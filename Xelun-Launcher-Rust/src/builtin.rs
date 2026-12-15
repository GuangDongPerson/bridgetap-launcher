//! The two plugins that ship inside the launcher, and the one-time copy that puts them where the
//! injector looks.
//!
//! <p>Why copy at all: injection is a separate process (`inject.exe`) that reads
//! `%LOCALAPPDATA%\Xelun\plugin\<id>\` and nothing else. It cannot look inside the launcher, and
//! it must not — "this plugin is disabled" is defined as *that folder's `state.json` says so*. So the
//! first launch writes the jars out of `vendor\launcher` into the plugin folder, exactly as if the
//! user had dragged them in. From then on they are ordinary plugins: they can be disabled,
//! configured, replaced or deleted.
//!
//! <p>What is recorded is `plugin\.builtin.json` — one entry per id, with the version this launcher
//! last put there. That ledger is what separates "follow the launcher" from "the user has their own
//! build":
//!
//! <p>1. **Never seeded** → copy. This is also how a machine that ran the 2.x plugin builds migrates:
//!    its folder exists, its version is older, and there is no ledger entry to contradict a copy.
//! <p>2. **Seeded, installed version still ours, built-in version differs** → replace.
//! <p>3. **Seeded, then removed** → stay removed. Recreating a folder someone deleted on purpose is
//!    not "sensible defaults", it is a haunting.
//! <p>4. **Seeded, but the installed version is not the one we wrote** → leave it alone. A user who
//!    swapped in their own build outranks the copy that came with the installer.
//!
//! 随启动器一起发的两个插件，以及把它们放到注入器会看的地方的那一次复制。
//!
//! <p>为什么要复制：注入是一个独立进程（`inject.exe`），它只读 `%LOCALAPPDATA%\Xelun\plugin\<id>\`，
//! 别的地方一概不看。它也**不该**看——"这个插件被禁用了"的定义就是*那个目录里的 `state.json` 这么说*。
//! 所以首次启动把 `vendor\launcher` 里的 jar 写进插件目录，与用户自己拖进去完全一样。之后它们就是普通
//! 插件：可以禁用、可以配置、可以换、可以删。
//!
//! <p>被记下来的是 `plugin\.builtin.json`——一个 id 一条，写着这个启动器上次放进去的版本。这本账是
//! "跟着启动器走"与"用户有自己的构建"之间的分界线：
//!
//! <p>1. **从未播种** → 复制。跑过 2.x 插件构建的机器也是这样迁移过来的：目录在、版本更旧、账本里没有
//!    与之矛盾的记录。
//! <p>2. **播种过、装着的还是我们那份、内置版本不同** → 替换。
//! <p>3. **播种过、然后被删了** → 保持删除。把别人特意删掉的目录再造出来不叫"合理默认"，叫阴魂不散。
//! <p>4. **播种过、但装着的版本不是我们写的那个** → 不碰。用户换了自己的构建，优先级高于安装包自带的那份。

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value};

use crate::plugins;

/// The ledger, beside the plugin folders. A file, not a folder: `plugins::list` walks directories and
/// `inject.exe` skips everything that is not one, so nothing mistakes it for a plugin.
/// 账本，放在各插件目录旁边。是文件不是目录：`plugins::list` 只遍历目录，`inject.exe` 跳过一切不是
/// 目录的东西，所以没有谁会把它当成插件。
const LEDGER: &str = ".builtin.json";

fn ledger_path(root: &Path) -> PathBuf {
    root.join(LEDGER)
}

fn read_ledger(root: &Path) -> Map<String, Value> {
    fs::read_to_string(ledger_path(root))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default()
}

fn write_ledger(root: &Path, ledger: &Map<String, Value>) {
    let _ = fs::create_dir_all(root);
    let path = ledger_path(root);
    // Written through a temp file for the same reason the client's properties file is: this folder is
    // polled by another process, and a half-written ledger would be read as "never seeded".
    // 与客户端 properties 文件同样的理由走临时文件：这个目录被另一个进程轮询，写了一半的账本会被读成
    // "从未播种"。
    let temp = path.with_file_name(format!("{LEDGER}.tmp"));
    let text = serde_json::to_string_pretty(&Value::Object(ledger.clone())).unwrap_or_default();
    if fs::write(&temp, text).is_ok() && fs::rename(&temp, &path).is_err() {
        let _ = fs::remove_file(&temp);
    }
}

