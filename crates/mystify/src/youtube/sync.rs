//! One bounded pipeline for manual, scheduled and single-playlist refreshes.
use super::*;
use futures_util::stream::{self, FuturesUnordered, StreamExt};
use std::collections::VecDeque;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc;

const CATALOG_THREADS: usize = 6;
const GOOGLE_THREADS: usize = 4;
const CATEGORY_TTL: u64 = 7 * 86400;
type Key = (String, String);

fn key(item: &Entry) -> Key {
    (item.title.clone(), item.channel.clone())
}

#[derive(Default)]
pub(super) struct SearchBatch {
    results: HashMap<Key, Option<Track>>,
    failed: HashSet<Key>,
    unresolved: HashSet<Key>,
    model: recommend::Model,
    index: recommend::Index,
    confirmed: HashMap<String, Track>,
    suggestions: HashMap<Key, Track>,
    saved: HashMap<String, Track>,
    hits: usize,
}

impl SearchBatch {
    // Only use pages from this Spotify profile. The ordinary matcher still
    // checks playability, title, artist and version for every cached candidate.
    fn index(&mut self, track: Track) {
        self.index.add(track);
    }

    fn from_cache(user: &str) -> Self {
        let mut batch = Self::default();
        let mut uris = vec![LIKED.to_owned()];
        if let Some(Page::Library(lib)) = page_cache::load(user, &Route::library()) {
            uris.extend(
                lib.items.into_iter().map(|e| e.uri).filter(|u| {
                    u.starts_with("spotify:playlist:") || u.starts_with("spotify:album:")
                }),
            );
        }
        for uri in uris {
            let Some(page) = page_cache::load(user, &Route::item(&uri)) else {
                continue;
            };
            let Some((_, _, tracks)) = page.playback() else {
                continue;
            };
            for t in tracks {
                batch.index(t.clone());
            }
        }
        batch
    }

    fn local_match(&self, item: &Entry, query: &str) -> Option<Track> {
        matching::choose(item, self.index.exact_candidates(query))
    }

    fn remember(&mut self, snapshot: &Snapshot) {
        for (i, (item, index)) in snapshot.sources.iter().enumerate() {
            let Some(track) = index
                .and_then(|n| snapshot.tracks.get(n))
                .or_else(|| snapshot.suggestions.get(&i))
                .filter(|t| t.is_playable())
            else {
                self.unresolved.insert(key(item));
                continue;
            };
            self.index.add(track.clone());
            if snapshot.confirmed.contains(&item.id) {
                if !self.confirmed.contains_key(&item.id) {
                    self.model.learn(item, track);
                }
                self.confirmed.insert(item.id.clone(), track.clone());
            } else {
                self.saved.insert(item.id.clone(), track.clone());
            }
            self.results
                .entry(key(item))
                .or_insert_with(|| Some(track.clone()));
        }
    }

