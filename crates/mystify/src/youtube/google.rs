//! Google Desktop OAuth with PKCE. No service endpoint comes from a client file.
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
struct Installed {
    installed: Credentials,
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

/// Only explicit Echofern configuration is eligible for unattended selection.
pub(super) fn configured_client() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("ECHOFERN_GOOGLE_CLIENT").filter(|v| !v.is_empty()) {
        return Some(path.into());
    }
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    let file = base.join("echofern/google-client.json");
    file.is_file().then_some(file)
}

fn desktop_client(mut creds: Credentials) -> Result<Credentials> {
    if !creds.client_id.ends_with(".apps.googleusercontent.com") {
        return Err("Invalid Google desktop client ID.");
    }
    // Consent must always obtain a new token for the selected account.
    creds.refresh_token.clear();
    Ok(creds)
}

fn choose_client() -> Result<Credentials> {
    let file = native::pick_google_client().map(PathBuf::from);
    load_client(file.ok_or("No file selected. Choose a Desktop client JSON file to continue.")?)
}

fn load_client(path: PathBuf) -> Result<Credentials> {
    let data = std::fs::read(path).map_err(|_| "Cannot read the Google client file.")?;
    let client = serde_json::from_slice::<Installed>(&data)
        .map_err(|_| "Choose the JSON for a Google OAuth Desktop app.")?;
    desktop_client(client.installed)
}

fn authorize(
    saved: Option<Credentials>,
    choose: bool,
) -> Result<(Credentials, String, String, String)> {
    let creds = if choose {
        choose_client()?
    } else if let Some(saved) = saved {
        desktop_client(saved)?
    } else if let Some(file) = configured_client() {
        load_client(file)?
    } else {
        return Err("Set up your Google Desktop client first.");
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
    rust_glass::app::try_open_url(url.as_str())
        .map_err(|_| "Could not open your browser. Check the default browser and try again.")?;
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

pub(super) async fn login(
    client: &Client,
    stored: Option<Credentials>,
    interactive: bool,
    choose: bool,
) -> Result<(Credentials, String)> {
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
            tokio::task::spawn_blocking(move || authorize(stored, choose))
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
struct Batch {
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

pub(super) async fn list(
    client: &Client,
    token: &str,
    playlist: Option<&str>,
) -> Result<Vec<Entry>> {
    let (endpoint, filter) = match playlist {
        None => ("playlists", ("mine", "true")),
        Some(id) => ("playlistItems", ("playlistId", id)),
    };
    let mut out = vec![];
    let mut pages = HashSet::new();
    let mut cursor = String::new();
    loop {
        let mut req = client
            .get(format!("https://www.googleapis.com/youtube/v3/{endpoint}"))
            .bearer_auth(token)
            .query(&[("part", "snippet"), ("maxResults", "50"), filter]);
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
        let Some(next) = batch.next.filter(|v| !v.is_empty()) else {
            return Ok(out);
        };
        if !pages.insert(next.clone()) {
            return Err("YouTube repeated a page. Try again later.");
        }
        cursor = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
