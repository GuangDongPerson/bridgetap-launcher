//! Launcher state: the two config surfaces (the launcher's own JSON, the client's properties file)
//! plus the field table and the language packs.
//!
//! Everything the old main process kept in `settings.js` / `i18n.js` lives here, and the shapes are
//! the ones the renderer already reads: `settings:read` must answer `{injector, mod}`, `mod` must
//! carry `fields`, `values`, `path`, `exists`, `source`, `paths`. Anything missing here shows up as a
//! blank settings page, not as an error.
//!
//! 启动器状态：两套配置（启动器自己的 JSON 与客户端的 properties 文件）、字段表、语言包。
//!
//! 旧主进程在 `settings.js` / `i18n.js` 里的东西都在这里，形状保持渲染层已经在读的那套：
//! `settings:read` 必须回答 `{injector, mod}`，`mod` 必须带 `fields`、`values`、`path`、`exists`、
//! `source`、`paths`。这里少一个，表现是设置页空白，而不是报错。

use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::{json, Map, Value};

use crate::assets;

/// Live launcher state. One instance, behind a mutex because worker threads (injection, update
/// check) read and write it while the UI thread does the same.
/// 活着的启动器状态。单实例，放在互斥锁后面：工作线程（注入、查更新）与界面线程都会读写它。
pub struct App {
    pub version: String,
    pub exe_dir: PathBuf,
    pub user_data: PathBuf,
    pub local: PathBuf,
    pub settings: Value,
    pub theme: String,
    pub language: String,
    pub mod_path: Option<PathBuf>,
    /// Which `presence.*` line the Discord card is currently showing. Kept so a language change can
    /// re-render the same line in the new language instead of waiting for the next phase event —
    /// without it the card sits in the old language until the next injection, which reads as "the
    /// setting did not work".
    /// 状态卡当前显示的是哪一条 `presence.*`。留着它，换语言时就能把同一行用新语言重画，而不必等下一次
    /// 阶段事件——否则卡片会停在旧语言直到下次注入，看起来就像"设置没生效"。
    pub presence_key: String,
    /// What the pre-rename data migration carried over, if anything. Reported once the log is up.
    /// 更名前的数据迁移搬过来了什么；有内容时在日志就绪后报一次。
    pub migrated: Option<String>,
}

pub type Shared = std::sync::Arc<std::sync::Mutex<App>>;

/// Take over the data a pre-rename build left behind.
///
/// <p>The product name changed; the folders on disk did not move themselves. Settings are the easy
/// half — `%APPDATA%\<name>` holds a settings file and a theme file, nothing has it open, so the
/// whole folder can be renamed in one step.
///
/// <p>`%LOCALAPPDATA%\<name>` cannot. It contains `app\<version>\<exe>`, and that executable is the
/// one running this code: Windows will not rename a directory holding an open image. So only the
/// parts worth keeping move — the installed plugins, which are the one thing a user would notice
/// losing — and the rest is left for the old build's own cleanup to find.
///
/// <p>Everything here is best-effort. A failed migration means the launcher starts with default
/// settings, which is recoverable; refusing to start is not.
///
/// 接手改名前的构建留下的数据。
///
/// <p>产品名换了，磁盘上的文件夹不会自己跟着搬。设置是容易的一半——`%APPDATA%\<名字>` 里只有一个设置
/// 文件和一个主题文件，没有谁开着它们，所以整个文件夹可以一步改名。
///
/// <p>`%LOCALAPPDATA%\<名字>` 不行。它里面有 `app\<版本>\<exe>`，而那个可执行文件正是运行这段代码的
/// 东西：Windows 不会改名一个装着已打开映像的目录。所以只搬值得留的部分——已安装的插件，那是用户唯一
/// 会注意到丢失的东西——其余留给旧构建自己的清理去找。
///
/// <p>这里全部是尽力而为。迁移失败意味着启动器用默认设置起来，这是可恢复的；拒绝启动不是。
/// The folder name the pre-rename builds used.
///
/// <p>Present only so their settings and plugins can be adopted; no code path creates or refers to it
/// otherwise. Deleting this constant and the two calls below is the whole of removing the last trace
/// of the old name from the launcher — at the cost of every existing install starting from defaults.
///
/// 改名前的构建用的文件夹名。
///
/// <p>只为接手它们的设置与插件而存在；除此之外没有任何代码路径创建或引用它。删掉这个常量与下面两处
/// 使用，就是把这个旧名从启动器里彻底清除的全部工作——代价是每一份已安装的启动器都从默认设置开始。
const LEGACY_DATA_DIR: &str = "BridgeTap";

fn adopt_legacy_data(user_data: &Path, local: &Path) -> Option<String> {
    let mut moved: Vec<&str> = Vec::new();

    if let Some(root) = user_data.parent() {
        let old = root.join(LEGACY_DATA_DIR);
        if !user_data.exists() && old.is_dir() && std::fs::rename(&old, user_data).is_ok() {
            moved.push("settings");
        }
    }

    if let Some(root) = local.parent() {
        let old = root.join(LEGACY_DATA_DIR);
        if old.is_dir() {
            let plugins_old = old.join("plugin");
            let plugins_new = local.join("plugin");
            // Only when there is nothing there yet: a second run must not undo what the user did
            // after the first one.
            // 只在目标还不存在时搬：第二次运行不该撤销用户在上一次之后做的改动。
            if plugins_old.is_dir() && !plugins_new.exists() {
                if std::fs::rename(&plugins_old, &plugins_new).is_ok()
                    || copy_tree(&plugins_old, &plugins_new).is_ok()
                {
                    moved.push("plugins");
                }
            }
            let icon_old = old.join("icon.ico");
            if icon_old.is_file() && !local.join("icon.ico").exists() {
                let _ = std::fs::create_dir_all(local);
                let _ = std::fs::copy(&icon_old, local.join("icon.ico"));
            }
        }
    }

    if moved.is_empty() {
        None
    } else {
        Some(format!("adopted {} from the pre-rename folders", moved.join(" + ")))
    }
}