    // Keep search slots full as pages arrive. A slow lookup on page one must
    // never hold up the other five slots, category checks, or page two.
    async fn consume<F, Fut>(
        &mut self,
        mut pages: mpsc::UnboundedReceiver<Chunk>,
        mut search: F,
        mut progress: impl FnMut(&Self, &ScanState, bool, usize, usize),
    ) -> ScanState
    where
        F: FnMut(usize, String, bool) -> Fut,
        Fut: std::future::Future<Output = Result<Vec<Track>>>,
    {
        let mut state = ScanState::default();
        let mut visited = HashSet::new();
        let mut pending: VecDeque<(usize, Key, Entry, String)> = VecDeque::new();
        let mut regular = std::mem::take(&mut self.unresolved);
        let mut running = FuturesUnordered::new();
        let (mut closed, mut total, mut done) = (false, 0, 0);
        loop {
            while running.len() < CATALOG_THREADS {
                let Some((n, k, item, query)) = pending.pop_front() else {
                    break;
                };
                let future = search(n, query.clone(), regular.contains(&k));
                running.push(async move { (n, k, item, query, future.await) });
            }
            if closed && running.is_empty() {
                break;
            }
            tokio::select! {
                chunk = pages.recv(), if !closed => {
                    let Some(chunk) = chunk else {
                        closed = true;
                        if done < total { progress(self, &state, true, done, total); }
                        continue;
                    };
                    state.read += chunk.read;
                    state.totals.extend(chunk.totals);
                    state.incomplete.extend(chunk.incomplete);
                    state.error = chunk.error.or(state.error);
                    for (id, entries) in chunk.lists {
                        let list = state.lists.entry(id).or_default();
                        for item in entries {
                            let k = key(&item);
                            if self.confirmed.contains_key(&item.id) || self.saved.contains_key(&item.id) {
                                self.hits+=1;
                            } else if visited.insert(k.clone()) {
                                if self.results.get(&k).is_some_and(Option::is_some) {
                                    self.hits += 1;
                                } else if !self.results.contains_key(&k) && !self.failed.contains(&k) {
                                    if let Some(q) = matching::query(&item) {
                                        if let Some(track) = self.local_match(&item, &q) {
                                            self.results.insert(k, Some(track));
                                            self.hits += 1;
                                        } else {
                                            if let Some((track,certain))=self.model.rank(&item,&self.index.nearest(&q)) {
                                                if certain {
                                                    self.results.insert(k,Some(track));
                                                    self.hits+=1;
                                                    list.push(item);
                                                    continue;
                                                }
                                                self.suggestions.insert(k.clone(),track);
                                            }
                                            pending.push_back((total, k, item.clone(), q));
                                            total += 1;
                                        }
                                    }
                                }
                            }
                            list.push(item);
                        }
                    }
                    progress(self, &state, false, done, total);
                }
                Some((n,k,item,query,result)) = running.next(), if !running.is_empty() => {
                    match result {
                        Ok(tracks) => {
                            let first = tracks.iter().find(|t| playable_song(t)).cloned();
                            let mut track = if regular.contains(&k) {
                                // The Search button uses this same query. Respect Spotify's
                                // order even for edits, mashups and incomplete credits.
                                first
                            } else {
                                matching::choose(&item, tracks.clone())
                            };
                            if track.is_none() && regular.insert(k.clone()) {
                                if let Some(hit) = self.model.rank(&item,&tracks).map(|r| r.0)
                                    .or_else(|| matching::catalog_fallback(&item,&tracks))
                                    .or_else(|| tracks.into_iter().find(playable_song)) {
                                    self.suggestions.insert(k.clone(),hit);
                                }
                                pending.push_back((n,k,item,query));
                                continue;
                            }
                            if track.is_none() {
                                if let Some(short) = matching::alternate(&item,&query) {
                                    if short != query && matching::query(&item).as_ref() == Some(&query) {
                                        pending.push_back((n,k,item,short));
                                        continue;
                                    }
                                }
                                track = self.suggestions.remove(&k);
                            } else {
                                self.suggestions.remove(&k);
                            }
                            self.hits += usize::from(track.is_some());
                            self.results.insert(k, track);
                        }
                        Err(_) => {
                            if let Some(t) = self.suggestions.remove(&k) {
                                self.results.insert(k,Some(t));
                                self.hits+=1;
                            } else {
                                self.failed.insert(k);
                            }
                        }
                    }
                    done += 1;
                    if self.hits == 1 || done == 1 || done == total || done % 5 == 0 {
                        progress(self, &state, closed, done, total);
                    }
                }
            }
        }
        state
    }

    #[cfg(test)]
    async fn fill<'a, F, Fut>(
        &mut self,
        items: impl Iterator<Item = &'a Entry>,
        mut search: F,
        mut progress: impl FnMut(&Self, usize, usize),
    ) where
        F: FnMut(usize, String) -> Fut,
        Fut: std::future::Future<Output = Result<Vec<Track>>>,
    {
        let (tx, rx) = mpsc::unbounded_channel();
        let mut chunk = Chunk::default();
        chunk.lists.insert(String::new(), items.cloned().collect());
        tx.send(chunk).unwrap();
        drop(tx);
        let mut last = None;
        self.consume(
            rx,
            |n, q, _| search(n, q),
            |batch, _, _, done, total| {
                if last != Some(done) {
                    progress(batch, done, total);
                    last = Some(done);
                }
            },
        )
        .await;
    }

    fn collect(&self, items: impl Iterator<Item = Entry>) -> Snapshot {
        let mut snapshot = Snapshot::default();
        for item in items {
            let k = key(&item);
            let track = if item.id.is_empty() {
                None
            } else {
                if let Some(t) = self.confirmed.get(&item.id) {
                    snapshot.confirmed.insert(item.id.clone());
                    Some(t.clone())
                } else if let Some(t) = self.saved.get(&item.id) {
                    Some(t.clone())
                } else {
                    if let Some(t) = self.suggestions.get(&k) {
                        snapshot
                            .suggestions
                            .insert(snapshot.sources.len(), t.clone());
                    }
                    self.results.get(&k).cloned().flatten()
                }
            };
            snapshot.push(item, track);
        }
        snapshot
    }
}

fn category_batches<'a>(
    items: impl Iterator<Item = &'a Entry>,
    categories: &HashMap<String, (bool, u64)>,
    now: u64,
) -> Vec<Vec<String>> {
    let mut seen = HashSet::new();
    let missing: Vec<_> = items
        .filter(|item| {
            seen.insert(&item.id)
                && !categories.get(&item.id).is_some_and(|(_, checked)| {
                    now.checked_sub(*checked)
                        .is_some_and(|age| age < CATEGORY_TTL)
                })
        })
        .map(|e| e.id.clone())
        .collect();
    missing.chunks(50).map(|c| c.to_vec()).collect()
}

