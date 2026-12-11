//! Replays and islands: the files the `bridgetap-replays` plugin keeps under its data folder.
//!
//! The plugin records runs to `data/replays/*.btreplay` and keeps custom islands in
//! `data/islands/**.btisland`. The launcher lists, renames, imports and deletes those files, and asks
//! the running game to play or place one by dropping a one-line request into `data/requests/`, which
//! the plugin polls once a second and ignores after a minute (so a request made while no game is
//! open does nothing later by surprise).
//!
//! 回放与岛屿：`bridgetap-replays` 插件在其数据目录下保存的文件。启动器负责列出、改名、导入、删除，
//! 并通过向 `data/requests/` 写一行请求让正在运行的游戏播放或放置；插件每秒轮询一次，一分钟后的
//! 请求直接忽略（没开游戏时点的按钮不会在之后突然生效）。

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

pub const PLUGIN_ID: &str = "bridgetap-replays";
pub const WEB_VIEWER: &str = "https://bridgetap.vercel.app/replay";

/// Publishing happens only after the user clicks Share online. Never upload during listing.
pub fn share(file: &str) -> Value {
    match share_to(file, "https://bridgetap.vercel.app/api/replay") {
        Ok(url) => {
            crate::winutil::open_external(&url);
            json!({ "ok": true, "url": url })
        }
        Err(error) => json!({ "ok": false, "error": error }),
    }
}

fn share_to(file: &str, endpoint: &str) -> Result<String, String> {
    let path = resolve(Kind::Replay, file)?;
    if fs::metadata(&path).map_err(|e| e.to_string())?.len() > 4 * 1024 * 1024 {
        return Err("Published replays must be 4 MiB or smaller.".into());
    }
    let bytes = fs::read(&path).map_err(|e| e.to_string())?;
    publish(&bytes, endpoint)
}

fn publish(bytes: &[u8], endpoint: &str) -> Result<String, String> {
    let agent = crate::net::agent(std::time::Duration::from_secs(10), std::time::Duration::from_secs(30), "BridgeTap-Launcher");
    let response = agent.post(endpoint).set("Content-Type", "application/octet-stream").send_bytes(bytes);
    let response = match response {
        Ok(response) => response,
        Err(ureq::Error::Status(status, response)) => {
            let detail = response.into_json::<Value>().ok().and_then(|v| v["error"].as_str().map(str::to_string));
            return Err(detail.unwrap_or_else(|| format!("Publishing failed (HTTP {status}).")));
        }
        Err(error) => return Err(format!("Could not publish replay: {error}")),
    };
    let data: Value = response.into_json().map_err(|_| "Invalid publishing response".to_string())?;
    let id = data["id"].as_str().unwrap_or("");
    if id.len() != 36 || !id.bytes().enumerate().all(|(i,c)| {
        if [8,13,18,23].contains(&i) { c == b'-' } else { c.is_ascii_digit() || (b'a'..=b'f').contains(&c) }
    }) { return Err("The publishing service returned an invalid replay link.".into()); }
    Ok(format!("{WEB_VIEWER}/{id}"))
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Replay,
    Island,
}

impl Kind {
    pub fn parse(text: &str) -> Option<Kind> {
        match text {
            "replay" | "replays" => Some(Kind::Replay),
            "island" | "islands" => Some(Kind::Island),
            _ => None,
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Kind::Replay => "btreplay",
            Kind::Island => "btisland",
        }
    }

    fn dir(self) -> PathBuf {
        data_dir().join(match self {
            Kind::Replay => "replays",
            Kind::Island => "islands",
        })
    }
}

fn data_dir() -> PathBuf {
    crate::plugins::root().join(PLUGIN_ID).join("data")
}

fn installed() -> bool {
    crate::plugins::root().join(PLUGIN_ID).is_dir()
}

fn millis(time: std::io::Result<SystemTime>) -> u64 {
    time.ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// `relative` as given by the page, resolved inside the kind's folder. Anything that climbs out of
/// it (`..`, an absolute path, another extension) is refused.
/// 页面给出的相对路径，在该类目录内解析。任何爬出目录（`..`、绝对路径、别的扩展名）的都拒绝。
fn resolve(kind: Kind, relative: &str) -> Result<PathBuf, String> {
    let rel = Path::new(relative);
    let clean = !relative.is_empty()
        && rel.components().all(|c| matches!(c, std::path::Component::Normal(_)))
        && rel.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case(kind.extension())) == Some(true);
    if !clean {
        return Err(format!("invalid file: {}", relative));
    }
    // Only replays directly in the folder; islands may sit one level down (`defaults/`).
    // 回放只能直接在目录里；岛屿可以在下一级（`defaults/`）。
    let depth = rel.components().count();
    if depth > if kind == Kind::Replay { 1 } else { 2 } {
        return Err(format!("invalid file: {}", relative));
    }
    Ok(kind.dir().join(rel))
}

