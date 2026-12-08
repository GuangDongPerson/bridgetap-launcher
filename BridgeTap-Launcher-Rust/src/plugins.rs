//! The plugin store: one directory per plugin, a jar inside it, a `plugin.json` copy beside it.
//!
//! This mirrors what the old `plugins.js` did, including the part that took two releases to get
//! right: the cached descriptor is only trusted while its `source` fingerprint still matches the jar
//! on disk. A version number is not a fingerprint — the same `2.6.0` jar was rebuilt three times with
//! different descriptors, and a cache keyed on the version stayed stale forever.
//!
//! 插件仓库：一个插件一个目录，里面一个 jar，旁边一份 `plugin.json` 副本。
//!
//! 这里对应旧的 `plugins.js`，包括那条花了两个版本才修对的东西：缓存描述符只在 `source` 指纹仍与
//! 磁盘上的 jar 一致时才可信。版本号不是指纹——同一个 `2.6.0` 的 jar 被重打过三次、描述符每次都变，
//! 按版本号校验的缓存于是永远停在旧的。

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde_json::{json, Map, Value};

pub const BRIDGETAP_ENTRY: &str = "com.bridger.compat.agent.Bootstrap";

pub fn root() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_default();
    base.join("BridgeTap").join("plugin")
}

fn plugin_dir(id: &str) -> PathBuf {
    root().join(id)
}

pub(crate) fn find_jar(dir: &Path) -> Option<PathBuf> {
    let mut jars: Vec<PathBuf> = fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|entry| {
            entry
                .path()
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("jar"))
                == Some(true)
        })
        .map(|entry| entry.path())
        .collect();
    jars.sort();
    jars.into_iter().next()
}

pub(crate) fn fingerprint(jar: &Path) -> String {
    match fs::metadata(jar) {
        Ok(meta) => {
            let mtime = meta
                .modified()
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis())
                .unwrap_or(0);
            format!("{}:{}", meta.len(), mtime)
        }
        Err(_) => String::new(),
    }
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

