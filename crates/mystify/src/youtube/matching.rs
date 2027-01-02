use super::*;

pub(super) fn tokens(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .filter(|w| {
            !matches!(
                *w,
                "official"
                    | "video"
                    | "audio"
                    | "lyrics"
                    | "lyric"
                    | "visualizer"
                    | "hd"
                    | "4k"
                    | "mv"
                    | "musicvideo"
                    | "feat"
                    | "ft"
            )
        })
}

fn valid_title<'a>(item: &Entry, lower: &'a str) -> Option<Vec<&'a str>> {
    if item.id.is_empty() || matches!(item.title.as_str(), "Private video" | "Deleted video") {
        return None;
    }
    let words: Vec<_> = tokens(lower).collect();
    if words.iter().any(|s| {
        matches!(
            *s,
            "reaction"
                | "review"
                | "tutorial"
                | "interview"
                | "podcast"
                | "vlog"
                | "walkthrough"
                | "explained"
                | "trailer"
                | "gameplay"
                | "unboxing"
        )
    }) {
        return None;
    }
    if words.is_empty() {
        return None;
    }
    Some(words)
}

// Search the headline, then verify against the entire credit line. A long
// list of cast, production and label names can otherwise drown out the song.
pub(super) fn headline(lower: &str) -> &str {
    let first = lower.split(['|', '｜', '#']).next().unwrap_or(lower).trim();
    let first = if first.is_empty() { lower } else { first };
    let first = first.split_once(": ").map_or(first, |(left, right)| {
        if left.trim_end().ends_with(')') || left.trim_end().ends_with(']') {
            left
        } else {
            right
        }
    });
    let mut first = first;
    for sep in [" - ", " – ", " — "] {
        if let Some((left, right)) = first.split_once(sep) {
            if left.starts_with('@') {
                first = right;
            } else if right.starts_with('@') || right.starts_with("animated love story") {
                first = left;
            }
        }
    }
    for tag in [
        " song by ",
        " (official ",
        " edit audio",
        " (8k ",
        " ft. ",
        " feat. ",
        " (volume ",
        " (music video)",
    ] {
        if let Some((title, _)) = first.split_once(tag) {
            first = title;
        }
    }
    first
        .trim_end_matches([')', ']'])
        .trim()
        .trim_end_matches("official music video")
        .trim_end_matches("full video song")
        .trim_end_matches("full song")
        .trim_end_matches("full video")
        .trim_end_matches("video song")
        .trim_end_matches("official video")
        .trim_end_matches("official audio")
        .trim_end_matches(['(', '[', ' '])
}

// Use Spotify's ordering to break ties on a noisy upload. A bare first
// result is insufficient for a mix, an unrelated artist or a different cut.
pub(super) fn catalog_fallback(item: &Entry, tracks: &[Track]) -> Option<Track> {
    let lower = item.title.to_lowercase();
    let source = valid_title(item, &lower)?;
    let flags = [
        "live",
        "cover",
        "karaoke",
        "remix",
        "slowed",
        "instrumental",
        "sped",
        "acoustic",
        "extended",
        "nightcore",
        "reverb",
        "mashup",
    ];
    if flags.iter().any(|w| source.contains(w)) || source.contains(&"x") {
        return None;
    }
    let head = headline(&lower);
    let base = head.split(['(', '[']).next()?.trim();
    let words = tokens(base).collect::<Vec<_>>();
    let channel = item.channel.to_lowercase();
    let topic = channel.strip_suffix(" - topic");
    tracks
        .iter()
        .filter(|t| t.is_playable() && t.uri.starts_with("spotify:track:"))
        .take(5)
        .find(|t| {
            let title = t.title.to_lowercase();
            if tokens(&title).any(|w| flags.contains(&w) || w == "edit") {
                return false;
            }
            let name = title
                .split(['(', '['])
                .next()
                .unwrap_or_default()
                .split(" - from ")
                .next()
                .unwrap_or_default();
            let song = tokens(name).collect::<Vec<_>>();
            if song.is_empty() || !words.windows(song.len()).any(|window| window == song) {
                return false;
            }
            let credited = |a: &str| {
                let artist = a.to_lowercase();
                let parts = tokens(&artist).collect::<Vec<_>>();
                !parts.is_empty()
                    && (source.windows(parts.len()).any(|window| window == parts)
                        || topic.is_some_and(|c| recommend::compact(c) == parts.concat()))
            };
            let named = if t.artists.is_empty() {
                t.artist_names.split(',').any(credited)
            } else {
                t.artists.iter().any(|a| credited(&a.name))
            };
            if named {
                return true;
            }
            // Title-only fan uploads with no conflicting artist metadata.
            topic.is_none() && song == words && song.len() >= 2 && !base.contains(" - ")
        })
        .cloned()
}