/// The version of the jar currently in a plugin folder, read from the jar's own descriptor.
///
/// <p>Not from the cached `plugin.json` copy: that cache is only refreshed by the launcher's list
/// view, so a jar replaced from outside would still report the old number — and the whole decision
/// below is about that number.
///
/// 插件目录里现存 jar 的版本，从 jar 自己的描述符里读。
///
/// <p>不读旁边那份缓存的 `plugin.json`：那份缓存只由启动器的列表页刷新，从外部换掉的 jar 仍然会报旧
/// 版本号——而下面整套判断依据的就是这个号。
fn installed_version(dir: &Path) -> Option<String> {
    let jar = plugins::find_jar(dir)?;
    plugins::descriptor_from_jar(&jar)
        .ok()?
        .get("version")?
        .as_str()
        .map(|version| version.to_string())
}

fn now_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|age| age.as_secs())
        .unwrap_or(0)
}

/// Whether the descriptor copy beside the jar still describes that jar.
///
/// <p>The plugin list reads this copy, not the jar — opening the zip on every listing is what the
/// cache exists to avoid. So a copy left behind by an older build keeps being shown, and it keeps
/// saying the old version, while the jar next to it is perfectly correct. That is how a plugin
/// reports `v2.6.0` with `1.0.0` inside it and nothing looks wrong on disk.
///
/// <p>Both halves are checked: the version has to agree, and the fingerprint has to point at the jar
/// that is actually there. Version alone is not enough — the same version gets rebuilt with
/// different contents, which is why a fingerprint is recorded at all.
///
/// 旁边那份描述符副本是否仍在描述这个 jar。
///
/// <p>插件列表读的是这份副本，不是 jar——每次列举都开一次 zip 正是缓存要避免的事。于是旧构建留下的
/// 副本会一直被显示，并且一直报旧版本，而旁边的 jar 完全正确。这就是"jar 里是 1.0.0、界面显示
/// v2.6.0、磁盘上却看不出哪里错"的来路。
///
/// <p>两半都要对：版本要一致，指纹要指向真的在那儿的那个 jar。只看版本不够——同一个版本号会被重打
/// 出不同内容，记指纹正是为了这个。
fn cache_matches(dir: &Path, version: &str) -> bool {
    let Ok(text) = fs::read_to_string(dir.join("plugin.json")) else {
        return false;
    };
    let Ok(cache) = serde_json::from_str::<Value>(&text) else {
        return false;
    };
    if cache["version"].as_str() != Some(version) {
        return false;
    }
    match plugins::find_jar(dir) {
        Some(jar) => cache["source"].as_str() == Some(plugins::fingerprint(&jar).as_str()),
        None => false,
    }
}

