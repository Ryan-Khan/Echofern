//! Google Desktop OAuth with PKCE. The publisher configures one public client for the app.
use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use reqwest::{Client, Url};
use ring::{
    digest,
    rand::{SecureRandom, SystemRandom},
};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Credentials {
    client_id: String,
    #[serde(default)]
    client_secret: String,
    #[serde(default)]
    refresh_token: String,
}
#[derive(Deserialize)]
struct Token {
    access_token: String,
    refresh_token: Option<String>,
}

fn random() -> Result<String> {
    let mut data = [0u8; 32];
    SystemRandom::new()
        .fill(&mut data)
        .map_err(|_| "Could not start secure sign-in.")?;
    Ok(B64.encode(data))
}

fn callback(line: &str, state: &str) -> Option<Result<String>> {
    let path = line.strip_prefix("GET ")?.split_whitespace().next()?;
    if !path.starts_with("/?") {
        return None;
    }
    let url = Url::parse(&format!("http://127.0.0.1{path}")).ok()?;
    let get = |key: &str| {
        url.query_pairs()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.into_owned())
    };
    if get("state")?.as_str() != state {
        return None;
    }
    Some(
        get("code")
            .filter(|x| !x.is_empty())
            .ok_or("YouTube access was declined."),
    )
}

// Installed clients cannot keep secrets. Only use credentials dedicated to this desktop app.
// Runtime values allow development without rebuilding. Never mix two different client pairs.
fn app_client() -> Result<Credentials> {
    let (id, secret) = match std::env::var("ECHOFERN_GOOGLE_CLIENT_ID") {
        Ok(id) => (
            id,
            std::env::var("ECHOFERN_GOOGLE_CLIENT_SECRET").unwrap_or_default(),
        ),
        Err(_) => (
            option_env!("ECHOFERN_GOOGLE_CLIENT_ID")
                .unwrap_or_default()
                .to_owned(),
            option_env!("ECHOFERN_GOOGLE_CLIENT_SECRET")
                .unwrap_or_default()
                .to_owned(),
        ),
    };
    if id.trim().is_empty() {
        return Err(
            "Google sign-in isn't available in this build yet. Check for an Echofern update.",
        );
    }
    desktop_client(Credentials {
        client_id: id.trim().to_owned(),
        client_secret: secret.trim().to_owned(),
        refresh_token: String::new(),
    })
}

fn desktop_client(mut creds: Credentials) -> Result<Credentials> {
    if !creds.client_id.ends_with(".apps.googleusercontent.com") {
        return Err("Invalid Google desktop client ID.");
    }
    // Consent must always obtain a new token for the selected account.
    creds.refresh_token.clear();
    Ok(creds)
}

fn authorize<F>(
    saved: Option<Credentials>,
    on_url: F,
) -> Result<(Credentials, String, String, String)>
where
    F: FnOnce(&str),
{
    let creds = match saved {
        Some(saved) => desktop_client(saved)?,
        None => app_client()?,
    };
    let listener =
        TcpListener::bind(("127.0.0.1", 0)).map_err(|_| "Could not open a local sign-in port.")?;
    listener
        .set_nonblocking(true)
        .map_err(|_| "Could not start sign-in.")?;
    let redirect = format!(
        "http://{}/",
        listener
            .local_addr()
            .map_err(|_| "Could not determine sign-in port.")?
    );
    let state = random()?;
    let verifier = random()?;
    let challenge = B64.encode(digest::digest(&digest::SHA256, verifier.as_bytes()));
    let mut url = Url::parse("https://accounts.google.com/o/oauth2/v2/auth").unwrap();
    url.query_pairs_mut().extend_pairs([
        ("client_id", creds.client_id.as_str()),
        ("response_type", "code"),
        ("scope", "https://www.googleapis.com/auth/youtube.readonly"),
        ("redirect_uri", &redirect),
        ("state", &state),
        ("access_type", "offline"),
        ("prompt", "select_account consent"),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
    ]);
    on_url(url.as_str());
    rust_glass::app::try_open_url(url.as_str())
        .map_err(|_| "Could not open your browser. Copy the link below and open it manually.")?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(180) {
        let Ok((mut stream, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(90));
            continue;
        };
        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
        let mut line = String::new();
        use std::io::Read;
        if BufReader::new((&stream).take(8192))
            .read_line(&mut line)
            .is_err()
        {
            continue;
        }
        let Some(code) = callback(&line, &state) else {
            continue;
        };
        let _=stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nCache-Control: no-store\r\nConnection: close\r\n\r\nReturn to Echofern to see the result. You can close this tab.");
        return Ok((creds, code?, verifier, redirect));
    }
    Err("Google sign-in timed out. Connect again.")
}