fn playable_song(t: &Track) -> bool {
    t.is_playable()
        && t.uri
            .strip_prefix("spotify:track:")
            .is_some_and(|id| !id.is_empty())
}

// Spotify omits Best match from the Songs list on some searches.
fn first_song(page: mystify_core::catalog::SearchData) -> Vec<Track> {
    use mystify_core::catalog::TopResult;
    let best = match page.top {
        Some(TopResult::Track(t)) if playable_song(&t) => Some(t),
        _ => None,
    };
    best.or_else(|| page.tracks.into_iter().find(playable_song))
        .into_iter()
        .collect()
}

struct Search<'a> {
    pf: &'a Pathfinder,
    desktop: std::sync::atomic::AtomicBool,
    throttled: std::sync::atomic::AtomicBool,
    failures: std::sync::atomic::AtomicUsize,
}

impl Search<'_> {
    async fn tracks(&self, query: String, regular: bool) -> Result<Vec<Track>> {
        use std::sync::atomic::Ordering::Relaxed;
        if self.throttled.load(Relaxed) {
            return Err("Spotify is busy. Retry later.");
        }
        // A dead endpoint should not cost a full timeout per song.
        if self.failures.load(Relaxed) >= CATALOG_THREADS {
            return Err("Spotify search unavailable.");
        }
        let result = self.lookup(query, regular).await;
        if result.is_ok() {
            self.failures.store(0, Relaxed);
        } else {
            self.failures.fetch_add(1, Relaxed);
        }
        result
    }
    async fn lookup(&self, query: String, regular: bool) -> Result<Vec<Track>> {
        use mystify_core::error::SpotifyError;
        use std::sync::atomic::Ordering::Relaxed;
        let timeout = Duration::from_secs(7);
        if !regular && !self.desktop.load(Relaxed) {
            // A short first page is enough for a targeted song + artist query.
            let request = self.pf.search_group("searchTracks", &query, 0, 15);
            match tokio::time::timeout(timeout, request).await {
                Ok(Ok(reply)) if reply.pointer("/data/searchV2/tracksV2/items").is_some() => {
                    return Ok(mystify_core::catalog::parse_search(&reply, &query).tracks);
                }
                Ok(Err(SpotifyError::Status { status: 429, .. })) => {
                    self.throttled.store(true, Relaxed);
                    return Err("Spotify is busy. Retry later.");
                }
                Ok(Err(SpotifyError::Status { status: 200, .. })) | Ok(Ok(_)) => {
                    // If the group query is unsupported, use the app's normal
                    // search endpoint for the rest of this refresh.
                    self.desktop.store(true, Relaxed);
                }
                _ => {
                    self.desktop.store(true, Relaxed);
                }
            }
        }
        if self.throttled.load(Relaxed) {
            return Err("Spotify is busy. Retry later.");
        }
        match tokio::time::timeout(timeout, load_search(self.pf, &query)).await {
            Ok(Ok(page)) => Ok(first_song(page)),
            Ok(Err(SpotifyError::Status { status: 429, .. })) => {
                self.throttled.store(true, Relaxed);
                Err("Spotify is busy. Retry later.")
            }
            _ => Err("Spotify search unavailable."),
        }
    }
}