/// Descriptor out of the jar's `plugin.json` entry.
pub(crate) fn descriptor_from_jar(jar: &Path) -> Result<Value, String> {
    let file = fs::File::open(jar).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut entry = archive
        .by_name("plugin.json")
        .map_err(|_| "no plugin.json in the jar".to_string())?;
    let mut text = String::new();
    entry.read_to_string(&mut text).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

/// Fill in the fields the UI reads, with the same defaults the JS normaliser used.
pub(crate) fn normalise(raw: &Value) -> Value {
    let entry = raw["entry"].as_str().unwrap_or("");
    let settings = raw["settings"].as_array().cloned().unwrap_or_default();
    let config_source = if raw["configSource"].as_str() == Some("none") {
        "none"
    } else {
        "client"
    };
    let bridge_tap = entry == BRIDGETAP_ENTRY;
    let has_config = config_source != "none" && (bridge_tap || !settings.is_empty());
    json!({
        "name": raw["name"].as_str().unwrap_or(""),
        "version": raw["version"].as_str().unwrap_or(""),
        "clients": raw["clients"].as_array().cloned().unwrap_or_default(),
        "description": raw["description"].as_str().unwrap_or(""),
        "runtime": raw["runtime"].as_str().unwrap_or("agent"),
        "configSource": config_source,
        "entry": entry,
        "settings": settings,
        "bridgeTap": bridge_tap,
        "hasConfig": has_config
    })
}

fn describe(id: &str, descriptor: Option<Value>, error: &str) -> Value {
    let dir = plugin_dir(id);
    let state = read_json(&dir.join("state.json")).unwrap_or_else(|| json!({}));
    let empty = json!({});
    let descriptor = descriptor.unwrap_or_else(|| empty.clone());
    json!({
        "id": id,
        "dir": dir.to_string_lossy(),
        "name": if descriptor["name"].as_str().unwrap_or("").is_empty() { id } else { descriptor["name"].as_str().unwrap_or("") },
        "version": descriptor["version"],
        "clients": descriptor["clients"],
        "description": descriptor["description"],
        "runtime": descriptor["runtime"],
        "configSource": descriptor["configSource"],
        "entry": descriptor["entry"],
        "settings": descriptor["settings"],
        "bridgeTap": descriptor["bridgeTap"],
        "hasConfig": descriptor["hasConfig"],
        "broken": !error.is_empty(),
        "error": error,
        "enabled": state["enabled"].as_bool() != Some(false)
    })
}

pub fn list() -> Value {
    let root = root();
    let mut plugins = Vec::new();
    let mut dirs: Vec<PathBuf> = fs::read_dir(&root)
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| entry.path().is_dir())
                .map(|entry| entry.path())
                .collect()
        })
        .unwrap_or_default();
    dirs.sort();

    for dir in dirs {
        let id = dir.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
        let descriptor_file = dir.join("plugin.json");
        let jar = find_jar(&dir);
        let cached = read_json(&descriptor_file);
        let mut error = String::new();
        let mut descriptor: Option<Value> = None;

        let fresh = match (&cached, &jar) {
            (Some(cache), Some(jar)) => cache["source"].as_str() == Some(fingerprint(jar).as_str()),
            _ => false,
        };

        if fresh {
            descriptor = cached.as_ref().map(normalise);
        } else if let Some(jar) = &jar {
            match descriptor_from_jar(jar) {
                Ok(raw) => {
                    let normalised = normalise(&raw);
                    // Cache it next to the jar with the fingerprint that produced it, so the next
                    // listing is one small read instead of opening the zip again.
                    // 连同产生它的指纹一起缓存到 jar 旁边，下次列举就是一次小读取，不必再开 zip。
                    let mut cache = normalised.clone();
                    if let Some(map) = cache.as_object_mut() {
                        map.insert("id".into(), json!(id));
                        map.insert("source".into(), json!(fingerprint(jar)));
                    }
                    let _ = fs::write(&descriptor_file, serde_json::to_string_pretty(&cache).unwrap_or_default());
                    descriptor = Some(normalised);
                }
                Err(reason) => error = reason,
            }
        } else if let Some(cache) = &cached {
            descriptor = Some(normalise(cache));
        } else {
            error = "no .jar in the plugin folder".into();
        }

        plugins.push(describe(&id, descriptor, &error));
    }

    plugins.sort_by(|a, b| {
        a["name"]
            .as_str()
            .unwrap_or("")
            .to_lowercase()
            .cmp(&b["name"].as_str().unwrap_or("").to_lowercase())
    });
    json!({ "root": root.to_string_lossy(), "plugins": plugins })
}

pub fn set_enabled(id: &str, enabled: bool) -> Value {
    let dir = plugin_dir(id);
    let mut state = read_json(&dir.join("state.json")).unwrap_or_else(|| json!({}));
    if let Some(map) = state.as_object_mut() {
        map.insert("enabled".into(), json!(enabled));
    }
    match fs::write(dir.join("state.json"), serde_json::to_string(&state).unwrap_or_default()) {
        Ok(_) => json!({ "ok": true }),
        Err(error) => json!({ "ok": false, "error": error.to_string() }),
    }
}

pub fn remove(id: &str) -> Value {
    let dir = plugin_dir(id);
    match fs::remove_dir_all(&dir) {
        Ok(_) => json!({ "ok": true }),
        Err(error) => json!({ "ok": false, "error": error.to_string() }),
    }
}

/* ── Per-plugin settings ─────────────────────────────────── */

