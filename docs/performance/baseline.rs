use super::*;

fn tokens(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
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
        .map(str::to_owned)
        .collect()
}

pub(super) fn query(item: &Entry) -> Option<String> {
    if item.id.is_empty() || matches!(item.title.as_str(), "Private video" | "Deleted video") {
        return None;
    }
    let mut words = tokens(&item.title);
    if words.iter().any(|s| {
        matches!(
            s.as_str(),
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
    if let Some(artist) = item.channel.strip_suffix(" - Topic") {
        let mut prefix = tokens(artist);
        if !prefix.iter().all(|a| words.contains(a)) {
            prefix.append(&mut words);
            words = prefix;
        }
    }
    Some(words.join(" ").chars().take(160).collect())
}

// A title alone is weak evidence. Require artist evidence from the title or
// uploader too, and keep distinct recordings separate.
pub(super) fn choose(item: &Entry, tracks: Vec<Track>) -> Option<Track> {
    query(item)?;
    let title = tokens(&item.title);
    let channel = tokens(
        item.channel
            .trim_end_matches(" - Topic")
            .trim_end_matches("VEVO"),
    );
    let mut best = None;
    let mut score = 0;
    for track in tracks {
        if !track.is_playable() || !track.uri.starts_with("spotify:track:") {
            continue;
        }
        let song = tokens(&track.title);
        let artist = tokens(
            track
                .artists
                .first()
                .map_or(track.artist_names.as_str(), |a| a.name.as_str()),
        );
        if song.is_empty() || artist.is_empty() || !song.iter().all(|w| title.contains(w)) {
            continue;
        }
        let named = artist.iter().all(|w| title.contains(w));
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
        ]
        .iter()
        .any(|v| title.iter().any(|t| t == v) != song.iter().any(|t| t == v))
        {
            continue;
        }
        let other = title
            .iter()
            .filter(|w| !song.contains(w) && !artist.contains(w))
            .count();
        if other > 0 && !(other == 1 && title.iter().any(|w| w == "music")) {
            continue;
        }
        let rank = 10 * song.len()
            + 4 * usize::from(named)
            + 2 * usize::from(other == 0)
            + usize::from(song == title);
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
    fn reject_uncertain_and_unplayable() {
        let video = entry("Snowfall (Live)", "Aurora Blue - Topic");
        assert!(choose(&video, vec![candidate("Snowfall", "Aurora Blue")]).is_none());
        let mut track = candidate("Snowfall (Live)", "Aurora Blue");
        track.playable = false;
        assert!(choose(&video, vec![track]).is_none());
        assert!(query(&entry("Private video", "")).is_none());
        assert!(
            choose(
                &entry("Snowfall", "unknown"),
                vec![candidate("Snowfall", "Aurora Blue")]
            )
            .is_none()
        );
    }
}
