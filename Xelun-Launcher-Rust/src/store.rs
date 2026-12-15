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
//! same ten lines of filesystem work as a dragged file, and the two can never drift apart. A third,
//! `versions`, fills in the release tags afterwards (see `versions`), one request per plugin, so the
//! list never waits on the slowest repository.
//!
//! 插件商店：一份 JSON 目录，从社区仓库取。
//!
//! <p>目录刻意用一张别名表解析，而不是 `serde` 结构体。这个文件是手工编辑的，写它的人是在发布一个
//! jar、不是在设计一个 schema；同样的三件事（名字、简介、jar 在哪）会随作者不同换个键名出现。严格的
//! 结构体会拒掉一份浏览器能正常渲染的目录，而那种失败的表现是"商店是空的"——最难诊断的一种。于是：
//! 认别名、跳过读不懂的条目、把实际读到了什么报出来。
//!
//! <p>三个通道都在界面线程之外（见 `handle_ipc`）：`catalog` 抓取并归一化，`install` 下载一个 jar 后
//! 交给普通的导入路径——商店安装与拖入一个文件走的是同样十行文件操作，两者不会各走各的。第三个
//! `versions` 事后补上发行版标签（见 `versions`），一项一个请求，于是列表永远不等最慢的那个仓库。

use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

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
    std::env::var("XELUN_STORE_URL")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_URL.to_string())
}