/// Copy one built-in jar into its plugin folder and write the descriptor copy beside it.
///
/// <p>Every jar in the folder is removed first. The injector takes `*.jar` and uses the first hit, so
/// a leftover 2.6.0 next to a fresh 1.0.0 would mean "whichever the directory listing happens to
/// return" — a coin flip for which build lands in the game.
///
/// 把一个内置 jar 复制进它的插件目录，并在旁边写下描述符副本。
///
/// <p>先删掉目录里所有 jar。注入器取 `*.jar` 的第一个命中，所以旧 2.6.0 和新 1.0.0 并排放着，等于
/// "目录列举碰巧返回哪一个"——进游戏的到底是哪个构建成了抛硬币。
fn install(jar: &Path, dir: &Path, id: &str, raw: &Value) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    for entry in fs::read_dir(dir).map_err(|error| error.to_string())?.flatten() {
        let path = entry.path();
        let is_jar = path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.eq_ignore_ascii_case("jar"))
            == Some(true);
        if is_jar {
            // Not `let _ = remove_file(..)`: a jar the running game has open cannot be deleted, and
            // swallowing that error leaves the old version in the folder beside the new one. The
            // injector takes the first `*.jar` it finds, so the player silently keeps running the
            // old plugin while the launcher claims it was updated. Failing here instead means the
            // update is retried on the next launch, and the launcher can say why.
            // 不用 `let _ = remove_file(..)`：正在运行的游戏占着的 jar 删不掉，把那个错误吞掉就等于
            // 让旧版本继续留在目录里和新版本并存。注入器只取它找到的第一个 `*.jar`，于是玩家一声不响地
            // 继续用旧插件，而启动器显示已更新。这里直接失败，更新会在下次启动重试，启动器也说得清原因。
            fs::remove_file(&path).map_err(|error| {
                format!(
                    "{} is in use: {} ({})",
                    path.display(),
                    error,
                    id
                )
            })?;
        }
    }

    let target = dir.join(jar.file_name().unwrap_or_default());
    fs::copy(jar, &target).map_err(|error| error.to_string())?;

    // The descriptor copy is the same shape `plugins::import` writes, fingerprint included, so the
    // list view does not have to re-open the zip on the first launch after an update.
    // 描述符副本与 `plugins::import` 写的形状一致、也带指纹，于是更新后的第一次启动，列表页不必再开一次 zip。
    let mut cache = plugins::normalise(raw, &id);
    if let Some(map) = cache.as_object_mut() {
        map.insert("id".into(), json!(id));
        map.insert("source".into(), json!(plugins::fingerprint(&target)));
    }
    fs::write(
        dir.join("plugin.json"),
        serde_json::to_string_pretty(&cache).unwrap_or_default(),
    )
    .map_err(|error| error.to_string())?;

    let _ = fs::create_dir_all(dir.join("data"));
    let _ = fs::create_dir_all(dir.join("logs"));

    // `enabled` belongs to the user when a state file already exists. A first install follows the
    // same prerequisite rule as an imported plugin, while source/importedAt make the file complete.
    let state_path = dir.join("state.json");
    let fresh = !state_path.exists();
    let mut state = fs::read_to_string(&state_path)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default();
    if fresh {
        let missing_required = raw["requires"]["required"]
            .as_object()
            .map(|required| {
                required.keys().any(|dependency| {
                    let dependency_dir = dir.parent().unwrap_or(dir).join(dependency);
                    !dependency_dir.is_dir()
                        || plugins::find_jar(&dependency_dir)
                            .and_then(|jar| plugins::descriptor_from_jar(&jar).ok())
                            .is_none()
                })
            })
            .unwrap_or(false);
        state.insert("enabled".into(), json!(!missing_required));
        state.insert("importedAt".into(), json!(now_seconds() * 1000));
    } else if !state.contains_key("enabled") {
        state.insert("enabled".into(), json!(true));
    }
    if !state.contains_key("importedAt") {
        state.insert("importedAt".into(), json!(now_seconds() * 1000));
    }
    state.insert("source".into(), json!(plugins::fingerprint(&target)));
    fs::write(
        state_path,
        serde_json::to_string_pretty(&Value::Object(state)).unwrap_or_default(),
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

/// Put the built-in plugins in place. Returns a report for `launcher.log`.
/// 把内置插件安置到位。返回一份给 `launcher.log` 的报告。
pub fn seed(exe_dir: &Path) -> Value {
    seed_at(exe_dir, &plugins::root())
}

/// The same, with the plugin folder spelled out.
///
/// <p>Split from [`seed`] so it can be driven against a scratch directory: the decision table below
/// is the whole point of this module, and it cannot be checked by reading it. Production passes
/// [`plugins::root`]; tests pass a temp dir and get to look at the result.
///
/// 同上，只是插件目录由调用方给定。
///
/// <p>与 [`seed`] 拆开是为了能对着临时目录跑：下面那张判断表正是这个模块的全部意义，而它没法靠读
/// 代码来验证。生产走 [`plugins::root`]；测试传一个临时目录，然后看结果。
fn seed_at(exe_dir: &Path, root: &Path) -> Value {
    let vendor = exe_dir.join("vendor").join("launcher");
    let root = root.to_path_buf();
    let mut ledger = read_ledger(&root);
    let mut seeded: Vec<Value> = Vec::new();
    let mut kept: Vec<Value> = Vec::new();
    let mut failed: Vec<Value> = Vec::new();

    let mut jars: Vec<PathBuf> = match fs::read_dir(&vendor) {
        Ok(entries) => entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .and_then(|ext| ext.to_str())
                    .map(|ext| ext.eq_ignore_ascii_case("jar"))
                    == Some(true)
            })
            .collect(),
        // No vendor folder: a developer build run straight out of `target\release`, or an install
        // whose payload was trimmed. Nothing to do, and nothing to complain about on every start.
        // 没有 vendor 目录：直接跑 `target\release` 的开发构建，或者被裁剪过的安装。无事可做，也不必每次
        // 启动都抱怨一句。
        Err(_) => Vec::new(),
    };
    jars.sort();

    for jar in jars {
        // The hud jar has no descriptor: it is a library the agent unpacks for itself, not a plugin.
        // hud jar 没有描述符：它是 agent 自己解出来用的库，不是插件。
        let Ok(raw) = plugins::descriptor_from_jar(&jar) else {
            continue;
        };
        let id = plugins::plugin_id(&raw, &jar);
        if id.is_empty() {
            continue;
        }
        let version = raw["version"].as_str().unwrap_or("").to_string();
        let dir = root.join(&id);
        let installed = installed_version(&dir);
        let recorded = ledger.get(&id).and_then(|value| value.as_object()).cloned();

        let reason = match (&installed, &recorded) {
            (None, None) => Some("first-run"),
            (None, Some(_)) => None,
            // The jar is the one we ship — but the descriptor copy beside it is what the list shows,
            // and it may still be a leftover from a build that aged out years of versions ago. A
            // matching version used to end the decision here, which made that stale copy permanent:
            // the ledger said 1.0.0, the jar said 1.0.0, the UI said 2.6.0, and no startup path ever
            // reconciled the three.
            // jar 是我们随包发的那份——但列表显示的是旁边那份描述符副本，它可能还是好几代以前的构建
            // 留下的。版本一致曾在这里结束判断，于是那份旧副本成了永久状态：账本 1.0.0、jar 1.0.0、
            // 界面 2.6.0，而没有任何启动路径去调和这三者。
            (Some(current), _) if *current == version => {
                if cache_matches(&dir, &version) {
                    None
                } else {
                    Some("repair")
                }
            }
            (Some(current), Some(entry)) if entry["version"].as_str() == Some(current.as_str()) => {
                Some("upgrade")
            }
            (Some(_), None) => Some("migrate"),
            (Some(_), Some(_)) => None,
        };

        match reason {
            Some(reason) => match install(&jar, &dir, &id, &raw) {
                Ok(_) => {
                    let name = jar.file_name().unwrap_or_default();
                    ledger.insert(
                        id.clone(),
                        json!({
                            "version": version,
                            "source": plugins::fingerprint(&dir.join(name)),
                            "seededAt": now_seconds(),
                        }),
                    );
                    seeded.push(json!({ "id": id, "version": version, "reason": reason }));
                }
                Err(error) => failed.push(json!({ "id": id, "error": error })),
            },
            None => kept.push(json!({ "id": id, "version": installed })),
        }
    }

    if !seeded.is_empty() {
        write_ledger(&root, &ledger);
    }

    json!({
        "root": root.to_string_lossy(),
        "seeded": seeded,
        "kept": kept,
        "failed": failed
    })
}

