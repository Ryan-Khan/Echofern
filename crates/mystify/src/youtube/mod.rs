//! One-way playlist snapshots for the current Spotify profile.
use super::*;
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};
mod google;
mod matching;
mod mix;
mod recommend;
use mix::is_mix;
mod sync;
#[cfg(test)]
use sync::*;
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
    #[serde(default)]
    suggestions: HashMap<usize, Track>,
    #[serde(default)]
    confirmed: HashSet<String>,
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
    fn accept(&mut self, i: usize) -> Result<()> {
        let (entry, None) = self.sources.get(i).ok_or("Song no longer available.")? else {
            return Err("Song already matched.");
        };
        let track = self
            .suggestions
            .remove(&i)
            .ok_or("Suggestion no longer available.")?;
        self.confirmed.insert(entry.id.clone());
        let pos = self.sources[..i]
            .iter()
            .filter(|(_, n)| n.is_some())
            .count();
        self.tracks.insert(pos, track);
        self.sources[i].1 = Some(pos);
        for (_, n) in &mut self.sources[i + 1..] {
            if let Some(j) = n {
                *j += 1;
            }
        }
        Ok(())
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
    #[serde(default)]
    categories: HashMap<String, (bool, u64)>,
    #[serde(default)]
    linked: HashSet<String>,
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
    link: String,
    mixer: Option<mix::Mixer>,
    importing: Option<String>,
    draft: Option<(String, Arc<Library>)>,
    show_missing: bool,
    overview: Option<Arc<Vec<Track>>>,
    pub(super) silent: bool,
    auth_url: Option<String>,
    progress: Option<Progress>,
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

#[derive(Clone, Copy, Default)]
pub(crate) struct Progress {
    percent: u8,
    matches: usize,
}

pub(crate) enum Update {
    Preview(Arc<Library>),
    Progress(Progress, String),
    AuthUrl(String),
    Done(Result<(Arc<Library>, String)>),
}
enum Task {
    Connect,
    Refresh,
    Sync(String),
    Import(String),
    Add(String, Arc<Library>),
    Accept(String, usize),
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
        if matches!(&update, Update::Preview(_) | Update::Done(_)) {
            self.overview = None;
        }
        match update {
            Update::Preview(lib) => {
                if let Some(id) = &self.importing {
                    self.draft = Some((id.clone(), lib));
                } else {
                    self.library = lib;
                }
            }
            Update::Progress(mut progress, message) => {
                self.auth_url = None;
                if let Some(previous) = self.progress {
                    progress.percent = progress.percent.max(previous.percent);
                }
                self.progress = Some(progress);
                self.message = message;
            }
            Update::AuthUrl(u) => self.auth_url = Some(u),
            Update::Done(result) => {
                self.busy = false;
                self.auth_url = None;
                self.progress = None;
                self.job = None;
                // Long imports can outlive the interval. Start the clock on
                // completion so a slow run never immediately starts again.
                self.next_refresh = Some(std::time::Instant::now() + Duration::from_secs(900));
                let importing = self.importing.take();
                match result {
                    Ok((library, msg)) => {
                        if let Some(id) = importing {
                            if library.synced.contains_key(&id) {
                                self.draft = Some((id, library));
                            }
                        } else {
                            self.library = library;
                        }
                        self.message = msg;
                    }
                    Err(e) => self.message = e.into(),
                }
            }
        }
    }

    pub(crate) fn accepts(&self, id: tokio::task::Id) -> bool {
        self.job.as_ref().is_some_and(|job| job.id() == id)
    }

    pub(crate) fn cancel_sign_in(&mut self) {
        if let Some(job) = self.job.take() {
            job.abort();
        }
        self.busy = false;
        self.confirm = false;
        self.auth_url = None;
        self.progress = None;
        self.message.clear();
        self.mixer = None;
        self.importing = None;
        self.draft = None;
    }

    fn start(&mut self, jobs: &Jobs, task: Task) {
        if self.busy {
            if self.silent && matches!(task, Task::Import(_)) {
                self.cancel_sign_in();
            } else {
                return;
            }
        }
        if jobs.user.is_empty() {
            self.message = "Sign in to Spotify first.".into();
            return;
        }
        self.silent = matches!(task, Task::Automatic);
        self.importing = if let Task::Import(id) = &task {
            Some(id.clone())
        } else {
            None
        };
        if !self.silent {
            self.draft = None;
            self.show_missing = false;
        }
        self.busy = true;
        self.confirm = false;
        self.auth_url = None;
        self.progress = None;
        self.message = match task {
            Task::Connect => "Choose your Google account in the browser…",
            Task::Refresh => "Refreshing playlists…",
            Task::Sync(_) | Task::Import(_) => "Reading YouTube playlist…",
            _ => "Updating local library…",
        }
        .into();
        let current = self.library.clone();
        let jobs = jobs.clone();
        self.job = Some(
            tokio::spawn(async move {
                let started = std::time::Instant::now();
                let id = tokio::task::id();
                let result = run(&jobs, task, current).await;
                // Only fixed status strings and totals, never names, URLs or tokens.
                let status = match &result {
                    Ok((_, msg)) => msg.as_str(),
                    Err(error) => *error,
                };
                crate::crash::record(
                    "youtube",
                    format!("{status} in {:.1}s", started.elapsed().as_secs_f32()),
                );
                jobs.send(Event::YouTube(id, Update::Done(result)));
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

// Accept only the selected snapshot. Scheduled refreshes may have updated
// other playlists, settings or credentials while this preview was open.
fn add_draft(lib: &mut Library, id: &str, draft: &Library) -> Result<()> {
    let entry = draft
        .playlists
        .iter()
        .find(|p| p.id == id)
        .ok_or("Playlist unavailable.")?;
    let songs = draft
        .synced
        .get(id)
        .filter(|s| !s.tracks.is_empty())
        .ok_or("No playable matches yet.")?;
    if !lib.playlists.iter().any(|p| p.id == id) {
        lib.playlists.push(entry.clone());
        if !is_mix(id) {
            lib.linked.insert(id.to_owned());
        }
    }
    for (e, _) in &songs.sources {
        if let Some(&flag) = draft.categories.get(&e.id) {
            lib.categories.insert(e.id.clone(), flag);
        }
    }
    let merged = if is_mix(id) {
        songs.clone()
    } else {
        sync::merge(lib.synced.get(id), songs, false)
    };
    lib.synced.insert(id.to_owned(), merged);
    Ok(())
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
    let preview = matches!(task, Task::Import(_));
    let message = if let Task::Add(id, draft) = task {
        add_draft(&mut lib, &id, &draft)?;
        "Playlist added to your Echofern library.".into()
    } else if let Task::Accept(id, i) = task {
        lib.synced
            .get_mut(&id)
            .ok_or("Playlist unavailable.")?
            .accept(i)?;
        "Match saved on this device.".into()
    } else if matches!(task, Task::Toggle) {
        lib.paused = !lib.paused;
        if lib.paused {
            "Automatic updates paused."
        } else {
            "Automatic updates enabled."
        }
        .into()
    } else if let Task::Forget(id) = task {
        lib.synced.remove(&id);
        if lib.linked.remove(&id) || is_mix(&id) {
            lib.playlists.retain(|list| list.id != id);
        }
        "Local copy removed.".into()
    } else {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(25))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| NETWORK)?;
        let interactive = matches!(task, Task::Connect);
        let jobs_for_url = jobs.clone();
        let job_id = tokio::task::id();
        let (creds, token) =
            google::login(&client, lib.credentials.take(), interactive, move |u| {
                jobs_for_url.send(Event::YouTube(job_id, Update::AuthUrl(u.to_owned())));
            })
            .await?;
        lib.credentials = Some(creds);
        if interactive {
            // Liked videos have the same special ID for every Google account.
            lib.synced.retain(|id, _| is_mix(id));
            lib.categories.clear();
            lib.linked.clear();
        }
        let target = match task {
            Task::Sync(id) => Some(id),
            Task::Import(id) => {
                if !lib.playlists.iter().any(|p| p.id == id) {
                    let title = google::playlist_title(&client, &token, &id).await?;
                    lib.playlists.push(Entry {
                        id: id.clone(),
                        title,
                        channel: String::new(),
                    });
                    lib.linked.insert(id.clone());
                }
                Some(id)
            }
            _ => None,
        };
        sync::refresh(jobs, &client, &token, &mut lib, target, preview).await?
    };
    if !preview {
        save(&path, &lib)?;
    }
    Ok((Arc::new(lib), message))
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
        let partial = failed.unwrap();
        assert_eq!(partial.tracks.len(), 1);
        assert_eq!(partial.missing(), 1);
        assert_eq!(old.tracks.len(), 3);
    }
    #[tokio::test]
    async fn refresh_shares_lookups_and_automatically_uses_suggestions() {
        let entry = |id: &str, channel: &str| Entry {
            id: id.into(),
            title: "Glow".into(),
            channel: channel.into(),
        };
        let calls = std::cell::Cell::new(0);
        let mut batch = SearchBatch::default();
        let mut search = |_, _: String| {
            calls.set(calls.get() + 1);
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
        assert_eq!(a.tracks.len(), 2);
        // Two tracks-only queries and one Best match lookup for the Guest row.
        assert_eq!(calls.get(), 3);
        let second = vec![
            entry("c", "Ferns"),
            entry("d", "Guest"),
            entry("", "Ferns"),
            entry("c", "Ferns"),
        ];
        let b = reconcile(second, None, &mut batch, &mut search)
            .await
            .unwrap();
        assert_eq!(b.tracks.len(), 3);
        assert_eq!(b.missing(), 1);
        assert_eq!(calls.get(), 3, "the second list should reuse both lookups");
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
        assert_eq!(retries, 0);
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

#[cfg(test)]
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

#[cfg(all(test, feature = "lab"))]
pub(crate) fn sample_import() -> State {
    let mut state = sample();
    Arc::make_mut(&mut state.library)
        .synced
        .get_mut("example")
        .unwrap()
        .suggestions
        .insert(
            2,
            Track {
                title: "Old Tram Session".into(),
                artist_names: "Pale Vale".into(),
                playable: true,
                uri: "spotify:track:suggestion".into(),
                ..Default::default()
            },
        );
    let songs = Arc::make_mut(&mut state.library)
        .synced
        .get_mut("example")
        .unwrap();
    *songs = sync::merge(None, songs, false);
    state.draft = Some(("example".into(), state.library.clone()));
    state.message = "100% · 5 playable · 0 unmatched".into();
    let lib = Arc::make_mut(&mut state.library);
    lib.synced.clear();
    lib.playlists.clear();
    state.picker = true;
    state
}

const ALL: &str = "@all";
pub(crate) const PREFIX: &str = "echofern:youtube:";

impl State {
    pub(crate) fn all_songs(&mut self) -> Arc<Vec<Track>> {
        self.overview
            .get_or_insert_with(|| {
                let mut seen = HashSet::new();
                Arc::new(
                    self.library
                        .playlists
                        .iter()
                        .filter_map(|p| self.library.synced.get(&p.id))
                        .flat_map(|s| &s.tracks)
                        .filter(|t| seen.insert(&t.uri))
                        .cloned()
                        .collect(),
                )
            })
            .clone()
    }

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
                    subtitle: format!(
                        "{} · {} songs",
                        if is_mix(&p.id) {
                            "Local mix"
                        } else {
                            "YouTube"
                        },
                        tracks.len()
                    ),
                    count: Some(tracks.len() as u64),
                    ..Default::default()
                })
            })
            .collect()
    }
    fn due(&mut self, now: std::time::Instant) -> bool {
        let first = now + Duration::from_secs(30);
        now >= *self.next_refresh.get_or_insert(first)
            && !self.busy
            && self.mixer.is_none()
            && self.draft.is_none()
            && !self.library.paused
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
            let mut routes = vec![Route::library()];
            if self.route != Route::library() {
                routes.push(self.route.clone());
            }
            for r in routes {
                if (r == Route::library()
                    || r.uri().starts_with("spotify:playlist:")
                    || r.uri() == LIKED)
                    && !self.loading.contains_key(&r)
                    && self.v.selected_tracks.is_empty()
                {
                    self.reload(r);
                }
            }
            if self.youtube.library.credentials.is_some() {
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
    fn linked_playlist_is_private_to_preview_until_added() {
        let draft = sample().library.clone();
        let mut state = State::default();
        state.importing = Some("example".into());
        state.receive(Update::Preview(draft.clone()));
        assert!(state.songs().is_empty());
        assert!(state.all_songs().is_empty());
        state.receive(Update::Done(Ok((draft.clone(), "ready".into()))));
        assert!(state.library.linked.is_empty());
        assert!(state.songs().is_empty());
        let mut next = Library {
            paused: true,
            ..Default::default()
        };
        add_draft(&mut next, "example", &draft).unwrap();
        add_draft(&mut next, "example", &draft).unwrap();
        assert!(next.paused);
        assert!(next.linked.contains("example"));
        assert_eq!(next.playlists.len(), 1);
        state.receive(Update::Done(Ok((Arc::new(next), "added".into()))));
        assert_eq!(state.songs()[0].count, Some(4));
        assert_eq!(state.all_songs().len(), 4);
    }

    #[test]
    fn preview_rebuilds_overview_and_never_duplicates_a_song() {
        let mut state = State::default();
        assert!(state.all_songs().is_empty());
        let mut lib = (*sample().library).clone();
        lib.playlists.push(lib.playlists[0].clone());
        state.receive(Update::Preview(Arc::new(lib)));
        assert_eq!(state.all_songs().len(), 4);
    }
    #[test]
    fn finishing_a_long_sync_does_not_trigger_an_immediate_restart() {
        let mut state = State::default();
        let now = std::time::Instant::now();
        state.next_refresh = Some(now);
        state.busy = true;
        for percent in [40, 49, 35, 54, 99] {
            state.receive(Update::Progress(
                Progress {
                    percent,
                    matches: 3,
                },
                String::new(),
            ));
            assert!(state.progress.unwrap().percent >= percent.max(40));
        }
        state.receive(Update::Done(Ok((Arc::default(), "Done".into()))));
        assert!(!state.due(now + Duration::from_secs(899)));
        assert!(state.due(now + Duration::from_secs(901)));
        assert!(state.progress.is_none());
    }

    #[tokio::test]
    async fn cancelled_job_cannot_overwrite_a_new_preview() {
        let mut state = State::default();
        let old = tokio::spawn(std::future::pending::<()>());
        state.job = Some(old.abort_handle());
        assert!(state.accepts(old.id()));
        state.cancel_sign_in();
        let next = tokio::spawn(std::future::pending::<()>());
        state.job = Some(next.abort_handle());
        assert!(!state.accepts(old.id()));
        assert!(state.accepts(next.id()));
    }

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

#[cfg(all(test, feature = "lab"))]
pub(crate) fn sample_mix() -> State {
    let mut state = sample();
    let lib = Arc::make_mut(&mut state.library);
    lib.playlists.push(Entry {
        id: "example2".into(),
        title: "Evening commute".into(),
        channel: String::new(),
    });
    let mut s = Snapshot::default();
    for (entry, n) in &lib.synced["example"].sources[..2] {
        s.push(
            entry.clone(),
            n.map(|j| lib.synced["example"].tracks[j].clone()),
        );
    }
    lib.synced.insert("example2".into(), s);
    state.picker = true;
    state
}