fn agent() -> ureq::Agent {
    let url = endpoint();
    crate::net::agent(
        &crate::net::host_of(&url),
        Duration::from_secs(15),
        Duration::from_secs(30),
        "Xelun-Launcher-Store",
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

/// The launcher version an entry asks for, as text.
///
/// <p>`pick` only sees strings, and a hand-written catalogue will sooner or later write
/// `"minLauncher": 2.4` — a number, because it looks like one. Refusing that would silently turn a
/// declared requirement into no requirement at all, which is the failure this field exists to
/// prevent. Numbers are stringified and handed on.
///
/// 条目要求的启动器版本，按文本取出。
///
/// <p>`pick` 只看字符串，而手写的目录早晚会写成 `"minLauncher": 2.4`——一个数字，因为它看起来就是个
/// 数字。拒绝它等于把一个声明过的要求悄悄变成没有要求，而这正是这个字段要防的那种失败。数字会被转成
/// 文本传下去。
fn pick_version(item: &Value, keys: &[&str]) -> Option<String> {
    for key in keys {
        let Some(value) = item.get(*key) else {
            continue;
        };
        let text = match value {
            Value::String(text) => text.trim().to_string(),
            Value::Number(number) => number.to_string(),
            _ => continue,
        };
        if !text.is_empty() {
            return Some(text);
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
/// The plugin's entry class — the one thing a catalogue row and an installed plugin both have.
///
/// <p>Names are labels: two authors ship a "Sound Device Selector", and one author renames theirs
/// between releases. The entry class is what the client actually loads, so it is what decides
/// "the same plugin". A row without one falls back to the name, because refusing to show it would be
/// worse than showing it with the weaker identity.
///
/// 插件的入口类——目录条目与已安装插件唯一都有的那件东西。
///
/// <p>名字是标签：两个作者都可以发布一个 "Sound Device Selector"，同一个作者也会在版本之间改名。
/// 入口类才是客户端真正加载的东西，所以由它决定"是不是同一个插件"。没有入口的条目退回用名字——
/// 不让它显示，比用一个更弱的身份让它显示更糟。
fn entry_of(item: &Value) -> String {
    pick(item, &["entry", "main", "mainClass", "class", "bootstrap"])
        .unwrap_or("")
        .trim()
        .to_string()
}

/// A stable, filesystem-ish id for one catalogue row. Not the identity — `entry_of` is — but the key
/// the page uses for its DOM nodes and its install-in-flight bookkeeping.
///
/// 一个目录行用的、像文件名一样的稳定 id。它不是身份——身份是 `entry_of`——而是页面用来挂 DOM 节点、
/// 记录"正在安装"的那个键。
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
    // No declared id: fold the entry, not the name. `com.acme.Foo` and `com.other.Foo` are two
    // plugins with the same class name, and folding the name would give both of them one id.
    // 没写 id：折入口，不折名字。`com.acme.Foo` 与 `com.other.Foo` 是两个同名类的插件，折名字会让它们
    // 共用一个 id。
    let entry = entry_of(item);
    let source = if entry.is_empty() { name } else { entry.as_str() };
    let slug: String = source
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect();
    let slug = slug.trim_matches('-').to_string();
    if slug.is_empty() {
        "plugin".to_string()
    } else {
        slug
    }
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

/// How long a version answer is reused, and how long a failure is believed.
///
/// <p>Asymmetric on purpose: a release tag can be a day old and still be right, while a failure is
/// usually a network that just came back. Ten minutes means opening the store, going to install, and
/// coming back does not re-ask GitHub for every plugin.
///
/// 版本答案复用多久，以及一个失败被相信多久。
///
/// <p>故意不对称：一个发行版标签放一天也还是对的，而失败通常只是网络刚回来。十分钟意味着一轮
/// "打开商店 → 装东西 → 回来"，不会为每个插件重新问一遍 GitHub。
const VERSION_TTL: Duration = Duration::from_secs(600);
const VERSION_TTL_FAILED: Duration = Duration::from_secs(45);

/// The budget for one plugin's version. Deliberately short and per-plugin: the list is on screen
/// while these run, so a hostile or dead host costs one card its version, not the page its contents.
/// 单个插件版本查询的预算。刻意短、且按插件算：这些请求在跑的时候列表已经在屏幕上了，所以一个坏掉的
/// 主机只让一张卡片丢掉版本号，而不是让整页丢掉内容。
const VERSION_CONNECT: Duration = Duration::from_secs(6);
const VERSION_READ: Duration = Duration::from_secs(8);
const VERSION_WORKERS: usize = 6;

fn version_cache() -> &'static Mutex<HashMap<String, (Instant, Result<String, String>)>> {
    static CACHE: OnceLock<Mutex<HashMap<String, (Instant, Result<String, String>)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// `<owner>/<repo>` → the latest tag, through the cache.
///
/// <p>`fresh` skips the *read* but still writes: opening the store is a request for the cloud's
/// current state, while the version pass itself may legitimately ask twice in one visit (a repaint,
/// a re-mount) and should not turn that into two round trips per plugin.
///
/// `<owner>/<repo>` → 最新的 tag，经过缓存。
///
/// <p>`fresh` 跳过的只是*读*，写照旧：打开商店就是"我要云端此刻的状态"，而版本那一轮本身在同一次访问里
/// 可能要问两遍（重绘、重新挂载），不该把这也变成每个插件两次往返。
fn latest_tag(repo: &Link, fresh: bool) -> Result<String, String> {
    if let Some(tag) = &repo.tag {
        return Ok(tag.clone());
    }
    let key = format!("{}/{}", repo.owner, repo.repo);
    if !fresh {
        if let Ok(cache) = version_cache().lock() {
            if let Some((at, answer)) = cache.get(&key) {
                let ttl = if answer.is_ok() { VERSION_TTL } else { VERSION_TTL_FAILED };
                if at.elapsed() < ttl {
                    return answer.clone();
                }
            }
        }
    }
    let answer = fetch_latest_tag(&repo.owner, &repo.repo);
    if let Ok(mut cache) = version_cache().lock() {
        cache.insert(key, (Instant::now(), answer.clone()));
    }
    answer
}

/// Ask GitHub for the latest release of a repository, and read the tag out of the redirect.
///
/// <p>`releases/latest` answers `302 Location: /owner/repo/releases/tag/<tag>`. Reading that header
/// costs an empty response; following it costs the whole release page — and, worse, would need the
/// page's HTML to be parsed to find the same string. A repository with no release at all answers
/// `404`, which is a fact about the plugin and not a network problem, so it is reported as such.
///
/// 问 GitHub 要仓库最新的发行版，并从重定向里读出标签。
///
/// <p>`releases/latest` 回 `302 Location: /owner/repo/releases/tag/<tag>`。读这个头只要一个空响应；
/// 跟着跳转就要整张发行版页面——更糟的是，还得解析那堆 HTML 才能找出同一个字符串。一个根本没有发行版的
/// 仓库回 `404`，那是插件本身的事实、不是网络问题，所以照实报。
fn fetch_latest_tag(owner: &str, repo: &str) -> Result<String, String> {
    let url = format!("https://github.com/{owner}/{repo}/releases/latest");
    let routed = race(candidates(&url), |candidate| {
        let agent = crate::net::agent_with(
            "github.com",
            VERSION_CONNECT,
            VERSION_READ,
            "Xelun-Launcher-Store",
            0,
        );
        let response = agent.get(candidate).call().map_err(|error| error.to_string())?;
        let status = response.status();
        let location = response.header("location").unwrap_or("").to_string();
        if let Some(tag) = tag_in(&location) {
            return Ok(tag);
        }
        if status == 404 {
            return Err("no release published".to_string());
        }
        Err(format!("HTTP {status}, no release tag in the answer"))
    });
    match routed {
        Ok((_via, tag)) => Ok(tag),
        Err(error) => Err(error),
    }
}

/// The tag inside a `…/releases/tag/<tag>` URL.
/// `…/releases/tag/<tag>` 里的那个 tag。
fn tag_in(url: &str) -> Option<String> {
    let rest = url.split("/releases/tag/").nth(1)?;
    let tag = rest.split(['?', '#']).next().unwrap_or("").trim_end_matches('/');
    if tag.is_empty() {
        None
    } else {
        Some(tag.to_string())
    }
}

/// The latest release tag of every link, keyed by the link that was asked about.
///
/// <p>Separate from `catalog` on purpose. The list paints from the catalogue alone, and these
/// answers arrive afterwards, one card at a time. Two consequences, both wanted: a catalogue with
/// twenty plugins does not spend twenty round trips before showing anything, and a plugin whose
/// repository is gone leaves one card saying "unknown" instead of taking the page down with it.
///
/// 每个链接的最新发行版标签，按被问到的链接索引。
///
/// <p>与 `catalog` 分开是有意的。列表只凭目录就画出来，这些答案稍后到、一张卡片一张卡片地落。两个后果
/// 都是想要的：二十个插件的目录不会先花二十次往返才显示任何东西；而仓库已经消失的那个插件，只会让一张
/// 卡片写着"未知"，不会把整页一起带走。
pub fn versions(links: &[String], fresh: bool) -> Value {
    let mut unique: Vec<String> = Vec::new();
    for link in links {
        let link = link.trim();
        if !link.is_empty() && !unique.iter().any(|seen| seen == link) {
            unique.push(link.to_string());
        }
    }
    unique.truncate(100);

    let queue = Mutex::new(unique.clone());
    let answers: Mutex<HashMap<String, Value>> = Mutex::new(HashMap::new());
    let workers = VERSION_WORKERS.min(unique.len());

    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                let next = queue.lock().ok().and_then(|mut queue| queue.pop());
                let Some(link) = next else {
                    break;
                };
                let answer = match classify(&link) {
                    Some(found) if found.kind.is_some() => match latest_tag(&found, fresh) {
                        Ok(tag) => json!({ "version": tag }),
                        Err(error) => json!({ "error": error }),
                    },
                    Some(_) => json!({ "error": "that link is not a GitHub release" }),
                    None => json!({ "error": "that link is not on github.com" }),
                };
                if let Ok(mut answers) = answers.lock() {
                    answers.insert(link, answer);
                }
            });
        }
    });

    let answers = answers.into_inner().unwrap_or_default();
    json!({ "ok": true, "versions": answers })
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

    let items = items_from(&root);
    json!({
        "ok": true,
        "source": source,
        "via": via,
        "items": items,
        "count": items.len()
    })
}

