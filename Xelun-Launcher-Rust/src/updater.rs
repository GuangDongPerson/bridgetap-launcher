//! Update check, mirror probing, download and apply.
//!
//! Ported from `updater.js` with the same endpoints, the same three mirror prefixes, the same
//! `{version, tag, notes, asset:{name,url,size}, sha}` update object, and the same event names
//! (`update:available` / `update:progress` / `update:mirror`) — the renderer's update card is
//! untouched.
//!
//! What is simpler: the JS version hand-rolls route ranking and a streaming downloader over Electron's
//! `net` module. Here one HTTP client (`ureq`) does both, and the ranking rule is the same triple
//! (unusable sinks, then speed desc, then latency asc).
//!
//! 更新检查、镜像测速、下载、替换。
//!
//! 自 `updater.js` 移植，端点、三条镜像前缀、`{version, tag, notes, asset:{name,url,size}, sha}`
//! 更新对象、事件名（`update:available` / `update:progress` / `update:mirror`）全部一致——渲染层的
//! 更新卡片一行没动。
//!
//! 简化的部分：JS 版本自己实现线路排序和基于 Electron `net` 的流式下载；这里一个 HTTP 客户端
//! （`ureq`）把两件事都做了，排序规则仍是同一个三元组（不可用垫底，然后速度降序、延迟升序）。

use std::io::{Read, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

pub const REPO: &str = "GuangDongPerson/bridgetap-launcher";
const API_LATEST: &str = "https://api.github.com/repos/GuangDongPerson/bridgetap-launcher/releases/latest";
const UA: &str = "Xelun-Launcher-Updater";

/// The three routes the Electron build shipped. Order matters for `check(via: mirror)`: the first one
/// that answers is adopted.
/// Electron 版的三条线路，顺序对 `check(via: mirror)` 有意义：第一条给出结果的即采用。
const MIRRORS: &[(&str, &str, &str)] = &[
    ("gh-proxy-org", "GH-Proxy.org", "https://gh-proxy.org/"),
    ("chenc", "chenc.dev", "https://github.chenc.dev/"),
    ("keleyaa", "keleyaa", "https://ghp.keleyaa.com/"),
];

fn agent(host: &str) -> ureq::Agent {
    // Same stack as the store, and for the same reason: see `net.rs`.
    // 与商店同一套栈，理由相同：见 `net.rs`。
    crate::net::agent(host, Duration::from_secs(15), Duration::from_secs(30), UA)
}

pub fn routes() -> Value {
    Value::Array(
        MIRRORS
            .iter()
            .map(|(id, name, prefix)| {
                json!({
                    "id": id,
                    "name": name,
                    "host": prefix.trim_start_matches("https://").trim_end_matches('/')
                })
            })
            .collect(),
    )
}

fn parse_version(text: &str) -> (Vec<i64>, String) {
    let core = text.trim_start_matches('v');
    let (numbers, pre) = match core.split_once('-') {
        Some((numbers, pre)) => (numbers, pre.to_string()),
        None => (core, String::new()),
    };
    let nums = numbers
        .split('.')
        .map(|part| part.parse::<i64>().unwrap_or(0))
        .collect();
    (nums, pre)
}

/// Semver-ish: compare the three numbers, then a pre-release ranks below the release.
/// 语义化近似比较：先比三个数字，预发布低于正式版。
fn newer(candidate: &str, current: &str) -> bool {
    let (left, left_pre) = parse_version(candidate);
    let (right, right_pre) = parse_version(current);
    for index in 0..3 {
        let a = left.get(index).copied().unwrap_or(0);
        let b = right.get(index).copied().unwrap_or(0);
        if a != b {
            return a > b;
        }
    }
    left_pre.is_empty() && !right_pre.is_empty()
}

fn fetch_json(url: &str) -> Result<Value, String> {
    let response = agent(&crate::net::host_of(url))
        .get(url)
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|error| error.to_string())?;
    response.into_json::<Value>().map_err(|error| error.to_string())
}

