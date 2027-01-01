// Offline matcher benchmark. Compile beside the production youtube/matching.rs with rustc -O.
mod matching;
struct Entry {
    id: String,
    title: String,
    channel: String,
}
#[derive(Clone)]
struct Artist {
    name: String,
}
#[derive(Clone)]
struct Track {
    uri: String,
    title: String,
    artists: Vec<Artist>,
    artist_names: String,
}
impl Track {
    fn is_playable(&self) -> bool {
        true
    }
}
fn main() {
    let mut sum = 0u64;
    let mut matches = 0;
    let mut query_bytes = 0;
    for i in 0..20000 {
        let name = ["Field Arcade", "Élan", "森の音", "N° Seven"][i % 4];
        let title = format!("Cloud Loom {}", i % 289);
        let item = Entry {
            id: i.to_string(),
            title: match i % 5 {
                0 => format!("{title} (Official Audio)"),
                1 => format!("{name} - {title} (Lyrics)"),
                2 => format!("{name} - {title} (live)"),
                3 => format!("{title} (remix)"),
                _ => format!("{name} - {title} (Tutorial)"),
            },
            channel: format!("{name} - Topic"),
        };
        if let Some(query) = matching::query(&item) {
            query_bytes += query.len();
            let tracks = (0..12)
                .map(|j| Track {
                    uri: format!("spotify:track:{j}"),
                    title: match j {
                        0 => title.clone(),
                        3 => format!("{title} Live"),
                        5 => format!("{title} Remix"),
                        _ => format!("Other recording {j}"),
                    },
                    artists: vec![Artist { name: name.into() }],
                    artist_names: name.into(),
                })
                .collect();
            if let Some(t) = matching::choose(&item, tracks) {
                matches += 1;
                for byte in t.uri.bytes() {
                    sum = sum.wrapping_mul(31).wrapping_add(byte as u64);
                }
            }
        }
    }
    println!("{matches} {query_bytes} {sum}");
}