/// The field table a plugin draws.
///
/// <p>Exactly one branch hands out the launcher's own controls, and it is keyed on the **entry class**:
/// the built-in agent (`com.bridger.compat.agent.Bootstrap`) declares no `settings` of its own because
/// its controls ship inside the launcher — `assets/fields.json`, the same table the settings page uses.
/// Everything else gets whatever its `settings` array declares, and "nothing" is a legitimate answer.
///
/// <p>Without this branch the built-in plugin's page says "this plugin declares no settings" while
/// its twenty-odd controls are sitting in the binary: the descriptor has no `settings`, so the honest
/// answer to "what fields does this plugin declare" is none.
///
/// 一个插件要画的字段表。
///
/// <p>只有一个分支交出启动器自己的控件，判据是**入口类**：内置 agent
/// （`com.bridger.compat.agent.Bootstrap`）不声明 `settings`，因为它的控件随启动器一起发——
/// `assets/fields.json`，也就是设置页用的同一张表。其余插件拿自己 `settings` 里声明的那张，
/// "什么都没声明"是正当答案。
///
/// <p>没有这个分支，内置插件那一页会显示"这个插件没有声明配置项"，而它的二十多个控件就在二进制里：
/// 描述符确实没有 `settings`，所以"这个插件声明了哪些字段"的诚实答案就是一个都没有。
fn fields_of(descriptor: &Value) -> Vec<Value> {
    if descriptor["bridgeTap"].as_bool() == Some(true) {
        return crate::state::fields();
    }
    descriptor["settings"].as_array().cloned().unwrap_or_default()
}

/// Where a plugin's settings file lives.
///
/// <p>One plugin is not like the others. The built-in agent
/// (`com.bridger.compat.agent.Bootstrap`) is the mod itself: its settings *are* the client's
/// `bridgetap.properties`, the file the agent reads at load time. Writing those controls into
/// `plugin\bridgetap\config.properties` would produce a file the page is happy with and the game
/// never looks at.
///
/// <p>Everything else keeps its own file. A third-party plugin has no business writing into a
/// Minecraft installation, and it may be running against no client at all; its own folder is the one
/// place the launcher already guarantees it owns.
///
/// 一个插件的设置文件放在哪。
///
/// <p>有一个插件跟别的不一样。内置 agent（`com.bridger.compat.agent.Bootstrap`）就是模组本身：它的
/// 设置**就是**客户端的 `bridgetap.properties`，agent 加载时读的那个文件。把这些控件写进
/// `plugin\bridgetap\config.properties`，会得到一个页面满意、游戏从来不看的文件。
///
/// <p>其它插件保留自己的文件。第三方插件没有理由往 Minecraft 安装目录里写东西，而且它很可能压根没在
/// 跑客户端；它自己的目录是启动器唯一保证归它的地方。
fn config_path(id: &str, bridge_tap: bool, mod_file: Option<PathBuf>) -> PathBuf {
    if !bridge_tap {
        return plugin_dir(id).join("config.properties");
    }
    // The learned path first, then the vanilla default: a client that has never been launched still
    // has a place its config belongs, and writing there is what makes the file appear when it does.
    // 先用到学习到的路径，再退到原版默认位置：还没启动过的客户端也有它配置该在的地方，写在那里正是
    // 它第一次启动时文件已经在的原因。
    mod_file
        .or_else(|| crate::state::known_mod_paths().into_iter().next())
        .unwrap_or_else(|| plugin_dir(id).join("config.properties"))
}