/// Build the update object out of a release payload, or `None` when this build is already current.
/// The build an update should download.
///
/// <p>Portable first, bare launcher second. A portable exe carries its own payload — the app, the
/// loader DLL, the bundled plugins — so it runs from any folder, including the update folder where
/// it lands. A bare launcher does not: it needs `WebView2Loader.dll` beside it, and a release that
/// ships only that file used to be the only thing this function would accept. Since the project
/// publishes portable packages, that is now the preferred shape, and the bare form stays supported
/// for older tags.
///
/// 一次更新该下载哪个构建。
///
/// <p>便携版优先，裸启动器其次。便携版自带载荷——应用、loader DLL、随包插件——放在任何目录都能跑，
/// 包括它落地的那个更新目录。裸启动器不行：它需要旁边有 `WebView2Loader.dll`，而过去的发布里只要有
/// 这一个文件，这个函数就只认它。项目现在发的是便携包，所以那成了首选形态，裸启动器留给旧 tag。
fn pick_asset(assets: &[Value]) -> Option<Value> {
    let named = |test: fn(&str) -> bool| {
        assets
            .iter()
            .find(|asset| {
                asset["name"]
                    .as_str()
                    .map(test)
                    .unwrap_or(false)
            })
            .cloned()
    };
    named(is_portable_name).or_else(|| named(is_launcher_name))
}

/// Whether an asset *name* says "portable".
///
/// <p>Only a preference when picking between several assets. Since portable packages now ship under
/// the `Xelun-Launcher-x.y.z.exe` name, this is mostly inert — but it keeps a release that does
/// spell it out (`Xelun_1.5.19_portable.exe`) from being ignored, and the `.exe.sha256` beside
/// either shape still fails the suffix test so the checksum is never downloaded as the build.
///
/// 资产**名字**是不是在说"便携包"。
///
/// <p>只在多个资产之间挑选时作为一个偏好。便携包现在沿用 `Xelun-Launcher-x.y.z.exe` 这个名字，
/// 所以这条基本用不上——但它能让一个真的写了 `Xelun_1.5.19_portable.exe` 的发布不被忽略，而两种
/// 形状旁边的 `.exe.sha256` 都过不了结尾判定，校验和不会被当成构建下载。
fn is_portable_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("portable") && lower.ends_with(".exe")
}

/// The bare launcher, for tags published before portable packages became the norm.
/// 裸启动器，给便携包成为惯例之前发布的那些 tag。
fn is_launcher_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("launcher") && lower.ends_with(".exe")
}

/// 从一个 release 载荷里构造更新对象；已经是最新时返回 `None`。
fn update_from_release(release: &Value, current: &str) -> Result<Option<Value>, String> {
    let tag = release["tag_name"].as_str().unwrap_or("");
    if tag.is_empty() {
        return Err("release has no tag".into());
    }
    let version = tag.trim_start_matches('v').to_string();
    if !newer(&version, current) {
        return Ok(None);
    }
    let assets = release["assets"].as_array().cloned().unwrap_or_default();
    let exe = pick_asset(&assets).ok_or_else(|| "release has no launcher exe".to_string())?;
    let sha_asset = assets.iter().find(|asset| {
        asset["name"]
            .as_str()
            .map(|name| name.ends_with(".sha256"))
            .unwrap_or(false)
    });
    Ok(Some(json!({
        "version": version,
        "tag": tag,
        "notes": release["body"].as_str().unwrap_or(""),
        "asset": {
            "name": exe["name"],
            "url": exe["browser_download_url"],
            "size": exe["size"].as_u64().unwrap_or(0)
        },
        "shaUrl": sha_asset.map(|asset| asset["browser_download_url"].clone()).unwrap_or(Value::Null),
        "sha": Value::Null
    })))
}