/// Copy a directory tree. Used only when a rename is refused — a different volume, or a handle that
/// has not closed yet.
/// 复制整棵目录树。只在改名被拒时使用——跨卷，或还没关闭的句柄。
fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

fn env_dir(key: &str) -> PathBuf {
    std::env::var_os(key).map(PathBuf::from).unwrap_or_default()
}

impl App {
    pub fn new() -> App {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|p| p.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."));
        let user_data = env_dir("APPDATA").join("Xelun");
        let local = env_dir("LOCALAPPDATA").join("Xelun");
        // Before anything is read: settings, plugins and the icon all live under the old name on a
        // machine that has run a pre-rename build.
        // 在读取任何东西之前：跑过改名前进过的机器上，设置、插件和图标都还在旧名字底下。
        let migrated = adopt_legacy_data(&user_data, &local);
        let mut app = App {
            version: env!("CARGO_PKG_VERSION").to_string(),
            exe_dir,
            user_data: user_data.clone(),
            local: local.clone(),
            settings: Value::Object(Map::new()),
            theme: "auto".into(),
            language: "auto".into(),
            mod_path: None,
            presence_key: "idle".into(),
            migrated,
        };
        // The logs folder has to exist before the first line is written to it: `init_log` runs a few
        // statements later and appends, which does not create parents.
        // 日志目录必须在第一行写进去之前就存在：`init_log` 在后面几条语句里就追加写入，而追加不会
        // 创建父目录。
        let logs = app.logs_dir();
        let _ = fs::create_dir_all(&logs);
        adopt_launcher_log(&app.user_data, &logs);
        adopt_runtime_logs(&app.user_data, &app.local, &logs);
        app.settings = read_app_settings(&app.user_data);
        app.theme = read_theme(&app.user_data);
        app.language = app.settings["appLanguage"].as_str().unwrap_or("auto").to_string();
        app.mod_path = learn_mod_path(&app.local);
        app
    }

    /// `%APPDATA%\Xelun\settings.json`.
    pub fn settings_file(&self) -> PathBuf {
        self.user_data.join("settings.json")
    }

    /// Where the client keeps its properties file.
    ///
    /// <p>The path is learned from the agent log, and **re-learned whenever that log moves**. Learning
    /// once per session is what made the launcher write to the wrong file: the launcher starts a
    /// couple of seconds before the client, so the newest line it can see belongs to the *previous*
    /// client — a vanilla session leaves `…\.minecraft\config\bridgetap.properties` behind, the next
    /// Lunar session reads `…\Lunar Client\config\bridgetap.properties`, and a path cached at start-up
    /// keeps pointing at the file nobody is reading. The stat is cheap (0.02 ms); reading 96 KB on
    /// every write is not, so the cache is keyed on the log's size and mtime.
    ///
    /// <p>When the log has nothing usable, the *newest existing* candidate wins — not the first one in
    /// a fixed list. Inventing a path that does not exist is how a drag ended up creating
    /// `…\.minecraft\config\bridgetap.properties` on a machine that only ever runs Lunar.
    ///
    /// 客户端 properties 文件的位置。
    ///
    /// <p>路径从 agent 日志学，而且**日志一变就重新学**。一个会话只学一次，正是启动器写错文件的原因：
    /// 启动器比客户端早两秒起来，它能看到的最新一行属于**上一次**客户端——原版会话留下
    /// `…\.minecraft\config\bridgetap.properties`，下一次 Lunar 会话读的是
    /// `…\Lunar Client\config\bridgetap.properties`，而启动时缓存下来的路径会一直指着那个没人读的文件。
    /// stat 很便宜（0.02ms），每次写入都读 96KB 不是，所以缓存以日志的长度与 mtime 作为键。
    ///
    /// <p>日志里没有可用行时，取**存在的最新**那个候选，而不是固定列表里的第一个。凭空造一个不存在的
    /// 路径，就是一台只跑 Lunar 的机器上凭空长出 `…\.minecraft\config\bridgetap.properties` 的原因。
    pub fn mod_file(&self) -> Option<PathBuf> {
        if let Some(path) = learn_mod_path(&self.local) {
            return Some(path);
        }
        known_mod_paths()
            .into_iter()
            .filter(|path| path.exists())
            .max_by_key(|path| {
                fs::metadata(path)
                    .and_then(|meta| meta.modified())
                    .ok()
            })
    }