enum Scan {
    Page(String, Vec<Entry>, usize),
    Failed(String, &'static str),
}

// Keep the saved order even when YouTube rotates a Mix. Multiple videos
// and album/single releases can all identify one recording.
pub(super) fn merge(previous: Option<&Snapshot>, fresh: &Snapshot, partial: bool) -> Snapshot {
    let mut out = Snapshot::default();
    let mut videos = HashSet::new();
    let mut uris = HashSet::new();
    let mut recordings: HashMap<_, Vec<u64>> = HashMap::new();
    for list in previous.into_iter().chain([fresh]) {
        for (i, (entry, index)) in list.sources.iter().enumerate() {
            let Some(t) = index
                .and_then(|n| list.tracks.get(n))
                .or_else(|| list.suggestions.get(&i))
                .filter(|t| t.is_playable())
            else {
                continue;
            };
            if !videos.insert(entry.id.clone()) || !uris.insert(t.uri.clone()) {
                continue;
            }
            let title = recommend::compact(&t.title);
            let artist = recommend::compact(&t.artist_names);
            if !title.is_empty() && !artist.is_empty() {
                let durations = recordings.entry((title, artist)).or_default();
                if durations
                    .iter()
                    .any(|&d| d == 0 || t.duration_ms == 0 || d.abs_diff(t.duration_ms) <= 3000)
                {
                    continue;
                }
                durations.push(t.duration_ms);
            }
            if list.confirmed.contains(&entry.id) {
                out.confirmed.insert(entry.id.clone());
            }
            out.push(entry.clone(), Some(t.clone()));
        }
    }
    for list in std::iter::once(fresh).chain(previous.filter(|_| partial)) {
        for (entry, _) in &list.sources {
            if videos.insert(entry.id.clone()) {
                out.push(entry.clone(), None);
            }
        }
    }
    out
}

#[derive(Default)]
struct ScanState {
    lists: HashMap<String, Vec<Entry>>,
    incomplete: HashSet<String>,
    totals: HashMap<String, usize>,
    read: usize,
    error: Option<&'static str>,
}

type Chunk = ScanState;

impl ScanState {
    fn progress(
        &self,
        count: usize,
        closed: bool,
        done: usize,
        lookups: usize,
        matches: usize,
    ) -> (Progress, String) {
        // Reserve the second half for outstanding Spotify requests. Total
        // search work is only known after the last YouTube page is checked.
        let (percent, label) = if closed {
            (
                50 + 49 * done / lookups.max(1),
                format!("Spotify · {done} of {lookups} searches"),
            )
        } else {
            let total: usize = self.totals.values().sum();
            if total > 0 && self.totals.len() == count {
                (
                    49 * self.read.min(total) / total,
                    format!("YouTube · {} of {total} items checked", self.read),
                )
            } else {
                (0, format!("YouTube · {} items checked", self.read))
            }
        };
        (
            Progress {
                percent: percent.min(99) as u8,
                matches,
            },
            label,
        )
    }