pub(super) async fn login<F>(
    client: &Client,
    stored: Option<Credentials>,
    interactive: bool,
    on_url: F,
) -> Result<(Credentials, String)>
where
    F: FnOnce(&str) + Send + 'static,
{
    let (mut creds, mut form) = if !interactive {
        let creds = stored.ok_or("Connect YouTube first.")?;
        let token = creds.refresh_token.clone();
        (
            creds,
            vec![
                ("refresh_token", token),
                ("grant_type", "refresh_token".to_owned()),
            ],
        )
    } else {
        let (creds, code, verifier, redirect) =
            tokio::task::spawn_blocking(move || authorize(stored, on_url))
                .await
                .map_err(|_| "Sign-in stopped.")??;
        (
            creds,
            vec![
                ("code", code),
                ("code_verifier", verifier),
                ("redirect_uri", redirect),
                ("grant_type", "authorization_code".into()),
            ],
        )
    };
    form.push(("client_id", creds.client_id.clone()));
    if !creds.client_secret.is_empty() {
        form.push(("client_secret", creds.client_secret.clone()))
    }
    let response = client
        .post("https://oauth2.googleapis.com/token")
        .form(&form)
        .send()
        .await
        .map_err(|_| NETWORK)?;
    if !response.status().is_success() {
        return Err("Google authorization failed. Use Reconnect to renew access.");
    }
    let token: Token = response.json().await.map_err(|_| NETWORK)?;
    if let Some(new) = token.refresh_token {
        creds.refresh_token = new;
    }
    if creds.refresh_token.is_empty() {
        return Err("Google did not grant offline access. Reconnect to try again.");
    }
    Ok((creds, token.access_token))
}

