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
use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value};

/// Bumped when the cached descriptor shape changes; see `normalise`.
///
/// <p>3 is the step where `description` stopped being a string and became "a string, or a locale
/// map". A cache written by build 2 holds the old `""` for every plugin whose descriptor already
/// shipped the object form, and that empty string would survive every restart until the jar was
/// replaced — the fingerprint does not change when only the launcher learns a new shape.
/// 缓存描述符的形状变化时加一；见 `normalise`。
///
/// <p>3 是 `description` 从字符串变成"字符串或语言映射"的那一步。build 2 写下的缓存，对每一个描述符
/// 已经用对象形式的插件都存着旧的 `""`，而那个空串会一直活到 jar 被换掉为止——只让启动器学会一种
/// 新形状，指纹并不会变。
const CACHE_VERSION: u64 = 4;

const BRIDGETAP_ENTRY: &str = "com.bridger.compat.agent.Bootstrap";
const MAX_PLUGIN_BYTES: u64 = 64 * 1024 * 1024;

pub fn root() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_default();
    base.join("Xelun").join("plugin")
}

fn plugin_dir(id: &str) -> PathBuf {
    root().join(id)
}

fn is_safe_plugin_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id != "."
        && id != ".."
        && !id.starts_with('.')
        && !id.ends_with('.')
        && id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
}

fn plugin_dir_checked(id: &str) -> Option<PathBuf> {
    is_safe_plugin_id(id).then(|| plugin_dir(id))
}

/// Whether this path is a jar, comparing the extension case-insensitively.
///
/// <p>`Foo.JAR` is the same format as `foo.jar`, and a file manager that shows the name in capitals
/// is not a different kind of file.
///
/// 这个路径是不是 jar，扩展名不区分大小写比较。
///
/// <p>`Foo.JAR` 与 `foo.jar` 是同一种格式，资源管理器把名字显示成大写并不代表那是另一种文件。
fn is_jar(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("jar"))
        == Some(true)
}

/// Every jar in `dir`, in a stable order.
///
/// <p>Sorted so that two callers looking at the same folder agree on which one is "first" — the
/// injector takes the first `*.jar` it finds, and a list that follows directory order would be a
/// different answer every time the filesystem felt like it.
///
/// `dir` 里所有的 jar，顺序稳定。
///
/// <p>排序是为了让两个看同一个目录的调用方对"第一个是谁"有一致的答案——注入器取它找到的第一个
/// `*.jar`，而跟着目录顺序走的列表，每次都可能是不同答案。
fn jars_in(dir: &Path) -> Vec<PathBuf> {
    let mut jars: Vec<PathBuf> = match fs::read_dir(dir) {
        Ok(entries) => entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| is_jar(path))
            .collect(),
        Err(_) => Vec::new(),
    };
    jars.sort();
    jars
}

pub(crate) fn find_jar(dir: &Path) -> Option<PathBuf> {
    jars_in(dir).into_iter().next()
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

/// Descriptor out of the jar's root `plugin.json`, with a stable error code for UI/MCP callers.
fn descriptor_from_jar_checked(jar: &Path) -> Result<Value, (&'static str, String)> {
    let metadata = fs::metadata(jar).map_err(|error| ("unreadable", error.to_string()))?;
    if !metadata.is_file() {
        return Err(("not-a-file", "the selected path is not a regular file".into()));
    }
    if !is_jar(jar) {
        return Err(("not-jar", "only .jar plugin files can be imported".into()));
    }
    if metadata.len() == 0 {
        return Err(("empty", "the selected jar is empty".into()));
    }
    if metadata.len() > MAX_PLUGIN_BYTES {
        return Err(("too-large", "plugin jars must not exceed 64 MiB".into()));
    }
    let file = fs::File::open(jar).map_err(|error| ("unreadable", error.to_string()))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|error| ("bad-descriptor", format!("invalid jar: {error}")))?;
    let mut entry = archive
        .by_name("plugin.json")
        .map_err(|_| ("no-descriptor", "no plugin.json at the jar root".to_string()))?;
    let mut text = String::new();
    entry
        .read_to_string(&mut text)
        .map_err(|error| ("bad-descriptor", error.to_string()))?;
    let value: Value =
        serde_json::from_str(&text).map_err(|error| ("bad-descriptor", error.to_string()))?;
    let name_ok = value["name"]
        .as_str()
        .map(|name| !name.trim().is_empty())
        .unwrap_or(false);
    let version_ok = value["version"]
        .as_str()
        .map(|version| !version.trim().is_empty())
        .unwrap_or(false);
    if !name_ok || !version_ok {
        return Err((
            "bad-descriptor",
            "plugin.json requires non-empty name and version strings".into(),
        ));
    }
    Ok(value)
}

/// Descriptor out of the jar's `plugin.json` entry for callers that only need a readable error.
pub(crate) fn descriptor_from_jar(jar: &Path) -> Result<Value, String> {
    descriptor_from_jar_checked(jar).map_err(|(_, message)| message)
}

/// Parse a dotted version into comparable parts, ignoring any operator prefix.
///
/// <p>`">=2.0.1"`, `"2.0.1"` and `"2"` all parse; anything else is `None`, and `None` means "no
/// requirement" everywhere it is used — an unparseable declaration must not be able to make a plugin
/// unenablable.
///
/// 把点分版本解析成可比较的段，忽略前缀的运算符。
///
/// <p>`">=2.0.1"`、`"2.0.1"`、`"2"` 都能解析；其余返回 `None`，而在所有用到它的地方 `None` 都表示
/// "没有要求"——一个解析不了的声明不该有权让插件变成启不了。
fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let trimmed = text.trim();
    let trimmed = trimmed
        .strip_prefix(">=")
        .or_else(|| trimmed.strip_prefix('>'))
        .or_else(|| trimmed.strip_prefix('='))
        .unwrap_or(trimmed)
        .trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut parts = trimmed.split('.');
    let major = parts.next()?.trim().parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").trim().parse::<u64>().unwrap_or(0);
    let patch = parts.next().unwrap_or("0").trim().parse::<u64>().unwrap_or(0);
    Some((major, minor, patch))
}

/// Whether `have` satisfies `need`. `None` on either side means satisfied.
fn version_met(have: Option<(u64, u64, u64)>, need: Option<(u64, u64, u64)>) -> bool {
    match (have, need) {
        (Some(have), Some(need)) => have >= need,
        _ => true,
    }
}

fn normalise_locale_text(raw: &Value) -> Option<Value> {
    match raw {
        Value::String(text) if !text.trim().is_empty() => Some(json!(text)),
        Value::Object(map) => {
            let mut out = Map::new();
            for (locale, value) in map {
                if let Some(text) = value.as_str().filter(|text| !text.trim().is_empty()) {
                    out.insert(locale.clone(), json!(text));
                }
            }
            (!out.is_empty()).then_some(Value::Object(out))
        }
        _ => None,
    }
}

fn normalise_requires(raw: &Value, self_id: &str) -> Value {
    let empty = || json!({ "required": {}, "recommended": {} });
    let Some(root) = raw.as_object() else {
        return empty();
    };
    let mut levels = Map::new();
    for key in ["required", "recommended"] {
        let mut out = Map::new();
        match root.get(key) {
            None => {}
            Some(Value::Object(map)) => {
                for (dep, constraint) in map {
                    let Some(constraint) = constraint.as_str() else {
                        // §3.4: one malformed prerequisite entry invalidates the whole declaration.
                        return empty();
                    };
                    if dep.is_empty() || dep == self_id || !is_safe_plugin_id(dep) {
                        continue;
                    }
                    out.insert(dep.clone(), json!(constraint));
                }
            }
            Some(_) => return empty(),
        }
        levels.insert(key.into(), Value::Object(out));
    }
    Value::Object(levels)
}