pub(super) fn index_key(title: &str) -> Option<String> {
    tokens(&title.to_lowercase()).next().map(str::to_owned)
}

pub(super) fn query(item: &Entry) -> Option<String> {
    let lower = item.title.to_lowercase();
    let all = valid_title(item, &lower)?;
    let mut words: Vec<_> = tokens(headline(&lower)).collect();
    if words.is_empty() {
        words = all;
    }
    let artist_lower;
    if let Some(artist) = item.channel.strip_suffix(" - Topic") {
        artist_lower = artist.to_lowercase();
        let mut prefix: Vec<_> = tokens(&artist_lower).collect();
        if !prefix.iter().all(|a| words.contains(a)) {
            prefix.append(&mut words);
            words = prefix;
        }
    }
    let mut query = words.join(" ");
    if query.len() > 160 {
        if let Some((end, _)) = query.char_indices().nth(160) {
            query.truncate(end);
        }
    }
    Some(query)
}

// Fallback only for noisy captions. Keep the first pass fast on clean metadata.
pub(super) fn alternate(item: &Entry, primary: &str) -> Option<String> {
    let lower = item.title.to_lowercase();
    let head = headline(&lower);
    let short = head
        .split(" (")
        .next()?
        .split(" [")
        .next()?
        .split(" ft ")
        .next()?
        .trim();
    let mut title = short;
    for sep in [" - ", " – ", " — "] {
        if let Some((left, right)) = short.split_once(sep) {
            let right = right.trim();
            title = if right.starts_with('@')
                || right.contains("video")
                || right.contains("lyrics")
                || right.contains("song")
                || recommend::compact(&item.channel).contains(&recommend::compact(right))
            {
                left
            } else {
                right
            };
            break;
        }
    }
    let q = tokens(title).collect::<Vec<_>>().join(" ");
    (q != primary && q.chars().count() >= 3 && q.len() <= 160 && (head != short || title != short))
        .then_some(q)
}

const NON_MUSIC_PLAYLIST_WORDS: &[&str] = &[
    "tutorial",
    "tutorials",
    "coding",
    "programming",
    "gaming",
    "gameplay",
    "vlog",
    "vlogs",
    "podcast",
    "podcasts",
    "lecture",
    "lectures",
    "course",
    "courses",
    "recipe",
    "recipes",
    "cooking",
    "documentary",
    "review",
    "reviews",
    "unboxing",
    "walkthrough",
    "news",
    "comedy",
    "highlights",
    "trailer",
    "trailers",
    "fitness",
    "workout",
    "watch later",
];

const MUSIC_CHANNEL_SUFFIXES: &[&str] = &[" - Topic", "VEVO", "Records", "Music"];

/// True if a playlist title clearly marks it as non-music content.
pub(super) fn is_non_music_playlist(title: &str) -> bool {
    let lower = title.to_lowercase();
    let padded = format!(" {lower} ");
    NON_MUSIC_PLAYLIST_WORDS.iter().any(|w| {
        if w.contains(' ') {
            lower.contains(w)
        } else {
            padded.contains(&format!(" {w} "))
                || lower
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|tok| tok == *w)
        }
    })
}

/// True if a video entry looks like a real music track (not reaction/podcast/tutorial/vlog).
pub(super) fn is_music_entry(item: &Entry) -> bool {
    valid_title(item, &item.title.to_lowercase()).is_some()
}