    fn apply(&self, batch: &SearchBatch, lib: &mut Library, preview: bool) {
        for (id, entries) in &self.lists {
            let fresh = batch.collect(entries.iter().cloned());
            let snapshot = merge(
                lib.synced.get(id),
                &fresh,
                preview || self.incomplete.contains(id),
            );
            lib.synced.insert(id.clone(), snapshot);
        }
    }
}

// Both halves live in the same task. Closing a profile cancels outstanding
// Google and Spotify requests together, including an in-flight next page.
async fn scan(
    ids: &[String],
    client: &reqwest::Client,
    token: &str,
    tx: tokio::sync::mpsc::UnboundedSender<Scan>,
) {
    stream::iter(ids.iter().cloned())
        .for_each_concurrent(GOOGLE_THREADS, |id| {
            let tx = tx.clone();
            async move {
                let result = google::pages(client, token, Some(&id), |items, total| {
                    let _ = tx.send(Scan::Page(id.clone(), items, total));
                })
                .await;
                if let Err(e) = result {
                    let _ = tx.send(Scan::Failed(id, e));
                }
            }
        })
        .await;
}

pub(super) async fn refresh(
    jobs: &Jobs,
    client: &reqwest::Client,
    token: &str,
    lib: &mut Library,
    target: Option<String>,
    preview: bool,
) -> Result<String> {
    let user = jobs.user.clone();
    let local = tokio::task::spawn_blocking(move || SearchBatch::from_cache(&user));
    let one = target.is_some();
    let ids = if let Some(id) = target {
        vec![id]
    } else {
        let mut fresh = google::list(client, token, None).await?;
        if !fresh.iter().any(|p| p.id == "LL") {
            fresh.push(Entry {
                id: "LL".into(),
                title: "Liked Music".into(),
                channel: String::new(),
            });
        }
        // The mine=true endpoint excludes playlists saved from other channels.
        lib.linked.retain(|id| !fresh.iter().any(|p| &p.id == id));
        fresh.extend(
            lib.playlists
                .iter()
                .filter(|p| is_mix(&p.id) || lib.linked.contains(&p.id))
                .cloned(),
        );
        let available: HashSet<_> = fresh.iter().map(|e| &e.id).collect();
        lib.synced.retain(|id, _| available.contains(id));
        lib.playlists = fresh;
        lib.playlists
            .iter()
            .filter(|e| !is_mix(&e.id))
            .map(|e| e.id.clone())
            .collect()
    };
    let mut failed_checks = HashSet::new();
    let count = ids.len();
    let mut batch = local.await.unwrap_or_default();
    for (id, old) in &lib.synced {
        if !is_mix(id) {
            batch.remember(old);
        }
    }
    if preview {
        // Reuse confirmed matches, but never present an unread old list as a fresh draft.
        lib.synced.remove(&ids[0]);
    }
    let pf = Pathfinder::new(jobs.api.clone());
    let catalog = Search {
        pf: &pf,
        desktop: Default::default(),
        throttled: Default::default(),
        failures: Default::default(),
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let (tx, mut rx) = mpsc::unbounded_channel();
    let (ready, songs_rx) = mpsc::unbounded_channel();
    let mut categories = lib.categories.clone();
    let mut seen = HashSet::new();
    let check = async {
        let ready = ready;
        let mut pages = Vec::new();
        while rx.recv_many(&mut pages, GOOGLE_THREADS).await > 0 {
            let mut chunk = Chunk::default();
            let mut candidates = Vec::new();
            let mut new_ids = Vec::new();
            for page in pages.drain(..) {
                match page {
                    Scan::Failed(id, e) => {
                        chunk.error = Some(e);
                        chunk.incomplete.insert(id);
                    }
                    Scan::Page(id, items, total) => {
                        chunk.totals.insert(id.clone(), total);
                        chunk.read += items.len();
                        chunk.lists.entry(id.clone()).or_default();
                        for item in items.into_iter().filter(matching::is_music_entry) {
                            if seen.insert(item.id.clone()) {
                                new_ids.push(item.clone());
                            }
                            candidates.push((id.clone(), item));
                        }
                    }
                }
            }
            let batches = category_batches(new_ids.iter(), &categories, now);
            let mut checks = stream::iter(batches)
                .map(|ids| async move {
                    let result = google::categories(client, token, ids.join(",")).await;
                    (ids, result)
                })
                .buffer_unordered(GOOGLE_THREADS);
            while let Some((ids, result)) = checks.next().await {
                match result {
                    Ok(flags) => {
                        for id in ids {
                            categories.remove(&id);
                        }
                        categories.extend(flags.into_iter().map(|(id, music)| (id, (music, now))));
                    }
                    Err(e) => {
                        chunk.error = Some(e);
                        failed_checks.extend(ids);
                    }
                }
            }
            for (id, item) in candidates {
                if failed_checks.contains(&item.id) {
                    chunk.incomplete.insert(id.clone());
                }
                if matches!(categories.get(&item.id), Some((true, _))) {
                    chunk.lists.get_mut(&id).unwrap().push(item);
                }
            }
            let _ = ready.send(chunk);
        }
    };
    let job = tokio::task::id();
    let mut last_preview: Option<std::time::Instant> = None;
    let mut last_tracks = 0;
    let mut last_report = None;
    let consume = batch.consume(
        songs_rx,
        |_, q, regular| catalog.tracks(q, regular),
        |batch, state, closed, done, pending| {
            let hits = batch.hits;
            let (progress, label) = state.progress(count, closed, done, pending, hits);
            if last_report != Some((progress.percent, hits, state.read, done)) {
                jobs.send(Event::YouTube(job, Update::Progress(progress, label)));
                last_report = Some((progress.percent, hits, state.read, done));
            }
            if last_preview.is_some_and(|t| t.elapsed() < Duration::from_millis(600))
                && !(last_tracks == 0 && hits > 0)
            {
                return;
            }
            if last_preview.is_none()
                || hits != last_tracks
                || (hits == 0 && state.lists.values().any(|v| !v.is_empty()))
            {
                let mut view = lib.clone();
                state.apply(batch, &mut view, true);
                if last_tracks == 0 && hits > 0 {
                    crate::crash::record("youtube", "First match ready");
                }
                jobs.send(Event::YouTube(job, Update::Preview(Arc::new(view))));
                last_tracks = hits;
                last_preview = Some(std::time::Instant::now());
            }
        },
    );
    crate::crash::record("youtube", "Reading playlists");
    let (_, _, state) = tokio::join!(scan(&ids, client, token, tx), check, consume);
    lib.categories = categories;
    if !one && state.incomplete.is_empty() {
        lib.categories.retain(|id, _| seen.contains(id));
    }
    let previous: HashSet<_> = ids
        .iter()
        .flat_map(|id| {
            lib.synced
                .get(id)
                .into_iter()
                .flat_map(move |s| s.tracks.iter().map(move |t| (id.clone(), t.uri.clone())))
        })
        .collect();
    state.apply(&batch, lib, false);
    let added: usize = ids
        .iter()
        .filter_map(|id| {
            lib.synced.get(id).map(|s| {
                s.tracks
                    .iter()
                    .filter(|t| !previous.contains(&(id.clone(), t.uri.clone())))
                    .count()
            })
        })
        .sum();
    let songs: usize = ids
        .iter()
        .filter_map(|id| lib.synced.get(id))
        .map(|s| s.tracks.len())
        .sum();
    let missing: usize = ids
        .iter()
        .filter_map(|id| lib.synced.get(id))
        .map(Snapshot::missing)
        .sum();
    let mut msg = format!("{added} new · {songs} playable · {missing} unmatched");
    if state.error.is_none() && batch.failed.is_empty() {
        msg = format!("100% · {msg}");
    }
    if let Some(error) = state.error {
        msg.push_str(&format!(" · {error}"));
    }
    if !batch.failed.is_empty() {
        if catalog.throttled.load(std::sync::atomic::Ordering::Relaxed) {
            msg.push_str(" · Spotify rate limit reached. Retry later.");
        } else {
            msg.push_str(&format!(
                " · {} Spotify lookups need a retry.",
                batch.failed.len()
            ));
        }
    }
    Ok(msg)
}

#[cfg(test)]
pub(super) async fn reconcile<F, Fut>(
    items: Vec<Entry>,
    previous: Option<&Snapshot>,
    batch: &mut SearchBatch,
    search: F,
) -> Result<Snapshot>
where
    F: FnMut(usize, String) -> Fut,
    Fut: std::future::Future<Output = Result<Vec<Track>>>,
{
    if let Some(old) = previous {
        batch.remember(old);
    }
    batch.fill(items.iter(), search, |_, _, _| {}).await;
    Ok(batch.collect(items.into_iter()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(n: usize) -> Entry {
        Entry {
            id: n.to_string(),
            title: format!("Orchard {n}"),
            channel: "Ferns - Topic".into(),
        }
    }

    fn track(n: usize) -> Track {
        Track {
            uri: format!("spotify:track:{n}"),
            title: format!("Orchard {n}"),
            artist_names: "Ferns".into(),
            playable: true,
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn retry_shorter_query_once_and_recover_song() {
        let mut batch = SearchBatch::default();
        let mut e = entry(7);
        e.title = "Orchard 7 - Ferns".into();
        let mut calls = vec![];
        let result = reconcile(vec![e], None, &mut batch, |_, q| {
            calls.push(q.clone());
            async move {
                Ok(if q == "orchard 7" {
                    vec![track(7)]
                } else {
                    vec![]
                })
            }
        })
        .await
        .unwrap();
        assert_eq!(calls, ["orchard 7 ferns", "orchard 7 ferns", "orchard 7"]);
        assert_eq!(result.tracks.len(), 1);
    }

    #[test]
    fn broad_local_retrieval_handles_typos_and_conflicting_artists() {
        let mut index = recommend::Index::default();
        for i in 0..2000 {
            index.add(track(i));
        }
        let model = recommend::Model::default();
        let mut e = entry(1999);
        e.title = "Orchard 1999".into();
        let found = index.nearest("orchrd 1999");
        assert!(found.len() <= 24);
        assert_eq!(model.rank(&e, &found).unwrap().0.uri, track(1999).uri);
        e.channel = "Various".into();
        assert!(!model.rank(&e, &found).unwrap().1);
    }

    #[test]
    fn confirmation_preserves_order_and_survives_a_refresh() {
        let mut old = Snapshot::default();
        old.push(entry(0), Some(track(0)));
        old.push(entry(1), None);
        old.push(entry(2), Some(track(2)));
        old.suggestions.insert(1, track(1));
        old.accept(1).unwrap();
        assert_eq!(old.sources[2].1, Some(2));
        assert!(old.accept(1).is_err());
        let mut batch = SearchBatch::default();
        batch.remember(&old);
        let mut renamed = entry(1);
        renamed.title = "New caption".into();
        let synced = batch.collect([renamed].into_iter());
        assert_eq!(synced.tracks[0].uri, track(1).uri);
        assert!(synced.confirmed.contains(&entry(1).id));
    }

    #[tokio::test]
    async fn local_library_match_skips_remote_search_and_rejects_other_artists() {
        let mut batch = SearchBatch::default();
        batch.index(track(0));
        let mut wrong = track(1);
        wrong.artist_names = "Unrelated".into();
        batch.index(wrong);
        let items = [entry(0), entry(1)];
        let mut calls = 0;
        batch
            .fill(
                items.iter(),
                |_, q| {
                    calls += 1;
                    assert_eq!(q, "ferns orchard 1");
                    async { Ok(vec![track(1)]) }
                },
                |_, _, _| {},
            )
            .await;
        assert_eq!(calls, 1);
        assert_eq!(batch.collect(items.into_iter()).tracks.len(), 2);
    }

    #[tokio::test]
    async fn next_page_search_finishes_while_first_page_is_still_blocked() {
        let (tx, rx) = mpsc::unbounded_channel();
        let send = move |n| {
            let mut chunk = Chunk::default();
            chunk.lists.insert("a".into(), vec![entry(n)]);
            chunk.totals.insert("a".into(), 2);
            chunk.read = 1;
            tx.send(chunk).unwrap();
        };
        send(0);
        let first = tokio::sync::Notify::new();
        let second = tokio::sync::Notify::new();
        let mut batch = SearchBatch::default();
        let mut percentages = Vec::new();
        let mut order = Vec::new();
        let consume = batch.consume(
            rx,
            |n, _, _| {
                let (first, second) = (&first, &second);
                async move {
                    if n == 0 {
                        first.notify_one();
                        second.notified().await;
                    } else {
                        second.notify_one();
                    }
                    Ok(vec![track(n)])
                }
            },
            |b, state, closed, done, pending| {
                let (progress, _) = state.progress(1, closed, done, pending, b.hits);
                percentages.push(progress.percent);
                if done == 1 && b.hits > 0 {
                    let partial = b.collect(state.lists["a"].iter().cloned());
                    order.push(partial.tracks[0].title.clone());
                }
            },
        );
        let enqueue = async {
            first.notified().await;
            send(1);
            drop(send);
        };
        let (_, state) = tokio::time::timeout(Duration::from_secs(2), async {
            tokio::join!(enqueue, consume)
        })
        .await
        .expect("later pages must not wait for the first search");
        assert_eq!(order.first().unwrap(), "Orchard 1");
        assert!(percentages.windows(2).all(|w| w[0] <= w[1]));
        assert!(percentages.iter().all(|&p| p < 100));
        let complete = batch.collect(state.lists["a"].iter().cloned());
        assert_eq!(complete.tracks[0].title, "Orchard 0");
        assert_eq!(complete.tracks.len(), 2);
    }

    #[tokio::test]
    async fn large_library_has_no_cutoff_and_reuses_all_warm_matches() {
        let entries: Vec<_> = (0..1001).map(entry).collect();
        let mut lib = Library::default();
        let fresh = category_batches(entries.iter().chain(entries.iter()), &lib.categories, 100);
        assert_eq!(fresh.len(), 21);
        assert_eq!(fresh.last().unwrap().len(), 1);
        lib.categories
            .extend(entries.iter().map(|e| (e.id.clone(), (true, 100))));
        assert!(category_batches(entries.iter(), &lib.categories, 101).is_empty());
        assert_eq!(
            category_batches(entries.iter(), &lib.categories, 100 + CATEGORY_TTL).len(),
            21
        );
        let mut first = SearchBatch::default();
        let mut calls = 0;
        first
            .fill(
                entries.iter().chain(entries.iter()),
                |i, _| {
                    calls += 1;
                    async move { Ok(vec![track(i)]) }
                },
                |_, _, _| {},
            )
            .await;
        assert_eq!(calls, 1001);
        let old = first.collect(entries.clone().into_iter());
        assert_eq!(old.tracks.len(), 1001);
        let mut warm = SearchBatch::default();
        warm.remember(&old);
        let mut next = entries.clone();
        next.reverse();
        next.push(entry(2));
        warm.fill(
            next.iter(),
            |_, _| {
                calls += 1;
                async { Ok(vec![]) }
            },
            |_, _, _| {},
        )
        .await;
        assert_eq!(calls, 1001);
        let updated = warm.collect(next.into_iter());
        assert_eq!(updated.tracks.len(), 1002);
        assert_eq!(updated.tracks[0].uri, "spotify:track:1000");
        assert_eq!(updated.tracks.last().unwrap().uri, "spotify:track:2");
    }

    #[tokio::test]
    async fn failed_search_keeps_playable_siblings_and_retries_only_the_gap() {
        let mut batch = SearchBatch::default();
        let entries = vec![entry(0), entry(1), entry(2)];
        batch
            .fill(
                entries.iter(),
                |n, _| async move {
                    if n == 1 {
                        Err("offline")
                    } else {
                        Ok(vec![track(n)])
                    }
                },
                |_, _, _| {},
            )
            .await;
        let partial = batch.collect(entries.iter().cloned());
        assert_eq!(partial.tracks.len(), 2);
        assert_eq!(partial.sources[1].1, None);
        let mut next = SearchBatch::default();
        next.remember(&partial);
        let mut retries = 0;
        next.fill(
            entries.iter(),
            |_, query| {
                retries += 1;
                assert_eq!(query, "ferns orchard 1");
                async { Ok(vec![track(1)]) }
            },
            |_, _, _| {},
        )
        .await;
        assert_eq!(retries, 1);
        let complete = next.collect(entries.into_iter());
        assert_eq!(complete.tracks[1].title, "Orchard 1");
        assert_eq!(complete.missing(), 0);
    }

    #[tokio::test]
    async fn first_song_is_visible_before_slow_search_finishes() {
        let entries = vec![entry(0), entry(1)];
        let mut batch = SearchBatch::default();
        let mut progress = Vec::new();
        batch
            .fill(
                entries.iter(),
                |n, _| async move {
                    if n == 0 {
                        tokio::task::yield_now().await;
                    }
                    Ok(vec![track(n)])
                },
                |b, _, _| {
                    progress.push(b.collect(entries.iter().cloned()).tracks.len());
                },
            )
            .await;
        assert_eq!(progress, [0, 1, 2]);
        let saved = batch.collect(entries.into_iter());
        assert_eq!(saved.tracks[0].title, "Orchard 0");
    }

    #[test]
    fn partial_and_full_scans_keep_old_recordings_once() {
        let mut lib = Library::default();
        let mut old = Snapshot::default();
        for n in [1, 1, 2] {
            old.push(entry(n), Some(track(n)));
        }
        let mut batch = SearchBatch::default();
        batch.remember(&old);
        lib.synced.insert("id".into(), old);
        let mut state = ScanState::default();
        state.lists.insert("id".into(), vec![entry(1)]);
        state.apply(&batch, &mut lib, true);
        assert_eq!(lib.synced["id"].tracks.len(), 2);
        state.incomplete.insert("id".into());
        state.apply(&batch, &mut lib, false);
        assert_eq!(lib.synced["id"].tracks.len(), 2);
        state.incomplete.clear();
        state.apply(&batch, &mut lib, false);
        assert_eq!(lib.synced["id"].tracks.len(), 2);
    }

    #[test]
    fn refresh_accepts_old_suggestions_recovers_misses_and_deduplicates_reissues() {
        let mut old = Snapshot::default();
        old.push(entry(1), Some(track(1)));
        old.push(entry(2), None);
        old.suggestions.insert(1, track(2));
        old.push(entry(3), None);
        let mut fresh = Snapshot::default();
        for n in [3, 2, 4, 4] {
            fresh.push(entry(n), Some(track(n)));
        }
        let mut album = track(1);
        album.uri.push_str("album");
        fresh.push(entry(5), Some(album));
        fresh.push(entry(6), Some(track(2)));
        fresh.push(entry(7), None);
        let once = merge(Some(&old), &fresh, false);
        let twice = merge(Some(&once), &fresh, false);
        for s in [once, twice] {
            assert_eq!(
                s.tracks.iter().map(|t| t.uri.clone()).collect::<Vec<_>>(),
                (1..=4).map(|i| track(i).uri).collect::<Vec<_>>()
            );
            assert_eq!(s.missing(), 1);
            assert!(s.confirmed.is_empty());
            assert!(s.suggestions.is_empty());
        }
    }

    #[tokio::test]
    async fn normal_search_rescues_an_empty_tracks_page() {
        let mut batch = SearchBatch::default();
        let (tx, rx) = mpsc::unbounded_channel();
        let mut chunk = Chunk::default();
        chunk.lists.insert("id".into(), vec![entry(7)]);
        tx.send(chunk).unwrap();
        drop(tx);
        let mut modes = vec![];
        batch
            .consume(
                rx,
                |_, _, regular| {
                    modes.push(regular);
                    async move { Ok(if regular { vec![track(7)] } else { vec![] }) }
                },
                |_, _, _, _, _| {},
            )
            .await;
        assert_eq!(modes, [false, true]);
        assert_eq!(batch.hits, 1);
    }

    #[tokio::test]
    async fn saved_miss_uses_best_match_before_remake_and_skips_repeat_search() {
        use mystify_core::catalog::{SearchData, TopResult};
        let mut item = entry(0);
        item.title = "Hasan Raheem - Wishes ft Talwiinder | Prod by Umair".into();
        item.channel = "Hasan Raheem".into();
        let mut original = track(1);
        original.title = "Wishes".into();
        original.artist_names = "Talwiinder & Hasan Raheem".into();
        let mut old = Snapshot::default();
        old.push(item.clone(), None);
        let mut batch = SearchBatch::default();
        let result = reconcile(vec![item.clone()], Some(&old), &mut batch, |_, q| {
            assert_eq!(q, "hasan raheem wishes talwiinder");
            let page = SearchData {
                top: Some(TopResult::Track(original.clone())),
                tracks: vec![track(2)],
                ..Default::default()
            };
            async move { Ok(first_song(page)) }
        })
        .await
        .unwrap();
        assert_eq!(result.tracks[0].uri, original.uri);
        let next = reconcile(
            vec![item],
            Some(&result),
            &mut SearchBatch::default(),
            |_, _| async { panic!("already saved") },
        )
        .await
        .unwrap();
        assert_eq!(next.tracks.len(), 1);
    }

    #[test]
    fn first_song_skips_unplayable_best_match_and_non_songs() {
        use mystify_core::catalog::{SearchData, TopResult};
        let mut unavailable = track(1);
        unavailable.playable = false;
        let mut episode = track(2);
        episode.uri = "spotify:episode:2".into();
        let page = SearchData {
            top: Some(TopResult::Track(unavailable)),
            tracks: vec![episode, track(3), track(4)],
            ..Default::default()
        };
        assert_eq!(first_song(page)[0].uri, track(3).uri);
        assert!(first_song(SearchData::default()).is_empty());
    }
}
