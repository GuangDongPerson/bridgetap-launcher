//! The plugin store: one JSON catalogue, fetched from the community repository.
//!
//! <p>The catalogue is deliberately parsed by a rule list rather than by a struct. A store file is
//! edited by hand, by people who are shipping a jar and not a schema; the same three facts (name,
//! description, where the jar is) turn up under different keys depending on who wrote the file. A
//! strict `serde` struct would reject a catalogue that a browser renders perfectly, and the failure
//! would look like "the store is empty" — the least diagnosable outcome there is. So: accept the
//! aliases, skip what cannot be read, and report what was actually found.
//!
//! <p>Two channels, both off the UI thread (see `handle_ipc`): `catalog` fetches and normalises, and
//! `install` downloads one jar and hands it to the ordinary import path — so a store install is the
//! same ten lines of filesystem work as a dragged file, and the two can never drift apart.
//!
//! 插件商店：一份 JSON 目录，从社区仓库取。
//!
//! <p>目录刻意用一张别名表解析，而不是 `serde` 结构体。这个文件是手工编辑的，写它的人是在发布一个
//! jar、不是在设计一个 schema；同样的三件事（名字、简介、jar 在哪）会随作者不同换个键名出现。严格的
//! 结构体会拒掉一份浏览器能正常渲染的目录，而那种失败的表现是"商店是空的"——最难诊断的一种。于是：
//! 认别名、跳过读不懂的条目、把实际读到了什么报出来。
//!
//! <p>两个通道都在界面线程之外（见 `handle_ipc`）：`catalog` 抓取并归一化，`install` 下载一个 jar 后
//! 交给普通的导入路径——商店安装与拖入一个文件走的是同样十行文件操作，两者不会各走各的。

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

/// The catalogue. `raw.githubusercontent.com` rather than the `blob` page: the latter is HTML with a
/// toolbar around the file, and parsing that would mean shipping a second parser for GitHub's layout.
/// 目录地址。用 `raw.githubusercontent.com` 而不是 `blob` 页面：后者是裹着工具栏的 HTML，解析它等于
/// 再维护一个 GitHub 版式解析器。
pub const DEFAULT_URL: &str =
    "https://raw.githubusercontent.com/GuangDongPerson/btl-plugins_store/main/plugins.json";

/// Dev override. Only read when set, so a release build has exactly one source.
/// 开发用覆盖。只有设置了才读，于是发布版本只有一个来源。
fn endpoint() -> String {
    std::env::var("BT_STORE_URL")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_URL.to_string())
}

fn agent() -> ureq::Agent {
    crate::net::agent(
        Duration::from_secs(10),
        Duration::from_secs(20),
        "BridgeTap-Launcher-Store",
    )
}

/// Read the first string among `keys` — the aliases a hand-written catalogue might use.
/// 按 `keys` 里的别名依次取第一个字符串——手工目录可能用的几种写法。
fn pick<'a>(item: &'a Value, keys: &[&str]) -> Option<&'a str> {
    for key in keys {
        if let Some(value) = item.get(*key).and_then(|value| value.as_str()) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }
    None
}

/// `lc` / `blc` / `["lc","blc"]` / `"lc,blc"` — every shape a description field could take.
/// `lc` / `blc` / `["lc","blc"]` / `"lc,blc"`——一个描述字段可能出现的每一种形状。
fn clients_of(item: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let push = |raw: &str, out: &mut Vec<String>| {
        for part in raw.split(|c| c == ',' || c == '/' || c == ' ') {
            let code = part.trim().to_ascii_lowercase();
            if !code.is_empty() && !out.contains(&code) {
                out.push(code);
            }
        }
    };
    match item.get("clients").or_else(|| item.get("client")) {
        Some(Value::Array(list)) => {
            for entry in list {
                if let Some(code) = entry.as_str() {
                    push(code, &mut out);
                }
            }
        }
        Some(Value::String(text)) => push(text, &mut out),
        _ => {}
    }
    out
}

/// A stable id for a catalogue entry: the declared one, or the name folded into a slug.
/// 目录条目的稳定 id：声明了就用声明的，否则把名字折成 slug。
fn id_of(item: &Value, name: &str) -> String {
    if let Some(id) = pick(item, &["id", "slug", "code"]) {
        let cleaned: String = id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
            .collect();
        let cleaned = cleaned.trim_matches('-').to_string();
        if !cleaned.is_empty() {
            return cleaned;
        }
    }
    let slug: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect();
    let slug = slug.trim_matches('-').to_string();
    if slug.is_empty() { "plugin".to_string() } else { slug }
}