    /// `%LOCALAPPDATA%\Xelun\logs` — shared runtime logs that do not belong to one plugin.
    ///
    /// <p>A directory of its own, rather than scattered between `%APPDATA%`, `%TEMP%` and the local
    /// folder: those three had no reason to be told apart, and a user who needs to send logs should
    /// not have to hunt for them.
    ///
    /// <p>`agent.log` stays where it is on purpose. The agent writes it, the game-side plugin appends
    /// to it, and three separate features read it back — the log viewer, the rotation in `logtail`,
    /// and the mod-path learning that re-reads it whenever its size or mtime changes. Moving it would
    /// move a file this program does not own and break all three at once. Plugin-owned diagnostic
    /// logs stay beside that plugin under `plugin\<id>\logs`.
    ///
    /// `%LOCALAPPDATA%\Xelun\logs`——不属于某个插件、由各运行时组件共享的日志目录。
    ///
    /// <p>给它一个自己的目录，而不是散落在 `%APPDATA%`、`%TEMP%` 和 local 三处：那三处本来也没有
    /// 区分的理由，而需要发日志的用户不该去到处找。
    ///
    /// <p>`agent.log` 有意留在原处。它由 agent 写、游戏侧插件往里追加，而三处功能都要读回它——日志
    /// 查看器、`logtail` 里的轮转、以及尺寸/修改时间一变就重读的 mod 路径学习。动它等于动一个本程序
    /// 并不拥有的文件，并且一次弄坏三处功能。插件自己的诊断日志则留在 `plugin\<id>\logs`。
    pub fn logs_dir(&self) -> PathBuf {
        self.local.join("logs")
    }
}

/// Move a pre-`logs/` launcher log into the new folder, once.
///
/// <p>Upgraded machines still have `%APPDATA%\Xelun\launcher.log`. Leaving it there would silently
/// drop the history out of an exported log zip, and would leave a stale file that looks like the
/// live one. Only moved when the new file does not exist yet, so a restart never overwrites what the
/// current session has written.
///
/// 把引入 `logs/` 之前的启动器日志搬进新目录，只搬一次。
///
/// <p>升级上来的机器上还留着 `%APPDATA%\Xelun\launcher.log`。留在那里等于把这段历史从导出的日志
/// 包里悄悄丢掉，还留下一个看起来像当前日志的旧文件。只在新文件还不存在时才搬，所以重启不会覆盖
/// 本次会话已经写下的内容。
fn adopt_launcher_log(user_data: &Path, logs: &Path) {
    for name in ["launcher.log", "launcher.old.log"] {
        adopt_log_file(&user_data.join(name), &logs.join(name));
    }
}

/// Move every pre-unification runtime log once. Shared components go to `logs/`; the HUD belongs to
/// the built-in BridgeTap plugin and goes to that plugin's own `logs/`. Destination files are never
/// overwritten, so a restart cannot replace the current session's log with stale history.
///
/// 把统一目录之前散落的运行日志各搬一次：共享组件进 `logs/`，HUD 日志属于内置 BridgeTap 插件，进它
/// 自己的 `logs/`。目标文件存在时绝不覆盖，重启不会拿旧历史覆盖本次会话的日志。
fn adopt_runtime_logs(user_data: &Path, local: &Path, logs: &Path) {
    for name in [
        "hook.log",
        "inject-native.log",
        "injector.log",
        "inject.log",
        "bridgetap.log",
    ] {
        adopt_log_file(&local.join(name), &logs.join(name));
    }

    let plugin_logs = local.join("plugin").join("bridgetap").join("logs");
    for name in ["hud.log", "hud-phase.log"] {
        adopt_log_file(&local.join(name), &plugin_logs.join(name));
    }

    // Older builds kept a mirror beside the vanilla client's own logs. Only that known location can
    // be adopted safely; every future mirror write goes straight to the shared logs directory.
    if let Some(app_data) = user_data.parent() {
        adopt_log_file(
            &app_data.join(".minecraft").join("logs").join("bridgetap.log"),
            &logs.join("bridgetap.log"),
        );
    }
    adopt_log_file(
        &std::env::temp_dir().join("xelun-msg.log"),
        &logs.join("xelun-msg.log"),
    );
}

fn adopt_log_file(old: &Path, new: &Path) {
    if !old.is_file() || new.exists() {
        return;
    }
    if let Some(parent) = new.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if fs::rename(old, new).is_ok() {
        return;
    }
    // Different volume, or a writer that allows reading but not renaming: copy and drop the
    // original. If even the copy fails, leave it where it is — a log in the wrong folder is better
    // than no log.
    // 跨盘，或写入方允许读取却拒绝改名：复制后删原件。连复制都失败就留在原地——日志放错地方也
    // 好过没有日志。
    if fs::copy(old, new).is_ok() {
        let _ = fs::remove_file(old);
    }
}

/* ── App settings ────────────────────────────────────────── */

pub fn default_app_settings() -> Value {
    json!({
        "logLines": 800,
        // Whether the log segment exists on the bar above. It reads like a BridgeTap setting and used to
        // live in that plugin's properties file, which was the mistake: nothing in BridgeTap consumes
        // it — the bar belongs to this window, and this window is the only reader. So it is stored
        // here, where the rest of this window's choices are, and it survives the plugin being removed.
        // 界面上方那一栏里有没有日志分段。它读起来像 BridgeTap 的设置，原先也真放在那个插件的
        // properties 文件里，那是错的：BridgeTap 里没有任何代码消费它——那一栏属于这个窗口，读它的也只有
        // 这个窗口。所以它存在这里，和这个窗口的其它选择放一起，插件卸掉它也在。
        "showLogTab": false,
        "autoInject": false,
        "autoInjectDelaySec": 20,
        "launchOnStartup": false,
        "appLanguage": "auto",
        "autoUpdateCheck": true,
        "useMirrorCheck": false,
        "discordPresence": true,
        // MCP server transport. Disabled until the user explicitly turns it on; the listener and
        // tools are local-process automation, so silently enabling them on upgrade would be unsafe.
        // MCP 服务传输配置。默认关闭；监听器和工具属于本机自动化接口，升级时静默开启不安全。
        "mcpEnabled": false,
        "mcpAddress": "127.0.0.1",
        "mcpPort": 39273,
        // What the close button does: `tray` hides the window and keeps the process alive, `quit`
        // ends it. Quitting is the default because closing the main window should behave like
        // closing the application unless the user explicitly chooses the tray alternative.
        // 关闭按钮做什么：`tray` 藏起窗口、进程继续；`quit` 结束进程。默认直接退出，
        // 只有用户明确选择时才改为最小化到托盘。
        "closeAction": DEFAULT_CLOSE_ACTION,
        // Written by the first-run tour when it ends (including "skip"). Absent from an existing
        // file means the user has been running the launcher since before the tour existed — see
        // `read_app_settings`.
        // 首次引导结束时写入（"跳过"也算）。已有文件里没有这一项，说明用户在这个引导存在之前就
        // 已经在用启动器了——见 `read_app_settings`。
        "onboardingDone": false,
        "schema": 4
    })
}