/// `check({via})`. With `via: "mirror"`, routes are tried in `MIRRORS` order and the first answer wins
/// — including "this repo really has no release", which is a working route.
/// `check({via})`。`via: "mirror"` 时按 `MIRRORS` 顺序试，第一个给出结果的即采用——包括"这个仓库
/// 确实没有 Release"，那说明线路是通的。
pub fn check(via_mirror: bool, current: &str) -> Value {
    if !via_mirror {
        return match fetch_json(API_LATEST).and_then(|release| update_from_release(&release, current)) {
            Ok(update) => json!({ "ok": true, "update": update, "via": "direct" }),
            Err(error) => json!({ "ok": false, "error": error, "via": "direct" }),
        };
    }
    let mut last = String::new();
    for (_, _, prefix) in MIRRORS {
        let url = format!("{}{}", prefix, API_LATEST);
        match fetch_json(&url).and_then(|release| update_from_release(&release, current)) {
            Ok(update) => return json!({ "ok": true, "update": update, "via": "mirror" }),
            Err(error) => last = error,
        }
    }
    json!({ "ok": false, "error": last, "via": "mirror" })
}

/// Probe every route against the real asset and report one result per route.
/// 对真实资产逐条测速，每条约一份结果。
pub fn probe(asset_url: &str, current: &str, on_result: &dyn Fn(Value)) -> Value {
    let mut results = Vec::new();
    for (id, name, prefix) in MIRRORS {
        let url = format!("{}{}", prefix, asset_url);
        let started = Instant::now();
        let mut received: u64 = 0;
        let ok = match agent(&crate::net::host_of(&url)).get(&url).set("Range", "bytes=0-262143").call() {
            Ok(response) => {
                let mut buffer = [0u8; 16 * 1024];
                let mut stream = response.into_reader();
                while let Ok(read) = stream.read(&mut buffer) {
                    if read == 0 {
                        break;
                    }
                    received += read as u64;
                    if received >= 256 * 1024 {
                        break;
                    }
                }
                true
            }
            Err(_) => false,
        };
        let elapsed = started.elapsed().as_secs_f64().max(0.001);
        let result = json!({
            "id": id,
            "name": name,
            "host": prefix.trim_start_matches("https://").trim_end_matches('/'),
            "ok": ok,
            "code": if ok { 200 } else { 0 },
            "latency": (elapsed * 1000.0).round(),
            "speed": (received as f64 / elapsed).round(),
            "received": received
        });
        on_result(result.clone());
        results.push(result);
    }
    // Same ranking as the JS: unusable last, then fastest, then lowest latency.
    // 与 JS 相同的排序：不可用垫底，然后快的在前，再按延迟升序。
    results.sort_by(|a, b| {
        let key = |item: &Value| {
            (
                if item["ok"].as_bool() == Some(true) { 0 } else { 1 },
                -(item["speed"].as_f64().unwrap_or(0.0) as i64),
                item["latency"].as_u64().unwrap_or(u64::MAX) as i64,
            )
        };
        key(a).cmp(&key(b))
    });
    let _ = current;
    json!({ "ok": true, "results": results })
}

fn update_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_default();
    base.join("Xelun").join("update")
}

