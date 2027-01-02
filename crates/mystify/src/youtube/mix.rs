use super::*;

pub(super) fn is_mix(id: &str) -> bool {
    id.starts_with("@mix-")
}

#[derive(Default)]
pub(super) struct Mixer {
    pub ids: Vec<String>,
    pub name: String,
}

pub(super) fn blend(
    lib: &Library,
    sources: [(&str, &[Track]); 2],
    name: &str,
) -> Result<(String, Arc<Library>)> {
    let [(a, left), (b, right)] = sources;
    if left.is_empty() || right.is_empty() {
        return Err("Choose two non-empty playlists.");
    }
    let id = (1..)
        .map(|i| format!("@mix-{i}"))
        .find(|id| !lib.synced.contains_key(id))
        .unwrap();
    let mut songs = Snapshot::default();
    let mut seen = HashSet::new();
    for n in 0..left.len().max(right.len()) {
        for t in [left.get(n), right.get(n)].into_iter().flatten() {
            if t.is_playable() && !t.uri.is_empty() && seen.insert(&t.uri) {
                songs.push(
                    Entry {
                        id: String::new(),
                        title: t.title.clone(),
                        channel: t.artist_names.clone(),
                    },
                    Some(t.clone()),
                );
            }
        }
    }
    if songs.tracks.is_empty() {
        return Err("No playable songs in these lists.");
    }
    let title = if name.trim().is_empty() {
        format!("{a} + {b}")
    } else {
        name.trim().to_owned()
    };
    let mut draft = Library::default();
    draft.playlists.push(Entry {
        id: id.clone(),
        title,
        channel: String::new(),
    });
    draft.synced.insert(id.clone(), songs);
    Ok((id, Arc::new(draft)))
}

#[test]
fn alternate_keep_tail_deduplicate_and_never_sync_mix_to_google() {
    let t = |i| Track {
        uri: format!("spotify:track:{i}"),
        playable: true,
        ..Default::default()
    };
    let mut lib = Library::default();
    let (id, draft) = blend(
        &lib,
        [("A", &[t(1), t(2), t(3), t(4)]), ("B", &[t(2), t(5)])],
        "",
    )
    .unwrap();
    add_draft(&mut lib, &id, &draft).unwrap();
    assert!(lib.linked.is_empty());
    assert_eq!(lib.playlists[0].title, "A + B");
    assert_eq!(
        lib.synced[&id]
            .tracks
            .iter()
            .map(|t| t.uri.clone())
            .collect::<Vec<_>>(),
        [1, 2, 5, 3, 4].map(|i| t(i).uri)
    );
}