pub fn read_config(id: &str, mod_file: Option<PathBuf>) -> Value {
    let descriptor = list()["plugins"]
        .as_array()
        .and_then(|items| items.iter().find(|item| item["id"].as_str() == Some(id)).cloned())
        .unwrap_or_else(|| json!({}));
    let bridge_tap = descriptor["bridgeTap"].as_bool() == Some(true);
    let fields = fields_of(&descriptor);
    let path = config_path(id, bridge_tap, mod_file);
    let text = fs::read_to_string(&path).ok();
    let map = text
        .as_deref()
        .map(crate::state::parse_properties)
        .unwrap_or_default();

    let mut values = Map::new();
    for field in &fields {
        let key = field["key"].as_str().unwrap_or("");
        if key.is_empty() {
            continue;
        }
        let value = map
            .get(key)
            .and_then(|v| v.as_str())
            .map(|v| v.to_string())
            .unwrap_or_else(|| crate::state::default_of(field));
        values.insert(key.to_string(), json!(value));
    }

    // `reason` is diagnostic only — the page never reads it — but it is the difference between
    // "no fields declared" and "fields declared, file not written yet" when someone is looking at a
    // blank page and trying to work out which of the two it is.
    // `reason` 只用于诊断——页面从不读它——但当一个空白页面摆在你面前、需要判断"是没声明字段"还是
    // "声明了、文件还没写"时，它就是这两者的区别。
    let reason = if fields.is_empty() {
        "no-fields"
    } else if text.is_some() {
        "ok"
    } else {
        "missing"
    };

    json!({
        "id": id,
        "bridgeTap": descriptor["bridgeTap"].as_bool() == Some(true),
        "fields": fields,
        "values": Value::Object(values),
        "path": path.to_string_lossy(),
        "exists": path.exists(),
        "hasConfig": descriptor["hasConfig"],
        "reason": reason
    })
}