/// The list inside whatever shape the file actually has: a bare array, or one wrapped in a key.
/// 文件实际是什么形状就从里面取列表：裸数组，或者被某个键包着。
fn entries(root: &Value) -> Vec<&Value> {
    if let Some(array) = root.as_array() {
        return array.iter().collect();
    }
    for key in ["plugins", "items", "list", "data", "store", "entries"] {
        if let Some(array) = root.get(key).and_then(|value| value.as_array()) {
            return array.iter().collect();
        }
    }
    Vec::new()
}

/// Routes for a GitHub URL: the URL itself, then the same URL through the proxies the updater
/// already ships.
///
/// <p>Not a fallback for slow networks — a fallback for networks that reset the connection at the
/// handshake or mid-response. Measured on this project's machine: the same raw URL answered `curl`
/// in 200 ms and then, minutes later, had every route to it reset (`os error 10054`), while the two
/// proxies below kept answering `200 test`. A store with one route is a store that is empty at
/// random.
///
/// GitHub 地址的线路：原地址，然后是更新器早已在用的两个代理前缀。
///
/// <p>不是给慢网络用的后备——是给会在握手或响应中途重置连接的网络的。本项目机器上实测：同一个
/// raw 地址先是 200 毫秒被 `curl` 拿到，几分钟后所有直连都被重置（`os error 10054`），而下面两个
/// 代理仍然回 `200 test`。只有一条线路的商店，是一个会随机变空的商店。
const MIRRORS: &[(&str, &str)] = &[
    ("gh-proxy", "https://gh-proxy.org/"),
    ("keleyaa", "https://ghp.keleyaa.com/"),
];

fn is_github(url: &str) -> bool {
    url.starts_with("https://github.com/")
        || url.starts_with("https://raw.githubusercontent.com/")
        || url.starts_with("https://objects.githubusercontent.com/")
        || url.starts_with("https://gist.githubusercontent.com/")
}

fn candidates(url: &str) -> Vec<(&'static str, String)> {
    let mut out = vec![("direct", url.to_string())];
    if is_github(url) {
        for (id, prefix) in MIRRORS {
            out.push((id, format!("{}{}", prefix, url)));
        }
    }
    out
}

fn fetch_text(url: &str) -> Result<String, String> {
    let response = agent().get(url).call().map_err(|error| error.to_string())?;
    response.into_string().map_err(|error| error.to_string())
}

/// One GET, capped at `limit` bytes plus one — the extra byte is how "too large" is detected without
/// trusting `Content-Length`, which a mirror may not send and a hostile host may lie about.
/// 一次 GET，最多 `limit` 字节再加一个——多要的那一个字节就是"太大"的判据，不依赖 `Content-Length`：
/// 镜像可能不发，恶意主机可能撒谎。
fn download(url: &str, limit: u64) -> Result<Vec<u8>, String> {
    let response = agent().get(url).call().map_err(|error| error.to_string())?;
    let mut buffer = Vec::new();
    response
        .into_reader()
        .take(limit + 1)
        .read_to_end(&mut buffer)
        .map_err(|error| error.to_string())?;
    Ok(buffer)
}