pub fn read_app_settings(user_data: &Path) -> Value {
    let file = user_data.join("settings.json");
    let mut merged = default_app_settings();
    let raw = fs::read_to_string(&file)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok());
    let declared = raw
        .as_ref()
        .and_then(|value| value.get("onboardingDone"))
        .is_some();
    if let (Some(base), Some(Value::Object(extra))) = (merged.as_object_mut(), raw)
    {
        for (key, value) in extra {
            base.insert(key, value);
        }
    }
    // A settings file that predates this field belongs to someone who already uses the launcher.
    // Showing them a first-run tour is not a welcome, it is a regression — so absence in an existing
    // file reads as "done", and only a missing file (a genuinely new install) reads as "not yet".
    // 文件里没有这个字段，说明是已经在用启动器的老用户。给他们弹首次引导不是欢迎，是倒退——所以
    // 旧文件里缺这一项就记作"已完成"，只有文件本身不存在（真正的新装）才算"还没走过"。
    if !declared && file.exists() {
        merged["onboardingDone"] = json!(true);
    }
    merged
}

/// Merge a patch, coerce it, write the whole object back.
///
/// The old writer did the same thing in the same order, including the clamps: `logLines` stays in
/// 100..5000 and the countdown in 1..120, so a hand-edited file cannot produce a negative timer.
///
/// 合并补丁、做类型转换、整份写回。旧写入器的顺序与钳制范围一致：`logLines` 在 100..5000，
/// 倒计时在 1..120，手改文件也造不出负数计时器。
pub fn write_app_settings(app: &mut App, patch: &Value) -> Value {
    let mut next = app.settings.clone();
    if let (Some(base), Some(extra)) = (next.as_object_mut(), patch.as_object()) {
        for (key, value) in extra {
            base.insert(key.clone(), value.clone());
        }
    }
    let log_lines = next["logLines"].as_f64().unwrap_or(800.0).round().clamp(100.0, 5000.0);
    next["logLines"] = json!(log_lines as i64);

    for key in ["autoInject", "autoUpdateCheck", "useMirrorCheck", "launchOnStartup", "discordPresence", "showLogTab", "mcpEnabled"] {
        let on = next[key].as_bool().unwrap_or(false) || next[key].as_str() == Some("true");
        let fallback = default_app_settings()[key].as_bool().unwrap_or(false);
        next[key] = json!(if next[key].is_null() { fallback } else { on });
    }
    let delay = next["autoInjectDelaySec"].as_f64().unwrap_or(20.0).round().clamp(1.0, 120.0);
    next["autoInjectDelaySec"] = json!(delay as i64);

    let address = next["mcpAddress"]
        .as_str()
        .unwrap_or("127.0.0.1")
        .trim()
        .trim_matches(['[', ']']);
    let address_ok = !address.is_empty()
        && address.len() <= 253
        && !address
            .chars()
            .any(|c| c.is_whitespace() || c == '/' || c == '\\');
    next["mcpAddress"] = json!(if address_ok { address } else { "127.0.0.1" });
    let mcp_port = next["mcpPort"].as_f64().unwrap_or(39273.0).round().clamp(1.0, 65535.0);
    next["mcpPort"] = json!(mcp_port as u16);

    let known = i18n_codes();
    let language = next["appLanguage"].as_str().unwrap_or("auto").to_string();
    if language != "auto" && !known.iter().any(|code| code == &language) {
        next["appLanguage"] = json!("auto");
    }
    // Two legal values, nothing else. A typo written straight into the file would otherwise reach the
    // close handler as a third case, and "close does something nobody wrote" is the worst of the
    // three possible outcomes.
    // 只有两个合法值，别的都不算。直接写进文件里的错字否则会以第三种情况抵达关闭处理，而"关闭做了
    // 谁也没写过的事"是三种结果里最糟的。
    next["closeAction"] = json!(normalise_close_action(next["closeAction"].as_str()));
    next["schema"] = json!(4);

    app.settings = next.clone();
    app.language = next["appLanguage"].as_str().unwrap_or("auto").to_string();
    let _ = fs::create_dir_all(&app.user_data);
    if let Ok(text) = serde_json::to_string_pretty(&next) {
        let _ = fs::write(app.settings_file(), text);
    }
    next
}

const DEFAULT_CLOSE_ACTION: &str = "quit";

fn normalise_close_action(raw: Option<&str>) -> &'static str {
    if raw == Some("tray") {
        "tray"
    } else {
        DEFAULT_CLOSE_ACTION
    }
}