/// Download the asset, streaming progress, and verify it when a checksum is available.
/// 下载资产、推送进度，并在能拿到校验和时验证。
pub fn download(update: &Value, mirror: Option<&str>, on_progress: &dyn Fn(u64, u64)) -> Value {
    let url = update["asset"]["url"].as_str().unwrap_or("");
    let name = update["asset"]["name"].as_str().unwrap_or("Xelun-Launcher.exe");
    let total = update["asset"]["size"].as_u64().unwrap_or(0);
    if url.is_empty() {
        return json!({ "ok": false, "error": "update has no asset url" });
    }
    let target = match mirror {
        Some(id) => MIRRORS
            .iter()
            .find(|(route, _, _)| *route == id)
            .map(|(_, _, prefix)| format!("{}{}", prefix, url))
            .unwrap_or_else(|| url.to_string()),
        None => url.to_string(),
    };

    let dir = update_dir();
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join(name);
    let partial = file.with_extension("part");

    let response = match agent(&crate::net::host_of(&target)).get(&target).call() {
        Ok(response) => response,
        Err(error) => return json!({ "ok": false, "error": error.to_string() }),
    };

    let mut hasher = Sha256::new();
    let mut received: u64 = 0;
    let mut stream = response.into_reader();
    let mut handle = match std::fs::File::create(&partial) {
        Ok(handle) => handle,
        Err(error) => return json!({ "ok": false, "error": error.to_string() }),
    };
    let mut buffer = [0u8; 64 * 1024];
    loop {
        match stream.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                if handle.write_all(&buffer[..read]).is_err() {
                    return json!({ "ok": false, "error": "cannot write the update file" });
                }
                hasher.update(&buffer[..read]);
                received += read as u64;
                on_progress(received, total);
            }
            Err(error) => {
                let _ = std::fs::remove_file(&partial);
                return json!({ "ok": false, "error": error.to_string() });
            }
        }
    }
    drop(handle);
    if total > 0 && received != total {
        let _ = std::fs::remove_file(&partial);
        return json!({ "ok": false, "error": "download ended early", "received": received, "total": total });
    }

    let actual = hex::encode(hasher.finalize());
    // The checksum comes either from a dedicated asset or from the release notes; when neither is
    // available the download is accepted and the hash is reported so a failure can be diagnosed.
    // 校验和要么来自单独的资产，要么写在发布说明里；两者都没有时接受这次下载并回报哈希，便于事后诊断。
    let expected = update["sha"].as_str().map(|s| s.to_string()).or_else(|| {
        update["shaUrl"].as_str().and_then(|url| {
            agent(&crate::net::host_of(url))
                .get(url)
                .call()
                .ok()
                .and_then(|response| response.into_string().ok())
                .map(|text| text.split_whitespace().next().unwrap_or("").to_lowercase())
        })
    });
    if let Some(expected) = expected {
        if !expected.is_empty() && expected != actual {
            let _ = std::fs::remove_file(&partial);
            return json!({ "ok": false, "error": "checksum mismatch", "expected": expected, "actual": actual });
        }
    }
    if let Err(error) = std::fs::rename(&partial, &file) {
        return json!({ "ok": false, "error": error.to_string() });
    }
    json!({ "ok": true, "file": file.to_string_lossy(), "sha": actual })
}

/// Whether a file is a portable shell, judged by the payload footer and **not** by its name.
///
/// <p>The name cannot answer this any more: portable packages keep the `Xelun-Launcher-x.y.z.exe`
/// shape, the same as the bare launcher they replaced, so a name test would either miss every real
/// portable or claim a bare exe is one. The footer can: a portable ends with `BTPORT\x01\x00` plus
/// the payload's offset and length. Reading 32 bytes is cheaper and truer than trusting a filename.
///
/// 这个文件是不是便携壳，看尾注而不是看名字。
///
/// <p>名字已经回答不了这个问题：便携包沿用 `Xelun-Launcher-x.y.z.exe` 的形状，和它取代的裸启动器
/// 一模一样，按名字判断要么漏掉每一个真的便携包，要么把一个裸 exe 说成便携包。尾注能回答：便携包以
/// `BTPORT\x01\x00` 加载荷偏移与长度结尾。读 32 个字节比信任文件名更省也更准。
fn is_portable_file(path: &std::path::Path) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    const FOOTER: u64 = 32;
    const MAGIC: &[u8; 8] = b"BTPORT\x01\x00";
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let Ok(size) = file.metadata().map(|meta| meta.len()) else {
        return false;
    };
    if size < FOOTER || file.seek(SeekFrom::End(-(FOOTER as i64))).is_err() {
        return false;
    }
    let mut footer = [0u8; FOOTER as usize];
    if file.read_exact(&mut footer).is_err() {
        return false;
    }
    &footer[..8] == MAGIC
}