fn normalise_settings(raw: &Value) -> Vec<Value> {
    let Some(items) = raw.as_array() else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in items {
        let Some(object) = item.as_object() else {
            continue;
        };
        let Some(key) = object
            .get("key")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|key| !key.is_empty())
        else {
            continue;
        };
        if !seen.insert(key.to_string()) {
            continue;
        }
        let kind = object.get("type").and_then(Value::as_str).unwrap_or("");
        if !matches!(kind, "switch" | "number" | "text" | "select") {
            continue;
        }
        let mut field = object.clone();
        field.insert(
            "label".into(),
            normalise_locale_text(object.get("label").unwrap_or(&Value::Null))
                .unwrap_or_else(|| json!(key)),
        );
        if let Some(hint) = object.get("hint").and_then(normalise_locale_text) {
            field.insert("hint".into(), hint);
        } else {
            field.remove("hint");
        }
        match kind {
            "select" => {
                let options: Vec<Value> = object
                    .get("options")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|option| {
                        let value = option.get("value")?.as_str()?.trim();
                        if value.is_empty() {
                            return None;
                        }
                        let mut clean = option.clone();
                        clean["label"] = normalise_locale_text(option.get("label").unwrap_or(&Value::Null))
                            .unwrap_or_else(|| json!(value));
                        Some(clean)
                    })
                    .collect();
                if options.is_empty() {
                    continue;
                }
                field.insert("options".into(), Value::Array(options));
            }
            "number" => {
                let mut min = object.get("min").and_then(Value::as_f64).unwrap_or(0.0);
                let mut max = object.get("max").and_then(Value::as_f64).unwrap_or(min);
                if max < min {
                    std::mem::swap(&mut min, &mut max);
                }
                let step = object
                    .get("step")
                    .and_then(Value::as_f64)
                    .filter(|step| *step > 0.0)
                    .unwrap_or(1.0);
                field.insert("min".into(), json!(min));
                field.insert("max".into(), json!(max));
                field.insert("step".into(), json!(step));
            }
            "text" => {
                let max_length = object
                    .get("maxLength")
                    .and_then(Value::as_u64)
                    .unwrap_or(64)
                    .clamp(1, 200);
                field.insert("maxLength".into(), json!(max_length));
                if let Some(placeholder) =
                    object.get("placeholder").and_then(normalise_locale_text)
                {
                    field.insert("placeholder".into(), placeholder);
                } else {
                    field.remove("placeholder");
                }
            }
            "switch" => {}
            _ => unreachable!(),
        }
        out.push(Value::Object(field));
    }
    out
}

/// Fill in the fields the UI reads, with the same defaults the JS normaliser used.
///
/// <p>`self_id` is needed for one thing: a plugin naming itself as its own prerequisite is ignored
/// on both levels, because a plugin that waits for itself when it is enabled is a deadlock
/// (spec §4.3, rule 1). The id is not known inside the descriptor, so it comes in from the caller —
/// which also means the filter survives an author renaming the plugin: the folder name is the truth.
///
/// 填出界面要读的字段，默认值与 JS 时期的 normaliser 一致。
///
/// <p>`self_id` 只为一件事：把自己写成自己前置的插件，两级里都忽略该项，因为一个在启用时等待自己的
/// 插件就是死锁（规范 §4.3 第 1 条）。`id` 不在描述符里，只能由调用方带进来——这同时意味着作者改名
/// 也躲不过这个过滤：目录名才是事实。
pub(crate) fn normalise(raw: &Value, self_id: &str) -> Value {
    let entry = raw["entry"].as_str().unwrap_or("");
    let description = normalise_description(&raw["description"]);
    let settings = normalise_settings(&raw["settings"]);
    let config_source = if raw["configSource"].as_str() == Some("none") {
        "none"
    } else {
        "client"
    };
    let bridge_tap = entry == BRIDGETAP_ENTRY;
    let has_config = config_source != "none" && (bridge_tap || !settings.is_empty());

    // A positive integer, or the baseline. Absent and malformed both read as 8 with no badge, which
    // is the compatibility path for descriptors written before the field existed (spec §3.4).
    // 正整数，否则退回基准。缺失与写坏都读成 8 且不挂徽标，这是给这个字段出现之前写的描述符留的兼容
    // 路径（规范 §3.4）。
    let java_version = raw["javaVersion"]
        .as_u64()
        .filter(|value| *value > 0 && *value <= 100)
        .unwrap_or(8);

    let launcher_version = raw["launcherVersion"]
        .as_str()
        .filter(|text| parse_version(text).is_some())
        .unwrap_or("");
    let clients: Vec<Value> = ["blc", "lc"]
        .into_iter()
        .filter(|wanted| {
            raw["clients"]
                .as_array()
                .map(|items| items.iter().any(|item| item.as_str() == Some(*wanted)))
                .unwrap_or(false)
        })
        .map(|client| json!(client))
        .collect();

    let requires = normalise_requires(&raw["requires"], self_id);

    json!({
        "name": raw["name"].as_str().unwrap_or(""),
        "version": raw["version"].as_str().unwrap_or(""),
        "clients": clients,
        "description": description,
        "runtime": raw["runtime"].as_str().unwrap_or("agent"),
        "configSource": config_source,
        "entry": entry,
        "settings": settings,
        "bridgeTap": bridge_tap,
        "hasConfig": has_config,
        "javaVersion": java_version,
        "launcherVersion": launcher_version,
        "requires": requires,
        // Bumped whenever the shape below changes. The fingerprint answers "did the jar change";
        // this answers "do I still know how to read what is in it" — and after an upgrade the first
        // is unchanged while the second is not.
        // 下面这个形状一变就加一。指纹回答的是"jar 变了吗"；这个回答的是"我还读得懂它里面的东西吗"
        // ——升级之后前者没变，后者变了。
        "cacheVersion": CACHE_VERSION
    })
}

/// `description` in the shape the renderer can resolve: a plain string, or a locale map.
///
/// <p>Spec §10.6 asks a descriptor to write the introduction in both languages, which means an object
/// keyed by locale; a string is still legal and means "this one sentence in every language". The two
/// shapes are handed to the renderer as they are — `localised()` in `i18n.js` owns the fallback chain,
/// and keeping the decision in one place is what stops the card and the detail page from answering
/// differently for the same plugin.
///
/// <p>Anything else degrades to "no description" rather than being passed through: an array, a number,
/// or an object whose every value is empty would otherwise reach the page as a value it has to guess
/// at, and the spec is explicit that a malformed map must not paint half a JSON blob on screen.
///
/// 渲染层能解析的 `description` 形状：纯字符串，或语言映射。
///
/// <p>规范 §10.6 要求描述符把介绍写成两门语言，也就是按语言键控的对象；字符串仍然合法，意思是
/// "每门语言都显示这一句"。两种形状原样交给渲染层——回退链由 `i18n.js` 里的 `localised()` 负责，
/// 把判定收在一处，正是卡片与详情页不会对同一个插件给出不同答案的原因。
///
/// <p>其余形状一律退化成"没有介绍"而不是照传：数组、数字、或者每个值都是空串的对象，否则会作为一个
/// 页面得去猜的值到达，而规范明确说过写坏的映射不能把半截 JSON 印到界面上。
fn normalise_description(raw: &Value) -> Value {
    match raw {
        Value::String(text) => json!(text),
        Value::Object(map) => {
            let mut out = Map::new();
            for (tag, text) in map {
                if let Some(text) = text.as_str() {
                    if !text.trim().is_empty() {
                        out.insert(tag.clone(), json!(text));
                    }
                }
            }
            if out.is_empty() {
                json!("")
            } else {
                Value::Object(out)
            }
        }
        _ => json!(""),
    }
}