#[derive(Deserialize)]
struct PageInfo {
    #[serde(rename = "totalResults")]
    total: usize,
}
#[derive(Deserialize)]
struct Batch {
    #[serde(rename = "pageInfo")]
    info: Option<PageInfo>,
    items: Vec<Item>,
    #[serde(rename = "nextPageToken")]
    next: Option<String>,
}
#[derive(Deserialize)]
struct Item {
    id: String,
    snippet: Snippet,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Snippet {
    title: String,
    video_owner_channel_title: Option<String>,
    resource_id: Option<Resource>,
}
#[derive(Deserialize)]
struct Resource {
    #[serde(rename = "videoId")]
    video_id: Option<String>,
}

pub(super) fn playlist_id(text: &str) -> Option<String> {
    let url = Url::parse(text.trim()).ok()?;
    if url.scheme() != "https"
        || !matches!(
            url.host_str()?,
            "youtube.com" | "www.youtube.com" | "music.youtube.com" | "m.youtube.com" | "youtu.be"
        )
    {
        return None;
    }
    let id = url.query_pairs().find(|(k, _)| k == "list")?.1;
    ((2..=128).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')))
    .then(|| id.into_owned())
}

pub(super) async fn playlist_title(client: &Client, token: &str, id: &str) -> Result<String> {
    let batch = client
        .get("https://www.googleapis.com/youtube/v3/playlists")
        .bearer_auth(token)
        .query(&[
            ("part", "snippet"),
            ("fields", "items(id,snippet(title))"),
            ("id", id),
        ])
        .send()
        .await
        .map_err(|_| NETWORK)?
        .error_for_status()
        .map_err(|_| "YouTube declined access to this playlist.")?
        .json::<Batch>()
        .await
        .map_err(|_| NETWORK)?;
    batch.items.into_iter().find(|p|p.id==id).map(|p|p.snippet.title)
        .ok_or("This playlist is unavailable. Private mixes may need to be copied to your own playlist.")
}

pub(super) async fn list(
    client: &Client,
    token: &str,
    playlist: Option<&str>,
) -> Result<Vec<Entry>> {
    let mut out = Vec::new();
    pages(client, token, playlist, |page, _| out.extend(page)).await?;
    Ok(out)
}

// A generated Mix can return overlapping windows and a cursor cycle.
// Keep the first appearance of each video in a Mix only. Listener-created
// playlists are ordered lists where repeating a song can be intentional.
#[derive(Default)]
struct Pagination {
    cursors: HashSet<String>,
    mix_videos: Option<HashSet<String>>,
}

impl Pagination {
    fn new(id: Option<&str>) -> Self {
        Self {
            mix_videos: id.filter(|id| id.starts_with("RD")).map(|_| HashSet::new()),
            ..Default::default()
        }
    }

    fn advance(&mut self, page: &mut Vec<Entry>, next: Option<String>) -> Result<Option<String>> {
        if let Some(seen) = &mut self.mix_videos {
            page.retain(|e| !e.id.is_empty() && seen.insert(e.id.clone()));
            if page.is_empty() {
                return Ok(None);
            }
        }
        let Some(cursor) = next.filter(|s| !s.is_empty()) else {
            return Ok(None);
        };
        if self.cursors.insert(cursor.clone()) {
            return Ok(Some(cursor));
        }
        if self.mix_videos.is_some() {
            return Ok(None);
        }
        Err("YouTube repeated a page. Try again later.")
    }
}

// Publish each page before asking for the next cursor. In particular, a large
// Liked Music list must never hold up the first playable song.
pub(super) async fn pages(
    client: &Client,
    token: &str,
    playlist: Option<&str>,
    mut publish: impl FnMut(Vec<Entry>, usize),
) -> Result<()> {
    let (endpoint, filter) = match playlist {
        None => ("playlists", ("mine", "true")),
        Some(id) => ("playlistItems", ("playlistId", id)),
    };
    let fields = if playlist.is_some() {
        "nextPageToken,pageInfo/totalResults,items(id,snippet(title,videoOwnerChannelTitle,resourceId/videoId))"
    } else {
        "nextPageToken,items(id,snippet(title))"
    };
    let mut pages = Pagination::new(playlist);
    let mut cursor = String::new();
    loop {
        let mut req = client
            .get(format!("https://www.googleapis.com/youtube/v3/{endpoint}"))
            .bearer_auth(token)
            .query(&[
                ("part", "snippet"),
                ("maxResults", "50"),
                ("fields", fields),
                filter,
            ]);
        if !cursor.is_empty() {
            req = req.query(&[("pageToken", &cursor)])
        }
        let response = req.send().await.map_err(|_| NETWORK)?;
        match response.status().as_u16() {
            200 => (),
            401 => return Err("Google access expired. Reconnect to YouTube."),
            403 => return Err("Check YouTube Data API v3 access and your Google project quota."),
            404 => return Err("This playlist is unavailable. Refresh your lists."),
            _ => return Err(NETWORK),
        }
        let batch: Batch = response
            .json()
            .await
            .map_err(|_| "Could not read YouTube’s playlist response.")?;
        let mut out = Vec::with_capacity(batch.items.len());
        for item in batch.items {
            let snippet = item.snippet;
            let id = if playlist.is_some() {
                snippet
                    .resource_id
                    .and_then(|r| r.video_id)
                    .unwrap_or_default()
            } else {
                item.id
            };
            out.push(Entry {
                id,
                title: snippet.title,
                channel: snippet.video_owner_channel_title.unwrap_or_default(),
            })
        }
        let next = pages.advance(&mut out, batch.next)?;
        publish(out, batch.info.map_or(0, |info| info.total));
        let Some(next) = next else {
            return Ok(());
        };
        cursor = next;
    }
}

#[derive(Deserialize)]
struct VideosBatch {
    items: Vec<VideoMeta>,
}
#[derive(Deserialize)]
struct VideoMeta {
    id: String,
    snippet: VideoSnippet,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct VideoSnippet {
    category_id: Option<String>,
}

/// Batch-check YouTube video IDs (50 per API call) and return only
/// the IDs in category "10" (Music). Drops memes, gaming, shorts, tech, vlogs, etc.
/// before touching Spotify.
/// A failed request is never an empty batch. Omitted (private) videos
/// have no durable category and will be checked on the next scan.
pub(super) async fn categories(
    client: &Client,
    token: &str,
    joined: String,
) -> Result<Vec<(String, bool)>> {
    let batch = client
        .get("https://www.googleapis.com/youtube/v3/videos")
        .bearer_auth(token)
        .query(&[
            ("part", "snippet"),
            ("fields", "items(id,snippet/categoryId)"),
            ("id", &joined),
        ])
        .send()
        .await
        .map_err(|_| NETWORK)?
        .error_for_status()
        .map_err(|_| "YouTube could not check music categories. Try again later.")?
        .json::<VideosBatch>()
        .await
        .map_err(|_| NETWORK)?;
    Ok(batch
        .items
        .into_iter()
        .filter_map(|v| v.snippet.category_id.map(|id| (v.id, id == "10")))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overlapping_mix_ends_once_without_losing_the_last_new_song() {
        let songs = |ids: &[&str]| {
            ids.iter()
                .map(|id| Entry {
                    id: id.to_string(),
                    title: id.to_string(),
                    channel: String::new(),
                })
                .collect::<Vec<_>>()
        };
        let mut mix = Pagination::new(Some("RDexample"));
        let next = || Some("cursor".to_owned());
        assert_eq!(
            mix.advance(&mut songs(&["a", "b"]), next()).unwrap(),
            next()
        );
        let mut more = songs(&["b", "c", "c"]);
        assert!(mix.advance(&mut more, next()).unwrap().is_none());
        assert_eq!(more.len(), 1);
        assert_eq!(more[0].id, "c");
        let mut normal = Pagination::new(Some("PLexample"));
        let mut repeated = songs(&["a", "a"]);
        assert_eq!(normal.advance(&mut repeated, next()).unwrap(), next());
        assert_eq!(repeated.len(), 2);
        assert!(normal.advance(&mut repeated, next()).is_err());
    }

    #[test]
    fn accepts_only_youtube_playlist_links() {
        assert_eq!(
            playlist_id("https://music.youtube.com/watch?v=q&list=PL_23-1").as_deref(),
            Some("PL_23-1")
        );
        for input in [
            " https://www.youtube.com/playlist?list=PL_X-7&si=share ",
            "https://youtu.be/video?si=foo&list=PL_X-7",
            "https://music.youtube.com/playlist?list=PL_X-7",
        ] {
            assert_eq!(playlist_id(input).as_deref(), Some("PL_X-7"));
        }
        for input in [
            "https://youtube.com.bad.example/?list=PL123",
            "https://other.invalid/?list=PL123",
            "https://youtube.com/?list=%26bad",
            "clipboard text",
            "https://youtube.com/watch?v=123",
        ] {
            assert!(playlist_id(input).is_none());
        }
    }
    #[test]
    fn reconnect_uses_client_without_old_account_token() {
        let mut creds = Credentials {
            client_id: "test.apps.googleusercontent.com".into(),
            client_secret: "test".into(),
            refresh_token: "previous".into(),
        };
        assert!(desktop_client(creds.clone())
            .unwrap()
            .refresh_token
            .is_empty());
        creds.client_id = "wrong.invalid".into();
        assert!(desktop_client(creds).is_err());
    }

    #[test]
    fn callback_checks_state_and_decodes_code() {
        assert_eq!(
            callback("GET /?code=a%2Bb&state=x HTTP/1.1", "x"),
            Some(Ok("a+b".into()))
        );
        assert!(callback("GET /?code=a&state=y HTTP/1.1", "x").is_none());
        assert!(callback("GET /?state=x&error=access_denied HTTP/1.1", "x")
            .unwrap()
            .is_err());
    }
    #[test]
    fn playlist_items_decode() {
        let batch:Batch=serde_json::from_str(r#"{"items":[{"id":"entry","snippet":{"title":"Example","videoOwnerChannelTitle":"A","resourceId":{"videoId":"id"}}}],"nextPageToken":"next"}"#).unwrap();
        assert_eq!(batch.next.as_deref(), Some("next"));
        assert_eq!(
            batch.items[0]
                .snippet
                .resource_id
                .as_ref()
                .unwrap()
                .video_id
                .as_deref(),
            Some("id")
        );
    }
}
