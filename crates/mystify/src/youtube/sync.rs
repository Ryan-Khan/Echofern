//! One bounded pipeline for manual, scheduled and single-playlist refreshes.
use super::*;
use futures_util::stream::{self, StreamExt};
use std::time::{SystemTime, UNIX_EPOCH};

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
}

impl SearchBatch {
    fn remember(&mut self, snapshot: &Snapshot) {
        for (item, index) in &snapshot.sources {
            if let Some(track) = index.and_then(|n| snapshot.tracks.get(n)) {
                let k = key(item);
                if !self.results.contains_key(&k) {
                    if let Some(hit) = matching::choose(item, vec![track.clone()]) {
                        self.results.insert(k, Some(hit));
                    }
                }
            }
        }
    }

    // Schedule each distinct lookup once, even if a song is in many playlists.
    async fn fill<'a, F, Fut>(
        &mut self,
        items: impl Iterator<Item = &'a Entry>,
        mut search: F,
        mut progress: impl FnMut(usize, usize),
    ) where
        F: FnMut(usize, String) -> Fut,
        Fut: std::future::Future<Output = Result<Vec<Track>>>,
    {
        let mut seen = HashSet::new();
        let pending: Vec<_> = items
            .filter_map(|e| {
                let k = key(e);
                if self.results.contains_key(&k) || !seen.insert(k.clone()) {
                    return None;
                }
                Some((k, e.clone(), matching::query(e)?))
            })
            .collect();
        let total = pending.len();
        progress(0, total);
        let mut requests = stream::iter(pending.into_iter().enumerate())
            .map(|(i, (k, e, q))| {
                let future = search(i, q);
                async move { (k, future.await.map(|tracks| matching::choose(&e, tracks))) }
            })
            .buffer_unordered(CATALOG_THREADS);
        let mut done = 0;
        while let Some((k, result)) = requests.next().await {
            match result {
                Ok(track) => {
                    self.results.insert(k, track);
                }
                Err(_) => {
                    self.failed.insert(k);
                }
            }
            done += 1;
            if done == 1 || done == total || done % 10 == 0 {
                progress(done, total);
            }
        }
    }

    fn snapshot(&self, items: Vec<Entry>) -> Result<Snapshot> {
        let mut snapshot = Snapshot::default();
        for item in items {
            let k = key(&item);
            let track = if item.id.is_empty() {
                None
            } else {
                if self.failed.contains(&k) {
                    return Err("Spotify search interrupted. Try syncing again.");
                }
                self.results.get(&k).cloned().flatten()
            };
            snapshot.push(item, track);
        }
        Ok(snapshot)
    }
}

fn category_batches<'a>(
    items: impl Iterator<Item = &'a Entry>,
    lib: &Library,
    now: u64,
) -> Vec<Vec<String>> {
    let mut seen = HashSet::new();
    let missing: Vec<_> = items
        .filter(|item| {
            seen.insert(&item.id)
                && !lib.categories.get(&item.id).is_some_and(|(_, checked)| {
                    now.checked_sub(*checked)
                        .is_some_and(|age| age < CATEGORY_TTL)
                })
        })
        .map(|e| e.id.clone())
        .collect();
    missing.chunks(50).map(|c| c.to_vec()).collect()
}

async fn search(pf: &Pathfinder, query: String) -> Result<Vec<Track>> {
    for attempt in 0..2 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        if let Ok(Ok(page)) = tokio::time::timeout(
            Duration::from_secs(15),
            load_search_page(pf, &query, SearchGroup::Tracks, 0),
        )
        .await
        {
            return Ok(page.tracks);
        }
    }
    Err("Spotify search unavailable.")
}