pub fn write_config(id: &str, patch: &Value, mod_file: Option<PathBuf>) -> Value {
    let client_known = mod_file.is_some();
    let current = read_config(id, mod_file);
    let fields = current["fields"].as_array().cloned().unwrap_or_default();
    if fields.is_empty() {
        return json!({ "ok": false, "error": "this plugin declares no settings" });
    }
    let path = PathBuf::from(current["path"].as_str().unwrap_or(""));
    let bridge_tap = current["bridgeTap"].as_bool() == Some(true);
    // No client anywhere: the fallback path would mean creating `%APPDATA%\.minecraft\config` out of
    // nothing, inside a game installation that does not exist. Reading still works (defaults), writing
    // does not — the same answer `state::write_mod` gives when it has no path.
    // 哪儿都没有客户端：那条兜底路径会凭空在并不存在的游戏安装目录里造出
    // `%APPDATA%\.minecraft\config`。读仍然可用（默认值），写不行——与 `state::write_mod` 没有路径
    // 时给出的答案一致。
    if bridge_tap && !client_known && !path.exists() {
        return json!({ "ok": false, "error": "the client's bridgetap.properties was not found" });
    }
    let mut map = fs::read_to_string(&path)
        .map(|text| crate::state::parse_properties(&text))
        .unwrap_or_default();

    // Validate the whole patch before touching anything, then apply it: a rejected value must not
    // leave half a patch on disk. Same rule as the built-in table — `coerce` is the one place that
    // decides what a legitimate value is.
    // 先整体校验再落盘：被拒绝的值不能留下半份已写入的补丁。与内置表同一套规则——"什么算合法值"只有
    // `coerce` 一处说了算。
    let mut updates: Vec<(String, String)> = Vec::new();
    if let Some(patch) = patch.as_object() {
        for (key, raw) in patch {
            let Some(field) = fields.iter().find(|field| field["key"].as_str() == Some(key)) else {
                continue;
            };
            match crate::state::coerce(field, raw) {
                Ok(value) => updates.push((key.clone(), value)),
                Err(error) => return json!({ "ok": false, "error": error }),
            }
        }
    }

    // Every declared default goes in first, so the file is complete the first time it is written
    // instead of filling in as the user clicks around.
    // 先把声明的默认值全部铺上，文件第一次写出来就是完整的，而不是随用户乱点慢慢补齐。
    for field in &fields {
        if let Some(key) = field["key"].as_str() {
            map.entry(key.to_string())
                .or_insert_with(|| json!(crate::state::default_of(field)));
        }
    }
    for (key, value) in updates {
        map.insert(key, json!(value));
    }
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    // The client's file keeps the layout `state::write_mod` gives it — declared order, no banner —
    // because the agent reads this file and a diff on the user's machine should look like an edit,
    // not like a second program rewrote it. A third-party plugin's own file has no such reader, so it
    // gets a header saying who wrote it.
    // 客户端那个文件保持 `state::write_mod` 给它的版式——按声明顺序、没有横幅——因为 agent 会读它，
    // 用户机器上的差异应该像一次编辑，而不是另一个程序重写了一遍。第三方插件自己的文件没有这样的读者，
    // 所以给它一个说明写入者的头。
    let text = if bridge_tap {
        // The same serializer the settings page writes the client file with: one file, one shape,
        // whichever page touched it last. (`Map` is sorted, so "declared order" is not something this
        // writer can promise — neither could `state::write_mod`.)
        // 与设置页写客户端文件用的是同一个序列化函数：同一个文件、同一种形状，不管最后是哪个页面碰的。
        // （`Map` 自带排序，所以"按声明顺序"这件事这个写入器保证不了——`state::write_mod` 也保证不了。）
        crate::state::serialize_properties(&map)
    } else {
        let header = format!("# {} — plugin settings
#edited by the desktop launcher
", id);
        let body = crate::state::serialize_properties(&map);
        let body = body
            .lines()
            .skip_while(|line| line.starts_with('#'))
            .collect::<Vec<_>>()
            .join("
");
        format!("{}{}
", header, body)
    };
    match crate::state::write_atomic(&path, &text) {
        Ok(_) => json!({ "ok": true, "values": map, "path": path.to_string_lossy() }),
        Err(error) => json!({ "ok": false, "error": error.to_string() }),
    }
}

/* ── Import ──────────────────────────────────────────────── */

/// Copy a jar into the store.
///
/// The id comes from the descriptor (`id`, then the file stem) and is sanitised, because it becomes a
/// directory name. A jar whose descriptor cannot be read is refused here — installing it would only
/// produce a "broken plugin" row that the user cannot do anything with.
///
/// 把一个 jar 复制进仓库。
///
/// id 取自描述符（先看 `id`，再看文件名），并做净化，因为它会变成目录名。描述符读不出来的 jar 在
/// 这里就拒绝——装进去只会得到一行"损坏插件"，用户拿它没有任何办法。
pub fn import(source: &Path) -> Value {
    let jar = if source.is_dir() {
        match find_jar(source) {
            Some(jar) => jar,
            None => return json!({ "ok": false, "error": "no .jar in that folder" }),
        }
    } else {
        source.to_path_buf()
    };
    // Compare lowercased: `Foo.JAR` is the same format as `foo.jar`, and a file manager that shows
    // the name in capitals is not a different kind of file.
    // 转小写比较：`Foo.JAR` 与 `foo.jar` 是同一种格式，资源管理器把名字显示成大写并不代表那是另一种文件。
    let is_jar = jar
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("jar"))
        == Some(true);
    if !is_jar {
        return json!({ "ok": false, "error": "only .jar plugins can be imported" });
    }

    let raw = match descriptor_from_jar(&jar) {
        Ok(raw) => raw,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let id = plugin_id(&raw, &jar);

    let dir = plugin_dir(&id);
    if fs::create_dir_all(&dir).is_err() {
        return json!({ "ok": false, "error": "cannot create the plugin folder" });
    }
    let target = dir.join(jar.file_name().unwrap_or_default());
    if fs::copy(&jar, &target).is_err() {
        return json!({ "ok": false, "error": "cannot copy the jar" });
    }
    let mut cache = normalise(&raw);
    if let Some(map) = cache.as_object_mut() {
        map.insert("id".into(), json!(id));
        map.insert("source".into(), json!(fingerprint(&target)));
    }
    let _ = fs::write(dir.join("plugin.json"), serde_json::to_string_pretty(&cache).unwrap_or_default());
    if !dir.join("state.json").exists() {
        let _ = fs::write(dir.join("state.json"), json!({ "enabled": true }).to_string());
    }
    json!({ "ok": true, "id": id })
}

/// Where a dragged-and-dropped jar is parked between "the page read it" and "the installer copies it".
///
/// <p>WebView2 hands the page a `File` with no absolute path — there is no `File.path` outside
/// Electron — so a drop arrives as bytes. They have to become a real file before the installer can
/// inspect and copy it, and a directory that is wiped on every use is enough for that.
///
/// 拖进来的 jar 在"页面读完"到"安装器复制"之间停在这里。
///
/// <p>WebView2 交给页面的是一个没有绝对路径的 `File`——Electron 之外没有 `File.path`——所以拖放是以
/// 字节到达的。安装器要检查和复制，得先变成真文件；一个每次使用都清空的目录足够承担这件事。
fn staging_dir() -> PathBuf {
    std::env::temp_dir().join(format!("bridgetap-drop-{}", std::process::id()))
}

/// Write a dropped jar into the staging folder and answer its path.
///
/// <p>Staging rather than importing here keeps one code path for both entry points: the caller runs
/// the ordinary inspect → confirm → import sequence on the returned path, exactly as it does for a
/// jar chosen in the Open dialog.
///
/// 把拖进来的 jar 写进暂存目录，返回它的路径。
///
/// <p>在这里暂存而不是直接安装，是为了让两个入口共用一条路径：调用方拿着返回的路径走普通的
/// 检查 → 确认 → 安装流程，与在对话框里选中的 jar 完全一致。
/// The folder name a descriptor maps to: its own `id`, or the jar's stem when it has none.
///
/// <p>Only `[A-Za-z0-9._-]` survives, because this string becomes a directory name under
/// `%LOCALAPPDATA%` — a descriptor carrying `../..` would otherwise choose where the plugin lands.
///
/// 描述符对应的目录名：用它自己的 `id`，没有就用 jar 的文件名。
///
/// <p>只保留 `[A-Za-z0-9._-]`，因为这个字符串会成为 `%LOCALAPPDATA%` 下的目录名——否则一个带 `../..`
/// 的描述符就能决定插件落在哪里。
pub(crate) fn plugin_id(raw: &Value, jar: &Path) -> String {
    let stem = jar
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("plugin")
        .to_string();
    raw["id"]
        .as_str()
        .filter(|id| !id.is_empty())
        .unwrap_or(&stem)
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '-' })
        .collect()
}

/// What the install confirmation needs to know about a jar, without installing it.
///
/// <p>The renderer's dialog reads `info.name`, `info.version`, `info.clients`, `info.size`,
/// `info.replaces` and `info.installedVersion`. Answering with only `{ok, jar}` — which is what this
/// used to do — made `info.name` throw inside the page's async import function: the promise rejected,
/// nothing was installed, and there was no error on screen. The dialog is the whole reason the button
/// looked dead even once it had a path.
///
/// 安装确认需要知道的关于一个 jar 的事，而不真的安装它。
///
/// <p>渲染层的对话框会读 `info.name`、`info.version`、`info.clients`、`info.size`、`info.replaces`、
/// `info.installedVersion`。只回 `{ok, jar}`——这正是它原来的回答——会让页面里 `info.name` 抛异常：
/// promise 被拒，什么都没装，屏幕上也没有任何错误。这个对话框正是"按钮即使拿到了路径也像坏了"的
/// 全部原因。
pub fn inspect(jar: &Path) -> Value {
    let raw = match descriptor_from_jar(jar) {
        Ok(raw) => raw,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let info = normalise(&raw);
    let id = plugin_id(&raw, jar);
    let installed = read_json(&plugin_dir(&id).join("plugin.json"));
    let installed_version = installed
        .as_ref()
        .and_then(|value| value["version"].as_str())
        .map(|version| version.to_string());
    json!({
        "ok": true,
        "jar": jar.to_string_lossy(),
        "info": {
            "name": info["name"],
            "version": info["version"],
            "clients": info["clients"],
            "size": fs::metadata(jar).map(|meta| meta.len()).unwrap_or(0),
            "replaces": installed_version.is_some(),
            "installedVersion": installed_version
        }
    })
}

pub fn stage_dropped(name: &str, base64_data: &str) -> Value {
    // The name comes from the page, so keep only the last path segment and refuse anything that is
    // not a jar. A name like `..\..\startup` would otherwise decide where the file lands.
    // 名字来自页面，所以只取最后一段路径、并拒绝一切不是 jar 的东西。否则 `..\..\startup` 这样的
    // 名字就能决定文件落在哪里。
    let safe_name = Path::new(name)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("plugin.jar");
    if !safe_name.to_ascii_lowercase().ends_with(".jar") {
        return json!({ "ok": false, "error": "only .jar plugins can be imported" });
    }
    let Some(bytes) = decode_base64(base64_data) else {
        return json!({ "ok": false, "error": "the dropped file could not be read" });
    };
    if bytes.len() > 64 * 1024 * 1024 {
        return json!({ "ok": false, "error": "that file is too large for a plugin" });
    }
    let dir = staging_dir();
    let _ = fs::remove_dir_all(&dir);
    if fs::create_dir_all(&dir).is_err() {
        return json!({ "ok": false, "error": "cannot create the staging folder" });
    }
    let path = dir.join(safe_name);
    if fs::write(&path, &bytes).is_err() {
        return json!({ "ok": false, "error": "cannot write the dropped file" });
    }
    json!({ "ok": true, "path": path.to_string_lossy() })
}

/// Standard base64 (RFC 4648, with padding) to bytes. `None` on any malformed input.
///
/// <p>Twenty lines instead of a dependency: the launcher ships as a 7 MB single file and this is the
/// only place that needs it. Whitespace is ignored because `FileReader` output is wrapped at times.
///
/// 标准 base64（RFC 4648，带填充）转字节。输入不合法返回 `None`。
///
/// <p>二十行而不是一个依赖：启动器是一个 7 MB 的单文件，而只有这里需要它。空白被忽略，因为
/// `FileReader` 的输出偶尔会折行。
fn decode_base64(input: &str) -> Option<Vec<u8>> {
    fn value(byte: u8) -> Option<u8> {
        match byte {
            b'A'..=b'Z' => Some(byte - b'A'),
            b'a'..=b'z' => Some(byte - b'a' + 26),
            b'0'..=b'9' => Some(byte - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }

    let mut out = Vec::with_capacity(input.len() / 4 * 3);
    let mut block = [0u8; 4];
    let mut filled = 0;
    let mut padding = 0;
    for byte in input.bytes() {
        if byte == b'=' {
            padding += 1;
            continue;
        }
        if byte.is_ascii_whitespace() {
            continue;
        }
        block[filled] = value(byte)?;
        filled += 1;
        if filled == 4 {
            out.push((block[0] << 2) | (block[1] >> 4));
            out.push((block[1] << 4) | (block[2] >> 2));
            out.push((block[2] << 6) | block[3]);
            filled = 0;
        }
    }
    match filled {
        0 => {}
        2 => out.push((block[0] << 2) | (block[1] >> 4)),
        3 => {
            out.push((block[0] << 2) | (block[1] >> 4));
            out.push((block[1] << 4) | (block[2] >> 2));
        }
        _ => return None,
    }
    let _ = padding;
    Some(out)
}

/// The jar of the enabled BridgeTap-compatible plugin, for the injector's `--plugins` preview.
pub fn active_agent_jar() -> Option<PathBuf> {
    let listing = list();
    for plugin in listing["plugins"].as_array()? {
        if plugin["enabled"].as_bool() == Some(true) && plugin["broken"].as_bool() != Some(true) {
            if let Some(jar) = find_jar(Path::new(plugin["dir"].as_str()?)) {
                return Some(jar);
            }
        }
    }
    None
}
