//! Local nearest-neighbour ranking for review. No audio or model service is used.
//! Learn channel/artist associations from accepted songs in this profile only.
use super::*;

pub(super) fn compact(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn grams(text: &str) -> HashSet<(char, char)> {
    text.chars().zip(text.chars().skip(1)).collect()
}
fn similarity(a: &str, b: &str) -> usize {
    if a == b {
        return 100;
    }
    if a.chars()
        .filter(char::is_ascii_digit)
        .ne(b.chars().filter(char::is_ascii_digit))
        || a.chars().count() < 5
        || b.chars().count() < 5
    {
        return 0;
    }
    let (x, y) = (grams(a), grams(b));
    200 * x.intersection(&y).count() / (x.len() + y.len())
}
fn artist(track: &Track) -> String {
    compact(track.artists.first().map_or_else(
        || track.artist_names.split(',').next().unwrap_or_default(),
        |a| &a.name,
    ))
}

#[derive(Default)]
pub(super) struct Model {
    votes: HashMap<String, HashMap<String, usize>>,
}
impl Model {
    pub fn learn(&mut self, item: &Entry, track: &Track) {
        if !item.channel.is_empty() {
            *self
                .votes
                .entry(compact(&item.channel))
                .or_default()
                .entry(artist(track))
                .or_default() += 1;
        }
    }
    #[cfg(test)]
    pub fn suggest(&self, item: &Entry, candidates: &[Track]) -> Option<Track> {
        self.rank(item, candidates).map(|p| p.0)
    }

    // Require a margin over other artists and independent evidence before
    // accepting a fuzzy match. Reissues of one recording count as one vote.
    pub fn rank(&self, item: &Entry, candidates: &[Track]) -> Option<(Track, bool)> {
        let lower = item.title.to_lowercase();
        let head = matching::headline(&lower);
        let mut titles = vec![compact(head)];
        for sep in [" - ", " – ", " — "] {
            if let Some((a, b)) = head.split_once(sep) {
                titles.extend([compact(a), compact(b)]);
            }
        }
        if let Some((title, _)) = head.split_once(" (") {
            titles.push(compact(title));
        }
        let channel = compact(&item.channel);
        let credit: Vec<_> = lower
            .split(|c: char| !c.is_alphanumeric())
            .filter(|s| !s.is_empty())
            .collect();
        let votes = self.votes.get(&channel);
        let mut best = None;
        let mut score = 0;
        let mut second = 0;
        let mut winner = String::new();
        let mut certain = false;
        for t in candidates {
            if !t.is_playable() || !t.uri.starts_with("spotify:track:") {
                continue;
            }
            let song = t.title.to_lowercase();
            if [
                "live",
                "cover",
                "karaoke",
                "remix",
                "slowed",
                "instrumental",
                "sped",
                "acoustic",
                "extended",
                "edit",
                "nightcore",
                "reverb",
                "mashup",
            ]
            .iter()
            .any(|v| {
                matching::tokens(&lower).any(|w| w == *v)
                    != matching::tokens(&song).any(|w| w == *v)
            }) {
                continue;
            }
            let title = compact(
                song.split(" (")
                    .next()
                    .unwrap_or(&song)
                    .split(" - ")
                    .next()
                    .unwrap_or(&song),
            );
            let artist = artist(t);
            if title.is_empty() || artist.is_empty() {
                continue;
            }
            // Match complete artist credits, including guests and joined handles.
            // A partial name in a longer word is not independent evidence.
            let credited = |name: &str| {
                let name = name.to_lowercase();
                let parts: Vec<_> = name
                    .split(|c: char| !c.is_alphanumeric())
                    .filter(|s| !s.is_empty())
                    .collect();
                let joined = parts.concat();
                joined.chars().count() >= 3
                    && (channel.trim_end_matches("topic").trim_end_matches("vevo") == joined
                        || credit.contains(&joined.as_str())
                        || credit.windows(parts.len()).any(|w| w == parts))
            };
            let evidence = if t.artists.is_empty() {
                t.artist_names.split(',').any(credited)
            } else {
                t.artists.iter().any(|a| credited(&a.name))
            };
            let confidence = titles
                .iter()
                .map(|s| similarity(s, &title))
                .max()
                .unwrap_or(0);
            let prior = votes
                .and_then(|v| v.get(&artist))
                .copied()
                .unwrap_or_default()
                .min(5);
            if confidence < 70 || (confidence < 95 && !evidence && prior == 0) {
                continue;
            }
            let rank = confidence + usize::from(evidence) * 35 + prior * 5;
            let identity = format!("{artist}/{title}");
            if rank > score {
                if winner != identity {
                    second = score;
                }
                score = rank;
                let unplugged = lower.contains("unplg") || lower.contains("unplugged");
                certain = unplugged == song.contains("unplugged")
                    && ((confidence >= 88 && evidence)
                        || (confidence == 100
                            && prior >= 2
                            && votes.is_some_and(|v| v.len() == 1)));
                winner = identity;
                best = Some(t);
            } else if winner != identity {
                second = second.max(rank);
            }
        }
        best.cloned().map(|t| (t, certain && score >= second + 8))
    }
}

#[test]
fn confirmed_examples_rerank_ambiguous_matches_and_exclude_remixes() {
    let item = Entry {
        id: "id".into(),
        channel: "Label".into(),
        title: "Blue Night".into(),
    };
    let song = |title: &str, a: &str| Track {
        title: title.into(),
        artist_names: a.into(),
        uri: format!("spotify:track:{a}"),
        playable: true,
        ..Default::default()
    };
    let options = [
        song("Blue Night", "A"),
        song("Blue Night", "B"),
        song("Blue Night (Remix)", "C"),
    ];
    let mut model = Model::default();
    assert_eq!(model.suggest(&item, &options).unwrap().artist_names, "A");
    model.learn(&item, &options[1]);
    assert_eq!(model.suggest(&item, &options).unwrap().artist_names, "B");
    assert!(model.suggest(&item, &options[2..]).is_none());
    assert_eq!(similarity("orchestra1998", "orchestra1999"), 0);
    let credit = Entry {
        title: "Blue Night | River North, cast and production".into(),
        ..item.clone()
    };
    assert!(
        model
            .rank(&credit, &[song("Blue Night", "Composer, River North")])
            .unwrap()
            .1
    );
    assert!(
        !model
            .rank(&credit, &[song("Blue Night", "River Nor")])
            .unwrap()
            .1
    );
    let typo = Entry {
        title: "Northern Lightss".into(),
        channel: "Aurora - Topic".into(),
        ..item.clone()
    };
    let candidates = [
        song("Northern Lights", "Aurora"),
        song("Northern Light", "Aurora"),
    ];
    assert!(model.rank(&typo, &candidates[..1]).unwrap().1);
    assert!(!model.rank(&typo, &candidates).unwrap().1);
}

// Retrieve the nearest saved titles without comparing every pair. Keep only
// indices in the posting lists, even for very large user libraries.
#[derive(Default)]
pub(super) struct Index {
    postings: HashMap<(char, char, char), Vec<usize>>,
    words: HashMap<String, Vec<usize>>,
    songs: Vec<Track>,
    seen: HashSet<String>,
}
fn triples(s: &str) -> HashSet<(char, char, char)> {
    let text = compact(s);
    text.chars()
        .zip(text.chars().skip(1))
        .zip(text.chars().skip(2))
        .map(|((a, b), c)| (a, b, c))
        .collect()
}
impl Index {
    pub fn add(&mut self, t: Track) {
        if !t.is_playable() || !self.seen.insert(t.uri.clone()) {
            return;
        }
        if let Some(word) = matching::index_key(&t.title) {
            self.words.entry(word).or_default().push(self.songs.len());
        }
        for triple in triples(&t.title) {
            self.postings
                .entry(triple)
                .or_default()
                .push(self.songs.len());
        }
        self.songs.push(t);
    }
    pub fn exact_candidates(&self, query: &str) -> Vec<Track> {
        let mut seen = HashSet::new();
        query
            .split_whitespace()
            .filter(|w| seen.insert(*w))
            .filter_map(|w| self.words.get(w))
            .flatten()
            .map(|&i| self.songs[i].clone())
            .collect()
    }
    pub fn nearest(&self, query: &str) -> Vec<Track> {
        let mut counts = HashMap::new();
        for gram in triples(query) {
            if let Some(ids) = self.postings.get(&gram) {
                for &i in ids {
                    *counts.entry(i).or_insert(0usize) += 1;
                }
            }
        }
        let mut ranked: Vec<_> = counts
            .into_iter()
            .map(|(i, n)| (std::cmp::Reverse(n), i))
            .collect();
        if ranked.len() > 24 {
            ranked.select_nth_unstable(24);
            ranked.truncate(24);
        }
        ranked.sort_unstable();
        ranked
            .into_iter()
            .map(|(_, i)| self.songs[i].clone())
            .collect()
    }
}
