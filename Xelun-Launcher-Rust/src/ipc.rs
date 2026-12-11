//! One function per IPC channel.
//!
//! The channel strings are the same ones `src/shared/contract.js` defined, and the return shapes are
//! the ones the renderer already destructures. A channel that is not implemented here is answered
//! with an explicit error object instead of `null`, so the page shows a sentence rather than an
//! undefined-property crash three frames later.
//!
//! 每个 IPC 通道一个分支。
//!
//! 通道字符串就是 `src/shared/contract.js` 里定义的那些，返回形状是渲染层已经在解构的那些。这里没
//! 实现的通道会明确回一个错误对象而不是 `null`，于是页面显示一句话，而不是三帧之后某个 undefined
//! 属性引发的崩溃。

use serde_json::{json, Value};

use crate::plugins;
use crate::state::{self, Shared};

fn arg(args: &[Value], index: usize) -> Value {
    args.get(index).cloned().unwrap_or(Value::Null)
}

/// A string argument as an owned `String`.
///
/// Owned on purpose: `arg(..).as_str()` borrows a temporary that dies at the end of the statement,
/// which the compiler refuses — and rightly, because the reference would outlive the value.
/// 以自有 `String` 取字符串参数。刻意自有：`arg(..).as_str()` 借的是语句结束就消失的临时值，
/// 编译器拒绝是对的——那个引用的寿命会比值长。
fn text(args: &[Value], index: usize) -> String {
    arg(args, index).as_str().unwrap_or("").to_string()
}