/// Turn whatever the file held into the rows the page draws.
///
/// <p>Split out of `catalog` so the rules can be exercised without a network: which rows survive, what
/// their ids are, and — the one this was pulled apart for — what counts as the same plugin twice.
///
/// 把文件里的东西变成页面画的那几行。
///
/// <p>从 `catalog` 里拆出来，是为了这些规则能脱离网络被检验：哪些行留下来、它们的 id 是什么，以及
/// ——这次拆开的真正原因——什么算"同一个插件出现了两次"。
fn items_from(root: &Value) -> Vec<Value> {
    let mut items: Vec<Value> = Vec::new();
    for entry in entries(root).into_iter().take(200) {
        if !entry.is_object() {
            continue;
        }
        let name = pick(entry, &["name", "title", "display", "displayName", "plugin"]);
        let Some(name) = name else {
            // A row with no name cannot be rendered as a card, and inventing one ("Plugin 3") is
            // worse than leaving it out: nobody can tell which entry it was.
            // 没有名字的行画不成卡片，而替它编一个（"插件 3"）比不显示更糟：没人分得清那是哪一条。
            continue;
        };
        let id = id_of(entry, name);
        let identity = entry_of(entry);
        // Uniqueness is the entry class. Two rows that load the same class are one plugin whichever
        // way their names are spelled, and the first one wins — a catalogue that lists a plugin twice
        // by accident should show one card, not two that install over each other.
        // 唯一性是入口类。两行加载同一个类的，不管名字怎么写都是同一个插件，取第一条——一份不小心把
        // 同一个插件写了两遍的目录，应该显示一张卡片，而不是两张互相覆盖的。
        let duplicate = if identity.is_empty() {
            items.iter().any(|item| item["id"] == json!(id))
        } else {
            items.iter().any(|item| item["entry"] == json!(identity))
        };
        if duplicate {
            continue;
        }
        let link = link_of(entry);
        items.push(json!({
            "id": id,
            "entry": identity,
            "name": name,
            "description": description_of(entry),
            "version": pick(entry, &["version", "ver", "latest"]).unwrap_or(""),
            // The launcher a plugin needs, if it needs one. Passed through as written — the card
            // compares it against its own version and decides; parsing it here would mean two
            // opinions about what a version string is, and they would drift.
            // 插件要求的启动器版本（如果它要求）。原样传下去——卡片拿它和自己的版本比，然后决定；
            // 在这里解析等于对"版本串是什么"有两个意见，而两者会长歪。
            "minLauncher": pick_version(
                entry,
                &["minLauncher", "launcher", "minLauncherVersion", "launcherVersion", "requiresLauncher"]
            )
            .unwrap_or_default(),
            "author": pick(entry, &["author", "by", "owner", "publisher"]).unwrap_or(""),
            "clients": clients_of(entry),
            // `url` is only ever a link the installer can act on. The declared one is kept beside it
            // so a card whose link was refused can still say what was written — the difference
            // between "the author forgot the link" and "the author wrote a link to the repository"
            // is the whole message on that card.
            // `url` 只会是安装器能动手的链接。声明的那一条另存一份，这样被拒的卡片仍然能说出人家写了
            // 什么——"作者忘了写链接"和"作者写了个仓库主页的链接"是两条完全不同的信息。
            "url": link.url,
            "declared": link.declared,
            "linkProblem": link.problem
        }));
    }
    items
}