/// Start the downloaded build in place of this one, and let the caller hand over.
///
/// <p>What "install" means here is a hand-over, not a file swap: the downloaded file *is* the new
/// launcher, so starting it is the update. The caller releases the single-instance mutex first (the
/// new build checks it within milliseconds) and exits after. `WebView2Loader.dll` is copied beside
/// the download when the running build has one, because a launcher cannot load it from a folder it
/// does not live in.
///
/// <p>Two launch paths, because the two releases this can meet want different things. A launcher
/// built as `asInvoker` (what this build is) starts with a plain spawn. One built as
/// `requireAdministrator` (the published 1.1.0) cannot: `CreateProcess` answers `ERROR_ELEVATION_REQUIRED`
/// and the update would stop with a number. That case is handed to the shell's `runas` verb, which
/// raises the consent dialog; a refusal is reported as an error, and nothing is left half-installed.
///
/// 把下载好的构建就地拉起来，交给调用方完成交接。
///
/// <p>这里的"安装"是一次交接，不是文件替换：下载下来的就是新启动器，把它启动起来就是更新。调用方先
/// 放掉单实例互斥体（新构建几毫秒内就会去查它），然后退出。当前构建带 `WebView2Loader.dll` 时，会把它
/// 复制到下载文件旁边——启动器没法从一个自己不在的目录里加载它。
///
/// <p>两条启动路径，因为可能遇到的两种发布要的东西不同。按 `asInvoker` 构建的启动器（也就是本构建）
/// 直接拉起即可；按 `requireAdministrator` 构建的（已发布的 1.1.0）不行：`CreateProcess` 会回
/// `ERROR_ELEVATION_REQUIRED`，更新就停在一个数字上。那种情况交给 shell 的 `runas` 动词，它负责弹出
/// 同意框；拒绝就会得到一个错误，而不会留下一个装了一半的东西。
///
/// <p>两条启动路径，因为可能遇到的两种发布要的东西不同。按 `asInvoker` 构建的启动器（也就是本构建）
/// 直接拉起即可；按 `requireAdministrator` 构建的（已发布的 1.1.0）不行：`CreateProcess` 会回
/// `ERROR_ELEVATION_REQUIRED`，更新就停在一个数字上。那种情况交给 shell 的 `runas` 动词，它负责弹出
/// 同意框；拒绝就会得到一个错误，而不会留下一个装了一半的东西。
pub fn apply(file: &str) -> Value {
    let path = std::path::Path::new(file);
    if !path.exists() {
        return json!({ "ok": false, "error": "the update file is gone" });
    }

    // A launcher exe cannot run outside its own folder: it loads `WebView2Loader.dll` from beside
    // itself, and the update folder has only the downloaded file. Without this the new build dies on
    // a hard-error dialog — "由于找不到 WebView2Loader.dll" — before any window exists, which is
    // exactly what the first run of this channel produced. The loader is the same file the running
    // build is using, so copying it across is the whole fix.
    // 启动器 exe 离了自己的目录跑不起来：它从自己旁边加载 `WebView2Loader.dll`，而更新目录里只有下载
    // 下来的那一个文件。少了这一步，新构建会在任何窗口出现之前死在一个硬错误弹窗上——"由于找不到
    // WebView2Loader.dll"——这正是这条通道第一次跑出来的结果。这个 loader 就是当前构建正在用的那个
    // 文件，复制过去就是全部修复。
    if let (Ok(current), Some(target_dir)) = (std::env::current_exe(), path.parent()) {
        if let Some(source_dir) = current.parent() {
            let source = source_dir.join("WebView2Loader.dll");
            let target = target_dir.join("WebView2Loader.dll");
            if source.exists() && !target.exists() {
                let _ = std::fs::copy(&source, &target);
            }
        }
    }

    // A portable update also replaces the file the user double-clicks.
    //
    // <p>That file is not the running image — the shell unpacks to `app\<version>` and exits, so the
    // portable itself is unlocked by the time an update is applied. Copying the new build over it is
    // what stops the update from being undone on the next double-click: without this, the desktop
    // exe stays at the old version and offers the same update again every launch.
    //
    // <p>Only for portable assets. The other shape a release can carry is a bare launcher, and
    // writing that over somebody's portable would replace a working package with half of one.
    //
    // 便携包的更新也会替换用户双击的那个文件。
    //
    // <p>那个文件不是正在运行的映像——外壳解包到 `app\<版本>` 之后自己就退出了，所以应用更新时便携包
    // 本身没有被锁。把新构建覆盖上去，才是"这次更新不会在下次双击时被撤销"的原因：少了这一步，桌面上
    // 那个 exe 永远停在旧版本，每次启动都再提示一次同样的更新。
    //
    // <p>只针对便携版资产。发布里可能带的另一种形态是裸启动器，把它写到别人的便携包上，等于用一个
    // 残件替换一个能用的整包。
    let portable_asset = is_portable_file(path);
    if portable_asset {
        if let Ok(origin) = std::env::var("XELUN_PORTABLE_PATH") {
            let origin = std::path::Path::new(&origin);
            if origin.exists() && origin != path {
                let _ = std::fs::copy(path, origin);
            }
        }
    }

    use std::os::windows::process::CommandExt;
    match std::process::Command::new(file).creation_flags(0x0000_0008).spawn() {
        Ok(_) => json!({ "ok": true }),
        // 740 = ERROR_ELEVATION_REQUIRED. The file's own manifest is asking for administrator.
        // 740 = ERROR_ELEVATION_REQUIRED：文件自己的清单在要管理员。
        Err(error) if requires_elevation(&error) => {
            if crate::winutil::run_elevated(path) {
                json!({ "ok": true, "elevated": true })
            } else {
                json!({ "ok": false, "error": "elevation was refused" })
            }
        }
        Err(error) => json!({ "ok": false, "error": error.to_string() }),
    }
}