#[cfg(test)]
mod tests {
    use super::{cache_matches, seed_at};
    use crate::plugins;
    use serde_json::Value;
    use std::fs;
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::time::{SystemTime, UNIX_EPOCH};

    /// A throwaway directory that does not collide between runs.
    /// 每次跑都不重名的临时目录。
    fn scratch(tag: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("xelun-builtin-{tag}-{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_cache(dir: &PathBuf, version: &str, source: &str) {
        let body = format!(
            "{{\"id\":\"bridgetap\",\"name\":\"BridgeTap\",\"version\":\"{version}\",\"source\":\"{source}\"}}"
        );
        fs::write(dir.join("plugin.json"), body).unwrap();
    }

    /// A jar with nothing in it but the descriptor the seeder reads.
    /// 只有一个描述符的 jar，够 seeder 读了。
    fn make_jar(path: &Path, version: &str) {
        let file = fs::File::create(path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("plugin.json", options).unwrap();
        let body = format!("{{\"id\":\"bridgetap\",\"name\":\"BridgeTap\",\"version\":\"{version}\"}}");
        zip.write_all(body.as_bytes()).unwrap();
        zip.finish().unwrap();
    }

    fn read_version(path: &Path) -> String {
        let text = fs::read_to_string(path).unwrap();
        serde_json::from_str::<Value>(&text).unwrap()["version"]
            .as_str()
            .unwrap_or("")
            .to_string()
    }

    #[test]
    fn a_stale_descriptor_copy_is_not_a_match() {
        let dir = scratch("stale");
        let jar = dir.join("bridgetap-agent-1.0.0.jar");
        fs::write(&jar, b"not really a jar").unwrap();

        // A copy left behind by an older build: right shape, wrong version.
        // 旧构建留下的副本：形状对，版本错。
        write_cache(&dir, "2.6.0", &plugins::fingerprint(&jar));
        assert!(!cache_matches(&dir, "1.0.0"), "2.6.0 must not count as 1.0.0");

        // Right version, but nothing to do with the jar beside it.
        // 版本对，但与旁边的 jar 无关。
        write_cache(&dir, "1.0.0", "352635:1796062088000");
        assert!(!cache_matches(&dir, "1.0.0"), "a foreign fingerprint must not match");

        // Finally consistent.
        // 终于一致。
        write_cache(&dir, "1.0.0", &plugins::fingerprint(&jar));
        assert!(cache_matches(&dir, "1.0.0"), "version and fingerprint both agree");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_cache_or_jar_is_not_a_match() {
        let dir = scratch("missing");
        let jar = dir.join("bridgetap-agent-1.0.0.jar");
        fs::write(&jar, b"not really a jar").unwrap();

        assert!(!cache_matches(&dir, "1.0.0"), "no plugin.json at all");

        write_cache(&dir, "1.0.0", &plugins::fingerprint(&jar));
        fs::remove_file(&jar).unwrap();
        assert!(!cache_matches(&dir, "1.0.0"), "cache without a jar cannot be fresh");

        let _ = fs::remove_dir_all(&dir);
    }

    /// The case this was written for: 1.0.0 inside the jar, 2.6.0 on the label, forever.
    /// 写这段的原因：jar 里 1.0.0、标签上 2.6.0，而且永远不会自己好。
    #[test]
    fn a_stale_label_is_repaired_on_the_next_start() {
        let exe = scratch("exe");
        let root = scratch("root");
        let vendor = exe.join("vendor").join("launcher");
        fs::create_dir_all(&vendor).unwrap();
        make_jar(&vendor.join("bridgetap-agent-1.0.0.jar"), "1.0.0");

        let cache = root.join("bridgetap").join("plugin.json");

        // First start: nothing installed yet.
        // 第一次启动：空目录。
        let first = seed_at(&exe, &root);
        assert_eq!(first["seeded"][0]["reason"], "first-run", "first start seeds");
        assert_eq!(read_version(&cache), "1.0.0", "and writes the shipped version");

        // An older launcher's copy is left behind, saying 2.6.0.
        // 旧启动器留下的副本说 2.6.0。
        write_cache(&root.join("bridgetap"), "2.6.0", "352635:1796062088000");

        // Second start: same jar, same version number — but the label is wrong, so it is rewritten.
        // 第二次启动：同一个 jar、同一个版本号——但标签是错的，于是重写。
        let second = seed_at(&exe, &root);
        assert_eq!(second["seeded"][0]["reason"], "repair", "a stale label is repaired");
        assert_eq!(read_version(&cache), "1.0.0", "and now reads v1.0.0");

        // Third start: nothing left to do, and that has to stay true or every launch rewrites the jar.
        // 第三次启动：无事可做，而且必须一直如此，否则每次启动都会重写 jar。
        let third = seed_at(&exe, &root);
        assert_eq!(
            third["seeded"].as_array().map(|a| a.len()).unwrap_or(9),
            0,
            "a repaired install is left alone afterwards"
        );
        assert_eq!(third["kept"].as_array().map(|a| a.len()).unwrap_or(0), 1);

        let _ = fs::remove_dir_all(&exe);
        let _ = fs::remove_dir_all(&root);
    }

    /// A jar the game holds open must block the upgrade rather than quietly leave two versions.
    ///
    /// <p>This is the regression the hard failure exists for: the old code ignored the failed
    /// delete and copied the new jar beside the old one, and since the injector takes the first
    /// `*.jar` it finds, "updated" could mean "still running the old plugin". The test holds the
    /// file with `share_mode(1)` — deny everything but read — which is what an open jar looks like
    /// to `remove_file`.
    ///
    /// 游戏占着的 jar 必须挡住升级，而不是悄悄留下两个版本。
    ///
    /// <p>这就是硬失败要防的那个回归：旧代码忽略删除失败，把新 jar 复制到旧 jar 旁边，而注入器只取它
    /// 找到的第一个 `*.jar`，于是"已更新"可能意味着"还在跑旧插件"。测试用 `share_mode(1)`——除读以外
    /// 全部拒绝——占住文件，那正是 `remove_file` 眼里的"jar 开着"。
    #[test]
    fn a_locked_old_plugin_blocks_the_upgrade_until_the_game_closes() {
        use std::os::windows::fs::OpenOptionsExt;

        let exe = scratch("locked-exe");
        let root = scratch("locked-root");
        let vendor = exe.join("vendor").join("launcher");
        fs::create_dir_all(&vendor).unwrap();

        let old = vendor.join("plugin-1.0.0.jar");
        make_jar(&old, "1.0.0");
        seed_at(&exe, &root);

        let dir = root.join("bridgetap");
        // Settings and data written by the user: neither may be touched by a failed upgrade.
        // 用户写的设置与数据：一次失败的升级不许动它们。
        fs::write(dir.join("state.json"), "{\"enabled\":false}").unwrap();
        fs::create_dir_all(dir.join("data")).unwrap();
        fs::write(dir.join("data/replay.btreplay"), "keep").unwrap();

        fs::remove_file(&old).unwrap();
        make_jar(&vendor.join("plugin-1.0.1.jar"), "1.0.1");

        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(dir.join("plugin-1.0.0.jar"))
            .unwrap();
        let blocked = seed_at(&exe, &root);
        assert_eq!(blocked["failed"].as_array().unwrap().len(), 1, "the upgrade fails loudly");
        assert!(
            !dir.join("plugin-1.0.1.jar").exists(),
            "never leave two injectable versions behind"
        );
        assert_eq!(read_version(&dir.join("plugin.json")), "1.0.0", "the old label stays");
        drop(held);

        // With the game closed the same upgrade goes through, and the user's files survive.
        // 游戏关掉之后同一次升级就能过，而且用户的文件还在。
        let upgraded = seed_at(&exe, &root);
        assert_eq!(upgraded["seeded"][0]["reason"], "upgrade", "retried on the next start");
        assert_eq!(read_version(&dir.join("plugin.json")), "1.0.1");
        assert!(!dir.join("plugin-1.0.0.jar").exists(), "the old jar is gone");
        let state: Value = serde_json::from_str(&fs::read_to_string(dir.join("state.json")).unwrap()).unwrap();
        assert_eq!(state["enabled"], false, "the user's disabled state survives");
        assert!(state["importedAt"].as_u64().is_some(), "state gains lifecycle metadata");
        assert!(state["source"].as_str().is_some(), "state records the seeded fingerprint");
        assert_eq!(fs::read_to_string(dir.join("data/replay.btreplay")).unwrap(), "keep");

        let _ = fs::remove_dir_all(&exe);
        let _ = fs::remove_dir_all(&root);
    }
}