pub(super) async fn refresh(
    jobs: &Jobs,
    client: &reqwest::Client,
    token: &str,
    lib: &mut Library,
    target: Option<String>,
) -> Result<String> {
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
                .filter(|p| lib.linked.contains(&p.id))
                .cloned(),
        );
        let available: HashSet<_> = fresh.iter().map(|e| &e.id).collect();
        lib.synced.retain(|id, _| available.contains(id));
        lib.playlists = fresh;
        lib.playlists.iter().map(|e| e.id.clone()).collect()
    };
    let count = ids.len();
    let mut scans = stream::iter(ids)
        .map(|id| async move {
            let items = google::list(client, token, Some(&id)).await;
            (id, items)
        })
        .buffer_unordered(GOOGLE_THREADS);
    let mut lists = Vec::new();
    let mut failures = 0;
    let mut labels = HashSet::new();
    while let Some((id, result)) = scans.next().await {
        match result {
            Ok(mut items) => {
                items.retain(matching::is_music_entry);
                labels.extend(items.iter().map(|e| e.id.clone()));
                lists.push((id, items));
            }
            Err(e) if one => return Err(e),
            Err(_) => failures += 1,
        }
        jobs.send(Event::YouTube(Update::Progress(format!(
            "Read {} of {count} YouTube lists",
            lists.len() + failures
        ))));
    }
    if !one && failures == 0 {
        lib.categories.retain(|id, _| labels.contains(id));
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let batches = category_batches(lists.iter().flat_map(|(_, items)| items), lib, now);
    let mut checks = stream::iter(batches)
        .map(|ids| async move {
            let result = google::categories(client, token, ids.join(",")).await;
            (ids, result)
        })
        .buffer_unordered(GOOGLE_THREADS);
    let mut unavailable = HashSet::new();
    while let Some((ids, result)) = checks.next().await {
        match result {
            Ok(flags) => {
                for id in ids {
                    lib.categories.remove(&id);
                }
                lib.categories
                    .extend(flags.into_iter().map(|(id, music)| (id, (music, now))));
            }
            Err(e) if one => return Err(e),
            Err(_) => unavailable.extend(ids),
        }
    }
    lists.retain_mut(|(_, items)| {
        if items.iter().any(|e| unavailable.contains(&e.id)) {
            failures += 1;
            return false;
        }
        items.retain(|e| matches!(lib.categories.get(&e.id), Some((true, _))));
        true
    });
    let mut batch = SearchBatch::default();
    for old in lib.synced.values() {
        batch.remember(old);
    }
    let pf = Pathfinder::new(jobs.api.clone());
    batch
        .fill(
            lists.iter().flat_map(|(_, items)| items),
            |_, q| search(&pf, q),
            |done, total| {
                jobs.send(Event::YouTube(Update::Meter(done, total)));
                if total > 0 {
                    jobs.send(Event::YouTube(Update::Progress(format!(
                        "Matching {done} of {total} songs"
                    ))));
                }
            },
        )
        .await;
    let mut songs = 0;
    let mut matched = 0;
    let mut missing = 0;
    for (id, items) in lists {
        match batch.snapshot(items) {
            Ok(snapshot) => {
                songs += snapshot.tracks.len();
                missing += snapshot.missing();
                if snapshot.sources.is_empty() && !lib.linked.contains(&id) {
                    lib.synced.remove(&id);
                } else {
                    lib.synced.insert(id, snapshot);
                    matched += 1;
                }
            }
            Err(e) if one => return Err(e),
            Err(_) => failures += 1,
        }
    }
    let mut msg = format!("{songs} songs in {matched} lists. {missing} unmatched.");
    if failures > 0 {
        msg.push_str(&format!(
            " {failures} lists could not refresh. Saved copies kept."
        ));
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
    batch.fill(items.iter(), search, |_, _| {}).await;
    batch.snapshot(items)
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
    async fn large_library_has_no_cutoff_and_reuses_all_warm_matches() {
        let entries: Vec<_> = (0..1001).map(entry).collect();
        let mut lib = Library::default();
        let fresh = category_batches(entries.iter().chain(entries.iter()), &lib, 100);
        assert_eq!(fresh.len(), 21);
        assert_eq!(fresh.last().unwrap().len(), 1);
        lib.categories
            .extend(entries.iter().map(|e| (e.id.clone(), (true, 100))));
        assert!(category_batches(entries.iter(), &lib, 101).is_empty());
        assert_eq!(
            category_batches(entries.iter(), &lib, 100 + CATEGORY_TTL).len(),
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
                |_, _| {},
            )
            .await;
        assert_eq!(calls, 1001);
        let old = first.snapshot(entries.clone()).unwrap();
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
            |_, _| {},
        )
        .await;
        assert_eq!(calls, 1001);
        let updated = warm.snapshot(next).unwrap();
        assert_eq!(updated.tracks.len(), 1002);
        assert_eq!(updated.tracks[0].uri, "spotify:track:1000");
        assert_eq!(updated.tracks.last().unwrap().uri, "spotify:track:2");
    }

    #[tokio::test]
    async fn failed_catalog_requests_only_block_affected_playlists() {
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
                |_, _| {},
            )
            .await;
        assert!(batch.snapshot(entries).is_err());
        assert_eq!(
            batch
                .snapshot(vec![entry(2), entry(0)])
                .unwrap()
                .tracks
                .len(),
            2
        );
    }
}