/// What the dependency checks need to know about one plugin on disk.
///
/// <p>Three facts, and the spec fixes all three: *installed* is "folder present, descriptor readable
/// and exactly one jar in it" (§4.7 ②); *enabled* is `state.json.enabled === true` — not "field
/// absent", which is how a freshly imported plugin used to read as enabled by default; *name* is what
/// the toast prints, because naming the thing is the whole point of the message (§4 principle 3).
///
/// 依赖判定需要知道的一个插件在磁盘上的三件事。
///
/// <p>三条事实，规范里都定死了：*已安装* 是"目录在、描述符可读、目录里恰好一个 jar"（§4.7 ②）；
/// *已启用* 是 `state.json.enabled === true`——不是"字段缺失"，那正是刚导入的插件过去被当成默认启用的
/// 原因；*名称* 是 toast 要打印的东西，因为把东西叫出名字正是那条消息的全部意义（§4 第 3 条原则）。
struct DepInfo {
    name: String,
    installed: bool,
    enabled: bool,
}

fn describe(
    id: &str,
    descriptor: Option<Value>,
    error: &str,
    index: &std::collections::HashMap<String, DepInfo>,
) -> Value {
    let dir = plugin_dir(id);
    let state = read_json(&dir.join("state.json")).unwrap_or_else(|| json!({}));
    let empty = json!({});
    let descriptor = descriptor.unwrap_or_else(|| empty.clone());

    // Resolve each declared prerequisite against what is actually on disk, so the renderer never has
    // to cross-reference two lists and can never disagree with the gate: both read this one answer.
    // 把每个声明的前置对照磁盘上真实存在的东西解析一遍，渲染层不必交叉比对两张表，也不可能与门禁
    // 不一致：两边读的都是这一个答案。
    let resolve = |key: &str| -> Value {
        let mut out = serde_json::Map::new();
        if let Some(map) = descriptor["requires"][key].as_object() {
            for (dep, constraint) in map {
                let info = index.get(dep.as_str());
                out.insert(
                    dep.clone(),
                    json!({
                        "constraint": constraint.as_str().unwrap_or(""),
                        "name": info.map(|i| i.name.clone()).unwrap_or_else(|| dep.clone()),
                        "installed": info.map(|i| i.installed).unwrap_or(false),
                        "enabled": info.map(|i| i.enabled).unwrap_or(false)
                    }),
                );
            }
        }
        Value::Object(out)
    };

    // A card marker for "one of my required prerequisites is missing or switched off". Not a gate —
    // injection still happens; the point is telling "I turned that off yesterday" apart from
    // "it broke by itself" (spec §4.9).
    // 卡片上的标记："我的某个必要前置缺失或被关掉了"。不是门禁——注入照旧；它的意义是把"我昨天把它
    // 关了"和"它自己坏了"分开（规范 §4.9）。
    let dependency_warning = descriptor["requires"]["required"]
        .as_object()
        .map(|map| {
            map.keys().any(|dep| {
                index
                    .get(dep.as_str())
                    .map(|info| !info.installed || !info.enabled)
                    .unwrap_or(true)
            })
        })
        .unwrap_or(false);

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
        "javaVersion": descriptor["javaVersion"],
        "launcherVersion": descriptor["launcherVersion"],
        "requires": {
            "required": resolve("required"),
            "recommended": resolve("recommended")
        },
        "dependencyWarning": dependency_warning,
        "broken": !error.is_empty(),
        "error": error,
        "enabled": state["enabled"].as_bool() != Some(false)
    })
}

