//! One-way playlist snapshots for the current Spotify profile.
use super::*;
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};
mod google;
mod matching;
mod ui;

type Result<T> = std::result::Result<T, &'static str>;
const NETWORK: &str = "Could not reach Google. Check your connection and retry.";
const STORAGE: &str = "Could not save the YouTube connection. Check the Echofern data directory.";

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
struct Entry {
    id: String,
    title: String,
    channel: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Snapshot {
    tracks: Vec<Track>,
    // Indices refer to tracks in source order, including repeated songs.
    sources: Vec<(Entry, Option<usize>)>,
}
impl Snapshot {
    fn push(&mut self, entry: Entry, track: Option<Track>) {
        let index = track.map(|t| {
            self.tracks.push(t);
            self.tracks.len() - 1
        });
        self.sources.push((entry, index));
    }
    fn missing(&self) -> usize {
        self.sources.len() - self.tracks.len()
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct Library {
    credentials: Option<google::Credentials>,
    playlists: Vec<Entry>,
    #[serde(default)]
    paused: bool,
    synced: HashMap<String, Snapshot>,
}

#[derive(Default)]
pub(crate) struct State {
    library: Arc<Library>,
    busy: bool,
    job: Option<tokio::task::AbortHandle>,
    confirm: bool,
    motion: f32,
    pub(crate) picker: bool,
    next_refresh: Option<std::time::Instant>,
    message: String,
    auth_url: Option<String>,
    progress: Option<(usize, usize)>,
    started_at: Option<std::time::Instant>,
}

fn location(user: &str) -> PathBuf {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
    use ring::digest::{digest, SHA256};
    let id = URL_SAFE_NO_PAD.encode(digest(&SHA256, user.as_bytes()));
    user_data::data_dir()
        .join("youtube")
        .join(format!("{id}.json"))
}

fn save(path: &Path, lib: &Library) -> Result<()> {
    use std::io::Write;
    let parent = path.parent().ok_or(STORAGE)?;
    fs::create_dir_all(parent).map_err(|_| STORAGE)?;
    let tmp = parent.join(format!("{}.tmp", uuid::Uuid::new_v4()));
    let mut opts = fs::OpenOptions::new();
    opts.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        fs::set_permissions(parent, fs::Permissions::from_mode(0o700)).map_err(|_| STORAGE)?;
        opts.mode(0o600);
    }
    let mut file = opts.open(&tmp).map_err(|_| STORAGE)?;
    let result = (|| {
        let mut writer = std::io::BufWriter::new(&mut file);
        serde_json::to_writer(&mut writer, lib).map_err(|_| STORAGE)?;
        writer.flush().map_err(|_| STORAGE)?;
        drop(writer);
        file.sync_all().map_err(|_| STORAGE)?;
        fs::rename(&tmp, path).map_err(|_| STORAGE)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

pub(crate) enum Update {
    Progress(String),
    Meter(usize, usize),
    AuthUrl(String),
    Done(Result<(Arc<Library>, String)>),
}
enum Task {
    Connect,
    Refresh,
    Sync(String),
    Automatic,
    Toggle,
    Forget(String),
    Disconnect,
}
impl State {
    pub(crate) fn load(user: &str) -> Self {
        let mut state = Self::default();
        match fs::read(location(user)) {
            Ok(data) => match serde_json::from_slice(&data) {
                Ok(lib) => state.library = Arc::new(lib),
                Err(_) => {
                    state.message = "Saved lists could not be read. Reconnect to start over.".into()
                }
            },
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => state.message = STORAGE.into(),
            _ => (),
        }
        state
    }
    pub(crate) fn receive(&mut self, update: Update) {
        match update {
            Update::Progress(s) => {
                self.auth_url = None;
                self.message = s;
            }
            Update::Meter(done, total) => {
                self.auth_url = None;
                if total == 0 {
                    self.progress = None;
                    self.started_at = None;
                } else {
                    if self.started_at.is_none() {
                        self.started_at = Some(std::time::Instant::now());
                    }
                    self.progress = Some((done, total));
                }
            }
            Update::AuthUrl(u) => self.auth_url = Some(u),
            Update::Done(result) => {
                self.busy = false;
                self.auth_url = None;
                self.progress = None;
                self.started_at = None;
                match result {
                    Ok((library, msg)) => {
                        self.library = library;
                        self.message = msg;
                    }
                    Err(e) => self.message = e.into(),
                }
            }
        }
    }

    pub(crate) fn eta_label(&self) -> Option<String> {
        let (done, total) = self.progress?;
        if done == 0 || total == 0 || done >= total {
            return None;
        }
        // Wait for a small sample so track 1 never flashes a wild number like "362m left".
        if done < 10 && total > 30 {
            return Some("Estimating…".into());
        }
        let elapsed = self.started_at?.elapsed().as_secs_f32();
        if elapsed < 0.8 {
            return Some("Estimating…".into());
        }
        let remaining = ((elapsed / done as f32) * (total - done) as f32).round() as u64;
        if remaining < 10 {
            Some("~5s".into())
        } else if remaining < 30 {
            Some("~20s".into())
        } else if remaining < 60 {
            Some("< 1 min".into())
        } else {
            let mins = ((remaining + 30) / 60).max(1);
            Some(format!("~{mins} min"))
        }
    }

    pub(crate) fn cancel_sign_in(&mut self) {
        if let Some(job) = self.job.take() {
            job.abort();
        }
        self.busy = false;
        self.confirm = false;
        self.auth_url = None;
        self.progress = None;
        self.started_at = None;
        self.message.clear();
    }

    fn start(&mut self, jobs: &Jobs, task: Task) {
        if self.busy {
            return;
        }
        if jobs.user.is_empty() {
            self.message = "Sign in to Spotify first.".into();
            return;
        }
        if matches!(task, Task::Automatic | Task::Sync(_) | Task::Toggle) {
            self.next_refresh = Some(std::time::Instant::now() + Duration::from_secs(900));
        }
        self.busy = true;
        self.confirm = false;
        self.auth_url = None;
        self.progress = None;
        self.started_at = None;
        self.message = match task {
            Task::Connect => "Choose your Google account in the browser…",
            Task::Refresh => "Refreshing playlists…",
            Task::Sync(_) => "Reading YouTube playlist…",
            _ => "Updating local library…",
        }
        .into();
        let current = self.library.clone();
        let jobs = jobs.clone();
        self.job = Some(
            tokio::spawn(async move {
                let result = run(&jobs, task, current).await;
                jobs.send(Event::YouTube(Update::Done(result)));
            })
            .abort_handle(),
        );
    }
}

impl Drop for State {
    fn drop(&mut self) {
        if let Some(job) = self.job.take() {
            job.abort()
        }
    }
}

async fn run(jobs: &Jobs, task: Task, current: Arc<Library>) -> Result<(Arc<Library>, String)> {
    let path = location(&jobs.user);
    if matches!(task, Task::Disconnect) {
        match fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(STORAGE),
            _ => {
                return Ok((
                    Arc::default(),
                    "YouTube disconnected and local copies removed.".into(),
                ));
            }
        }
    }
    let mut lib = (*current).clone();
    let message = if matches!(task, Task::Toggle) {
        lib.paused = !lib.paused;
        if lib.paused {
            "Automatic updates paused."
        } else {
            "Automatic updates enabled."
        }
        .into()
    } else if let Task::Forget(id) = task {
        lib.synced.remove(&id);
        "Local copy removed.".into()
    } else {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(25))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| NETWORK)?;
        let interactive = matches!(task, Task::Connect);
        let jobs_for_url = jobs.clone();
        let (creds, token) = google::login(&client, lib.credentials.take(), interactive, move |u| {
            jobs_for_url.send(Event::YouTube(Update::AuthUrl(u.to_owned())));
        })
        .await?;
        lib.credentials = Some(creds);
        let mut batch = SearchBatch::default();
        if matches!(task, Task::Automatic) {
            // Re-scan playlists so newly created mixes & music playlists are picked up automatically.
            if let Ok(mut fresh) = google::list(&client, &token, None).await {
                if !fresh.iter().any(|p| p.id == "LL") {
                    fresh.push(Entry {
                        id: "LL".into(),
                        title: "Liked Music".into(),
                        channel: String::new(),
                    });
                }
                lib.playlists = fresh;
                lib.synced
                    .retain(|id, _| lib.playlists.iter().any(|p| p.id == *id));
            }
            let summary = auto_sync_music_playlists(jobs, &client, &token, &mut lib, &mut batch).await;
            summary
        } else if let Task::Sync(id) = task {
            let items = google::list(&client, &token, Some(&id)).await?;
            let mut music_items: Vec<Entry> = items
                .into_iter()
                .filter(matching::is_music_entry)
                .collect();
            if id == "LL" && music_items.len() > 200 {
                music_items.truncate(200);
            }
            let snapshot = resolve(jobs, &mut batch, music_items, lib.synced.get(&id)).await?;
            let summary = format!(
                "Synced {} songs from {} music items. Skipped {}.",
                snapshot.tracks.len(),
                snapshot.sources.len(),
                snapshot.missing()
            );
            lib.synced.insert(id, snapshot);
            summary
        } else {
            let mut lists = google::list(&client, &token, None).await?;
            // YouTube Data API v3 hides the built-in Liked Videos list ("LL") from playlists?mine=true.
            // Include it automatically so liked music songs sync into their own segregated playlist.
            if !lists.iter().any(|p| p.id == "LL") {
                lists.push(Entry {
                    id: "LL".into(),
                    title: "Liked Music".into(),
                    channel: String::new(),
                });
            }
            lib.playlists = lists;
            lib.synced
                .retain(|id, _| lib.playlists.iter().any(|p| p.id == *id));
            auto_sync_music_playlists(jobs, &client, &token, &mut lib, &mut batch).await
        }
    };
    save(&path, &lib)?;
    Ok((Arc::new(lib), message))
}

async fn auto_sync_music_playlists(
    jobs: &Jobs,
    client: &reqwest::Client,
    token: &str,
    lib: &mut Library,
    batch: &mut SearchBatch,
) -> String {
    let playlists = lib.playlists.clone();
    let mut synced_lists = 0usize;
    let mut skipped_non_music = 0usize;
    let mut failed = 0usize;
    let mut total_songs = 0usize;
    let total = playlists.len();

    for (idx, playlist) in playlists.iter().enumerate() {
        if matching::is_non_music_playlist(&playlist.title) {
            lib.synced.remove(&playlist.id);
            skipped_non_music += 1;
            continue;
        }
        jobs.send(Event::YouTube(Update::Meter(0, 0)));
        jobs.send(Event::YouTube(Update::Progress(format!(
            "Scanning YouTube list {} of {total}: {}…",
            idx + 1,
            playlist.title
        ))));
        let items = match google::list(client, token, Some(&playlist.id)).await {
            Ok(items) => items,
            Err(_) => {
                failed += 1;
                continue;
            }
        };
        // Always extract music songs from the built-in Liked Videos list ("LL"),
        // even when it also contains non-music liked videos.
        if playlist.id != "LL" && !matching::looks_like_music_playlist(&playlist.title, &items) {
            lib.synced.remove(&playlist.id);
            skipped_non_music += 1;
            continue;
        }
        let mut music_items: Vec<Entry> = items
            .into_iter()
            .filter(matching::is_music_entry)
            .collect();
        // Fast YouTube categoryId == "10" (Music) batch pre-filter on large lists (> 50 items)
        // so non-music videos (gaming, memes, shorts, tech, tutorials) are dropped in ~1s
        // before querying Spotify.
        if music_items.len() > 50 {
            jobs.send(Event::YouTube(Update::Progress(format!(
                "Filtering {} items in {} to Music only…",
                music_items.len(),
                playlist.title
            ))));
            let ids: Vec<String> = music_items.iter().map(|e| e.id.clone()).collect();
            let music_ids = google::filter_music_video_ids(client, token, &ids).await;
            if !music_ids.is_empty() {
                music_items.retain(|e| music_ids.contains(&e.id));
            } else if playlist.id == "LL" {
                // If YouTube's videos metadata batch returned empty (quota/throttle),
                // keep the 120 most recent liked items instead of hammering Spotify with 4,000+ videos.
                music_items.truncate(120);
            }
        }
        if playlist.id == "LL" && music_items.len() > 200 {
            music_items.truncate(200);
        }
        if music_items.is_empty() {
            lib.synced.remove(&playlist.id);
            skipped_non_music += 1;
            continue;
        }
        // Save each synced playlist to disk immediately so small playlists appear in seconds
        // without waiting for huge lists like Liked Music (LL).
        let _ = save(&location(&jobs.user), lib);
        match resolve(jobs, batch, music_items, lib.synced.get(&playlist.id)).await {
            Ok(snapshot) => {
                total_songs += snapshot.tracks.len();
                lib.synced.insert(playlist.id.clone(), snapshot);
                synced_lists += 1;
                let _ = save(&location(&jobs.user), lib);
            }
            Err(_) => failed += 1,
        }
    }

    if failed > 0 {
        format!(
            "Auto-synced {synced_lists} music playlists ({total_songs} songs). Skipped {skipped_non_music} non-music. {failed} failed."
        )
    } else {
        format!(
            "Auto-synced {synced_lists} music playlists ({total_songs} songs). Skipped {skipped_non_music} non-music."
        )
    }
}

// Keep only the chosen result, scoped to this account and this refresh.
// A miss must be retried on the next refresh as new songs become available.
#[derive(Default)]
struct SearchBatch {
    results: HashMap<(String, String), Option<Track>>,
    next_request: Option<tokio::time::Instant>,
}

async fn resolve(
    jobs: &Jobs,
    batch: &mut SearchBatch,
    items: Vec<Entry>,
    previous: Option<&Snapshot>,
) -> Result<Snapshot> {
    use futures_util::stream::{self, StreamExt};
    let pf = Pathfinder::new(jobs.api.clone());
    let total = items.len();

    let mut known = HashMap::new();
    if let Some(old) = previous {
        for (entry, index) in &old.sources {
            if let Some(track) = index
                .and_then(|i| old.tracks.get(i))
                .filter(|t| matching::choose(entry, vec![(*t).clone()]).is_some())
            {
                known.insert(entry.clone(), track.clone());
            }
        }
    }

    // Deduplicate lookups across the entire playlist and skip already-cached/known items immediately.
    let mut pending_keys: Vec<(Entry, String)> = Vec::new();
    let mut seen_pending: HashSet<(String, String)> = HashSet::new();
    for item in &items {
        if known.contains_key(item) {
            continue;
        }
        let key = (item.title.clone(), item.channel.clone());
        if batch.results.contains_key(&key) || !seen_pending.insert(key) {
            continue;
        }
        if let Some(query) = matching::query(item) {
            pending_keys.push((item.clone(), query));
        }
    }

    let pending_total = pending_keys.len();
    if pending_total > 0 {
        let done_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        // Run 6 Spotify searches concurrently with automatic retry on transient 429/network errors
        // so large lists stay super fast without dropping tracks to rate limits.
        let fetched: Vec<((String, String), Option<Track>)> = stream::iter(pending_keys)
            .map(|(item, query)| {
                let pf = &pf;
                let jobs = jobs.clone();
                let done_count = done_count.clone();
                async move {
                    let mut tracks = Vec::new();
                    for attempt in 0..2 {
                        match tokio::time::timeout(Duration::from_secs(15), load_search(pf, &query)).await {
                            Ok(Ok(s)) => {
                                tracks = s.tracks;
                                break;
                            }
                            _ if attempt == 0 => {
                                tokio::time::sleep(Duration::from_millis(300)).await;
                            }
                            _ => break,
                        }
                    }
                    let hit = matching::choose(&item, tracks);
                    let n = done_count.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                    if n == 1 || n == pending_total || n % 5 == 0 {
                        jobs.send(Event::YouTube(Update::Meter(n, pending_total)));
                        jobs.send(Event::YouTube(Update::Progress(format!(
                            "Fast-matching {n} of {pending_total} songs ({total} total)…"
                        ))));
                    }
                    ((item.title, item.channel), hit)
                }
            })
            .buffer_unordered(6)
            .collect()
            .await;

        for (key, hit) in fetched {
            batch.results.insert(key, hit);
        }
    }

    let mut snapshot = Snapshot::default();
    for item in items {
        let track = if let Some(hit) = known.get(&item) {
            Some(hit.clone())
        } else {
            let key = (item.title.clone(), item.channel.clone());
            batch.results.get(&key).cloned().flatten()
        };
        snapshot.push(item, track);
    }
    Ok(snapshot)
}

// Build the replacement off to the side. A failed search never commits a partial playlist.
async fn reconcile<F, Fut>(
    items: Vec<Entry>,
    previous: Option<&Snapshot>,
    batch: &mut SearchBatch,
    mut search: F,
) -> Result<Snapshot>
where
    F: FnMut(usize, String) -> Fut,
    Fut: std::future::Future<Output = Result<Vec<Track>>>,
{
    let mut known = HashMap::new();
    if let Some(old) = previous {
        for (entry, index) in &old.sources {
            if let Some(track) = index
                .and_then(|i| old.tracks.get(i))
                .filter(|t| matching::choose(entry, vec![(*t).clone()]).is_some())
            {
                known.insert(entry, track);
            }
        }
    }
    let mut snapshot = Snapshot::default();
    for (n, item) in items.into_iter().enumerate() {
        let track = if let Some(hit) = known.get(&item) {
            Some((*hit).clone())
        } else if let Some(query) = matching::query(&item) {
            // Both the search and the ranking depend on title and channel.
            // Check query first to exclude deleted, private and invalid entries.
            let key = (item.title.clone(), item.channel.clone());
            if let Some(hit) = batch.results.get(&key) {
                hit.clone()
            } else {
                // Space request starts by 280 ms. Time spent waiting for the
                // previous response already counts toward that interval.
                if let Some(deadline) = batch.next_request {
                    tokio::time::sleep_until(deadline).await;
                }
                batch.next_request = Some(tokio::time::Instant::now() + Duration::from_millis(280));
                let hit = matching::choose(&item, search(n, query).await?);
                batch.results.insert(key, hit.clone());
                hit
            }
        } else {
            None
        };
        snapshot.push(item, track);
    }
    Ok(snapshot)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn sync_reflects_reorders_removals_and_duplicates() {
        let item = |name: &str| Entry {
            id: name.into(),
            title: name.into(),
            channel: "Ferns - Topic".into(),
        };
        let track = |name: &str| Track {
            uri: format!("spotify:track:{name}"),
            title: name.into(),
            artist_names: "Ferns".into(),
            playable: true,
            ..Default::default()
        };
        let mut old = Snapshot::default();
        old.push(item("one"), Some(track("one")));
        old.push(item("two"), Some(track("two")));
        old.push(item("three"), Some(track("three")));
        // An upload that had no Spotify release during the first sync
        // should be matched as soon as the track becomes available.
        old.push(item("four"), None);
        let mut calls = 0;
        let items = vec![item("three"), item("four"), item("one"), item("four")];
        let new = reconcile(items, Some(&old), &mut SearchBatch::default(), |_, q| {
            calls += 1;
            assert_eq!(q, "ferns four");
            std::future::ready(Ok(vec![track("four")]))
        })
        .await
        .unwrap();
        assert_eq!(calls, 1);
        assert_eq!(
            new.tracks
                .iter()
                .map(|t| t.title.as_str())
                .collect::<Vec<_>>(),
            ["three", "four", "one", "four"]
        );
        let failed = reconcile(
            vec![item("one"), item("new")],
            Some(&old),
            &mut SearchBatch::default(),
            |_, _| async { Err("offline") },
        )
        .await;
        assert!(failed.is_err());
        assert_eq!(old.tracks.len(), 3);
    }
    #[tokio::test]
    async fn refresh_shares_lookups_but_never_carries_misses_into_the_next_batch() {
        let entry = |id: &str, channel: &str| Entry {
            id: id.into(),
            title: "Glow".into(),
            channel: channel.into(),
        };
        let mut calls = 0;
        let mut batch = SearchBatch::default();
        let mut search = |_, _: String| {
            calls += 1;
            std::future::ready(Ok(vec![Track {
                uri: "spotify:track:glow".into(),
                title: "Glow".into(),
                artist_names: "Ferns".into(),
                playable: true,
                ..Default::default()
            }]))
        };
        let first = vec![entry("a", "Ferns"), entry("b", "Guest")];
        let a = reconcile(first, None, &mut batch, &mut search)
            .await
            .unwrap();
        assert_eq!(a.tracks.len(), 1);
        let second = vec![
            entry("c", "Ferns"),
            entry("d", "Guest"),
            entry("", "Ferns"),
            entry("c", "Ferns"),
        ];
        let b = reconcile(second, None, &mut batch, &mut search)
            .await
            .unwrap();
        assert_eq!(b.tracks.len(), 2);
        assert_eq!(b.missing(), 2);
        assert_eq!(calls, 2);
        let mut retries = 0;
        reconcile(
            vec![entry("d", "Guest")],
            Some(&b),
            &mut SearchBatch::default(),
            |_, _| {
                retries += 1;
                std::future::ready(Ok(vec![]))
            },
        )
        .await
        .unwrap();
        assert_eq!(retries, 1);
    }

    #[test]
    fn local_snapshot_roundtrip() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let path = dir.join("playlists.json");
        let entry = Entry {
            id: "a".into(),
            title: "Example".into(),
            channel: "Uploader".into(),
        };
        let mut lib = Library::default();
        let mut list = Snapshot::default();
        for track in [Some(Track::default()), None, Some(Track::default())] {
            list.push(entry.clone(), track);
        }
        lib.synced.insert("list".into(), list);
        save(&path, &lib).unwrap();
        let restored: Library = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let list = &restored.synced["list"];
        assert_eq!(list.missing(), 1);
        assert_eq!(list.sources[2].1, Some(1));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}

#[cfg(all(test, feature = "lab"))]
pub(crate) fn sample() -> State {
    let mut snapshot = Snapshot::default();
    for (n, (title, artist)) in [
        ("Night Orchard", "Iris Cove"),
        ("Mosslight", "The Low Canopy"),
        ("Old tram session", "Unavailable"),
        ("Cloud Loom", "Field Arcade"),
        ("Winding Steps", "Pale Vale"),
    ]
    .iter()
    .enumerate()
    {
        let source = Entry {
            id: n.to_string(),
            title: title.to_string(),
            channel: artist.to_string(),
        };
        let track = (n != 2).then(|| Track {
            uri: format!("spotify:track:example{n}"),
            title: title.to_string(),
            artist_names: artist.to_string(),
            duration_ms: 183000 + n as u64 * 20100,
            playable: true,
            ..Default::default()
        });
        snapshot.push(source, track);
    }
    let mut lib = Library::default();
    lib.credentials = Some(serde_json::from_str(r#"{"client_id":"fixture"}"#).unwrap());
    lib.playlists.push(Entry {
        id: "example".into(),
        title: "Greenhouse radio".into(),
        channel: String::new(),
    });
    lib.synced.insert("example".into(), snapshot);
    let mut state = State::default();
    state.library = Arc::new(lib);
    state
}

pub(crate) const PREFIX: &str = "echofern:youtube:";

impl State {
    pub(crate) fn songs(&self) -> Vec<LibraryItem> {
        self.library
            .playlists
            .iter()
            .filter_map(|p| {
                let tracks = &self.library.synced.get(&p.id)?.tracks;
                if tracks.is_empty() {
                    return None;
                }
                Some(LibraryItem {
                    uri: format!("{PREFIX}{}", p.id),
                    name: p.title.clone(),
                    kind: LibraryKind::Playlist,
                    subtitle: format!("{} songs", tracks.len()),
                    count: Some(tracks.len() as u64),
                    ..Default::default()
                })
            })
            .collect()
    }
    fn due(&mut self, now: std::time::Instant) -> bool {
        let first = now + Duration::from_secs(30);
        now >= *self.next_refresh.get_or_insert(first) && !self.busy && !self.library.paused
    }
}
impl Desk {
    pub(crate) fn refresh_songs(&mut self, ctx: &mut Context) {
        if self.jobs.user.is_empty() || self.youtube.library.paused {
            return;
        }
        let now = std::time::Instant::now();
        if self.youtube.due(now) {
            self.youtube.next_refresh = Some(now + Duration::from_secs(900));
            for r in [Route::library(), self.route.clone()] {
                if (r == Route::library()
                    || r.uri().starts_with("spotify:playlist:")
                    || r.uri() == LIKED)
                    && !self.loading.contains_key(&r)
                    && self.v.selected_tracks.is_empty()
                {
                    self.reload(r);
                }
            }
            if self.youtube.library.credentials.is_some() && !self.youtube.library.synced.is_empty()
            {
                self.youtube.start(&self.jobs, Task::Automatic);
            }
        }
        if let Some(at) = self.youtube.next_refresh {
            ctx.request_repaint_after(
                at.saturating_duration_since(now)
                    .max(Duration::from_secs(2)),
            );
        }
    }
}
#[cfg(test)]
mod periodic_tests {
    use super::*;
    #[test]
    fn refresh_waits_for_idle_and_respects_pause() {
        let mut state = State::default();
        let now = std::time::Instant::now();
        assert!(!state.due(now));
        let later = now + Duration::from_secs(31);
        assert!(state.due(later));
        state.busy = true;
        assert!(!state.due(later));
        state.busy = false;
        Arc::make_mut(&mut state.library).paused = true;
        assert!(!state.due(later));
    }
}