/// A GitHub link, taken apart.
///
/// <p>Only three shapes mean anything to the store: a release page (`/releases`, `/releases/latest`,
/// `/releases/tag/<tag>`), an asset inside one (`/releases/download/<tag>/<file>.jar`), and everything
/// else — a repository root, a blob, a wiki. The third kind is kept rather than dropped so the card
/// can explain itself; `kind` is `None` for it.
///
/// 一个 GitHub 链接，拆开来。
///
/// <p>对商店只有三种形状有意义：发行版页面（`/releases`、`/releases/latest`、`/releases/tag/<tag>`）、
/// 其中的一个资源（`/releases/download/<tag>/<file>.jar`），以及其余一切——仓库主页、blob、wiki。
/// 第三种不丢掉而是留着，好让卡片自己说明；它的 `kind` 是 `None`。
struct Link {
    /// The part that can be resolved: `release` or `asset`.
    /// 可以被解析的那部分：`release` 或 `asset`。
    kind: Option<&'static str>,
    owner: String,
    repo: String,
    /// The tag when the URL already names one, so `releases/tag/v1.2` costs no request at all.
    /// URL 里已经写着 tag 时就是它，于是 `releases/tag/v1.2` 一次请求都不用发。
    tag: Option<String>,
}

fn split_github(url: &str) -> Option<(String, Vec<String>)> {
    let rest = url.trim();
    let rest = rest
        .strip_prefix("https://github.com/")
        .or_else(|| rest.strip_prefix("http://github.com/"))
        .or_else(|| rest.strip_prefix("https://www.github.com/"))?;
    let rest = rest.split(['?', '#']).next().unwrap_or("");
    let segments: Vec<String> = rest
        .split('/')
        .filter(|part| !part.is_empty())
        .map(|part| part.to_string())
        .collect();
    if segments.len() < 2 {
        return None;
    }
    let owner = segments[0].clone();
    Some((owner, segments))
}

fn classify(url: &str) -> Option<Link> {
    let (owner, segments) = split_github(url)?;
    let repo = segments[1].clone();
    if segments.len() < 3 || segments[2] != "releases" {
        return Some(Link { kind: None, owner, repo, tag: None });
    }
    // `/releases/download/<tag>/<file>` is an asset, and only a jar is one the store can install.
    // `/releases/download/<tag>/<file>` 是资源，而商店能装的只有 jar 那一种。
    if segments.len() >= 5 && segments[3] == "download" {
        let jar = segments
            .last()
            .map(|name| name.to_ascii_lowercase().ends_with(".jar"))
            .unwrap_or(false);
        return Some(Link {
            kind: if jar { Some("asset") } else { None },
            owner,
            repo,
            tag: Some(segments[4].clone()),
        });
    }
    let tag = if segments.len() >= 5 && segments[3] == "tag" {
        Some(segments[4].clone())
    } else {
        None
    };
    Some(Link { kind: Some("release"), owner, repo, tag })
}

/// What the catalogue declared, and whether the installer can use it.
struct DeclaredLink {
    /// The URL the card will install from — empty when the declared one was refused.
    /// 卡片会用来安装的地址——声明的那条被拒时为空。
    url: String,
    declared: String,
    problem: String,
}

fn link_of(entry: &Value) -> DeclaredLink {
    let declared = pick(
        entry,
        &["release", "url", "download", "downloadUrl", "download_url", "href", "link", "file", "jar"],
    )
    .unwrap_or("")
    .to_string();
    if declared.is_empty() {
        return DeclaredLink { url: String::new(), declared, problem: "missing".into() };
    }
    match classify(&declared) {
        Some(link) if link.kind == Some("release") || link.kind == Some("asset") => DeclaredLink {
            url: declared.clone(),
            declared,
            problem: String::new(),
        },
        // A GitHub link that is not a release: the repository root, a branch, an issue. Refused here
        // rather than at download time, because "this entry points at a page, not a build" is worth
        // saying on the card, and downloading a page would only prove it again more slowly.
        // 一个不是发行版的 GitHub 链接：仓库主页、分支、issue。在这里拒掉而不是等下载时，因为
        // "这条指向的是一张网页，不是一个构建"值得写在卡片上，而下载一张网页只会更慢地再证明一次。
        Some(_) => DeclaredLink { url: String::new(), declared, problem: "notRelease".into() },
        None => DeclaredLink { url: String::new(), declared, problem: "notGithub".into() },
    }
}

/// The description as a locale map, so the page can pick by the language it is in.
///
/// <p>Three shapes arrive from hand-written catalogues: a plain string, a `{en, zh-CN}` object, and
/// a pair of flat keys (`description_en` / `description_zh`). All three become one object; the page's
/// `localised()` then falls back to the first language present, which is why an entry that only has
/// English still renders under a Chinese UI.
///
/// 简介归一成语言映射，好让页面按自己当前的语言挑。
///
/// <p>手工目录会送来三种形状：纯字符串、`{en, zh-CN}` 对象、以及一对平铺的键（`description_en` /
/// `description_zh`）。三种都归一成同一个对象；页面的 `localised()` 再退回"有的第一种语言"，所以
/// 只有英文的条目在中文界面下也照样能显示。
fn description_of(entry: &Value) -> Value {
    let mut out = serde_json::Map::new();
    let mut put = |tag: &str, text: &str| {
        let text = text.trim();
        if !text.is_empty() {
            out.insert(canonical_tag(tag), json!(text));
        }
    };

    match entry
        .get("description")
        .or_else(|| entry.get("desc"))
        .or_else(|| entry.get("intro"))
        .or_else(|| entry.get("summary"))
        .or_else(|| entry.get("about"))
        .or_else(|| entry.get("detail"))
    {
        Some(Value::String(text)) => put("en", text),
        Some(Value::Object(map)) => {
            for (tag, value) in map {
                if let Some(text) = value.as_str() {
                    put(tag, text);
                }
            }
        }
        _ => {}
    }
    // The flat form, and the one a store file written by a Chinese author tends to use: `intro_zh`.
    // 平铺形式，也是中文作者写的商店文件常用的那一种：`intro_zh`。
    for (key, tag) in [
        ("description_en", "en"),
        ("description_zh", "zh-CN"),
        ("description_zh-cn", "zh-CN"),
        ("description_zh_cn", "zh-CN"),
        ("intro_en", "en"),
        ("intro_zh", "zh-CN"),
        ("summary_en", "en"),
        ("summary_zh", "zh-CN"),
    ] {
        if let Some(text) = entry.get(key).and_then(|value| value.as_str()) {
            put(tag, text);
        }
    }
    Value::Object(out)
}