pub fn list() -> Value {
    let root = root();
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

    // Two passes. The first reads every folder and works out what is on it; the second can then
    // answer "is my prerequisite installed and enabled" for any id, including one that sorts later
    // in the directory listing. A single pass would make the answer depend on folder name order,
    // which is exactly the kind of thing that works until it does not.
    // 两遍。第一遍把每个目录读一遍并算出里面有什么；第二遍就能对任意 id 回答"我的前置装了没有、
    // 启用了没有"，包括在目录顺序里排在后面的那个。只走一遍会让答案取决于目录名字母序，而这正是那种
    // "一直没事、直到有事"的东西。
    struct Row {
        id: String,
        descriptor: Option<Value>,
        error: String,
        installed: bool,
        enabled: bool,
        name: String,
    }

    let mut rows: Vec<Row> = Vec::new();

    for dir in dirs {
        let id = dir.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
        let descriptor_file = dir.join("plugin.json");
        let jars = jars_in(&dir);
        let jar = (jars.len() == 1).then(|| jars[0].clone());
        let cached = read_json(&descriptor_file);
        let mut error = String::new();
        let mut descriptor: Option<Value> = None;

        // Both tests, not just the fingerprint. A cache written by an older build has the right
        // fingerprint and the wrong shape, so trusting it makes every newly added field read as
        // absent — for every user who upgrades, until they delete files by hand.
        // 两个都要，不能只看指纹。旧版本写的缓存指纹是对的、形状是错的，信了它就等于让每个新加的字段
        // 读成缺失——对每一个升级上来的用户，直到他手动删文件为止。
        let fresh = match (&cached, &jar) {
            (Some(cache), Some(jar)) => {
                cache["source"].as_str() == Some(fingerprint(jar).as_str())
                    && cache["cacheVersion"].as_u64() == Some(CACHE_VERSION)
            }
            _ => false,
        };

        if fresh {
            descriptor = cached.as_ref().map(|cache| normalise(cache, &id));
        } else if let Some(jar) = &jar {
            match descriptor_from_jar(jar) {
                Ok(raw) => {
                    let normalised = normalise(&raw, &id);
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
        } else if jars.len() > 1 {
            error = "more than one .jar in the plugin folder".into();
        } else if let Some(cache) = &cached {
            descriptor = Some(normalise(cache, &id));
        } else {
            error = "no .jar in the plugin folder".into();
        }

        let state = read_json(&dir.join("state.json")).unwrap_or_else(|| json!({}));
        let name = descriptor
            .as_ref()
            .and_then(|d| d["name"].as_str())
            .filter(|n| !n.is_empty())
            .unwrap_or(&id)
            .to_string();

        rows.push(Row {
            id,
            descriptor,
            error,
            installed: jar.is_some(),
            // Same expression `describe` uses. A missing field reads as enabled, which is what every
            // state file written by `import` says anyway; two different readings of one file is how
            // "the list says enabled but the gate says disabled" gets invented.
            // 与 `describe` 用同一个表达式。字段缺失读成启用——`import` 写出的每个 state 文件本来也都
            // 这么写；同一个文件两种读法，正是"列表说启用、门禁说未启用"这类矛盾的来源。
            enabled: state["enabled"].as_bool() != Some(false),
            name,
        });
    }

    let index: std::collections::HashMap<String, DepInfo> = rows
        .iter()
        .map(|row| {
            (
                row.id.clone(),
                DepInfo {
                    name: row.name.clone(),
                    // "Installed" is folder + readable descriptor + a jar — the same predicate that
                    // decides whether the plugin shows up at all, deliberately not a second one.
                    // "已安装"是目录 + 可读描述符 + 一个 jar——与"这个插件会不会出现在列表里"同一个判据，
                    // 刻意不另起一套。
                    installed: row.error.is_empty() && row.installed,
                    enabled: row.enabled,
                },
            )
        })
        .collect();

    let mut plugins: Vec<Value> = rows
        .into_iter()
        .map(|row| describe(&row.id, row.descriptor, &row.error, &index))
        .collect();

    plugins.sort_by(|a, b| {
        a["name"]
            .as_str()
            .unwrap_or("")
            .to_lowercase()
            .cmp(&b["name"].as_str().unwrap_or("").to_lowercase())
    });
    json!({ "root": root.to_string_lossy(), "plugins": plugins })
}

/// Why an enable was refused. Every variant maps to one toast and one `code` the renderer translates.
///
/// 一次启用被拒的原因。每个分支对应一条 toast 和一个渲染层翻译的 `code`。
enum Refusal {
    NotFound,
    LauncherTooOld { need: String, have: String },
    MissingRequired { missing: Vec<String> },
    Cycle,
    CascadeFailed { dependency: String, reason: Box<Refusal> },
}

/// The refusal at the bottom of a cascade chain.
///
/// <p>`CascadeFailed` wraps the reason its prerequisite was refused, and that reason may itself be a
/// `CascadeFailed`. Only the innermost one is actionable, so only that one is reported.
///
/// 级联链条最底下的那个拒绝。
///
/// <p>`CascadeFailed` 包着它的前置被拒的原因，而那个原因本身可能又是一个 `CascadeFailed`。只有最里层
/// 那一个是可行动的，所以也只报那一个。
fn root_cause(refusal: &Refusal) -> &Refusal {
    match refusal {
        Refusal::CascadeFailed { reason, .. } => root_cause(reason),
        other => other,
    }
}

fn refusal_json(refusal: Refusal) -> Value {
    match refusal {
        Refusal::NotFound => json!({ "ok": false, "code": "not-found" }),
        Refusal::LauncherTooOld { need, have } => {
            json!({ "ok": false, "code": "launcher-too-old", "need": need, "have": have })
        }
        Refusal::MissingRequired { missing } => {
            json!({ "ok": false, "code": "missing-required", "missing": missing })
        }
        Refusal::Cycle => json!({ "ok": false, "code": "cycle" }),
        // One level only, deliberately. The chain can be three deep, but the sentence the user needs
        // names the prerequisite they can see on the card plus the reason it would not start; a
        // nested translation of the whole chain is unreadable in a toast.
        // 刻意只展开一层。链条可能有三层深，但用户需要的那句话是"卡片上看得见的那个前置 + 它起不来的
        // 原因"；把整条链翻译成嵌套句子，在一条 toast 里读不下去。
        Refusal::CascadeFailed { dependency, reason } => {
            let mut out = json!({ "ok": false, "code": "cascade-failed", "dependency": dependency });
            // Walk to the bottom, not one level. An A -> B -> C cycle arrives here as
            // CascadeFailed(B, CascadeFailed(C, Cycle)), and reporting the middle wrapper as "failed"
            // throws away the only fact that explains the refusal.
            // 要走到最底下，而不是一层。A -> B -> C 的环到达这里是
            // CascadeFailed(B, CascadeFailed(C, Cycle))，把中间那层壳报成 "failed" 会丢掉唯一能解释
            // 这次拒绝的事实。
            match root_cause(&reason) {
                Refusal::MissingRequired { missing } => {
                    out["detail"] = json!("missing-required");
                    out["missing"] = json!(missing);
                }
                Refusal::LauncherTooOld { need, have } => {
                    out["detail"] = json!("launcher-too-old");
                    out["need"] = json!(need);
                    out["have"] = json!(have);
                }
                Refusal::Cycle => out["detail"] = json!("cycle"),
                _ => out["detail"] = json!("failed"),
            }
            out
        }
    }
}

/// Walk the gate for one plugin, pulling its required prerequisites in ahead of it.
///
/// <p>Two sets, not one. `visiting` is the recursion stack and exists to catch a cycle; `done` is
/// "already settled in this operation" and exists so that two dependents sharing one prerequisite do
/// not make the second one look like a cycle. Merging them produces a false `Cycle` the moment a
/// diamond appears — A requires C, B requires C, A is enabled first.
///
/// <p>`order` comes back in dependency order because a plugin is pushed only after its prerequisites
/// have been walked, which is also the order the state files must be written in: if the process dies
/// halfway, the plugins that did get written are a valid prefix, never a dependent without its base.
///
/// 走一个插件的门禁，并把它的必要前置先拉进来。
///
/// <p>两个集合，不是一个。`visiting` 是递归栈，用来抓环；`done` 是"本次操作里已经定了"，用来避免
/// 两个依赖同一个前置的插件让第二个看起来像环。把两者合并，一旦出现菱形就会假报 `Cycle`——A 需要 C、
/// B 需要 C，先启用 A。
///
/// <p>`order` 回来时是依赖序，因为插件只在它的前置走完之后才被推入；这也正是 state 文件必须的写入
/// 顺序：进程如果写到一半死掉，已经写下的那些是一个合法前缀，绝不会出现有依赖没底座。
fn gate_enable(
    id: &str,
    listing: &Value,
    launcher: Option<(u64, u64, u64)>,
    visiting: &mut std::collections::HashSet<String>,
    done: &mut std::collections::HashSet<String>,
    order: &mut Vec<String>,
) -> Result<(), Refusal> {
    if done.contains(id) {
        return Ok(());
    }
    if !visiting.insert(id.to_string()) {
        return Err(Refusal::Cycle);
    }

    let plugin = listing["plugins"]
        .as_array()
        .and_then(|all| all.iter().find(|p| p["id"].as_str() == Some(id)))
        .cloned()
        .ok_or(Refusal::NotFound)?;

    // ① Required launcher version first: it makes the plugin unable to run at all, which is harder
    // than a missing prerequisite, and it must not be reported as one.
    // ① 先查启动器版本：它会让插件根本跑不起来，比缺前置更硬，也不能被报成缺前置。
    let need_text = plugin["launcherVersion"].as_str().unwrap_or("");
    if let (Some(need), Some(have)) = (parse_version(need_text), launcher) {
        if have < need {
            visiting.remove(id);
            return Err(Refusal::LauncherTooOld {
                need: need_text.trim_start_matches(['>', '=', ' ']).to_string(),
                have: format!("{}.{}.{}", have.0, have.1, have.2),
            });
        }
    }

    let required = plugin["requires"]["required"]
        .as_object()
        .cloned()
        .unwrap_or_default();

    // ② Every required prerequisite must be installed before anything is written. Collected in one
    // pass so the toast can name all of them, not just the first.
    // ② 在写入任何东西之前，每一个必要前置都必须已安装。一次收集完，好让 toast 把它们全叫出来，
    // 而不是只说第一个。
    let mut missing: Vec<String> = Vec::new();
    for (dep, info) in &required {
        if !info["installed"].as_bool().unwrap_or(false) {
            missing.push(
                info["name"]
                    .as_str()
                    .filter(|n| !n.is_empty())
                    .unwrap_or(dep)
                    .to_string(),
            );
        }
    }
    if !missing.is_empty() {
        visiting.remove(id);
        return Err(Refusal::MissingRequired { missing });
    }

    // Cascade: any required prerequisite that is installed but switched off is enabled first, and
    // its own gate runs on the way — that is what makes the three-deep case work.
    // 级联：已安装但没启用的必要前置先启用，走的是它自己的门禁——三层深的情况就是这么成立的。
    for (dep, info) in &required {
        if info["enabled"].as_bool().unwrap_or(false) {
            continue;
        }
        let label = info["name"]
            .as_str()
            .filter(|n| !n.is_empty())
            .unwrap_or(dep)
            .to_string();
        if let Err(reason) = gate_enable(dep, listing, launcher, visiting, done, order) {
            visiting.remove(id);
            return Err(Refusal::CascadeFailed { dependency: label, reason: Box::new(reason) });
        }
    }

    visiting.remove(id);
    done.insert(id.to_string());
    order.push(id.to_string());
    Ok(())
}

fn write_enabled(id: &str, enabled: bool) -> Result<(), String> {
    let dir = plugin_dir(id);
    let mut state = read_json(&dir.join("state.json")).unwrap_or_else(|| json!({}));
    if let Some(map) = state.as_object_mut() {
        map.insert("enabled".into(), json!(enabled));
    }
    fs::write(dir.join("state.json"), serde_json::to_string(&state).unwrap_or_default())
        .map_err(|error| error.to_string())
}

/// Flip a plugin's switch.
///
/// <p>Disabling is unconditional and does not cascade — switching a prerequisite off leaves its
/// dependents enabled but marked (§4.9), because a user pausing one thing should not silently lose a
/// row of switches.
///
/// <p>Enabling runs the gate of §4.7 in a fixed order and writes nothing until the whole walk has
/// passed. That is not fastidiousness: a partial write is what turns "it refused to enable" into
/// "it enabled three of four and now nothing starts".
///
/// 拨动一个插件的开关。
///
/// <p>禁用是无条件的，也不级联——关掉一个前置，依赖它的插件保持启用但被标记（§4.9），因为用户暂停
/// 一件事不该悄悄丢掉一排开关。
///
/// <p>启用按 §4.7 的固定顺序跑门禁，而且整趟走通之前不写任何东西。这不是洁癖：写到一半，正是把
/// "它拒绝启用"变成"它启用了四个里的三个、现在什么都起不来"的原因。
pub fn set_enabled(id: &str, enabled: bool, launcher_version: &str) -> Value {
    if !is_safe_plugin_id(id) {
        return json!({ "ok": false, "code": "invalid-id", "error": "invalid plugin id" });
    }
    if !enabled {
        return match write_enabled(id, false) {
            Ok(_) => {
                crate::sys::log(&format!("disabled plugin {id}"));
                json!({ "ok": true })
            }
            Err(error) => json!({ "ok": false, "code": "write-failed", "error": error }),
        };
    }

    let listing = list();
    let launcher = parse_version(launcher_version);
    let mut visiting = std::collections::HashSet::new();
    let mut done = std::collections::HashSet::new();
    let mut order: Vec<String> = Vec::new();

    if let Err(refusal) = gate_enable(id, &listing, launcher, &mut visiting, &mut done, &mut order) {
        // Nothing has been written at this point, so the switch springing back needs no rollback.
        // 此刻一个字节都没写过，所以开关弹回不需要回滚。
        return refusal_json(refusal);
    }

    for step in &order {
        if let Err(error) = write_enabled(step, true) {
            return json!({ "ok": false, "code": "write-failed", "error": error });
        }
        let detail = if step == id {
            "enabled".to_string()
        } else {
            format!("enabled as required prerequisite of {id}")
        };
        crate::sys::log(&format!("enable {step}: ok ({detail})"));
    }

    // Recommended prerequisites are reported, never blocking. Counted from the same listing the gate
    // used, so the message cannot disagree with the card.
    // 推荐前置只报告，从不阻断。从门禁用的同一份列举里数出来，消息不可能和卡片不一致。
    let missing_recommended: Vec<String> = listing["plugins"]
        .as_array()
        .and_then(|all| all.iter().find(|p| p["id"].as_str() == Some(id)))
        .and_then(|plugin| plugin["requires"]["recommended"].as_object().cloned())
        .map(|map| {
            map.iter()
                .filter(|(_, info)| !info["installed"].as_bool().unwrap_or(false))
                .map(|(dep, info)| {
                    info["name"]
                        .as_str()
                        .filter(|n| !n.is_empty())
                        .unwrap_or(dep)
                        .to_string()
                })
                .collect()
        })
        .unwrap_or_default();

    let cascaded: Vec<String> = order.iter().filter(|step| step.as_str() != id).cloned().collect();

    json!({
        "ok": true,
        "cascaded": cascaded,
        "missingRecommended": missing_recommended
    })
}

pub fn remove(id: &str) -> Value {
    let Some(dir) = plugin_dir_checked(id) else {
        return json!({ "ok": false, "code": "invalid-id", "error": "invalid plugin id" });
    };
    match fs::remove_dir_all(&dir) {
        Ok(_) => {
            crate::sys::log(&format!("removed plugin {id}"));
            json!({ "ok": true })
        }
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
    if !is_safe_plugin_id(id) {
        return json!({
            "id": id,
            "fields": [],
            "values": {},
            "path": "",
            "exists": false,
            "hasConfig": false,
            "reason": "invalid-id"
        });
    }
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
        // Action rows are buttons, not settings: `hudJoystick` opens the HUD panel, `modPath` shows
        // where the config file is. Giving them a value means writing `modPath=` into the user's file
        // on the next save — a key this plugin does not own, which then travels with every write.
        // 动作行是按钮，不是设置：`hudJoystick` 打开 HUD 面板，`modPath` 显示配置文件在哪。给它们一个值，
        // 下一次保存就会往用户的文件里写 `modPath=`——一个这个插件并不拥有的键，之后每次写入都带着它走。
        if key.is_empty() || field["type"].as_str() == Some("action") {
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
    if !is_safe_plugin_id(id) {
        return json!({ "ok": false, "code": "invalid-id", "error": "invalid plugin id" });
    }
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
    let mut ignored_keys: Vec<String> = Vec::new();
    if let Some(patch) = patch.as_object() {
        for (key, raw) in patch {
            let Some(field) = fields.iter().find(|field| field["key"].as_str() == Some(key)) else {
                ignored_keys.push(key.clone());
                continue;
            };
            match crate::state::coerce(field, raw) {
                Ok(value) => updates.push((key.clone(), value)),
                Err(error) => return json!({ "ok": false, "error": error }),
            }
        }
    }

    // `showLogTab` was declared here until it moved to the launcher's own settings. A file that still
    // carries it is a file with a key nothing reads — so the next save that touches this file is the
    // one that retires it. Written out of the map rather than in a separate pass: one write, one story.
    // `showLogTab` 在搬到启动器自己的设置之前是声明在这里的。仍然带着它的文件里有一个没人读的键，所以
    // 下一次保存就是把它退掉的那一次。直接从映射里删，而不是另起一遍：写一次、一条因果。
    map.remove("showLogTab");

    // Every declared default goes in first, so the file is complete the first time it is written
    // instead of filling in as the user clicks around.
    // 先把声明的默认值全部铺上，文件第一次写出来就是完整的，而不是随用户乱点慢慢补齐。
    for field in &fields {
        if field["type"].as_str() == Some("action") {
            // A button is not a setting. Older builds wrote `hudJoystick=` here; carrying it forward
            // would keep a key the plugin never reads in the user's file forever.
            // 按钮不是设置。旧构建在这里写过 `hudJoystick=`；继续带着它，等于让一个插件从不读的键永远
            // 留在用户文件里。
            if let Some(key) = field["key"].as_str() {
                map.remove(key);
            }
            continue;
        }
        if let Some(key) = field["key"].as_str() {
            map.entry(key.to_string())
                .or_insert_with(|| json!(crate::state::default_of(field)));
        }
    }
    let updated_count = updates.len();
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
        Ok(_) => {
            crate::sys::log(&format!(
                "config updated for {id} ({updated_count} field(s), {} ignored)",
                ignored_keys.len()
            ));
            json!({
                "ok": true,
                "values": map,
                "path": path.to_string_lossy(),
                "ignoredKeys": ignored_keys
            })
        }
        Err(error) => json!({ "ok": false, "error": error.to_string() }),
    }
}

/* ── Import ──────────────────────────────────────────────── */

/// Suffix a jar is renamed to while it waits to be deleted.
///
/// <p>It has to stop looking like a jar in between: the injector takes the first `*.jar` in the
/// folder, and a tombstone that still ended in `.jar` would be exactly the second version this whole
/// routine exists to prevent.
///
/// 一个 jar 在等着被删除时被改名成的后缀。
///
/// <p>这段时间里它必须不再像 jar：注入器取目录里的第一个 `*.jar`，而一块扩展名仍以 `.jar` 结尾的
/// 墓碑，正好就是这套逻辑存在的意义——第二个版本。
const TOMBSTONE: &str = ".replaced";

/// Put `source` into `dir` as the only jar there. Answers the path it landed on.
///
/// <p>Import is a replacement, not an addition. A plugin's folder is keyed by its id, so a second jar
/// in it is never a second plugin — it is a stale build of the same one, and the injector takes
/// whichever `*.jar` the directory listing returns first. That is how a downgrade and an upgrade both
/// ended up as "some version, decided by the filesystem". So the old jars leave.
///
/// <p>The order matters, and it is the opposite of "delete, then copy": the new bytes are copied into
/// the folder under a name that is not a jar, the old jars are renamed out of the way, and only then
/// does the new file get its real name. Every step can fail without losing anything:
///
/// * copy fails → the folder is untouched; the half-written temp is removed.
/// * an old jar cannot be renamed (the game has it open) → the ones already moved are moved back,
///   the temp is removed, and the caller is told which file is stuck. The plugin keeps working on
///   the build it had.
/// * the final rename fails → same rollback.
///
/// 把 `source` 放进 `dir`，并成为里面唯一的 jar。返回它落到的路径。
///
/// <p>导入是替换，不是追加。插件的目录按 id 命名，所以里面第二个 jar 永远不是第二个插件——它是同一个
/// 插件的旧构建，而注入器取目录列举里碰巧排在前面的那个 `*.jar`。这正是"升级和降级都变成某个版本、
/// 由文件系统决定是哪个"的来路。所以旧 jar 得走。
///
/// <p>顺序很重要，而且和"先删再拷"正相反：新字节先以不像 jar 的名字复制进目录，旧 jar 被改名挪开，
/// 最后新文件才拿到它的真名。每一步失败都不丢东西：
///
/// * 复制失败 → 目录一个字节没变，写了一半的临时文件被删掉。
/// * 某个旧 jar 改不了名（游戏开着它）→ 已经挪开的挪回去，临时文件删掉，并告诉调用方是哪个文件卡住了。
///   插件继续用它原来那个构建，照常工作。
/// * 最后那步改名失败 → 同样回滚。
fn replace_jars(source: &Path, dir: &Path) -> Result<PathBuf, String> {
    let Some(name) = source.file_name().filter(|name| !name.is_empty()) else {
        return Err("that file has no name".into());
    };
    let target = dir.join(name);

    // Leftovers from a run that could not finish its cleanup. Not jars, so nothing is broken while
    // they sit there — but they would block the rename below on an old Windows.
    // 上一次没能收尾时留下的东西。它们不是 jar，放着也不坏事——但在老 Windows 上会挡住下面的改名。
    sweep_tombstones(dir);

    let staging = dir.join(format!(
        ".import-{}-{}.part",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    if let Err(error) = fs::copy(source, &staging) {
        let _ = fs::remove_file(&staging);
        return Err(format!("cannot copy the jar: {error}"));
    }

    // Old jars are moved aside rather than deleted: a rename either works or leaves the file exactly
    // where it was, which is what makes the rollback below exact.
    // 旧 jar 是挪开而不是删掉：改名要么成功、要么文件原地不动，这才是下面那个回滚能精确还原的原因。
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    for old in jars_in(dir) {
        let grave = old.with_file_name(format!(
            "{}{TOMBSTONE}",
            old.file_name().unwrap_or_default().to_string_lossy()
        ));
        if let Err(error) = fs::rename(&old, &grave) {
            restore(&moved);
            let _ = fs::remove_file(&staging);
            // "in use" is the case worth naming: it means the game is running with this build loaded,
            // and the answer is "close the game and try again", not "your plugin is broken".
            // "in use" 是值得点名的那种：意思是游戏正开着、还加载着这个构建，答案是"关掉游戏再试"，
            // 而不是"你的插件坏了"。
            return Err(format!("in use: {} ({error})", old.display()));
        }
        moved.push((old, grave));
    }

    if let Err(error) = fs::rename(&staging, &target) {
        restore(&moved);
        let _ = fs::remove_file(&staging);
        return Err(format!("cannot place the jar: {error}"));
    }

    // Best effort: a tombstone that will not delete is not a jar any more, so it cannot be injected,
    // and the next import sweeps it.
    // 尽力而为：删不掉的墓碑已经不是 jar，注入不到它，下一次导入会把它扫掉。
    for (_, grave) in &moved {
        let _ = fs::remove_file(grave);
    }
    Ok(target)
}

/// Move every renamed jar back where it was, newest first. Failures are ignored on purpose: this runs
/// while another error is already on its way out, and there is nothing useful to add to it.
///
/// 把每个改过名的 jar 挪回原位，从最后一个开始。失败是有意忽略的：这里已经在往外报另一个错，
/// 再叠一句没有用处。
fn restore(moved: &[(PathBuf, PathBuf)]) {
    for (original, grave) in moved.iter().rev() {
        let _ = fs::rename(grave, original);
    }
}

fn sweep_tombstones(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if name.ends_with(TOMBSTONE) || (name.starts_with(".import-") && name.ends_with(".part")) {
            let _ = fs::remove_file(&path);
        }
    }
}

/// Copy a jar into the store, replacing whatever build of the same plugin was there.
///
/// The id comes from the descriptor (`id`, then the file stem) and is sanitised, because it becomes a
/// directory name. A jar whose descriptor cannot be read is refused here — installing it would only
/// produce a "broken plugin" row that the user cannot do anything with.
///
/// 把一个 jar 复制进仓库，替换掉同一个插件原有的那个构建。
///
/// id 取自描述符（先看 `id`，再看文件名），并做净化，因为它会变成目录名。描述符读不出来的 jar 在
/// 这里就拒绝——装进去只会得到一行"损坏插件"，用户拿它没有任何办法。
fn installed_plugin(id: &str) -> bool {
    let Some(dir) = plugin_dir_checked(id) else {
        return false;
    };
    find_jar(&dir)
        .and_then(|jar| descriptor_from_jar(&jar).ok())
        .is_some()
}

fn missing_required_prerequisites(descriptor: &Value, self_id: &str) -> Vec<String> {
    descriptor["requires"]["required"]
        .as_object()
        .map(|required| {
            required
                .keys()
                .filter(|dep| dep.as_str() != self_id && !installed_plugin(dep))
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_millis() as u64)
        .unwrap_or(0)
}

pub fn import(source: &Path) -> Value {
    let jar = if source.is_dir() {
        let jars = jars_in(source);
        if jars.len() != 1 {
            return json!({
                "ok": false,
                "code": "not-a-file",
                "error": "a plugin folder must contain exactly one .jar"
            });
        }
        jars[0].clone()
    } else {
        source.to_path_buf()
    };
    let raw = match descriptor_from_jar_checked(&jar) {
        Ok(raw) => raw,
        Err((code, error)) => return json!({ "ok": false, "code": code, "error": error }),
    };
    let id = plugin_id(&raw, &jar);

    let dir = plugin_dir(&id);
    if fs::create_dir_all(&dir).is_err() {
        return json!({ "ok": false, "error": "cannot create the plugin folder" });
    }
    // One jar per folder, whichever way the version moved. The folder *is* the identity here: it was
    // chosen by the descriptor's id, so nothing outside it is touched.
    // 一个目录一个 jar，不管版本是往上还是往下走。目录*就是*这里的身份：它由描述符的 id 决定，
    // 所以目录之外的东西一律不碰。
    let target = match replace_jars(&jar, &dir) {
        Ok(target) => target,
        Err(error) => return json!({ "ok": false, "code": "failed", "error": error }),
    };
    let _ = fs::create_dir_all(dir.join("data"));
    let _ = fs::create_dir_all(dir.join("logs"));
    let mut cache = normalise(&raw, &id);
    if let Some(map) = cache.as_object_mut() {
        map.insert("id".into(), json!(id));
        map.insert("source".into(), json!(fingerprint(&target)));
    }
    if fs::write(
        dir.join("plugin.json"),
        serde_json::to_string_pretty(&cache).unwrap_or_default(),
    )
    .is_err()
    {
        return json!({ "ok": false, "code": "failed", "error": "cannot write the plugin descriptor cache" });
    }
    let state_path = dir.join("state.json");
    let fresh = !state_path.exists();
    let mut state = read_json(&state_path)
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default();
    if fresh {
        state.insert(
            "enabled".into(),
            json!(missing_required_prerequisites(&cache, &id).is_empty()),
        );
        state.insert("importedAt".into(), json!(now_millis()));
    } else if !state.contains_key("enabled") {
        // Old state files predate the explicit enabled field; keep their historical enabled meaning.
        state.insert("enabled".into(), json!(true));
    }
    if !state.contains_key("importedAt") {
        state.insert("importedAt".into(), json!(now_millis()));
    }
    state.insert("source".into(), json!(fingerprint(&target)));
    if fs::write(
        &state_path,
        serde_json::to_string_pretty(&Value::Object(state)).unwrap_or_default(),
    )
    .is_err()
    {
        return json!({ "ok": false, "code": "failed", "error": "cannot write state.json" });
    }
    let version = raw["version"].as_str().unwrap_or("");
    crate::sys::log(&format!("imported {id} {version}"));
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
    std::env::temp_dir().join(format!("xelun-drop-{}", std::process::id()))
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
    let fallback = raw["name"]
        .as_str()
        .filter(|name| !name.trim().is_empty())
        .or_else(|| jar.file_stem().and_then(|s| s.to_str()))
        .unwrap_or("plugin");
    let safe: String = raw["id"]
        .as_str()
        .filter(|id| !id.trim().is_empty())
        .unwrap_or(fallback)
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '-' })
        .collect();
    let trimmed = safe.trim_matches('.');
    if trimmed.is_empty() {
        "plugin".into()
    } else if trimmed.len() > 128 {
        trimmed[..128].to_string()
    } else {
        trimmed.to_string()
    }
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
    let target = if jar.is_dir() {
        let jars = jars_in(jar);
        if jars.len() != 1 {
            return json!({
                "ok": false,
                "code": "not-a-file",
                "error": "a plugin folder must contain exactly one .jar"
            });
        }
        jars[0].clone()
    } else {
        jar.to_path_buf()
    };
    let jar = target.as_path();
    let raw = match descriptor_from_jar_checked(jar) {
        Ok(raw) => raw,
        Err((code, error)) => return json!({ "ok": false, "code": code, "error": error }),
    };
    // The id first: `normalise` needs it to drop a plugin that names itself as its own prerequisite,
    // and the id may come from the jar filename when the descriptor has none.
    // 先算 id：`normalise` 需要它来丢掉"把自己写成自己前置"的那一项，而描述符没写 id 时它来自 jar 文件名。
    let id = plugin_id(&raw, jar);
    let info = normalise(&raw, &id);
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
        return json!({ "ok": false, "code": "not-jar", "error": "only .jar plugins can be imported" });
    }
    let Some(bytes) = decode_base64(base64_data) else {
        return json!({ "ok": false, "error": "the dropped file could not be read" });
    };
    if bytes.len() > 64 * 1024 * 1024 {
        return json!({ "ok": false, "code": "too-large", "error": "that file is too large for a plugin" });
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
pub fn injectable() -> Vec<Value> {
    list()["plugins"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|plugin| {
            plugin["enabled"].as_bool() == Some(true)
                && plugin["runtime"].as_str() == Some("agent")
                && plugin["broken"].as_bool() != Some(true)
                && plugin["dir"]
                    .as_str()
                    .map(|dir| find_jar(Path::new(dir)).is_some())
                    .unwrap_or(false)
        })
        .cloned()
        .collect()
}

pub fn has_injectable() -> bool {
    !injectable().is_empty()
}

pub fn active_agent_jar() -> Option<PathBuf> {
    for plugin in injectable() {
        if let Some(jar) = plugin["dir"].as_str().and_then(|dir| find_jar(Path::new(dir))) {
            return Some(jar);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A string is the pre-§10.6 form and must survive untouched: plugins written before the field
    /// could be a map still have to render their introduction.
    /// 字符串是 §10.6 之前的写法，必须原样活下来：在描述符能写映射之前写的插件，介绍仍然要能显示。
    #[test]
    fn a_plain_description_is_passed_through() {
        let raw = json!("Draws a stamina ring.");
        assert_eq!(normalise_description(&raw), json!("Draws a stamina ring."));
    }

    /// Both languages reach the renderer. The launcher does not pick one here — `localised()` does,
    /// because only the page knows which locale is in effect.
    /// 两门语言都要到达渲染层。启动器不在这里选——由 `localised()` 选，因为只有页面知道当前生效的是哪门语言。
    #[test]
    fn a_locale_map_keeps_both_languages() {
        let raw = json!({
            "zh-CN": "在准星旁画一圈体力环。",
            "en": "Draws a stamina ring next to the crosshair."
        });
        let out = normalise_description(&raw);
        assert_eq!(out["zh-CN"], json!("在准星旁画一圈体力环。"));
        assert_eq!(out["en"], json!("Draws a stamina ring next to the crosshair."));
    }

    /// An entry that is not a string, or is blank, must not reach the page: the renderer filters by
    /// `typeof text === 'string' && text.trim() !== ''` anyway, but dropping them here means a map
    /// that is entirely blank reads as "no description" instead of as a description nobody can read.
    /// 不是字符串或者空白的条目不能到达页面：渲染层本来就会按 `typeof text === 'string'` 过滤，但在这里丢掉
    /// 意味着整张映射都是空白时读成"没有介绍"，而不是一段没人看得懂的介绍。
    #[test]
    fn blank_and_non_string_entries_are_dropped() {
        let raw = json!({ "zh-CN": "  ", "en": "", "de": 7, "fr": null });
        assert_eq!(normalise_description(&raw), json!(""));

        let mixed = json!({ "zh-CN": "有内容", "en": 7 });
        let out = normalise_description(&mixed);
        assert_eq!(out.as_object().unwrap().len(), 1);
        assert_eq!(out["zh-CN"], json!("有内容"));
    }

    /// A shape nobody asked for — array, number, null — reads as "no description". Passing it through
    /// would hand the page something it has to guess at.
    /// 没人要求的形状——数组、数字、null——读成"没有介绍"。照传等于把一个页面得去猜的东西交过去。
    #[test]
    fn a_malformed_description_reads_as_absent() {
        assert_eq!(normalise_description(&json!(["a", "b"])), json!(""));
        assert_eq!(normalise_description(&json!(42)), json!(""));
        assert_eq!(normalise_description(&Value::Null), json!(""));
    }

    /// `normalise` is the only door the descriptor goes through, so the field has to come out of it
    /// as the map the renderer expects — not as the empty string a plain `as_str()` would produce.
    /// `normalise` 是描述符唯一的门，所以这个字段必须以渲染层期待的映射出来——而不是 `as_str()` 给出的空串。
    #[test]
    fn normalise_carries_the_locale_map_out() {
        let raw = json!({
            "id": "stamina",
            "name": "Stamina Bar",
            "version": "0.4.1",
            "entry": "com.example.stamina.Agent",
            "description": { "zh-CN": "体力环。", "en": "A stamina ring." }
        });
        let out = normalise(&raw, "stamina");
        assert_eq!(out["description"]["en"], json!("A stamina ring."));
        assert_eq!(out["cacheVersion"], json!(CACHE_VERSION));
    }

    /// A plugin that names itself as its own prerequisite is a deadlock, and the filter has to survive
    /// a description becoming a map — the two are unrelated, which is exactly why one test pins both.
    /// 把自己写成自己前置的插件是死锁，而这个过滤必须在 description 变成映射之后依然成立——两者无关，
    /// 而这正是一测试同时钉住两者的理由。
    #[test]
    fn self_dependency_is_still_dropped() {
        let raw = json!({
            "id": "stamina",
            "name": "Stamina Bar",
            "entry": "com.example.stamina.Agent",
            "description": { "en": "A stamina ring." },
            "requires": { "required": { "stamina": ">=1.0.0", "bridgetap": ">=1.1.3" } }
        });
        let out = normalise(&raw, "stamina");
        let required = out["requires"]["required"].as_object().unwrap();
        assert!(!required.contains_key("stamina"));
        assert_eq!(required["bridgetap"], json!(">=1.1.3"));
    }

    fn scratch(tag: &str) -> PathBuf {
        let stamp = std::time::SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("xelun-import-{tag}-{stamp}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A downgrade and an upgrade are the same event: the folder keeps one jar, and it is the new one.
    ///
    /// <p>The assertion is on `jars_in`, not on `read_dir`, because that is what the injector and the
    /// list view see — a leftover `*.replaced` or `.part` file must not count as an installed build.
    ///
    /// 降级和升级是同一件事：目录里只留一个 jar，而且它是新的那个。
    ///
    /// <p>断言看的是 `jars_in` 而不是 `read_dir`，因为那才是注入器和列表页看到的东西——遗留的
    /// `*.replaced` 或 `.part` 文件不该被当成一个已安装的构建。
    #[test]
    fn a_second_import_replaces_the_first() {
        let dir = scratch("replace");
        let source = scratch("source");
        for (old, new) in [("demo-3.jar", "demo-2.jar"), ("demo-3.jar", "demo-4.jar")] {
            fs::write(dir.join(old), b"old build").unwrap();
            fs::write(dir.join("readme.txt"), b"not a plugin").unwrap();
            let incoming = source.join(new);
            fs::write(&incoming, new.as_bytes()).unwrap();

            let landed = replace_jars(&incoming, &dir).expect("replace");
            assert_eq!(landed, dir.join(new));
            assert_eq!(jars_in(&dir), vec![dir.join(new)], "exactly one jar, the new one");
            assert_eq!(fs::read(&landed).unwrap(), new.as_bytes());
            assert!(dir.join("readme.txt").exists(), "other files are not touched");

            let leftovers: Vec<String> = fs::read_dir(&dir)
                .unwrap()
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.contains(".replaced") || n.ends_with(".part"))
                .collect();
            assert!(leftovers.is_empty(), "cleanup left {leftovers:?}");
            fs::remove_file(&landed).unwrap();
        }
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&source);
    }

    /// A jar the game has open cannot be renamed, and the import has to fail *without* changing
    /// anything: the plugin keeps its working build, and no second version appears.
    ///
    /// <p>`share_mode(0)` is how the test stands in for the game — it denies every other handle access,
    /// so the rename fails exactly as it does against a loaded jar.
    ///
    /// 游戏开着的 jar 改不了名，而这次导入必须失败得*什么都没变*：插件保持它那个还能用的构建，
    /// 也不冒出第二个版本。
    ///
    /// <p>`share_mode(0)` 是测试用来扮演游戏的手法——它拒绝其他所有句柄，于是改名会像对着一个已加载的
    /// jar 那样失败。
    #[cfg(windows)]
    #[test]
    fn a_locked_build_is_left_alone() {
        use std::os::windows::fs::OpenOptionsExt;

        let dir = scratch("locked");
        let source = scratch("locked-src");
        let old = dir.join("demo-3.jar");
        fs::write(&old, b"old build").unwrap();
        let incoming = source.join("demo-4.jar");
        fs::write(&incoming, b"new build").unwrap();

        let mut held = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&old)
            .expect("open exclusively");

        let error = replace_jars(&incoming, &dir).expect_err("a locked jar must refuse");
        assert!(error.starts_with("in use: "), "unhelpful error: {error}");
        // Read back through the handle that holds the file — a fresh `fs::read` would be refused by
        // the very sharing mode that makes this test work.
        // 通过占着文件的那个句柄读回来——另开一个 `fs::read` 会被让这个测试成立的那种共享模式拒绝。
        let mut kept = Vec::new();
        held.read_to_end(&mut kept).unwrap();
        assert_eq!(kept, b"old build", "the old build is intact");
        assert_eq!(jars_in(&dir), vec![old], "no second version appeared");
        drop(held);

        // Once the handle is gone the same import goes through.
        assert!(replace_jars(&incoming, &dir).is_ok());
        assert_eq!(jars_in(&dir), vec![dir.join("demo-4.jar")]);

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&source);
    }

    #[test]
    fn descriptor_settings_are_normalised_by_the_public_schema() {
        let raw = json!({
            "settings": [
                {"key":"mode","type":"select","label":{"zh-CN":"模式","en":"Mode"},
                 "options":[{"value":"fast","label":"Fast"}]},
                {"key":"mode","type":"text","label":"duplicate"},
                {"key":"bad","type":"action"},
                {"key":"range","type":"number","label":"Range","min":10,"max":2,"step":5}
            ]
        });
        let fields = normalise_settings(&raw["settings"]);
        assert_eq!(fields.len(), 2);
        assert_eq!(fields[0]["key"], "mode");
        assert_eq!(fields[1]["min"], 2.0);
        assert_eq!(fields[1]["max"], 10.0);
    }

    #[test]
    fn malformed_requires_is_dropped_as_one_declaration() {
        let raw = json!({"required":{"good":">=1","bad":7}});
        assert_eq!(
            normalise_requires(&raw, "self"),
            json!({"required": {}, "recommended": {}})
        );
    }

    #[test]
    fn ids_that_escape_the_plugin_root_are_not_accepted_by_public_operations() {
        assert!(is_safe_plugin_id("bridgetap-replays"));
        assert!(!is_safe_plugin_id(".."));
        assert!(!is_safe_plugin_id("../outside"));
        assert!(!is_safe_plugin_id("nested/path"));
        assert_eq!(remove("../outside")["code"], "invalid-id");
        assert_eq!(set_enabled("../outside", true, "99.0.0")["code"], "invalid-id");
    }

    #[test]
    fn missing_id_falls_back_to_name_before_filename() {
        let jar = Path::new("totally-different-file-name.jar");
        assert_eq!(plugin_id(&json!({"name":"Stamina Bar"}), jar), "Stamina-Bar");
    }
}
