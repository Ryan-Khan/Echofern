//! User-supplied text belongs to the current profile and the exact recording.
//! Track URIs can contain paths. Never use them as file names.
use super::*;
use std::io::Read;
use std::path::PathBuf;

const LIMIT: usize = 128 * 1024;
pub const SOURCE: &str = "echofern-personal";

fn path(user: &str, uri: &str) -> PathBuf {
    user_data::data_dir()
        .join("lyrics")
        .join(format!("{:016x}", page_cache::hash(user)))
        .join(format!("{:016x}.lrc", page_cache::hash(uri)))
}

fn parse(bytes: &[u8]) -> Option<lyrics::Lyrics> {
    if bytes.len() > LIMIT || bytes.contains(&0) {
        return None;
    }
    let mut l = lyrics::parse_lrc(true, bytes)?;
    if !l.lines.iter().any(|line| !line.words.trim().is_empty()) {
        return None;
    }
    l.provider = Some(SOURCE.into());
    l.provider_display_name = Some("My lyrics".into());
    Some(l)
}

pub fn load(user: &str, uri: &str) -> Option<lyrics::Lyrics> {
    let mut bytes = Vec::new();
    std::fs::File::open(path(user, uri))
        .ok()?
        .take(LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    parse(&bytes)
}

pub fn save(user: &str, uri: &str, text: &str) -> Result<lyrics::Lyrics, &'static str> {
    let l = parse(text.as_bytes())
        .ok_or("Copy plain lyrics or timed LRC text first (up to 128 KB).")?;
    let file = path(user, uri);
    let error = "Could not save lyrics on this device.";
    std::fs::create_dir_all(file.parent().unwrap()).map_err(|_| error)?;
    mystify_core::util::replace_file(&file, text);
    if std::fs::read(&file).ok().as_deref() != Some(text.as_bytes()) {
        return Err(error);
    }
    Ok(l)
}

pub fn remove(user: &str, uri: &str) -> bool {
    std::fs::remove_file(path(user, uri)).is_ok()
}

#[test]
fn imports_timed_and_plain_text_and_bounds_input() {
    let timed = parse(b"[00:01.00]Alpha\n[00:02.20]Beta").unwrap();
    assert_eq!(timed.lines[1].start_ms, 2200);
    assert_eq!(timed.sync_type, "LINE_SYNCED");
    assert_eq!(parse(b"Alpha\nBeta").unwrap().sync_type, "UNSYNCED");
    assert!(parse(b" \r\n").is_none());
    assert!(parse(b"\0\x01").is_none());
    assert!(parse(&vec![b'x'; LIMIT + 1]).is_none());
}

#[test]
fn profile_and_recording_are_isolated() {
    let p = path("a", "spotify:track:1");
    assert_ne!(p, path("b", "spotify:track:1"));
    assert_ne!(p, path("a", "spotify:track:2"));
    assert_eq!(p.parent(), path("a", "../../foo").parent());
}