/// Race every route and take the first one that answers.
///
/// <p>Sequential would be kinder to the proxies but wrong for the network this runs on: when the
/// direct route is being reset, the reset does not arrive as an error — it hangs until the 10-second
/// connect timeout expires. One route after another would spend half a minute saying "loading", and
/// the user has no way to tell that from a broken page. In parallel the wait is one timeout, not
/// three.
///
/// <p>The reported error is the last one collected, which is the least useful of the three; the
/// sentence in the page is "could not read the store" either way, and the detail is for diagnosis.
///
/// 每条线路同时发、谁先应答用谁。
///
/// <p>串行对代理更客气，但对这套网络是错的：直连被重置时，重置不是以错误返回的——它会一直挂到 10 秒
/// 连接超时。一条接一条就得半分钟都在显示"正在获取"，而用户没法把它和坏掉的页面区分开。并行的话，
/// 等待是一个超时，不是三个。
///
/// <p>报出来的错误是最后收到的那个，三条里最没用的一条；页面上的那句话无论如何都是"无法读取插件商店"，
/// 细节留给诊断。
fn race<T, F>(candidates: Vec<(&'static str, String)>, work: F) -> Result<(&'static str, T), String>
where
    T: Send + 'static,
    F: Fn(&str) -> Result<T, String> + Send + Sync + 'static,
{
    use std::sync::mpsc;
    use std::sync::Arc;

    let total = candidates.len();
    let work = Arc::new(work);
    let (sender, receiver) = mpsc::channel();
    for (id, url) in candidates {
        let sender = sender.clone();
        let work = Arc::clone(&work);
        std::thread::spawn(move || {
            let result = work(&url);
            let _ = sender.send((id, url, result));
        });
    }
    drop(sender);

    let mut last_error = String::new();
    for _ in 0..total {
        match receiver.recv() {
            Ok((id, _url, Ok(value))) => return Ok((id, value)),
            Ok((_id, url, Err(error))) => last_error = format!("{}: {}", url, error),
            Err(_) => break,
        }
    }
    Err(last_error)
}

/// Fetch and normalise the catalogue.
///
/// <p>Three outcomes, three shapes — `{ok:true, items}` for a readable file (including an empty one),
/// `{ok:false, kind:"network"}` when no route answered at all, and `{ok:false, kind:"invalid"}` when
/// a route answered something that is not JSON. The renderer needs the distinction: "check your
/// network" and "the file is still a placeholder" are different sentences, and the second one is what
/// a freshly created repository returns.
///
/// 抓取并归一化目录。
///
/// <p>三种结果、三种形状——读得懂（包括空的）给 `{ok:true, items}`，所有线路都没应答给
/// `{ok:false, kind:"network"}`，某条线路应答了但不是 JSON 给 `{ok:false, kind:"invalid"}`。渲染层
/// 需要这个区分："检查网络"和"文件还是个占位符"是两句话，而后者正是一个刚建好的仓库会返回的东西。
pub fn catalog() -> Value {
    let source = endpoint();
    let routed = race(candidates(&source), |url| fetch_text(url));
    let (via, body) = match routed {
        Ok(pair) => pair,
        Err(error) => {
            return json!({
                "ok": false,
                "kind": "network",
                "error": error,
                "source": source
            });
        }
    };

    let root: Value = match serde_json::from_str(&body) {
        Ok(value) => value,
        Err(error) => {
            // The sample is the whole diagnosis: a file containing `test` and a file containing
            // `{"plugins": [` look identical in a log line that only says "parse error".
            // 样本就是全部诊断：一个装着 `test` 的文件与一个装着 `{"plugins": [` 的文件，在一行只写着
            // "parse error" 的日志里长得一模一样。
            return json!({
                "ok": false,
                "kind": "invalid",
                "error": error.to_string(),
                "sample": body.chars().take(80).collect::<String>(),
                "source": source,
                "via": via
            });
        }
    };

    let mut items: Vec<Value> = Vec::new();
    for entry in entries(&root).into_iter().take(200) {
        if !entry.is_object() {
            continue;
        }
        let name = pick(entry, &["name", "title", "display", "displayName", "plugin"]);
        let url = pick(entry, &["url", "download", "downloadUrl", "download_url", "href", "link", "file", "jar"]);
        let Some(name) = name else {
            // A row with no name cannot be rendered as a card, and inventing one ("Plugin 3") is
            // worse than leaving it out: nobody can tell which entry it was.
            // 没有名字的行画不成卡片，而替它编一个（"插件 3"）比不显示更糟：没人分得清那是哪一条。
            continue;
        };
        let id = id_of(entry, name);
        if items.iter().any(|item| item["id"] == json!(id)) {
            continue;
        }
        items.push(json!({
            "id": id,
            "name": name,
            "description": pick(entry, &["description", "desc", "intro", "summary", "about", "detail"]).unwrap_or(""),
            "version": pick(entry, &["version", "ver", "latest"]).unwrap_or(""),
            "author": pick(entry, &["author", "by", "owner", "publisher"]).unwrap_or(""),
            "clients": clients_of(entry),
            "url": url.unwrap_or("")
        }));
    }

    json!({
        "ok": true,
        "source": source,
        "via": via,
        "items": items,
        "count": items.len()
    })
}

/// Where a store download is parked before the importer sees it.
/// 商店下载在导入器看到它之前停放的位置。
fn download_dir() -> PathBuf {
    std::env::temp_dir().join(format!("bridgetap-store-{}", std::process::id()))
}

/// The jar's file name, taken from the URL's last path segment.
///
/// <p>`plugins/chat.jar?raw=true` is the normal shape of a GitHub link, so the query has to go before
/// the extension is read. A name that is not a jar is refused here rather than after a download: the
/// importer would say the same thing, but only after moving megabytes.
///
/// 从 URL 最后一段路径取 jar 的文件名。
///
/// <p>`plugins/chat.jar?raw=true` 是 GitHub 链接的常见形状，所以读扩展名之前要先去掉查询串。不是 jar
/// 的名字在这里就拒绝，而不是下载完才拒绝：导入器会说同一句话，但代价是先搬完几兆字节。
fn file_name_for(url: &str) -> Option<String> {
    let without_query = url.split(['?', '#']).next().unwrap_or("");
    let last = without_query.rsplit('/').next().unwrap_or("");
    let name = last.trim();
    if name.is_empty() || !name.to_ascii_lowercase().ends_with(".jar") {
        return None;
    }
    // Only the last segment, and no path characters: the URL decides where this lands.
    // 只要最后一段，且不含路径字符：落点由这段名字决定。
    let safe: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
        .collect();
    if safe.starts_with('.') {
        return None;
    }
    Some(safe)
}

/// Download one catalogue entry and install it through the ordinary import path.
///
/// <p>Plain `http` is refused unless it points at this machine: a store file is remote content, and
/// letting it choose a cleartext URL would let whoever can edit that file choose what gets installed
/// in transit. Loopback stays allowed because that is how the store is exercised in tests.
///
/// 下载一条目录项，并通过普通导入路径安装。
///
/// <p>明文 `http` 只允许指向本机：目录文件是远端内容，如果它能选一个明文地址，那么能改那个文件的人
/// 就能决定传输途中装进去的是什么。回环地址保留，因为测试就是这么跑商店的。
pub fn install(url: &str) -> Value {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return json!({ "ok": false, "error": "the download link is not an http address" });
    }
    let loopback = url.starts_with("http://127.0.0.1")
        || url.starts_with("http://localhost")
        || url.starts_with("http://[::1]");
    if !url.starts_with("https://") && !loopback {
        return json!({ "ok": false, "error": "the download link is not https" });
    }
    let Some(name) = file_name_for(url) else {
        return json!({ "ok": false, "error": "the download link does not point at a .jar" });
    };

    let dir = download_dir();
    let _ = fs::remove_dir_all(&dir);
    if fs::create_dir_all(&dir).is_err() {
        return json!({ "ok": false, "error": "cannot create the download folder" });
    }
    let path = dir.join(&name);

    const LIMIT: u64 = 64 * 1024 * 1024;
    let routed = race(candidates(url), move |candidate| download(candidate, LIMIT));
    let bytes = match routed {
        Ok((_via, buffer)) => buffer,
        Err(error) => {
            let _ = fs::remove_dir_all(&dir);
            return json!({ "ok": false, "error": error });
        }
    };
    if bytes.len() as u64 > LIMIT {
        let _ = fs::remove_dir_all(&dir);
        return json!({ "ok": false, "error": "that file is too large for a plugin" });
    }
    if fs::write(&path, &bytes).is_err() {
        let _ = fs::remove_dir_all(&dir);
        return json!({ "ok": false, "error": "cannot write the downloaded file" });
    }

    let mut result = crate::plugins::import(&path);
    let _ = fs::remove_dir_all(&dir);
    if result["ok"].as_bool() == Some(true) {
        result["size"] = json!(bytes.len());
        result["name"] = json!(name);
    }
    result
}