fn relative_of(kind: Kind, path: &Path) -> String {
    path.strip_prefix(kind.dir())
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default()
}

/// Same rule as the plugin's `Store.safeName`: printable, no path or reserved characters.
/// 与插件 `Store.safeName` 规则相同：可打印、不含路径或保留字符。
fn safe_stem(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if "\\/:*?\"<>|".contains(c) || c.is_control() { ' ' } else { c })
        .collect();
    let trimmed = cleaned.trim().trim_end_matches('.').trim();
    trimmed.chars().take(80).collect()
}

fn unique(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let mut candidate = dir.join(format!("{}.{}", stem, ext));
    let mut n = 2;
    while candidate.exists() {
        candidate = dir.join(format!("{} ({}).{}", stem, n, ext));
        n += 1;
    }
    candidate
}

fn read_properties(path: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Ok(file) = fs::File::open(path) else { return out };
    let Ok(mut archive) = zip::ZipArchive::new(file) else { return out };
    let Ok(mut entry) = archive.by_name("metadata.properties") else { return out };
    let mut text = String::new();
    if entry.read_to_string(&mut text).is_err() {
        return out;
    }
    for line in text.lines() {
        let line = line.trim_start();
        if line.starts_with('#') || line.starts_with('!') {
            continue;
        }
        if let Some(split) = line.find(|c| c == '=' || c == ':') {
            out.push((unescape(line[..split].trim()), unescape(line[split + 1..].trim_start())));
        }
    }
    out
}

/// Java's `Properties.store` escapes `\`, `:`, `=`, `#`, `!` and non-Latin-1 as `\uXXXX`.
fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('u') => {
                let hex: String = chars.by_ref().take(4).collect();
                if let Some(ch) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    out.push(ch);
                }
            }
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