/// `zh`, `zh_CN`, `zh-cn`, `cn`, `chinese` all mean the same thing to `localised()`.
/// `zh`、`zh_CN`、`zh-cn`、`cn`、`chinese` 对 `localised()` 来说是一回事。
fn canonical_tag(tag: &str) -> String {
    let lowered = tag.trim().to_ascii_lowercase().replace('_', "-");
    match lowered.as_str() {
        "zh" | "zh-cn" | "zh-hans" | "cn" | "chinese" | "chs" => "zh-CN".to_string(),
        "en" | "en-us" | "en-gb" | "english" => "en".to_string(),
        other => other.to_string(),
    }
}

/// Where a store download is parked before the importer sees it.
/// 商店下载在导入器看到它之前停放的位置。
fn download_dir() -> PathBuf {
    std::env::temp_dir().join(format!("xelun-store-{}", std::process::id()))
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

/// The jar behind a catalogue link: the link itself when it already names one, otherwise the first
/// `.jar` asset of its latest release.
///
/// <p>A catalogue entry points at a release, because that is what a maintainer can keep current —
/// a link to a file inside a release is frozen at whatever version was current when the file was
/// written. That means the installer has to look inside, and GitHub offers two ways to: the HTML
/// fragment `releases/expanded_assets/<tag>` (no rate limit, needs a regex) and `api.github.com`
/// (clean JSON, sixty requests an hour per address). The fragment is the primary for exactly that
/// reason, and the API is the fallback for the day the fragment changes shape.
///
/// 目录链接背后的那个 jar：链接自己就指向 jar 时用它本身，否则用它最新发行版里的第一个 `.jar` 资源。
///
/// <p>目录条目指向一个发行版，因为那是维护者能一直保持最新的东西——指向发行版里某个文件的链接，会冻结在
/// 写下它的那一刻的版本上。于是安装器得往里看一眼，而 GitHub 给了两条路：HTML 片段
/// `releases/expanded_assets/<tag>`（没有频率限制，需要一条正则）和 `api.github.com`（干净的 JSON，
/// 每小时每地址六十次）。片段之所以是主路，正是因为这个；API 是留给片段改版那一天的后备。
fn resolved_jar(url: &str) -> Result<String, String> {
    let Some(link) = classify(url) else {
        return Err("that link is not on github.com".into());
    };
    match link.kind {
        Some("asset") => return Ok(url.to_string()),
        Some("release") => {}
        _ => return Err("that link is not a GitHub release".into()),
    }
    // Always fresh: pressing install is someone committing to "the current build", and a tag cached
    // ten minutes ago is exactly the case where a release landed in between.
    // 总是取最新的：按下安装意味着认定了"当前这个构建"，而十分钟前缓存的 tag 正好就是"中间又发了一版"
    // 的那一种情况。
    let tag = latest_tag(&link, true)?;
    let fragment = format!(
        "https://github.com/{}/{}/releases/expanded_assets/{}",
        link.owner, link.repo, tag
    );
    if let Ok((_via, html)) = race(candidates(&fragment), fetch_text) {
        if let Some(href) = jar_href(&html) {
            return Ok(format!("https://github.com{href}"));
        }
    }
    api_jar(&link, &tag)
}

/// The first `.jar` href in the assets fragment.
///
/// <p>The fragment lists the release's assets as bare relative hrefs, jar first in practice but not
/// by contract, so the scan takes the first one that is a jar and is not a checksum list. A release
/// with several jars yields the first; picking "the right one" is not something the URL can decide,
/// and installing the wrong jar fails loudly at the descriptor.
///
/// 资源片段里的第一个 `.jar` href。
///
/// <p>片段把发行版的资源列成裸的相对 href，实际上 jar 排在最前、但这不是约定，所以扫描取第一个既是 jar
/// 又不是校验和清单的。一个发行版里放了几个 jar 就取第一个；"挑对那个"不是 URL 能决定的事，而装错 jar
/// 会在描述符那里响亮地失败。
fn jar_href(html: &str) -> Option<String> {
    let mut rest = html;
    while let Some(start) = rest.find("href=\"") {
        rest = &rest[start + 6..];
        let end = rest.find('"')?;
        let href = &rest[..end];
        let lowered = href.to_ascii_lowercase();
        if lowered.ends_with(".jar") && href.starts_with('/') {
            return Some(href.to_string());
        }
        rest = &rest[end..];
    }
    None
}

/// The fallback: the release as JSON, and the first jar among its assets.
/// 后备：把发行版当 JSON 读，从它的资源里取第一个 jar。
fn api_jar(link: &Link, tag: &str) -> Result<String, String> {
    let url = format!(
        "https://api.github.com/repos/{}/{}/releases/tags/{tag}",
        link.owner, link.repo
    );
    let agent = crate::net::agent(
        "api.github.com",
        VERSION_CONNECT,
        VERSION_READ,
        "Xelun-Launcher-Store",
    );
    let body = agent
        .get(&url)
        .call()
        .map_err(|error| error.to_string())?
        .into_string()
        .map_err(|error| error.to_string())?;
    let release: Value = serde_json::from_str(&body).map_err(|error| error.to_string())?;
    for asset in release["assets"].as_array().into_iter().flatten() {
        if let Some(url) = asset["browser_download_url"].as_str() {
            if url.to_ascii_lowercase().ends_with(".jar") {
                return Ok(url.to_string());
            }
        }
    }
    Err("that release has no .jar attached".into())
}

/// One GET, streamed, reporting progress as it goes.
///
/// <p>The total comes from `Content-Length`, and it is not trusted when missing: a mirror may omit it,
/// and then the caller is told `0` until the last chunk — the page shows a bar without a percentage
/// rather than a percentage of a number somebody guessed. The final call always reports a real total,
/// so the bar can finish legitimately.
///
/// <p>Progress is throttled to ten a second. A 4 MiB jar is sixty-four chunks; forwarding every one of
/// them over IPC would put sixty-four paints on the page's queue to move a bar a few pixels, and the
/// queue would still be draining after the install finished.
///
/// 一次 GET，流式读，边走边报进度。
///
/// <p>总数来自 `Content-Length`，缺了就**不**猜：镜像可能不发这个头，那时给调用方的总数是 0，直到最后
/// 一块——页面于是显示一根没有百分比的进度条，而不是一个按猜出来的数算的百分比。最后一次调用一定会报
/// 真实总数，于是进度条能正常收尾。
///
/// <p>进度限流到每秒十次。4 MiB 的 jar 是六十四个分块；把它们全都转发过 IPC，等于为了挪几个像素往页面
/// 队列里塞六十四次重绘，而那次安装结束之后队列还在慢慢排。
fn download_stream(url: &str, limit: u64, on_progress: &dyn Fn(u64, u64)) -> Result<Vec<u8>, String> {
    const TICK: Duration = Duration::from_millis(100);
    let response = agent().get(url).call().map_err(|error| error.to_string())?;
    let total = response
        .header("content-length")
        .and_then(|value| value.trim().parse::<u64>().ok())
        .unwrap_or(0);
    let mut stream = response.into_reader();
    let mut buffer = [0u8; 64 * 1024];
    let mut out: Vec<u8> = Vec::new();
    let mut last = Instant::now();
    on_progress(0, total);
    loop {
        let read = stream.read(&mut buffer).map_err(|error| error.to_string())?;
        if read == 0 {
            break;
        }
        out.extend_from_slice(&buffer[..read]);
        if out.len() as u64 > limit {
            return Err("that file is too large for a plugin".into());
        }
        if last.elapsed() >= TICK {
            last = Instant::now();
            on_progress(out.len() as u64, total);
        }
    }
    let done = out.len() as u64;
    on_progress(done, if total == 0 { done } else { total });
    Ok(out)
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
pub fn install(url: &str, on_progress: &dyn Fn(u64, u64)) -> Value {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return json!({ "ok": false, "error": "the download link is not an http address" });
    }
    let loopback = url.starts_with("http://127.0.0.1")
        || url.starts_with("http://localhost")
        || url.starts_with("http://[::1]");
    if !url.starts_with("https://") && !loopback {
        return json!({ "ok": false, "error": "the download link is not https" });
    }
    // A catalogue entry names a release; the jar inside it is resolved first. This is the only step
    // that needs the network twice, and it is why a release link is worth accepting at all.
    // 目录条目写的是一个发行版；里面的 jar 要先解析出来。这是唯一需要两次联网的一步，也是接受发行版
    // 链接的意义所在。
    let url = match resolved_jar(url) {
        Ok(jar) => jar,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let Some(name) = file_name_for(&url) else {
        return json!({ "ok": false, "error": "the download link does not point at a .jar" });
    };

    let dir = download_dir();
    let _ = fs::remove_dir_all(&dir);
    if fs::create_dir_all(&dir).is_err() {
        return json!({ "ok": false, "error": "cannot create the download folder" });
    }
    let path = dir.join(&name);

    const LIMIT: u64 = 64 * 1024 * 1024;
    // Routes are tried one at a time, not raced. A race is right for a 60 KB catalogue (whichever
    // answers, the page is the same); for one file it would mean two bars reporting two different
    // byte counts for the same install, and the one on screen jumping backwards when the slower
    // route caught up. A retry restarts the bar from zero on purpose — that is what happened.
    // 线路一条一条试，而不是同时发。并发对 60 KB 的目录是对的（谁先应答页面都一样）；对同一个文件则
    // 意味着两条进度在报同一场安装的两个字节数，屏幕上那个会在慢的那条追上来时往回跳。重试会从零开始，
    // 那是故意的——确实是从零重来。
    let mut bytes: Option<Vec<u8>> = None;
    let mut last_error = String::new();
    for (route, candidate) in candidates(&url) {
        match download_stream(&candidate, LIMIT, on_progress) {
            Ok(buffer) => {
                bytes = Some(buffer);
                break;
            }
            Err(error) => {
                last_error = format!("{route}: {error}");
                on_progress(0, 0);
            }
        }
    }
    let bytes = match bytes {
        Some(buffer) => buffer,
        None => {
            let _ = fs::remove_dir_all(&dir);
            return json!({ "ok": false, "error": last_error });
        }
    };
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
        .map(|name| name.starts_with("xelun-store-"))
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

    /// The three shapes the catalogue accepts, and the one it refuses.
    /// 目录接受的三种形状，以及它拒绝的那一种。
    #[test]
    fn only_release_links_are_installable() {
        let latest = classify("https://github.com/o/r/releases/latest").unwrap();
        assert_eq!(latest.kind, Some("release"));
        assert_eq!(latest.tag, None, "latest has no tag until GitHub answers");

        let tagged = classify("https://github.com/o/r/releases/tag/v1.2.3").unwrap();
        assert_eq!(tagged.kind, Some("release"));
        assert_eq!(tagged.tag.as_deref(), Some("v1.2.3"), "a named tag costs no request");

        let asset = classify("https://github.com/o/r/releases/download/v1/x.jar").unwrap();
        assert_eq!(asset.kind, Some("asset"));
        assert_eq!(asset.tag.as_deref(), Some("v1"));

        // A repository root, a branch, a blob, and a non-jar asset are all "a page", not "a build".
        // 仓库主页、分支、blob，以及一个不是 jar 的资源，都是"一张网页"，不是"一个构建"。
        for page in [
            "https://github.com/o/r",
            "https://github.com/o/r/tree/main",
            "https://github.com/o/r/releases/download/v1/x.zip",
        ] {
            assert_eq!(classify(page).unwrap().kind, None, "{page}");
        }
        assert!(classify("https://example.com/o/r/releases").is_none());
    }

    #[test]
    fn a_catalogue_entry_carries_its_link_problem() {
        let good = link_of(&json!({ "release": "https://github.com/o/r/releases/latest" }));
        assert!(good.problem.is_empty());
        assert_eq!(good.url, "https://github.com/o/r/releases/latest");

        let wrong_page = link_of(&json!({ "url": "https://github.com/o/r" }));
        assert_eq!(wrong_page.problem, "notRelease");
        assert_eq!(wrong_page.url, "", "a refused link must not reach the installer");
        assert_eq!(wrong_page.declared, "https://github.com/o/r", "but the card can still say it");

        assert_eq!(link_of(&json!({ "url": "https://gitlab.com/o/r" })).problem, "notGithub");
        assert_eq!(link_of(&json!({ "name": "x" })).problem, "missing");
    }

    #[test]
    fn the_header_carries_the_tag() {
        assert_eq!(
            tag_in("https://github.com/o/r/releases/tag/v1.1.2").as_deref(),
            Some("v1.1.2")
        );
        assert_eq!(tag_in("/o/r/releases/tag/1.0?x=1").as_deref(), Some("1.0"));
        assert_eq!(tag_in("https://github.com/o/r/releases"), None);
        assert_eq!(tag_in(""), None);
    }

    /// The fragment lists assets as bare relative hrefs, and not everything in it is a jar.
    /// 片段把资源列成裸的相对 href，而且里面不是每样东西都是 jar。
    #[test]
    fn the_jar_is_picked_out_of_the_asset_list() {
        let html = r#"<div><a href="/o/r/releases/download/v1/Plugin-1.0.jar">Plugin</a>
            <a href="/o/r/releases/download/v1/Plugin-1.0.sha256">sha</a>
            <a href="/o/r/archive/refs/tags/v1.zip">zip</a></div>"#;
        assert_eq!(
            jar_href(html).as_deref(),
            Some("/o/r/releases/download/v1/Plugin-1.0.jar")
        );
        assert_eq!(jar_href("<a href=\"/o/r/archive/v1.zip\">z</a>"), None);
    }

    /// Three shapes of a hand-written description, one output.
    /// 手写简介的三种形状，一种输出。
    #[test]
    fn descriptions_become_a_locale_map() {
        let both = description_of(&json!({ "description": { "en": "Sound", "zh": "声音" } }));
        assert_eq!(both["en"], json!("Sound"));
        assert_eq!(both["zh-CN"], json!("声音"));

        let flat = description_of(&json!({ "name": "x", "description_zh": "中文", "intro_en": "English" }));
        assert_eq!(flat["en"], json!("English"));
        assert_eq!(flat["zh-CN"], json!("中文"));

        // A single string is English by default: that is the language every catalogue so far used.
        // 单个字符串默认按英文处理：到目前为止的每份目录都是这么写的。
        let plain = description_of(&json!({ "description": "One line" }));
        assert_eq!(plain["en"], json!("One line"));
        assert_eq!(description_of(&json!({ "name": "x" })), json!({}));
    }

    /// The version pass must answer per link, including for links it cannot use, and must not need
    /// the network when the URL already names a tag.
    ///
    /// 版本那一轮必须按链接逐条作答（包括它用不了的链接），而且 URL 里已经写着 tag 时不许联网。
    #[test]
    fn versions_answer_every_link_separately() {
        let answer = versions(
            &[
                "https://github.com/o/r/releases/tag/v9.9".to_string(),
                "https://example.com/o/r".to_string(),
                "https://github.com/o/r".to_string(),
                "https://github.com/o/r/releases/tag/v9.9".to_string(),
            ],
            false,
        );
        let map = answer["versions"].as_object().unwrap();
        assert_eq!(map.len(), 3, "the duplicate link is asked once");
        assert_eq!(map["https://github.com/o/r/releases/tag/v9.9"]["version"], json!("v9.9"));
        assert!(map["https://example.com/o/r"]["error"].as_str().unwrap().contains("github.com"));
        assert!(map["https://github.com/o/r"]["error"].as_str().unwrap().contains("release"));
    }

    /// Identity is the entry class, not the name: two rows that load the same class are one plugin,
    /// and two rows with the same name but different classes are two.
    ///
    /// 身份是入口类而不是名字：加载同一个类的两行是一个插件，名字相同而类不同的两行是两个。
    #[test]
    fn the_entry_class_decides_what_is_a_duplicate() {
        let catalogue = json!({ "plugins": [
            { "name": "Sound Device Selector", "entry": "com.acme.Snd", "release": "https://github.com/o/r/releases/latest",
              "description": { "zh": "一" } },
            { "name": "Sound Device Selector 中文版", "entry": "com.acme.Snd", "release": "https://github.com/o/r2/releases/latest" },
            { "name": "Sound Device Selector", "entry": "com.other.Snd", "release": "https://github.com/o/r3/releases/latest" },
            { "name": "No Entry At All", "release": "https://github.com/o/r4/releases/latest" }
        ] });
        let items = items_from(&catalogue);
        assert_eq!(items.len(), 3, "the same entry twice is one plugin");
        assert_eq!(items[0]["entry"], json!("com.acme.Snd"));
        assert_eq!(items[1]["entry"], json!("com.other.Snd"), "same name, different class, kept");
        assert_eq!(items[2]["entry"], json!(""), "a row without an entry is kept, with nothing to match on");

        // With no declared id, the id follows the entry — two plugins may share a class *name* in
        // different packages and must not collide.
        assert_eq!(items[0]["id"], json!("com-acme-snd"));
        assert_eq!(items[1]["id"], json!("com-other-snd"));
    }

    /// A declared id still wins, so catalogues that already have one keep their stable keys.
    /// 声明了 id 的仍然用声明的，于是已经有 id 的目录保持原有稳定键。
    #[test]
    fn a_declared_id_still_names_the_row() {
        let items = items_from(&json!({ "plugins": [
            { "id": "snd", "name": "Whatever", "entry": "com.acme.Snd", "release": "https://github.com/o/r/releases/latest" }
        ] }));
        assert_eq!(items[0]["id"], json!("snd"));
        assert_eq!(items[0]["entry"], json!("com.acme.Snd"));
    }

    /// The launcher requirement travels as written, under any of the names a hand-written catalogue
    /// might use, and a number is a version too.
    ///
    /// <p>Compared on the page, not here: parsing it in Rust would give two opinions about what a
    /// version string is. The one thing this side must not do is drop the field, in which case a
    /// plugin that needs a newer launcher would look installable on every build.
    ///
    /// 启动器版本要求原样带下去，手写目录可能用的任何一个名字都认，数字也算版本。
    ///
    /// <p>比较发生在页面里，不在这里：在 Rust 里解析等于对"版本串是什么"有两个意见。这一侧唯一不能做的
    /// 事就是把字段弄丢——那样一个要求新版启动器的插件，在每个构建上看起来都能装。
    #[test]
    fn the_launcher_requirement_is_carried_through() {
        let items = items_from(&json!({ "plugins": [
            { "name": "A", "entry": "a.A", "release": "https://github.com/o/r/releases/latest", "minLauncher": "2.4.0" },
            { "name": "B", "entry": "b.B", "release": "https://github.com/o/r/releases/latest", "launcher": "2.5" },
            { "name": "C", "entry": "c.C", "release": "https://github.com/o/r/releases/latest", "minLauncherVersion": " 3.0.0 " },
            { "name": "D", "entry": "d.D", "release": "https://github.com/o/r/releases/latest", "requiresLauncher": 2.6 },
            { "name": "E", "entry": "e.E", "release": "https://github.com/o/r/releases/latest" },
            { "name": "F", "entry": "f.F", "release": "https://github.com/o/r/releases/latest", "minLauncher": "   " }
        ] }));
        assert_eq!(items[0]["minLauncher"], json!("2.4.0"));
        assert_eq!(items[1]["minLauncher"], json!("2.5"), "the `launcher` alias is the same field");
        assert_eq!(items[2]["minLauncher"], json!("3.0.0"), "surrounding space is not part of a version");
        assert_eq!(items[3]["minLauncher"], json!("2.6"), "a JSON number is a version, not a mistake");
        assert_eq!(items[4]["minLauncher"], json!(""), "no requirement reads as no requirement");
        assert_eq!(items[5]["minLauncher"], json!(""), "a blank string is not a requirement either");
    }
}