pub fn dispatch(app: &Shared, channel: &str, args: &[Value]) -> Value {
    match channel {
        "app:info" => app_info(app),
        "theme:set" => {
            let mut state = app.lock().unwrap();
            let mode = text(args, 0);
            let result = state::write_theme(&state, &mode);
            state.theme = mode;
            result
        }
        "settings:read" => {
            let state = app.lock().unwrap();
            let mut injector = state.settings.clone();
            if let Some(map) = injector.as_object_mut() {
                map.insert(
                    "theme".into(),
                    json!({ "mode": state.theme, "resolved": state::resolved_theme(&state.theme) }),
                );
                map.insert("version".into(), json!(state.version));
            }
            json!({ "injector": injector, "mod": state::read_mod(&state) })
        }
        "settings:write-mod" => {
            let state = app.lock().unwrap();
            match state::write_mod(&state, &arg(args, 0)) {
                Ok(result) => result,
                Err(error) => json!({ "ok": false, "error": error }),
            }
        }
        // Turning the logon task on has an OS side effect, and the OS can refuse it (no elevation,
        // policy, antivirus). The renderer already knows how to show that: it looks for
        // `startupError` on the returned object and toasts it — the same contract the Electron build
        // used when `schtasks` failed.
        // 打开登录任务有系统副作用，而系统可以拒绝（没有提权、策略、杀软）。渲染层本来就知道怎么显示：
        // 它在返回对象上找 `startupError` 并弹提示——与 Electron 版在 `schtasks` 失败时的契约相同。
        "settings:write-app" => {
            let patch = arg(args, 0);
            let mut state = app.lock().unwrap();
            let mut next = state::write_app_settings(&mut state, &patch);
            let wants_task = patch["launchOnStartup"].as_bool();
            let mut result = next.clone();
            if let Some(enabled) = wants_task {
                let exe = crate::sys::launch_target();
                if let Err(error) = crate::sys::sync_autostart(enabled, &exe) {
                    // The OS refused, so the setting is a lie until it is put back. Rolling it back
                    // here is what keeps the switch honest: it flips off in front of the user with a
                    // toast, instead of reading "on" for a feature that is not registered anywhere.
                    // 系统拒绝了，那么在改回去之前这个设置就是假的。在这里回滚是让开关保持诚实的方式：
                    // 它当着用户的面翻回关、配一条提示，而不是为一个根本没登记上的功能显示"开"。
                    next["launchOnStartup"] = json!(false);
                    result = state::write_app_settings(&mut state, &json!({ "launchOnStartup": false }));
                    result["startupError"] = json!(error);
                }
            }
            result
        }
        "settings:relocate" => {
            let mut state = app.lock().unwrap();
            state.mod_path = None;
            let learned = state::read_mod(&state);
            let path = learned["path"].clone();
            state.mod_path = path.as_str().map(std::path::PathBuf::from);
            json!({ "path": path, "exists": learned["exists"] })
        }
        "plugin:list" => plugins::list(),
        // The built-in plugin's file is the client's `bridgetap.properties`, so the caller has to say
        // where that is: only the app state knows the path learned from the agent log.
        // 内置插件的文件是客户端的 `bridgetap.properties`，所以调用方得告诉它那个文件在哪：只有应用
        // 状态知道从 agent 日志里学到的路径。
        "plugin:config-read" => {
            let mod_file = app.lock().unwrap().mod_file();
            plugins::read_config(&text(args, 0), mod_file)
        }
        "plugin:config-write" => {
            let mod_file = app.lock().unwrap().mod_file();
            plugins::write_config(&text(args, 0), &arg(args, 1), mod_file)
        }
        "plugin:set-enabled" => {
            // The launcher's own version comes from the host, not from the renderer: it is the
            // host that owns `env!("CARGO_PKG_VERSION")`, and a page that could claim any version
            // could walk its own gate.
            // 启动器自己的版本由宿主给，不由渲染层传：`env!("CARGO_PKG_VERSION")` 归宿主所有，而一个
            // 能随便声称自己版本号的页面可以自己走通自己的门禁。
            let version = app.lock().map(|state| state.version.clone()).unwrap_or_default();
            plugins::set_enabled(&text(args, 0), arg(args, 1).as_bool() == Some(true), &version)
        }
        "plugin:remove" => plugins::remove(&text(args, 0)),
        // An empty path means "ask the user". The renderer's button calls `importPlugin()` with no
        // argument, exactly as it did against Electron, and Electron answered that by opening the
        // file dialog. Returning an error here instead is why the button looked dead: the call
        // succeeded, the answer was a failure object nobody displayed.
        // 空路径的意思是"去问用户"。渲染层的按钮就是不带参数调 `importPlugin()`，与它对 Electron 的
        // 调用一致，而 Electron 用打开文件对话框来回应。这里改成返回错误，正是按钮看起来没反应的
        // 原因：调用成功了，回来的失败对象没有任何地方显示。
        "plugin:import" => {
            let path = text(args, 0);
            if path.is_empty() {
                match crate::winutil::pick_file(
                    crate::main_window(),
                    "选择 BridgeTap 插件",
                    "jar",
                ) {
                    Some(picked) => plugins::import(&picked),
                    None => json!({ "cancelled": true }),
                }
            } else {
                plugins::import(std::path::Path::new(&path))
            }
        }
        // A dropped file arrives as bytes — WebView2 gives the page no path — so the host parks it
        // in a staging folder and hands back a path the ordinary import sequence can use.
        // 拖进来的文件是以字节到达的——WebView2 不把路径交给页面——所以宿主先把它停到暂存目录，再
        // 回一个普通导入流程能用的路径。
        "plugin:stage-bytes" => {
            let name = text(args, 0);
            let data = text(args, 1);
            plugins::stage_dropped(&name, &data)
        }
        "plugin:open-folder" => {
            let id = text(args, 0);
            crate::winutil::open_path(&plugins::root().join(&id));
            json!({ "ok": true })
        }
        "plugin:inspect" => {
            // The old inspector opened the descriptor and reported what would be installed. Reading
            // the same jar produces the same answer without a second code path.
            // 旧的检查器会打开描述符并报告将要装进去什么。读同一个 jar 就能得到同样的答案，不必写第二条路。
            let path = text(args, 0);
            let dir = std::path::Path::new(&path);
            let jar = if dir.is_dir() {
                std::fs::read_dir(dir)
                    .ok()
                    .and_then(|mut entries| entries.find_map(|e| e.ok()).map(|e| e.path()))
                    .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("jar"))
            } else {
                Some(dir.to_path_buf())
            };
            match jar {
                Some(jar) => plugins::inspect(&jar),
                None => json!({ "ok": false, "error": "no .jar in that folder" }),
            }
        }

        // Replays and islands of the bridgetap-replays plugin · bridgetap-replays 插件的回放与岛屿
        "media:list" => match crate::media::Kind::parse(&text(args, 0)) {
            Some(kind) => crate::media::list(kind),
            None => json!({ "ok": false, "error": "unknown kind" }),
        },
        "media:rename" => match crate::media::Kind::parse(&text(args, 0)) {
            Some(kind) => crate::media::rename(kind, &text(args, 1), &text(args, 2)),
            None => json!({ "ok": false, "error": "unknown kind" }),
        },
        "media:delete" => match crate::media::Kind::parse(&text(args, 0)) {
            Some(kind) => crate::media::delete(kind, &text(args, 1)),
            None => json!({ "ok": false, "error": "unknown kind" }),
        },
        "media:protect" => crate::media::set_protected(&text(args, 0), arg(args, 1).as_bool() == Some(true)),
        "media:import" => match crate::media::Kind::parse(&text(args, 0)) {
            Some(kind) => {
                let ext = if kind == crate::media::Kind::Replay { "btreplay" } else { "btisland" };
                match crate::winutil::pick_file(crate::main_window(), "BridgeTap", ext) {
                    Some(picked) => crate::media::import(kind, &picked),
                    None => json!({ "cancelled": true }),
                }
            }
            None => json!({ "ok": false, "error": "unknown kind" }),
        },
        "media:import-bytes" => match crate::media::Kind::parse(&text(args, 0)) {
            Some(kind) => crate::media::import_bytes(kind, &text(args, 1), &text(args, 2)),
            None => json!({ "ok": false, "error": "unknown kind" }),
        },
        "media:reveal" => match crate::media::Kind::parse(&text(args, 0)).and_then(|k| crate::media::path_of(k, &text(args, 1))) {
            Some(path) => {
                let _ = std::fs::create_dir_all(if path.extension().is_some() { path.parent().unwrap_or(&path) } else { &path });
                crate::winutil::reveal(&path);
                json!({ "ok": true })
            }
            None => json!({ "ok": false, "error": "invalid file" }),
        },
        "media:web-viewer" => {
            if let Some(path) = crate::media::path_of(crate::media::Kind::Replay, &text(args, 0)) {
                crate::winutil::reveal(&path);
            }
            crate::winutil::open_external(crate::media::WEB_VIEWER);
            json!({ "ok": true })
        }
        "media:request" => crate::media::request(&text(args, 0)),
        "media:game" => crate::media::game_state(),

        "inject:cancel" => json!({ "ok": true }),
        "log:read" => {
            let lines = arg(args, 0).as_u64().unwrap_or(300) as usize;
            let state = app.lock().unwrap();
            json!(crate::inject::tail_log(&state.local, lines))
        }
        "app:open-folder" => {
            let which = text(args, 0);
            let state = app.lock().unwrap();
            // "mod" is a *file* (`…\config\bridgetap.properties`), and `ShellExecuteW open` on an
            // unassociated `.properties` does nothing at all — which is exactly what the button did.
            // `reveal` selects it inside its folder instead, and falls back to the folder itself.
            // "mod" 是一个**文件**（`…\config\bridgetap.properties`），而对没有关联程序的
            // `.properties` 调 `ShellExecuteW open` 什么都不会发生——这正是那个按钮的表现。`reveal`
            // 改成在它所在的目录里选中它，取不到时退回到打开目录。
            let path = if which == "mod" {
                state.mod_file().unwrap_or_else(|| state.local.clone())
            } else {
                state.local.clone()
            };
            crate::winutil::reveal(&path);
            json!({ "ok": true })
        }
        "update:routes" => crate::updater::routes(),
        "i18n:index" => state::i18n_index(),
        // The renderer destructures `{code, dict, defaultLocale, locales, requested, auto, detected}`
        // from this answer. Returning the bare dictionary — the obvious thing — leaves every label on
        // screen as its own key, which is exactly what the first build of this port did.
        // 渲染层从这份回答里解构 `{code, dict, defaultLocale, locales, requested, auto, detected}`。
        // 直接返回裸字典（最直觉的写法）会让屏幕上每个标签都显示成自己的键名——这个移植的第一版
        // 就是这样。
        "i18n:load" => {
            let state = app.lock().unwrap();
            let requested = {
                let raw = text(args, 0);
                if raw.is_empty() { state.language.clone() } else { raw }
            };
            let index = state::i18n_index();
            let default_locale = index["default"].as_str().unwrap_or("zh-CN").to_string();
            let auto = requested == "auto";
            let code = if auto { default_locale.clone() } else { requested.clone() };
            json!({
                "code": code,
                "requested": requested,
                "auto": auto,
                "detected": Value::Null,
                "defaultLocale": default_locale,
                "locales": index["locales"],
                "dict": state::i18n_pack(&code)
            })
        }
        "window:opacity" => json!({ "ok": true, "dimmed": arg(args, 0).as_bool() == Some(true) }),
        // Explicit "not in this build" answers rather than silent nulls. Each of these is listed in
        // docs/RUST-REWRITE.md §5 with what the Electron build did.
        // 明确的"这个构建里没有"回答，而不是静默的 null。每一条都在 docs/RUST-REWRITE.md §5 里
        // 记着 Electron 版本当时做什么。
        other => json!({ "ok": false, "error": format!("not ported yet: {}", other) }),
    }
}

fn app_info(app: &Shared) -> Value {
    let state = app.lock().unwrap();
    let injector = crate::inject::injector_path(&state.exe_dir);
    json!({
        "version": state.version,
        "injectorPath": injector.to_string_lossy(),
        "injectorReady": injector.exists(),
        // No resident service in this build: injection spawns `inject.exe --pid` per attempt.
        // 这个构建没有常驻服务：每次注入直接拉起 `inject.exe --pid`。
        "service": Value::Null,
        "theme": { "mode": state.theme, "resolved": state::resolved_theme(&state.theme) }
    })
}