fn escape(text: &str, key: bool) -> String {
    let mut out = String::new();
    for (i, c) in text.chars().enumerate() {
        match c {
            '\\' | ':' | '=' | '#' | '!' => {
                out.push('\\');
                out.push(c);
            }
            ' ' if key || i == 0 => out.push_str("\\ "),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 || (c as u32) > 0x7e => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn replay_entry(path: &Path) -> Value {
    let meta = fs::metadata(path).ok();
    let props = read_properties(path);
    let get = |key: &str| props.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    json!({
        "file": relative_of(Kind::Replay, path),
        "name": stem,
        "size": meta.as_ref().map(|m| m.len()).unwrap_or(0),
        "modified": millis(meta.as_ref().map(|m| m.modified()).unwrap_or(Err(std::io::ErrorKind::Other.into()))),
        "status": get("status").unwrap_or_default(),
        "time": get("time").and_then(|t| t.parse::<f64>().ok()),
        "jumps": get("jumps").and_then(|t| t.parse::<u32>().ok()),
        "axis": get("axis").unwrap_or_default(),
        "server": get("server").unwrap_or_default(),
        "created": get("created").and_then(|t| t.parse::<u64>().ok()),
        "protected": get("protected").as_deref() == Some("true"),
        "imported": get("imported").as_deref() == Some("true"),
        "valid": get("format").is_some() || !props.is_empty(),
    })
}

fn island_entry(path: &Path) -> Value {
    let meta = fs::metadata(path).ok();
    let rel = relative_of(Kind::Island, path);
    json!({
        "file": rel,
        "name": path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
        "size": meta.as_ref().map(|m| m.len()).unwrap_or(0),
        "modified": millis(meta.as_ref().map(|m| m.modified()).unwrap_or(Err(std::io::ErrorKind::Other.into()))),
        "builtin": rel.starts_with("defaults/"),
    })
}

fn files_in(dir: &Path, ext: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.is_file() && p.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case(ext)) == Some(true))
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

pub fn list(kind: Kind) -> Value {
    let dir = kind.dir();
    let items: Vec<Value> = match kind {
        Kind::Replay => {
            let mut files = files_in(&dir, kind.extension());
            files.sort_by_key(|p| std::cmp::Reverse(fs::metadata(p).and_then(|m| m.modified()).ok()));
            files.iter().map(|p| replay_entry(p)).collect()
        }
        Kind::Island => {
            let mut files = files_in(&dir, kind.extension());
            files.extend(files_in(&dir.join("defaults"), kind.extension()));
            files.iter().map(|p| island_entry(p)).collect()
        }
    };
    json!({
        "ok": true,
        "installed": installed(),
        "folder": dir.to_string_lossy(),
        "items": items,
    })
}

pub fn rename(kind: Kind, relative: &str, name: &str) -> Value {
    let path = match resolve(kind, relative) {
        Ok(p) => p,
        Err(e) => return json!({ "ok": false, "error": e }),
    };
    if kind == Kind::Island && relative.starts_with("defaults/") {
        return json!({ "ok": false, "error": "built-in islands cannot be renamed" });
    }
    let stem = safe_stem(name);
    if stem.is_empty() {
        return json!({ "ok": false, "error": "empty name" });
    }
    let parent = path.parent().unwrap_or(&path).to_path_buf();
    let target = parent.join(format!("{}.{}", stem, kind.extension()));
    if target == path {
        return json!({ "ok": true, "file": relative });
    }
    if target.exists() {
        return json!({ "ok": false, "error": "a file with that name already exists" });
    }
    match fs::rename(&path, &target) {
        Ok(()) => {
            if kind == Kind::Replay {
                let _ = set_property(&target, "name", &stem);
            }
            json!({ "ok": true, "file": relative_of(kind, &target) })
        }
        Err(e) => json!({ "ok": false, "error": e.to_string() }),
    }
}

pub fn delete(kind: Kind, relative: &str) -> Value {
    let path = match resolve(kind, relative) {
        Ok(p) => p,
        Err(e) => return json!({ "ok": false, "error": e }),
    };
    if kind == Kind::Island && relative.starts_with("defaults/") {
        return json!({ "ok": false, "error": "built-in islands cannot be deleted" });
    }
    match fs::remove_file(&path) {
        Ok(()) => json!({ "ok": true }),
        Err(e) => json!({ "ok": false, "error": e.to_string() }),
    }
}

/// Rewrites one key of a replay's `metadata.properties`, copying the recording through untouched.
/// 改写回放 `metadata.properties` 里的一个键，录像数据原样拷贝。
fn set_property(path: &Path, key: &str, value: &str) -> Result<(), String> {
    let mut props = read_properties(path);
    match props.iter_mut().find(|(k, _)| k == key) {
        Some(entry) => entry.1 = value.to_string(),
        None => props.push((key.to_string(), value.to_string())),
    }
    let mut text = String::from("#BridgeTap portable replay\n");
    for (k, v) in &props {
        text.push_str(&format!("{}={}\n", escape(k, true), escape(v, false)));
    }
    let source = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(source).map_err(|e| e.to_string())?;
    let part = path.with_extension("btreplay.part");
    {
        let out = fs::File::create(&part).map_err(|e| e.to_string())?;
        let mut writer = zip::ZipWriter::new(out);
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        writer.start_file("metadata.properties", options).map_err(|e| e.to_string())?;
        writer.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        for i in 0..archive.len() {
            let entry = archive.by_index_raw(i).map_err(|e| e.to_string())?;
            if entry.name() == "metadata.properties" {
                continue;
            }
            writer.raw_copy_file(entry).map_err(|e| e.to_string())?;
        }
        writer.finish().map_err(|e| e.to_string())?;
    }
    drop(archive);
    fs::rename(&part, path).map_err(|e| {
        let _ = fs::remove_file(&part);
        e.to_string()
    })
}

pub fn set_protected(relative: &str, protected: bool) -> Value {
    match resolve(Kind::Replay, relative).and_then(|p| set_property(&p, "protected", if protected { "true" } else { "false" })) {
        Ok(()) => json!({ "ok": true }),
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

/// Copies a file into the kind's folder. Replays are checked to be zips with a recording, so a stray
/// file does not show up as an unplayable entry; imported replays are marked so pruning keeps them.
/// 把文件拷进对应目录。回放会检查是否是带录像的 zip，免得混进来一个放不了的条目；导入的回放会打上标记，
/// 自动清理不会删掉它们。
pub fn import(kind: Kind, source: &Path) -> Value {
    let ext_ok = source.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case(kind.extension())) == Some(true);
    if !ext_ok || !source.is_file() {
        return json!({ "ok": false, "error": format!("expected a .{} file", kind.extension()) });
    }
    if kind == Kind::Replay {
        let valid = fs::File::open(source)
            .ok()
            .and_then(|f| zip::ZipArchive::new(f).ok())
            .map(|mut a| a.by_name("recording.btr").is_ok())
            .unwrap_or(false);
        if !valid {
            return json!({ "ok": false, "error": "not a BridgeTap replay" });
        }
    } else {
        let mut magic = [0u8; 2];
        let gz = fs::File::open(source).and_then(|mut f| f.read_exact(&mut magic)).is_ok() && magic == [0x1f, 0x8b];
        if !gz {
            return json!({ "ok": false, "error": "not a BridgeTap island" });
        }
    }
    let dir = kind.dir();
    if let Err(e) = fs::create_dir_all(&dir) {
        return json!({ "ok": false, "error": e.to_string() });
    }
    let stem = safe_stem(&source.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default());
    let target = unique(&dir, if stem.is_empty() { "Imported" } else { &stem }, kind.extension());
    if let Err(e) = fs::copy(source, &target) {
        return json!({ "ok": false, "error": e.to_string() });
    }
    if kind == Kind::Replay {
        let _ = set_property(&target, "imported", "true");
    }
    json!({ "ok": true, "file": relative_of(kind, &target) })
}

/// A dropped file arrives base64-encoded; park it in the temp folder and import it from there.
/// 拖进来的文件是 base64；先放到临时目录，再从那里导入。
pub fn import_bytes(kind: Kind, name: &str, base64: &str) -> Value {
    let bytes = match decode_base64(base64) {
        Some(b) => b,
        None => return json!({ "ok": false, "error": "unreadable file" }),
    };
    let base = Path::new(name).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let staging = std::env::temp_dir().join("xelun-media-import");
    let _ = fs::create_dir_all(&staging);
    let path = staging.join(if base.is_empty() { format!("drop.{}", kind.extension()) } else { base });
    if let Err(e) = fs::write(&path, bytes) {
        return json!({ "ok": false, "error": e.to_string() });
    }
    let result = import(kind, &path);
    let _ = fs::remove_file(&path);
    result
}

fn decode_base64(text: &str) -> Option<Vec<u8>> {
    let payload = text.rsplit(',').next().unwrap_or(text);
    let mut out = Vec::with_capacity(payload.len() * 3 / 4);
    let mut buffer = 0u32;
    let mut bits = 0;
    for c in payload.bytes() {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b'\r' | b'\n' | b' ' => continue,
            _ => return None,
        } as u32;
        buffer = (buffer << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    Some(out)
}

pub fn path_of(kind: Kind, relative: &str) -> Option<PathBuf> {
    if relative.is_empty() {
        return Some(kind.dir());
    }
    resolve(kind, relative).ok()
}

/// Asks the running game to act. `command` is one of the plugin's request lines.
/// 请运行中的游戏执行动作。`command` 是插件认识的请求行之一。
pub fn request(command: &str) -> Value {
    if !installed() {
        return json!({ "ok": false, "error": "plugin-missing" });
    }
    let allowed = ["play ", "play-here ", "island ", "island@"].iter().any(|p| command.starts_with(p))
        || ["stop", "rec", "pause", "island-clear"].contains(&command);
    if !allowed || command.contains('\n') {
        return json!({ "ok": false, "error": "unknown request" });
    }
    let dir = data_dir().join("requests");
    if let Err(e) = fs::create_dir_all(&dir) {
        return json!({ "ok": false, "error": e.to_string() });
    }
    let stamp = millis(Ok(SystemTime::now()));
    let part = dir.join(format!("{}.part", stamp));
    let done = dir.join(format!("{}.txt", stamp));
    let written = fs::write(&part, command.as_bytes()).and_then(|_| fs::rename(&part, &done));
    match written {
        Ok(()) => json!({ "ok": true }),
        Err(e) => json!({ "ok": false, "error": e.to_string() }),
    }
}

/// Whether a game with the plugin is listening: the plugin rewrites `data/heartbeat` every few
/// seconds while the client runs, with `world` or `menu` as its content.
/// 是否有装了插件的游戏在听：客户端运行时插件每隔几秒重写 `data/heartbeat`，内容是 `world` 或 `menu`。
pub fn game_state() -> Value {
    let beat = data_dir().join("heartbeat");
    let fresh = fs::metadata(&beat)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .map(|age| age.as_secs() < 15)
        .unwrap_or(false);
    let where_ = if fresh { fs::read_to_string(&beat).unwrap_or_default().trim().to_string() } else { String::new() };
    json!({ "installed": installed(), "running": fresh, "inWorld": where_ == "world" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publishing_checks_the_response_and_reports_storage_errors() {
        use std::net::TcpListener;
        for (status, body, expected) in [
            (201, "{\"id\":\"11111111-2222-4333-a444-555555555555\"}", "https://bridgetap.vercel.app/replay/11111111-2222-4333-a444-555555555555"),
            (503, "{\"error\":\"Replay storage is unavailable\"}", "Replay storage is unavailable"),
            (201, "{\"id\":\"../../invalid\"}", "The publishing service returned an invalid replay link."),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let endpoint = format!("http://{}/api/replay", listener.local_addr().unwrap());
            let server = std::thread::spawn(move || {
                let (mut socket, _) = listener.accept().unwrap();
                socket.set_read_timeout(Some(std::time::Duration::from_secs(3))).unwrap();
                let mut request = Vec::new();
                let mut byte = [0u8; 1];
                while !request.ends_with(b"\r\n\r\n") { socket.read_exact(&mut byte).unwrap(); request.push(byte[0]); }
                let headers = String::from_utf8(request).unwrap().to_lowercase();
                assert!(headers.starts_with("post /api/replay "));
                assert!(headers.contains("content-type: application/octet-stream"));
                let mut payload = [0u8; 4]; socket.read_exact(&mut payload).unwrap(); assert_eq!(&payload, b"test");
                write!(socket, "HTTP/1.1 {status} Result\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            });
            let result = publish(b"test", &endpoint);
            assert_eq!(result.unwrap_or_else(|error| error), expected);
            server.join().unwrap();
        }
    }

    #[test]
    fn manage_replay_files() {
        let home = std::env::temp_dir().join(format!("xelun-media-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        std::env::set_var("LOCALAPPDATA", &home);
        let dir = Kind::Replay.dir();
        fs::create_dir_all(&dir).unwrap();

        // a minimal replay: metadata + recording entry
        let source = home.join("Run 1.btreplay");
        {
            let mut zip = zip::ZipWriter::new(fs::File::create(&source).unwrap());
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file("metadata.properties", options).unwrap();
            let metadata = "status=SUCCESS\ntime=6.6\nserver=Hypixel\\: Bridge\nprotected=false\n";
            zip.write_all(metadata.as_bytes()).unwrap();
            zip.start_file("recording.btr", options).unwrap();
            zip.write_all(&[1, 2, 3]).unwrap();
            zip.finish().unwrap();
        }

        assert_eq!(import(Kind::Replay, &source)["ok"], json!(true));
        let listed = list(Kind::Replay);
        assert_eq!(listed["items"][0]["file"], json!("Run 1.btreplay"));
        assert_eq!(listed["items"][0]["server"], json!("Hypixel: Bridge"));
        assert_eq!(listed["items"][0]["imported"], json!(true));

        assert_eq!(set_protected("Run 1.btreplay", true)["ok"], json!(true));
        assert_eq!(rename(Kind::Replay, "Run 1.btreplay", "Best: run?")["file"], json!("Best  run.btreplay"));
        let item = &list(Kind::Replay)["items"][0];
        assert_eq!(item["protected"], json!(true));
        assert_eq!(item["time"], json!(6.6));
        // the recording survived both rewrites
        let mut archive = zip::ZipArchive::new(fs::File::open(dir.join("Best  run.btreplay")).unwrap()).unwrap();
        let mut bytes = Vec::new();
        archive.by_name("recording.btr").unwrap().read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes, vec![1, 2, 3]);

        assert_eq!(delete(Kind::Replay, "../x.btreplay")["ok"], json!(false));
        assert_eq!(delete(Kind::Replay, "Best  run.btreplay")["ok"], json!(true));
        assert!(list(Kind::Replay)["items"].as_array().unwrap().is_empty());
        let _ = fs::remove_dir_all(&home);
    }
}