fn read_theme(user_data: &Path) -> String {
    fs::read_to_string(user_data.join("theme.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|value| value["mode"].as_str().map(|m| m.to_string()))
        .filter(|mode| matches!(mode.as_str(), "auto" | "light" | "dark"))
        .unwrap_or_else(|| "auto".into())
}

pub fn write_theme(app: &App, mode: &str) -> Value {
    let mode = match mode {
        "light" => "light",
        "dark" => "dark",
        _ => "auto",
    };
    let _ = fs::create_dir_all(&app.user_data);
    let _ = fs::write(
        app.user_data.join("theme.json"),
        serde_json::to_string(&json!({ "mode": mode })).unwrap_or_default(),
    );
    json!({ "mode": mode, "resolved": resolved_theme(mode) })
}

/// Electron asked Windows for this; here it is the registry's `AppsUseLightTheme`, falling back to
/// light when the key is missing — the same default Chromium uses.
/// Electron 是问 Windows 的；这里读注册表的 `AppsUseLightTheme`，读不到时回退浅色——与 Chromium 的默认一致。
pub fn resolved_theme(mode: &str) -> &'static str {
    match mode {
        "light" => "light",
        "dark" => "dark",
        _ => {
            if system_prefers_dark() {
                "dark"
            } else {
                "light"
            }
        }
    }
}

fn system_prefers_dark() -> bool {
    use std::os::windows::process::CommandExt;
    // Reading it through `reg query` keeps this file free of unsafe Win32 for one boolean.
    // 用 `reg query` 读，避免为一个布尔值在这个文件里写 unsafe Win32。
    let output = std::process::Command::new("reg")
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "/v",
            "AppsUseLightTheme",
        ])
        .creation_flags(0x0800_0000)
        .output();
    match output {
        Ok(out) => String::from_utf8_lossy(&out.stdout).contains("0x0"),
        Err(_) => false,
    }
}

/* ── The client's properties file ────────────────────────── */

pub fn known_mod_paths() -> Vec<PathBuf> {
    let appdata = env_dir("APPDATA");
    let local = env_dir("LOCALAPPDATA");
    vec![
        appdata.join(".minecraft").join("config").join("bridgetap.properties"),
        local.join("Programs").join("Lunar Client").join("config").join("bridgetap.properties"),
        appdata.join(".lunarclient").join("settings").join("bridgetap.properties"),
    ]
}

/// Pull the config path out of the agent log.
///
/// The agent prints where it loaded its config from; that is the only trustworthy answer, because
/// the client may be Lunar, Badlion or vanilla and each keeps the file somewhere else. Only the tail
/// is read — the log grows without bound and this runs at start-up.
///
/// 从 agent 日志里把配置路径捞出来。
///
/// agent 会打印它从哪儿加载了配置；那是唯一可信的答案，因为客户端可能是 Lunar、Badlion 或原版，
/// 各自把文件放在不同地方。只读末尾——日志会无限增长，而这段在启动时跑。
fn learn_mod_path(local: &Path) -> Option<PathBuf> {
    let log = local.join("agent.log");
    let meta = fs::metadata(&log).ok()?;
    let length = meta.len();
    let stamp = (
        length,
        meta.modified()
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|age| age.as_millis() as u64)
            .unwrap_or(0),
    );

    // One stat per call, one 96 KB read per log change. A drag writes every ~120 ms, and re-parsing
    // the window on every one of those writes would cost more than the write itself.
    // 每次调用一次 stat，日志变化时才读一次 96KB。拖动时大约每 120ms 写一次，每次都重解析那个窗口
    // 比写入本身还贵。
    {
        let cache = MOD_LOG_CACHE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some((cached_stamp, cached_path)) = cache.as_ref() {
            if *cached_stamp == stamp {
                return cached_path.clone();
            }
        }
    }

    let mut file = fs::File::open(&log).ok()?;
    let start = length.saturating_sub(96 * 1024);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut text = String::new();
    let _ = file.read_to_string(&mut text);

    let mut found = None;
    for line in text.lines() {
        // Only the agent's own lines. Everything else here belongs to plugins — `[autoswitch] agent
        // start; ...  config=.../autoswitch/config.properties` is a `.properties` path the old filter
        // happily returned, which is a second way to end up writing the wrong file.
        // 只要 agent 自己的行。日志里其余内容都来自插件——`[autoswitch] agent start; … config=…/autoswitch/
        // config.properties` 就是老过滤器会老老实实返回的 `.properties` 路径，这是写错文件的第二种方式。
        // The prefix is the plugin id, and the agent now writes it lower-cased. Compared without
        // case so a line left in the log by an older build still teaches the path.
        // 前缀就是插件 id，agent 现在写小写。比较时不区分大小写，于是旧构建留在日志里的行也还能教会路径。
        if !line.to_ascii_lowercase().contains("[bridgetap]") || !line.contains("config") {
            continue;
        }
        if let Some(path) = extract_windows_path(line) {
            // Keep the *last* match: it is the newest session inside the window.
            // 取**最后**一条：那是窗口里最新的会话。
            found = Some(PathBuf::from(path));
        }
    }

    let mut cache = MOD_LOG_CACHE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    *cache = Some((stamp, found.clone()));
    found
}

/// Last log stamp and the path learned from it.
/// 上一次日志的标记，以及从它学到的路径。
static MOD_LOG_CACHE: Mutex<Option<((u64, u64), Option<PathBuf>)>> = Mutex::new(None);