/// True if a YouTube playlist or Mix is primarily music and should be auto-exported.
/// Non-music playlists are skipped automatically.
pub(super) fn looks_like_music_playlist(playlist_title: &str, items: &[Entry]) -> bool {
    if is_non_music_playlist(playlist_title) {
        return false;
    }
    if items.is_empty() {
        return false;
    }
    let mut music_count = 0usize;
    let mut topic_or_vevo = 0usize;
    for item in items {
        if is_music_entry(item) {
            music_count += 1;
            if MUSIC_CHANNEL_SUFFIXES
                .iter()
                .any(|s| item.channel.ends_with(s))
            {
                topic_or_vevo += 1;
            }
        }
    }
    // Strong music signal: at least 60% valid music entries, OR at least 40% with Topic/VEVO channels.
    let total = items.len();
    music_count * 5 >= total * 3 || (topic_or_vevo >= 2 && music_count * 5 >= total * 2)
}

// A title alone is weak evidence. Require artist evidence from the title or
// uploader too, and keep distinct recordings separate.
pub(super) fn choose(item: &Entry, tracks: Vec<Track>) -> Option<Track> {
    let lower = item.title.to_lowercase();
    let title = valid_title(item, &lower)?;
    let channel_lower = item
        .channel
        .trim_end_matches(" - Topic")
        .trim_end_matches("VEVO")
        .to_lowercase();
    let channel: Vec<_> = tokens(&channel_lower).collect();
    let mut best = None;
    let mut score = 0;
    for track in tracks {
        if !track.is_playable() || !track.uri.starts_with("spotify:track:") {
            continue;
        }
        // Reject unrelated titles before allocating a word list or parsing artist metadata.
        let song_lower = track.title.to_lowercase();
        // Film and feature credits are metadata. Retain the version check
        // against the full title so live/remix editions cannot slip through.
        let base = [" (from ", " - from ", " (feat. ", " (with "]
            .into_iter()
            .filter_map(|suffix| song_lower.find(suffix))
            .min()
            .map_or(song_lower.as_str(), |end| &song_lower[..end]);
        let mut words = tokens(base);
        let Some(first) = words.next() else { continue };
        if !title.contains(&first) {
            continue;
        }
        let song: Vec<_> = std::iter::once(first).chain(words).collect();
        if !song[1..].iter().all(|w| title.contains(w)) {
            continue;
        }
        let artist_lower = track
            .artists
            .first()
            .map_or(track.artist_names.as_str(), |a| a.name.as_str())
            .to_lowercase();
        let artist: Vec<_> = tokens(&artist_lower).collect();
        if artist.is_empty() {
            continue;
        }
        let handle = format!("@{}", artist.join(""));
        let named = artist.iter().all(|w| title.contains(w))
            || lower.split_whitespace().any(|w| w == handle);
        if lower.contains("unplg")
            || lower.contains("unplugged") != song_lower.contains("unplugged")
        {
            continue;
        }
        if !named && !artist.iter().all(|w| channel.contains(w)) {
            continue;
        }
        if [
            "live",
            "cover",
            "karaoke",
            "acoustic",
            "remix",
            "instrumental",
            "slowed",
            "sped",
            "extended",
            "edit",
            "nightcore",
            "mashup",
            "reverb",
        ]
        .iter()
        .any(|v| title.contains(v) != tokens(&song_lower).any(|t| t == *v))
        {
            continue;
        }
        let other = title
            .iter()
            .filter(|w| !song.contains(w) && !artist.contains(w))
            .count();
        let rank = if other == 0 || (other == 1 && title.contains(&"music")) {
            100 + 10 * song.len()
                + 4 * usize::from(named)
                + 2 * usize::from(other == 0)
                + usize::from(song == title)
        } else {
            // Fallback: match on song name + singer even when YouTube has extra tags (e.g., "full song", "2024", "remastered").
            let extra_ignored = [
                "full",
                "song",
                "version",
                "remastered",
                "explicit",
                "clean",
                "album",
                "single",
                "prod",
                "by",
                "original",
                "topic",
                "vevo",
                "music",
                "records",
            ];
            let meaningful_other = title
                .iter()
                .filter(|w| !song.contains(w) && !artist.contains(w) && !extra_ignored.contains(w))
                .count();
            if meaningful_other > 2 {
                // Require a complete headline (optionally prefixed by the artist)
                // and explicit artist credit when discarding long trailing credits.
                let head: Vec<_> = tokens(headline(&lower)).collect();
                let plain = head.strip_prefix(artist.as_slice()).unwrap_or(&head);
                if !named || plain != song {
                    continue;
                }
            }
            10 * song.len() + 4 * usize::from(named)
        };
        if rank > score {
            score = rank;
            best = Some(track)
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    fn candidate(title: &str, artist: &str) -> Track {
        Track {
            uri: "spotify:track:example".into(),
            title: title.into(),
            artist_names: artist.into(),
            playable: true,
            ..Default::default()
        }
    }
    fn entry(title: &str, channel: &str) -> Entry {
        Entry {
            id: "vid".into(),
            title: title.into(),
            channel: channel.into(),
        }
    }
    #[test]
    fn searches_headline_and_checks_artist_and_version_in_full_credits() {
        let video = entry(
            "Winter Road: Snowfall (Full Video Song) | Aurora Blue | Dawn Park | New City Records",
            "Label",
        );
        assert_eq!(query(&video).as_deref(), Some("snowfall"));
        let correct = candidate("Snowfall (From \"Winter Road\")", "Aurora Blue");
        assert!(choose(&video, vec![correct]).is_some());
        assert!(choose(&video, vec![candidate("Snowfall", "Another Singer")]).is_none());
        assert!(choose(&video, vec![candidate("Snowfall (Live)", "Aurora Blue")]).is_none());
        assert!(choose(&video, vec![candidate("New City", "Aurora Blue")]).is_none());
    }

    #[test]
    fn credits_handles_and_animated_video_titles() {
        for (title, artist, song, q) in [
            (
                "Maroon 5 - Girls Like You ft. Cardi B (Volume 2) (Official Music Video)",
                "Maroon 5",
                "Girls Like You",
                "maroon 5 girls like you",
            ),
            (
                "Bairan – Animated Love Story | Banjaare (Official Video)",
                "Banjaare",
                "Bairan",
                "bairan",
            ),
            (
                "@SaiAbhyankkar - Aasa Kooda (Music Video) | Thejo Bharathwaj | Pre",
                "Sai Abhyankkar",
                "Aasa Kooda",
                "aasa kooda",
            ),
        ] {
            let video = entry(title, "Label");
            assert_eq!(query(&video).as_deref(), Some(q));
            assert!(
                choose(&video, vec![candidate(song, artist)]).is_some(),
                "{title}"
            );
        }
        let video = entry("Paro - @adityarikhari UNPLG'd", "Label");
        let options = vec![candidate("Paro", "Aditya Rikhari")];
        assert_eq!(query(&video).as_deref(), Some("paro"));
        assert!(choose(&video, options.clone()).is_none());
        assert!(recommend::Model::default()
            .suggest(&video, &options)
            .is_some());
    }

    #[test]
    fn topic_and_music_video() {
        let video = entry("Snowfall", "Aurora Blue - Topic");
        assert_eq!(query(&video).as_deref(), Some("aurora blue snowfall"));
        assert!(choose(&video, vec![candidate("Snowfall", "Aurora Blue")]).is_some());
        let video = entry("Aurora Blue – Snowfall (Official Music Video)", "Label");
        let good = candidate("Snowfall", "Aurora Blue");
        let bad = candidate("Snowfall", "Other Artist");
        assert_eq!(
            choose(&video, vec![bad, good]).unwrap().artist_names,
            "Aurora Blue"
        );
    }
    #[test]
    fn only_music_matches_are_kept() {
        for title in [
            "Snowfall reaction",
            "Snowfall tutorial",
            "Snowfall podcast",
            "Snowfall interview",
            "Snowfall review",
        ] {
            let video = entry(title, "Aurora Blue");
            assert!(query(&video).is_none());
            assert!(choose(&video, vec![candidate("Snowfall", "Aurora Blue")]).is_none());
        }
    }
    #[test]
    fn unicode_titles_preserve_words_and_query_character_limit() {
        let video = entry("森の音 (Official Audio)", "ÉLAN - Topic");
        assert_eq!(query(&video).as_deref(), Some("élan 森の音"));
        let blank = candidate("Official Audio", "Élan");
        let good = candidate("森の音", "Élan");
        assert_eq!(choose(&video, vec![blank, good]).unwrap().title, "森の音");
        let long = entry(&"風".repeat(165), "");
        assert_eq!(query(&long).unwrap(), "風".repeat(160));
    }
    #[test]
    fn reject_uncertain_and_unplayable() {
        let video = entry("Snowfall (Live)", "Aurora Blue - Topic");
        assert!(choose(&video, vec![candidate("Snowfall", "Aurora Blue")]).is_none());
        let mut track = candidate("Snowfall (Live)", "Aurora Blue");
        track.playable = false;
        assert!(choose(&video, vec![track]).is_none());
        assert!(query(&entry("Private video", "")).is_none());
        assert!(choose(
            &entry("Snowfall", "unknown"),
            vec![candidate("Snowfall", "Aurora Blue")]
        )
        .is_none());
    }

    #[test]
    fn music_only_playlist_detection() {
        let music_items = vec![
            entry("Snowfall", "Aurora Blue - Topic"),
            entry("Midnight Drive (Official Audio)", "Neon Wave VEVO"),
            entry("Rainy Day", "LoFi Beats"),
        ];
        assert!(looks_like_music_playlist("My Mix 1", &music_items));
        assert!(looks_like_music_playlist("Late Night Vibes", &music_items));
        assert!(!looks_like_music_playlist("Coding Tutorials", &music_items));
        assert!(!looks_like_music_playlist(
            "Podcasts & Interviews",
            &music_items
        ));

        let mixed_junk = vec![
            entry("Python tutorial for beginners", "DevChannel"),
            entry("Phone unboxing review", "TechGuy"),
            entry("Snowfall reaction", "Reactor"),
        ];
        assert!(!looks_like_music_playlist("Favorites", &mixed_junk));
        assert!(!looks_like_music_playlist("Empty list", &[]));
    }

    #[test]
    fn fallback_matches_by_song_name_and_singer() {
        let video = entry(
            "Aurora Blue - Snowfall (Full Song Remastered 2024)",
            "Label",
        );
        let good = candidate("Snowfall", "Aurora Blue");
        let wrong_artist = candidate("Snowfall", "Someone Else");
        assert_eq!(
            choose(&video, vec![wrong_artist, good])
                .unwrap()
                .artist_names,
            "Aurora Blue"
        );
    }
    #[test]
    fn catalog_recovers_captioned_titles_and_edits_but_not_other_versions() {
        for (title, song, artist) in [
            (
                "OutStation - Kho Sa Gaya Hoon (after dark edit)",
                "Kho Sa Gaya Hoon",
                "OutStation",
            ),
            (
                "Finding Her (Jana Mere Sawaalon Ka Manzar Tu) : Kushagra | Vanshika",
                "Finding Her",
                "Kushagra",
            ),
            (
                "“Ambarsariya Fukrey” Song By Sona Mohapatra | Pulkit",
                "Ambarsariya",
                "Sona Mohapatra",
            ),
            (
                "Night River edit audio (friendship/ship)",
                "Night River",
                "Iris Cove",
            ),
        ] {
            assert!(
                catalog_fallback(
                    &entry(title, "Label"),
                    &[candidate("Two", "Other"), candidate(song, artist)]
                )
                .is_some(),
                "{title}"
            );
        }
        for title in [
            "Iris - Night River (remix)",
            "Iris - Another Song",
            "Other - Night River (after dark edit)",
            "Night River x Sunrise",
        ] {
            assert!(
                catalog_fallback(&entry(title, "Label"), &[candidate("Night River", "Iris")])
                    .is_none()
            );
        }
    }
}