/// Whether a path looks like the download folder this module owns. Used by maintenance to clean up
/// after a crash, where nothing else knows the name.
/// 判断一个路径是否像本模块的下载目录。给维护逻辑在崩溃后清理用，别的地方不知道这个名字。
pub fn is_download_dir(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .map(|name| name.starts_with("bridgetap-store-"))
        .unwrap_or(false)
}

/// Route selection is not observable from the outside when the network happens to be healthy, so it
/// is checked here instead: a race that only worked on the direct route would look perfect until the
/// day it was needed.
/// 网络恰好正常时，线路选择从外面看不到，所以在这里检查：一个只在直连可用时才成立的竞速，会一直
/// 看起来完美，直到真正需要它的那一天。
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn race_takes_whichever_route_answers_first() {
        let routes = vec![
            ("direct", "reset".to_string()),
            ("gh-proxy", "ok".to_string()),
        ];
        let got = race(routes, |url| {
            if url == "reset" {
                Err("connection reset".to_string())
            } else {
                Ok("test".to_string())
            }
        });
        assert_eq!(got, Ok(("gh-proxy", "test".to_string())));
    }

    #[test]
    fn race_reports_an_error_when_no_route_answers() {
        let routes = vec![("direct", "a".to_string()), ("gh-proxy", "b".to_string())];
        let got = race(routes, |_| Err::<String, _>("reset".to_string()));
        assert!(got.is_err());
    }

    #[test]
    fn mirrors_are_only_prepended_for_github() {
        let github = candidates("https://raw.githubusercontent.com/u/r/main/plugins.json");
        assert_eq!(github[0].0, "direct");
        assert!(github.len() > 1);
        assert!(github[1].1.starts_with("https://gh-proxy.org/"));

        // A local test server must not be re-routed: a prefix would turn a working URL into a 404.
        // 本地测试服务器不能被转接：加前缀只是把一个能用的地址变成 404。
        let local = candidates("http://127.0.0.1:8787/plugins.json");
        assert_eq!(local.len(), 1);
    }

    #[test]
    fn download_links_must_name_a_jar() {
        assert_eq!(
            file_name_for("https://x.test/plugins/chat.jar?raw=true").as_deref(),
            Some("chat.jar")
        );
        assert_eq!(file_name_for("https://x.test/plugins/chat.zip"), None);
        assert_eq!(file_name_for("https://x.test/plugins/"), None);
    }
}