/// `C:\…\x.properties` out of an arbitrary log line, quotes or not.
fn extract_windows_path(line: &str) -> Option<String> {
    let bytes = line.as_bytes();
    for start in 0..bytes.len() {
        let is_drive = bytes[start].is_ascii_alphabetic()
            && start + 2 < bytes.len()
            && bytes[start + 1] == b':'
            && (bytes[start + 2] == b'\\' || bytes[start + 2] == b'/');
        if !is_drive {
            continue;
        }
        let rest = &line[start..];
        let end = rest
            .find(|c: char| c == '"' || c == '\'' || c == '\n' || c == '\r' || c == ',' || c == ')')
            .unwrap_or(rest.len());
        let candidate = rest[..end].trim().replace('/', "\\");
        if candidate.to_ascii_lowercase().ends_with(".properties") {
            return Some(candidate);
        }
    }
    None
}

/// `key=value` per line; `#` and `!` start a comment. Values keep their raw text — the agent parses
/// them itself, and re-formatting numbers here would change what the game sees.
/// 每行 `key=value`，`#` 与 `!` 是注释。值保留原文——解析由 agent 自己做，这里重新格式化数字会改变
/// 游戏看到的东西。
pub fn parse_properties(text: &str) -> Map<String, Value> {
    let mut map = Map::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('!') {
            continue;
        }
        let split = trimmed.find('=').or_else(|| trimmed.find(':'));
        let Some(index) = split else { continue };
        let key = trimmed[..index].trim();
        if key.is_empty() {
            continue;
        }
        let value = trimmed[index + 1..].trim();
        map.insert(key.to_string(), json!(value));
    }
    map
}

pub fn serialize_properties(values: &Map<String, Value>) -> String {
    let mut out = String::from("#BridgeTap Configuration\n#edited by the desktop launcher\n");
    for (key, value) in values {
        out.push_str(key);
        out.push('=');
        out.push_str(value.as_str().unwrap_or(""));
        out.push('\n');
    }
    out
}

/* ── Field table ─────────────────────────────────────────── */

pub fn field_table() -> Value {
    static TABLE: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    TABLE
        .get_or_init(|| {
            let raw = assets::read("fields.json").unwrap_or_default();
            serde_json::from_slice(&raw).unwrap_or_else(|_| json!({ "fields": [], "modFields": [] }))
        })
        .clone()
}

pub fn fields() -> Vec<Value> {
    field_table()["fields"].as_array().cloned().unwrap_or_default()
}

fn field_by_key(key: &str) -> Option<Value> {
    field_table()["modFields"]
        .as_array()?
        .iter()
        .find(|field| field["key"].as_str() == Some(key))
        .cloned()
}

pub fn default_of(field: &Value) -> String {
    if let Some(value) = field["defaultValue"].as_str() {
        return value.to_string();
    }
    match field["type"].as_str().unwrap_or("") {
        "switch" => "true".into(),
        "range" | "number" => field["min"].as_f64().map(|v| format!("{}", v)).unwrap_or_else(|| "0".into()),
        "select" | "segmented" => field["options"]
            .as_array()
            .and_then(|options| options.first())
            .and_then(|option| option["value"].as_str())
            .unwrap_or("")
            .to_string(),
        _ => String::new(),
    }
}

pub fn read_mod(app: &App) -> Value {
    let path = app.mod_file();
    let paths: Vec<String> = known_mod_paths()
        .into_iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    let fields = fields();
    let path_text = path.as_ref().map(|p| p.to_string_lossy().into_owned());

    let mut values = Map::new();
    let (exists, map) = match path.as_ref().and_then(|p| fs::read_to_string(p).ok()) {
        Some(text) => (true, parse_properties(&text)),
        None => (false, Map::new()),
    };
    for field in &fields {
        let key = field["key"].as_str().unwrap_or("");
        // Action rows have no value to read: `hudJoystick` opens a panel, `modPath` shows where the
        // file is. Reading them would put two keys in the mapping that no file ever contains, and
        // every later write would then carry them along.
        // 动作行没有值可读：`hudJoystick` 打开一个面板，`modPath` 显示文件在哪。读它们等于往映射里塞
        // 两个任何文件都没有的键，之后每次写入都会把它们一起带上。
        if key.is_empty() || key == "hudJoystick" || key == "modPath" {
            continue;
        }
        let value = map
            .get(key)
            .and_then(|v| v.as_str())
            .map(|v| v.to_string())
            .unwrap_or_else(|| default_of(field));
        values.insert(key.to_string(), json!(value));
    }

    json!({
        "fields": fields,
        "values": Value::Object(values),
        "path": path_text,
        "exists": exists,
        "source": if app.mod_path.is_some() { "log" } else { "probe" },
        "paths": paths,
        "reason": if exists { Value::Null } else { json!("missing") }
    })
}