/// `ERROR_ELEVATION_REQUIRED` — the one error that means "this file would start, if it were allowed
/// to". Kept as a function so the rule can be checked without an actual administrator-only binary.
/// `ERROR_ELEVATION_REQUIRED`——唯一一个意思是"这个文件本来能起来，只是没被允许"的错误。写成函数是
/// 为了不用真的准备一个只许管理员运行的程序就能验证这条规则。
fn requires_elevation(error: &std::io::Error) -> bool {
    error.raw_os_error() == Some(740)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elevation_error_is_recognised_by_its_os_code() {
        assert!(requires_elevation(&std::io::Error::from_raw_os_error(740)));
        assert!(!requires_elevation(&std::io::Error::from_raw_os_error(5)));
        assert!(!requires_elevation(&std::io::Error::from_raw_os_error(2)));
    }

    #[test]
    fn the_portable_build_wins_when_a_release_has_both() {
        let assets = vec![
            json!({ "name": "Xelun-Launcher-9.0.0.exe", "size": 1 }),
            json!({ "name": "Xelun-Portable-9.0.0.exe", "size": 2 }),
            json!({ "name": "Xelun-Launcher-9.0.0.exe.sha256", "size": 3 }),
        ];
        let picked = pick_asset(&assets).unwrap();
        assert_eq!(picked["name"], "Xelun-Portable-9.0.0.exe");
    }

    #[test]
    fn a_bare_launcher_is_still_accepted() {
        // Old tags carry only this shape; refusing it would make every older release look empty.
        // 旧的 tag 只有这一种形态；拒绝它会让所有更早的发布看起来是空的。
        let assets = vec![json!({ "name": "Xelun-Launcher-1.0.0.exe", "size": 1 })];
        assert_eq!(pick_asset(&assets).unwrap()["name"], "Xelun-Launcher-1.0.0.exe");
    }

    #[test]
    fn sha_files_and_other_assets_are_not_mistaken_for_the_build() {
        let assets = vec![
            json!({ "name": "Xelun-Portable-9.0.0.exe.sha256" }),
            json!({ "name": "notes.txt" }),
        ];
        assert!(pick_asset(&assets).is_none());
    }

    #[test]
    fn portability_is_read_from_the_footer_not_the_name() {
        let dir = std::env::temp_dir().join(format!("xelun-upd-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();

        // Same name in both cases — that is the point: the name stopped being evidence.
        // 两种情况名字一样——这正是重点：名字已经不是证据了。
        let bare = dir.join("Xelun-Launcher-9.0.0.exe");
        std::fs::write(&bare, b"MZ\x00\x00 this one has no payload").unwrap();
        assert!(!is_portable_file(&bare));

        let portable = dir.join("Xelun-Launcher-9.0.1.exe");
        let mut bytes = b"MZ\x00\x00 payload follows".to_vec();
        bytes.extend_from_slice(b"BTPORT\x01\x00");
        bytes.extend_from_slice(&[0u8; 24]);
        std::fs::write(&portable, &bytes).unwrap();
        assert!(is_portable_file(&portable));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