/// One field's value, coerced the way the old writer coerced it. An unknown option or a non-number
/// is an error the settings page shows next to the control, not a silent write.
/// 单个字段的值，按旧写入器的规则转换。未知选项或非数字是设置页会显示在控件旁的错误，而不是静默写入。
/// Validate one value against its field: text is trimmed and capped, switches become true/false,
/// selects must be one of the declared options, numbers are clamped and snapped to the step.
///
/// <p>`pub(crate)` because the plugin page writes through the same rules as the built-in settings
/// page — two validation paths is how the same file ends up with a value one page would reject.
///
/// 按字段校验一个值：文本去空白并限长，开关变 true/false，下拉必须是声明的选项之一，数值夹紧并按步长
/// 取整。
///
/// <p>`pub(crate)` 是因为插件页与内置设置页必须走同一套规则——两条校验路径，就是同一个文件里出现
/// 另一页会拒绝的值的方式。
pub(crate) fn coerce(field: &Value, raw: &Value) -> Result<String, String> {
    let label = field["labelKey"].as_str().unwrap_or(field["key"].as_str().unwrap_or(""));
    match field["type"].as_str().unwrap_or("") {
        "text" => {
            let text = raw.as_str().unwrap_or("").replace(['[', ']', '\r', '\n'], " ");
            let max = field["maxLength"].as_u64().unwrap_or(64).clamp(1, 200) as usize;
            Ok(text.trim().chars().take(max).collect())
        }
        "switch" => Ok(if raw.as_bool() == Some(true) || raw.as_str() == Some("true") {
            "true".into()
        } else {
            "false".into()
        }),
        "select" | "segmented" => {
            let value = raw.as_str().unwrap_or("");
            let allowed: Vec<String> = field["options"]
                .as_array()
                .map(|options| {
                    options
                        .iter()
                        .filter_map(|option| option["value"].as_str().map(|v| v.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            if allowed.iter().any(|item| item == value) {
                Ok(value.to_string())
            } else {
                Err(format!("{}: {}", label, allowed.join(" / ")))
            }
        }
        "range" | "number" => {
            let number = raw
                .as_f64()
                .or_else(|| raw.as_str().and_then(|text| text.trim().parse::<f64>().ok()))
                .ok_or_else(|| format!("{}: number required", label))?;
            let mut min = field["min"].as_f64().unwrap_or(f64::NEG_INFINITY);
            let mut max = field["max"].as_f64().unwrap_or(f64::INFINITY);
            if max < min {
                std::mem::swap(&mut min, &mut max);
            }
            let clamped = number.min(max).max(min);
            let step = field["step"].as_f64().unwrap_or(1.0);
            let rounded = if step > 0.0 && step.is_finite() {
                let anchor = if min.is_finite() { min } else { 0.0 };
                anchor + ((clamped - anchor) / step).round() * step
            } else {
                clamped
            };
            Ok(format!("{}", (rounded * 1000.0).round() / 1000.0))
        }
        _ => Ok(raw.as_str().unwrap_or("").to_string()),
    }
}

/// Keys the launcher writes that are **not** settings rows.
///
/// <p>`hudStickUntil` is a lease: the page writes an epoch-ms deadline, the agent polls at 8 ms until
/// that moment and then falls back to 500 ms. It is never shown, never defaulted and never part of
/// the field table — a normal page write lays the defaults down first, and a lease in that table
/// would be re-created on every save.
///
/// 启动器会写、但**不是**设置项的键。
///
/// <p>`hudStickUntil` 是一张租约：页面写一个 epoch 毫秒的截止点，agent 在那之前按 8ms 轮询，之后退回
/// 500ms。它从不显示、没有默认值、也不进字段表——普通写入会先把默认值铺一遍，租约要是进了那张表，
/// 每次保存都会被重新造出来。
const LEASE_KEYS: [&str; 1] = ["hudStickUntil"];

/// Coerce one lease value: an epoch-ms deadline, clamped to "now … now + 60 s".
///
/// <p>The agent clamps by the same ceiling, so a clock that jumped or a queued write that arrived
/// late can leave the agent polling fast for at most a minute — never for a session.
///
/// 校验租约值：一个 epoch 毫秒截止点，夹在"现在 … 现在 + 60 秒"之间。
///
/// <p>agent 侧用同一个上限夹紧，所以跳表或者排队太久的写入最多让 agent 快轮询一分钟，绝不会是一整个会话。
fn coerce_lease(raw: &Value) -> String {
    let value = raw
        .as_f64()
        .or_else(|| raw.as_str().and_then(|text| text.trim().parse::<f64>().ok()))
        .unwrap_or(0.0)
        .max(0.0);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as f64)
        .unwrap_or(0.0);
    let ceiling = now + 60_000.0;
    let clamped = if value == 0.0 { 0.0 } else { value.min(ceiling) };
    format!("{}", clamped.round() as i64)
}

/// Write a file so that a reader never sees it half-written.
///
/// <p>`fs::write` truncates first and fills afterwards. The agent watches this exact file and reloads
/// on every change, so a truncate is visible to it as "the config became empty" — and an empty file
/// means *defaults*: the HUD snaps to `hudXPercent=1.6 / hudYPercent=2.8` (the top-left corner) and
/// the background plate comes back on (its default is `true`), which is precisely the jump the user
/// saw mid-drag. The next write puts the real values back, so it looks like the HUD bounced.
///
/// <p>Writing a sibling file and renaming over the target is atomic on NTFS: the watcher sees one
/// change, and the change it sees is always a complete file. Same `<name>.injector.tmp` suffix the
/// Electron build used, so nothing that already ignores that name has to learn a new one.
///
/// 让读者永远看不到写了一半的文件。
///
/// <p>`fs::write` 先截断再填内容。agent 正好盯着这个文件、每次变化都重载，于是截断在它眼里就是
/// "配置变空了"——而空文件意味着**默认值**：HUD 跳到 `hudXPercent=1.6 / hudYPercent=2.8`（左上角），
/// 背景板也回来了（默认是 `true`），这正是用户拖动中看到的那一跳；下一次写入再把真值放回去，看起来
/// 就像 HUD 弹了一下。
///
/// <p>写同目录的临时文件再改名覆盖，在 NTFS 上是原子的：watcher 只看到一次变化，而那次变化里永远是
/// 一个完整的文件。临时后缀沿用 Electron 版的 `<name>.injector.tmp`，已经忽略这个名字的东西不用再学新的。
pub(crate) fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    let temp = path.with_extension("properties.injector.tmp");
    fs::write(&temp, text)?;
    match fs::rename(&temp, path) {
        Ok(()) => Ok(()),
        Err(error) => {
            let _ = fs::remove_file(&temp);
            Err(error)
        }
    }
}

pub fn write_mod(app: &App, patch: &Value) -> Result<Value, String> {
    let Some(path) = app.mod_file() else {
        return Err("no config path".into());
    };
    let mut map = fs::read_to_string(&path)
        .map(|text| parse_properties(&text))
        .unwrap_or_default();

    // One stray key must not cost the whole patch: the joystick writes position *and* lease in a
    // single call, and the Rust port used to answer `unknown key: hudStickUntil` — which the page
    // turned into a red toast while the position it was dragging never reached the disk. Leases are
    // written now; anything else unrecognised is skipped and reported back instead of aborting.
    // 一个陌生键不该让整批改动作废：摇杆把位置和租约放在同一次调用里，而 Rust 版回的是
    // `unknown key: hudStickUntil`——页面把它变成一条红色提示，而正在拖的位置一次都没落盘。现在租约
    // 照写，其它不认识的键跳过并在返回值里报出来，不再中断整批。
    let mut ignored: Vec<String> = Vec::new();
    if let Some(patch) = patch.as_object() {
        for (key, raw) in patch {
            if let Some(field) = field_by_key(key) {
                map.insert(key.clone(), json!(coerce(&field, raw)?));
            } else if LEASE_KEYS.contains(&key.as_str()) {
                map.insert(key.clone(), json!(coerce_lease(raw)));
            } else {
                ignored.push(key.clone());
            }
        }
    }

    // Same file, same header, same key order as the old writer: the agent reads this file and a diff
    // on the user's machine should look like an edit, not a rewrite.
    // 同一个文件、同一个文件头、同样的键顺序：agent 读这个文件，用户机器上的差异应该像一次编辑，
    // 而不是一次重写。
    let mut ordered = Map::new();
    for field in field_table()["modFields"].as_array().cloned().unwrap_or_default() {
        let key = field["key"].as_str().unwrap_or("");
        if let Some(value) = map.get(key) {
            ordered.insert(key.to_string(), value.clone());
        }
    }
    for (key, value) in &map {
        if !ordered.contains_key(key) {
            ordered.insert(key.clone(), value.clone());
        }
    }

    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    write_atomic(&path, &serialize_properties(&ordered)).map_err(|error| error.to_string())?;

    let mut values = Map::new();
    for (key, value) in &ordered {
        values.insert(key.clone(), value.clone());
    }
    Ok(json!({
        "ok": true,
        "values": Value::Object(values),
        "path": path.to_string_lossy(),
        "ignored": ignored
    }))
}

/* ── Language packs ──────────────────────────────────────── */

/// Where the shipped `i18n/` folder sits, when there is one next to the exe.
///
/// The Electron build treated the language packs as **editable resources**: dropping a json into
/// `i18n/` and adding one line to `index.json` grew the language list without a rebuild. Keeping that
/// promise costs one directory read, so the file on disk wins over the embedded copy.
///
/// 随包 `i18n/` 目录的位置（exe 旁边有的话）。
///
/// Electron 版把语言包当**可编辑资源**：往 `i18n/` 丢一个 json、在 `index.json` 加一行，语言列表就
/// 多一项，不用重新编译。守住这个承诺的代价是一次目录读取，所以磁盘上的文件优先于内嵌副本。
static EXE_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

pub fn set_exe_dir(dir: PathBuf) {
    let _ = EXE_DIR.set(dir);
}

fn read_i18n(relative: &str) -> Option<Vec<u8>> {
    if let Some(dir) = EXE_DIR.get() {
        if let Ok(bytes) = fs::read(dir.join("i18n").join(relative)) {
            return Some(bytes);
        }
    }
    assets::read(&format!("i18n/{}", relative))
}

pub fn i18n_index() -> Value {
    let raw = read_i18n("index.json").unwrap_or_default();
    serde_json::from_slice(&raw).unwrap_or_else(|_| json!({ "default": "zh-CN", "locales": [] }))
}

pub fn i18n_codes() -> Vec<String> {
    i18n_index()["locales"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item["code"].as_str().map(|c| c.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

/// The merged dictionary: the requested pack over the default one, so a missing key falls back
/// instead of rendering as its own name.
/// 合并后的字典：请求的语言包叠在默认包之上，缺键时回退，而不是把键名画出来。
pub fn i18n_pack(code: &str) -> Value {
    let index = i18n_index();
    let fallback = index["default"].as_str().unwrap_or("zh-CN").to_string();
    let file_of = |code: &str| -> String {
        index["locales"]
            .as_array()
            .and_then(|items| items.iter().find(|item| item["code"].as_str() == Some(code)))
            .and_then(|item| item["file"].as_str())
            .map(|f| f.to_string())
            .unwrap_or_else(|| format!("{}.json", code))
    };
    let mut merged = Map::new();
    for code in [fallback.as_str(), code] {
        let path = file_of(code);
        if let Some(raw) = read_i18n(&path) {
            if let Ok(Value::Object(map)) = serde_json::from_slice::<Value>(&raw) {
                for (key, value) in map {
                    merged.insert(key, value);
                }
            }
        }
    }
    Value::Object(merged)
}

#[cfg(test)]
mod tests {
    use super::{default_app_settings, normalise_close_action};
    use serde_json::json;

    #[test]
    fn closing_quits_by_default() {
        assert_eq!(default_app_settings()["closeAction"], json!("quit"));
        assert_eq!(normalise_close_action(None), "quit");
        assert_eq!(normalise_close_action(Some("invalid")), "quit");
    }

    #[test]
    fn explicit_tray_choice_is_preserved() {
        assert_eq!(normalise_close_action(Some("tray")), "tray");
    }
}
