// The window is the interface: a console behind it is noise, and it also flashes for a fraction of
// a second every time the launcher starts from the logon task.
// 窗口就是界面：背后多一个控制台是噪音，而且从登录任务启动时它会闪一下。
#![windows_subsystem = "windows"]

//! Process entry: window, webview, local server, dispatcher, tray, single instance.
//!
//! Order matters and mirrors the Electron build's `whenReady`: locale → tray (the window needs
//! somewhere to hide to) → window → IPC → presence. The one addition is the single-instance lock,
//! taken before anything is created so a second process exits immediately.
//!
//! 进程入口：窗口、webview、本地服务、分发器、托盘、单实例。
//!
//! 顺序与 Electron 版 `whenReady` 一致：语言 → 托盘（窗口需要有个"藏到这里"的地方）→ 窗口 → IPC →
//! 状态显示。多出来的一步是单实例锁，在任何东西创建之前拿，于是第二个进程立刻退出。

mod assets;
mod builtin;
mod http;
mod inject;
mod ipc;
mod logtail;
mod maintenance;
mod mcp;
mod media;
mod net;
mod plugins;
mod presence;
mod state;
mod store;
mod sys;
mod updater;
mod winutil;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use tao::dpi::{LogicalSize, PhysicalPosition};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::platform::windows::{EventLoopBuilderExtWindows, WindowExtWindows};
use tao::window::{Icon, WindowBuilder};
use wry::{PageLoadEvent, WebContext, WebViewBuilder, WebViewBuilderExtWindows};

use state::Shared;

const WINDOW_TITLE: &str = "Xelun · 启动器";

pub enum UserEvent {
    Ipc { id: u64, channel: String, args: Vec<Value> },
    Emit { channel: String, payload: Value },
    Reply { id: u64, payload: Value },
    Show,
    Quit,
}

static PROXY: Mutex<Option<EventLoopProxy<UserEvent>>> = Mutex::new(None);
static DIMMED: AtomicBool = AtomicBool::new(false);

/// The single-instance mutex, kept as the raw handle value.
///
/// <p>Raw because the update path has to close it from another thread before it starts the new build
/// — a named mutex lives exactly as long as some handle to it is open, so closing this one is what
/// makes the name free again. See `release_single_instance`.
///
/// 单实例互斥体，以原始句柄值保存。
///
/// <p>存原始值是因为更新路径要在另一个线程里关掉它，然后再拉起新构建——一个命名互斥体的寿命就是有人
/// 握着它的句柄那么长，关掉这个句柄名字才重新是空的。见 `release_single_instance`。
static SINGLE_INSTANCE: AtomicUsize = AtomicUsize::new(0);

/// Close the single-instance mutex so the next process can take it.
///
/// <p>Calling this while still running is deliberate: the new build checks the lock within
/// milliseconds of starting, and if it finds one it focuses our window and exits — after which we
/// exit too, and the update leaves nothing running at all. Releasing first, launching second, is the
/// only ordering that survives that check.
///
/// 关掉单实例互斥体，好让下一个进程能拿到它。
///
/// <p>还在运行就调用它是有意的：新构建启动后几毫秒内就会查这个锁，只要查到就会把我们的窗口提到前面
/// 然后退出——随后我们也退出，这次更新最后什么都不剩。先放锁、再拉起，是唯一能过那道检查的顺序。
fn release_single_instance() {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    let raw = SINGLE_INSTANCE.swap(0, Ordering::SeqCst);
    if raw != 0 {
        unsafe {
            let _ = CloseHandle(HANDLE(raw as *mut std::ffi::c_void));
        }
    }
}

/// Take the lock back after a launch that did not happen. Without this, a refused UAC prompt would
/// leave the running launcher unguarded — a second click on the desktop icon would start a duplicate.
/// 拉起失败后把锁拿回来。少了这一步，一次被拒绝的 UAC 会让还在运行的启动器失去保护——再点一次桌面
/// 图标就会开出第二个实例。
fn reacquire_single_instance() {
    if let Some(handle) = sys::acquire_single_instance() {
        SINGLE_INSTANCE.store(handle.0 as usize, Ordering::SeqCst);
        std::mem::forget(handle);
    }
}

/// Tint laid over the glass while the HUD stick is being dragged: `0xAABBGGRR`, 45 % black.
///
/// <p>Not a blur. The point of the effect is watching the HUD move *in the game*, and a blurred
/// backdrop would smear the very thing the player is aiming at. The tint is only there so the
/// panel's white text keeps its contrast over a bright sky.
///
/// 拖动 HUD 摇杆时铺在玻璃上的一层染色：`0xAABBGGRR`，45% 黑。
///
/// <p>不是模糊。这个效果的意义是看游戏里的 HUD 在动，模糊背景正好糊掉玩家正在对准的东西。这层染色只是
/// 为了让面板上的白字在亮天空上仍然有对比度。
const GLASS_TINT: u32 = 0x7300_0000;
static WINDOW_SHOWN: AtomicBool = AtomicBool::new(false);
/// The main window handle, for the few places that need an owner window (the Open dialog would
/// otherwise appear behind the launcher) . Stored as `isize` because handles are not `Send`.
/// 主窗口句柄，给少数几个需要"属主窗口"的地方用（否则"打开"对话框会跑到启动器后面去）。存成
/// `isize`，因为句柄不是 `Send`。
static MAIN_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

pub fn main_window() -> Option<windows::Win32::Foundation::HWND> {
    let raw = MAIN_HWND.load(Ordering::Relaxed);
    if raw == 0 {
        None
    } else {
        Some(windows::Win32::Foundation::HWND(raw as *mut std::ffi::c_void))
    }
}

pub fn request_show() {
    if let Ok(slot) = PROXY.lock() {
        if let Some(proxy) = slot.as_ref() {
            let _ = proxy.send_event(UserEvent::Show);
        }
    }
}

pub fn request_quit() {
    if let Ok(slot) = PROXY.lock() {
        if let Some(proxy) = slot.as_ref() {
            let _ = proxy.send_event(UserEvent::Quit);
        }
    }
}

/// Kept for the tray menu's foreground step; the window handle lives on this thread, so nothing to do.
pub fn request_window_foreground() {}

/// Milliseconds since the process started, for the stage lines in `launcher.log`.
///
/// <p>Startup is a chain of expensive one-time steps (WebView2 environment, profile creation, first
/// navigation). "It feels slow" is not actionable; "webview ready at 2810 ms" is.
///
/// 从进程启动到现在的毫秒数，用于 `launcher.log` 里的阶段行。
///
/// <p>启动是一串昂贵的一次性步骤（WebView2 环境、配置目录创建、首次导航）。"感觉有点慢"没法下手；
/// "webview ready at 2810 ms" 可以。
static STARTED_AT: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

fn stamp(label: &str) {
    let elapsed = STARTED_AT.get().map(|at| at.elapsed().as_millis()).unwrap_or(0);
    sys::log(&format!("boot: {label} at {elapsed} ms"));
}

fn main() {
    // The uninstall helper is this same binary started with `--cleanup-tree`: it must not take the
    // single-instance lock, create a window, or read settings — it only waits and deletes.
    // 卸载助手就是这个二进制带 `--cleanup-tree` 启动：它不能去抢单实例锁、不能建窗口、不能读设置——
    // 它只等待和删除。
    if maintenance::run_cleanup_helper_if_requested() {
        return;
    }
    let _ = STARTED_AT.set(std::time::Instant::now());
    let app: Shared = Arc::new(Mutex::new(state::App::new()));
    {
        let state = app.lock().unwrap();
        sys::init_log(&state.logs_dir());
        state::set_exe_dir(state.exe_dir.clone());
    }
    sys::log("start: app created");
    // The rename carried the old folders' contents over before anything was read; say so once, so a
    // user whose plugins suddenly appear in a new place has an explanation.
    // 更名在任何读取之前就把旧文件夹的内容搬了过来；这里说一次，好让"插件怎么跑到新地方去了"有个解释。
    if let Some(note) = app.lock().unwrap().migrated.clone() {
        sys::log(&note);
    }
    stamp("state ready");

    // Second instance: raise the first one's window and leave.
    // 第二个实例：把第一个的窗口提到前面然后退出。
    let Some(single) = sys::acquire_single_instance() else {
        sys::log("start: another instance is running, focusing it and exiting");
        sys::focus_existing_window(WINDOW_TITLE);
        return;
    };
    // Kept as a raw value and never closed here: `update:apply` closes it before starting the new
    // build. The wrapper is forgotten so there is exactly one owner of that handle.
    // 以原始值保留，不在这里关闭：`update:apply` 会在拉起新构建之前关掉它。包装值被 forget，
    // 于是那个句柄只有一个人负责。
    SINGLE_INSTANCE.store(single.0 as usize, Ordering::SeqCst);
    std::mem::forget(single);

    // The two plugins that ship with the launcher land in the plugin folder before anything reads it.
    // Three different things look there and none of them can see inside this exe: the plugin page's
    // list, the injector's `*.jar` scan, and the "does this plugin have settings" question. Seeding
    // after the single-instance lock means a second launch does not race the first over the same
    // folder.
    // 随启动器一起发的两个插件，在任何东西读那个目录之前先落地。有三处会看那里，而它们都看不见这个 exe
    // 内部：插件页的列表、注入器对 `*.jar` 的扫描、以及"这个插件有没有配置项"的判断。放在单实例锁之后
    // 播种，第二次启动就不会和第一次抢同一个目录。
    {
        let exe_dir = app.lock().unwrap().exe_dir.clone();
        let report = builtin::seed(&exe_dir);
        let seeded = report["seeded"].as_array().map(Vec::len).unwrap_or(0);
        let failed = report["failed"].as_array().map(Vec::len).unwrap_or(0);
        if seeded > 0 || failed > 0 {
            sys::log(&format!("builtin: {report}"));
        }
    }
    mcp::sync(&app);

    let start_hidden = std::env::args().any(|arg| arg == "--autostart")
        && app.lock().unwrap().settings["launchOnStartup"].as_bool() == Some(true);

    // Tray first: the close handler asks whether a tray exists, and a background start needs
    // somewhere for the window to be hidden to.
    // 托盘先建：关闭处理要问"托盘在不在"，后台启动也需要有个"藏到这里"的地方。
    //
    // The tray is created unconditionally now. It used to hang off `launchOnStartup`, on the theory
    // that the only reason to own a tray icon was to have somewhere to hide a logon-started window.
    // That stopped being true the moment "what the close button does" became a setting: a user who
    // never enabled autostart can still choose "minimise to tray", and with no tray in existence that
    // choice has nowhere to go — the close handler would find no icon to hide behind and quit anyway.
    // 托盘现在无条件创建。它原本挂在 `launchOnStartup` 上，理由是"持有托盘图标的唯一目的，是给开机
    // 自启的窗口一个藏身处"。在"关闭按钮做什么"变成一项设置的那一刻，这个理由就不成立了：从没开过
    // 自启的用户照样可以选"最小化到托盘"，而托盘不存在时这个选择无处可去——关闭处理会发现没有图标
    // 可藏，于是照样退出。
    {
        sys::create_tray("显示主窗口", "退出");
        sys::log(if sys::tray_exists() { "tray: ready" } else { "tray: could NOT be created" });
    }
    if app.lock().unwrap().settings["launchOnStartup"].as_bool() == Some(true) {
        // Re-register on every launch, not just when the switch is flipped: people move a portable
        // exe, and a logon entry pointing at the old path is a switch that does nothing. Logged
        // rather than swallowed — a silent failure here was half of why the last one went unnoticed.
        // 每次启动都重新登记，而不是只在拨开关时：便携版会被挪位置，指向旧路径的登录项就是一个不起作用
        // 的开关。失败要写日志而不是吞掉——上次那个问题有一半就是被静默吞掉的。
        let exe = sys::launch_target();
        match sys::sync_autostart(true, &exe) {
            Ok(_) => sys::log(&format!("autostart: registered for {}", exe.display())),
            Err(error) => sys::log(&format!("autostart: registration failed ({error})")),
        }
    }

    let token = format!(
        "{:016x}{:016x}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    );
    let (port, url) = match http::start(token) {
        Ok(pair) => pair,
        Err(error) => {
            sys::log(&format!("http: cannot start ({error})"));
            eprintln!("cannot start the local UI server: {error}");
            std::process::exit(1);
        }
    };

    // The replays plugin owns two of the seven tabs, and its own `showPages` switch decides whether
    // they exist. The page has to know that before its first paint: the tabs are markup, so a decision
    // made later in `boot()` is a bar that paints seven items and folds two away in front of the user.
    // Reading it here costs one descriptor-cached config read, before a window exists at all.
    //
    // An absent field means exactly what it means on the plugin's own page - not installed, or a
    // version that predates the switch - and both of those read as "show them".
    //
    // 回放插件拥有七个分段里的两个，由它自己的 `showPages` 开关决定它们存不存在。页面必须在首帧之前
    // 知道这件事：分段是写死在标记里的，等到 `boot()` 里再决定，就是先画出七项、再当着用户的面收起
    // 两项。在这里读只花一次走描述符缓存的配置读取，那时窗口都还不存在。
    //
    // 字段不存在时的含义与插件自己那一页完全一致——没装，或是版本里还没有这颗开关——两者都读作"显示"。
    //
    // The log segment is the same mechanism with the opposite default, but it is *this window's* own
    // setting, not a plugin's: the bar is ours, and the only code that ever reads the switch is this
    // process. So it is read straight out of `settings.json` — no descriptor, no properties file, and
    // it still answers correctly when BridgeTap is not installed at all.
    //
    // 运行日志那个分段是同一套机制、相反的默认值，但它是**这个窗口自己的**设置，不属于任何插件：
    // 那一栏是我们的，读这颗开关的代码只有这个进程。所以直接读 `settings.json`——不经过描述符、不经过
    // properties 文件，而且 BridgeTap 根本没装的时候它照样答得对。
    // `showLogTab` used to be declared as a BridgeTap setting, so a machine upgrading from that build
    // has the user's choice sitting in `bridgetap.properties` and nothing at all in `settings.json`.
    // Read it across once, before the hint below is built from it — otherwise the first launch after
    // the move silently folds away a segment the user had turned on.
    //
    // Absence in the settings file is what marks "not migrated yet"; the merged default (`false`) makes
    // the in-memory value useless for that question. The properties file is not rewritten here: saving
    // any BridgeTap setting drops the key (see `plugins::write_config`), and doing it twice is worse
    // than doing it once.
    //
    // `showLogTab` 曾经被声明为 BridgeTap 的设置，所以从那个构建升上来的机器上，用户的选择躺在
    // `bridgetap.properties` 里，而 `settings.json` 里什么都没有。在下面用提示拼地址之前先搬一次——
    // 否则搬完之后第一次启动会悄悄收起一个用户明明打开过的分段。
    //
    // 判据是"设置文件里没有这个键"：合并后的默认值（`false`）让内存里的值回答不了这个问题。
    // 这里不改写 properties：任何一次 BridgeTap 设置保存都会把那个键剔掉（见 `plugins::write_config`），
    // 改两遍比改一遍更糟。
    {
        let mut app_now = app.lock().unwrap();
        let declared = std::fs::read_to_string(app_now.settings_file())
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .map(|value| value.get("showLogTab").is_some())
            .unwrap_or(false);
        if !declared {
            let bridge = plugins::read_config("bridgetap", app_now.mod_file());
            let path = bridge["path"].as_str().unwrap_or("").to_string();
            let carried = std::fs::read_to_string(&path)
                .ok()
                .and_then(|text| {
                    text.lines()
                        .find(|line| line.trim_start().starts_with("showLogTab="))
                        .map(|line| line.splitn(2, '=').nth(1).unwrap_or("").trim().to_string())
                });
            if carried.as_deref() == Some("true") {
                state::write_app_settings(&mut app_now, &json!({ "showLogTab": true }));
            }
        }
    }

    let url = {
        let app_now = app.lock().unwrap();
        let mut hints: Vec<&str> = Vec::new();
        let replays = plugins::read_config("bridgetap-replays", app_now.mod_file());
        if replays["values"]["showPages"].as_str() == Some("false") {
            hints.push("tabs=0");
        }
        if app_now.settings["showLogTab"].as_bool() == Some(true) {
            hints.push("log=1");
        }
        if hints.is_empty() {
            url
        } else {
            format!("{url}?{}", hints.join("&"))
        }
    };

    let mut loop_builder = EventLoopBuilder::<UserEvent>::with_user_event();
    // The window is frameless, so the title bar is the page's own pixels and the drag has to be
    // started from the host. It is started with `WM_SYSCOMMAND` / `SC_MOVE`, not with a synthetic
    // caption click (`WM_NCLBUTTONDOWN` + `HTCAPTION`): DefWindowProc keeps a caption-click record,
    // and a caption click that lands inside the double-click interval of the click that *activated*
    // the window is read as the second half of a double click — the window maximises although the
    // user clicked once. `SC_MOVE` carries no caption semantics at all, so that pairing cannot
    // happen. "Double click = maximise" therefore has exactly one owner: the page's `dblclick`.
    // 窗口是无边框的，标题栏是页面自己画的像素，拖动只能由宿主发起。这里用 `WM_SYSCOMMAND` / `SC_MOVE`
    // 启动移动循环，而不是伪造一次标题栏点击（`WM_NCLBUTTONDOWN` + `HTCAPTION`）：DefWindowProc 会保留
    // 一份标题栏点击记录，落在"激活这块窗口的那一次点击"双击间隔内的标题栏点击会被当成双击的后半——
    // 于是用户只点了一下，窗口却最大化了。`SC_MOVE` 完全不带标题栏语义，这种配对不可能发生。
    // "双击 = 最大化"因此只剩一个主人：页面的 `dblclick` 处理器。
    //
    // `XELUN_MSGLOG=1` records the window messages that decide focus, hit-testing and system commands,
    // so a future "the window did something on its own" report can be answered with the message that
    // caused it rather than with a guess. Off by default; it writes a file per matching message.
    // `XELUN_MSGLOG=1` 记录决定焦点、命中测试与系统命令的那几条窗口消息，将来再遇到"窗口自己动了一下"
    // 的反馈，可以直接指出是哪条消息干的，而不是猜。默认关闭；每条命中的消息写一行文件。
    if std::env::var("XELUN_MSGLOG").is_ok() {
        // Same folder as the rest of the diagnostics, not `%TEMP%`: this is a file a user may be
        // asked to send, and `%TEMP%` is exactly where nobody looks.
        // 与其它诊断在同一个目录，不再放 `%TEMP%`：这是可能被要求发出来的文件，而 `%TEMP%` 正是没人
        // 会去看的地方。
        let msg_log = app.lock().unwrap().logs_dir().join("xelun-msg.log");
        loop_builder.with_msg_hook(move |raw| {
            if raw.is_null() {
                return false;
            }
            let message = unsafe { &*(raw as *const windows::Win32::UI::WindowsAndMessaging::MSG) };
            let interesting = matches!(
                message.message,
                0x0006 | 0x0021 | 0x0084 | 0x0086 | 0x0112 | 0x00A1 | 0x00A2 | 0x00A3 | 0x0201 | 0x0203
            );
            if !interesting {
                return false;
            }
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&msg_log)
            {
                let _ = writeln!(f, "msg=0x{:04X} w=0x{:X} l=0x{:X}", message.message, message.wParam.0, message.lParam.0);
            }
            false
        });
    }
    let event_loop = loop_builder.build();
    let proxy = event_loop.create_proxy();
    if let Ok(mut slot) = PROXY.lock() {
        *slot = Some(proxy.clone());
    }
    // The log page is a stream, and the agent writes to a file rather than to the injector's stdout.
    // Follow it from the moment the app starts, so the panel has the running session's lines the
    // first time the user opens it — not just whatever happens after.
    //
    // The file is rotated first: it is append-only across launches, and without this the panel's
    // first screenful is the archive of every previous session rather than this one.
    // 日志页是一个流，而 agent 写的是文件、不是注入器的 stdout。从应用启动就跟随它，用户第一次打开
    // 面板时看到的是已经在跑的这一局，而不是"从现在开始"之后才有的内容。
    //
    // 先轮转文件：它跨启动只追加，不做这一步，面板的第一屏是之前每一局的档案，而不是这一局。
    {
        let local = app.lock().unwrap().local.clone();
        let start = logtail::reset(&local);
        logtail::spawn(local, proxy.clone(), start);
    }

    // The window surface is painted before WebView2 has drawn anything: on a cold start that is the
    // stretch where the compositor holds an empty frame. Left at the default that frame is white, and a
    // white rectangle at full brightness is exactly the flash this change removes. Painting it in the
    // theme's own background colour makes the wait invisible — the window appears as the app it is
    // about to become.
    // 窗口表面会先于 WebView2 的任何绘制被合成：冷启动时那一段就是合成器手里那个空帧。默认是白色，
    // 一整块高亮白就是这次要消掉的闪。用主题自己的底色画它，这段等待就看不见了——窗口一出现就是它
    // 即将变成的样子。
    let surface = surface_color(&app);
    let resolved = state::resolved_theme(&app.lock().unwrap().theme).to_string();

    let window = WindowBuilder::new()
        .with_title(WINDOW_TITLE)
        .with_decorations(false)
        .with_inner_size(LogicalSize::new(1180.0, 760.0))
        .with_min_inner_size(LogicalSize::new(940.0, 620.0))
        // Created hidden in every case, then shown once the page has finished loading (or by the
        // fallback timer below). A hidden window cannot flash, whatever the renderer is doing.
        // 无论哪种情况都先建成隐藏，等页面加载完成再显示（或由下面的兜底定时器显示）。隐藏的窗口
        // 不可能闪，不管渲染进程当时在干什么。
        .with_visible(false)
        .with_background_color(surface)
        .with_window_icon(window_icon())
        .build(&event_loop)
        .expect("cannot create the window");

    stamp("window created");

    // Centre before showing, so the first frame is already in the right place: centring a visible
    // window shows the user a window jumping across the screen.
    // 先居中再显示，第一帧就在正确位置：对已经可见的窗口居中，用户看到的是它横跳一下。
    center_on_work_area(&window);
    MAIN_HWND.store(window.hwnd() as isize, Ordering::Relaxed);
    drop_window_frame(&window);
    // Installed after tao's own subclass, so it sees `WM_NCHITTEST` first and can refuse the resize
    // frame while the window is in the background. See `sys::guard_window_edges`.
    // 在 tao 自己的子类化之后安装，所以它会先看到 `WM_NCHITTEST`，可以在窗口处于后台时拒绝那条
    // 调整大小的边框。见 `sys::guard_window_edges`。
    sys::guard_window_edges(window.hwnd() as isize);

    // WebView2's own data directory (cache, Local Storage, GPU shaders) belongs in the launcher's
    // user-data folder, not inside the folder the portable shell extracts. Left to itself wry puts it
    // next to the exe, which means a new version starts with a cold cache and the extracted directory
    // grows a `Xelun.exe.WebView2` sibling.
    // WebView2 自己的数据目录（缓存、Local Storage、GPU 着色器）属于启动器的用户数据目录，而不是便携
    // 外壳解出来的那个文件夹。交给 wry 默认，它会放在 exe 旁边：新版本从冷缓存开始，解出来的目录里
    // 还会多出一个 `Xelun.exe.WebView2`。
    let mut web_context = WebContext::new(Some({
        let state = app.lock().unwrap();
        state.local.clone()
    }.join("webview")));

    let ipc_proxy = proxy.clone();
    // Same colour one layer down: WebView2 keeps its own background for the gap between "controller
    // attached" and "first paint of the document", and its default is white regardless of the page.
    // 同一只颜色再往下铺一层：从"控制器挂上"到"文档首帧"之间，WebView2 有自己的背景色，默认是白，
    // 与页面无关。
    // The embedded view renders one origin — the loopback server this process started — and nothing
    // else. Any other URL (the About page's author links are `target="_blank"`) goes to the system
    // browser: left alone, WebView2 would navigate the launcher itself to youtube.com, and there is
    // no address bar to come back from.
    // 内嵌视图只渲染一个源——本进程启动的回环服务——别的都不渲染。其他 URL（关于页的作者链接是
    // `target="_blank"`）交给系统浏览器：不管的话 WebView2 会把启动器本身导航到 youtube.com，而且
    // 没有地址栏可以退回来。
    let origin = format!("http://127.0.0.1:{}/", port);
    let nav_origin = origin.clone();
    let builder = WebViewBuilder::with_web_context(&mut web_context)
        .with_url(url)
        // Transparency has to be asked for on the *controller*: with an opaque default background
        // WebView2 composites its own surface opaquely and the window's alpha never reaches the
        // pixels. The page still paints `--bg` everywhere, so an opaque window looks exactly as it
        // did; the difference only shows while the HUD stick is being dragged.
        // 透明度必须向**控制器**申请：默认背景不透明时 WebView2 自己那层就是不透明的，窗口的 alpha
        // 到不了像素上。页面本身照旧整幅铺 `--bg`，所以不透明的窗口看起来和以前一模一样；差别只在拖
        // HUD 摇杆的那段时间里出现。
        .with_transparent(true)
        // No browser context menu anywhere in the window. It is Chromium's menu — Back, Refresh,
        // Save as, Print, Inspect — in an application that is not a browser: every item on it is
        // either meaningless here or a way to leave the app (Refresh reloads the UI and wipes the
        // session; Back goes nowhere). Diagnostics still have a path: `XELUN_DEBUG_PORT` + CDP.
        // 窗口里任何位置都没有浏览器右键菜单。那是 Chromium 的菜单——返回、刷新、另存为、打印、检查——
        // 出现在一个不是浏览器的应用里：上面每一项在这里要么没有意义，要么是离开应用的途径（刷新会重载
        // 界面并丢掉会话，返回无处可去）。诊断仍有路子：`XELUN_DEBUG_PORT` + CDP。
        .with_default_context_menus(false)
        .with_navigation_handler(move |target| {
            if target.starts_with(&nav_origin) || target == "about:blank" {
                return true;
            }
            crate::winutil::open_external(&target);
            false
        })
        .with_new_window_req_handler(|target| {
            crate::winutil::open_external(&target);
            false
        });
    let builder = match std::env::var("XELUN_DEBUG_PORT") {
        Ok(port) if !port.is_empty() => {
            builder.with_additional_browser_args(&format!("--remote-debugging-port={port}"))
        }
        _ => builder,
    };

    let load_proxy = proxy.clone();
    let webview = builder
        .with_initialization_script(&boot_theme_script(&resolved))
        .with_initialization_script(include_str!("bridge.js"))
        .with_on_page_load_handler(move |event, _url| {
            // `Finished` means the document, its stylesheets and its scripts are in. That is the
            // earliest moment where revealing the window cannot show an empty frame, and it is well
            // before "everything settled" — the page paints its own skeleton immediately.
            // `Finished` 表示文档、样式与脚本都已就位。这是"揭开窗口一定不会看到空帧"的最早时刻，
            // 而且远早于"一切都安顿好"——页面立刻就画出了自己的骨架。
            if matches!(event, PageLoadEvent::Finished) {
                stamp("page loaded");
            }
            if matches!(event, PageLoadEvent::Finished) && !start_hidden {
                let _ = load_proxy.send_event(UserEvent::Show);
            }
        })
        .with_ipc_handler(move |request| {
            let body = request.body().to_string();
            let Ok(message) = serde_json::from_str::<Value>(&body) else {
                return;
            };
            let id = message["id"].as_u64().unwrap_or(0);
            let channel = message["channel"].as_str().unwrap_or("").to_string();
            let args = message["args"].as_array().cloned().unwrap_or_default();
            let _ = ipc_proxy.send_event(UserEvent::Ipc { id, channel, args });
        })
        .build(&window)
        .expect("cannot create the webview");
    stamp("webview created");

    // The renderer never scans on its own. It renders whatever arrives as an `app:event` with kind
    // `targets`, exactly as it did under Electron, where the main process polled. Without this loop
    // the client list stays empty no matter what is running — the scan worked, the answer simply had
    // nobody to reach: `inject:list-targets` was only ever *asked*, never *pushed*.
    // 渲染层自己从不扫描。它只渲染以 `app:event`、kind 为 `targets` 到达的东西，与 Electron 时一样——
    // 那时是主进程在轮询。没有这个循环，客户端列表永远空着，不管实际跑着什么：扫描本身是好的，只是
    // 那个答案没有人送过去——`inject:list-targets` 一直只被"问"，从来没有被"推"。
    {
        let scan_proxy = proxy.clone();
        std::thread::spawn(move || {
            let mut last = String::new();
            loop {
                let targets = inject::scan();
                // Only push when the list actually changed: the renderer debounces by signature too,
                // but not sending an identical frame every 2.5 s is cheaper than sending one.
                // 只在列表真的变了才推：渲染层也会按签名去抖，但每 2.5 秒发一份完全相同的东西还是不如
                // 不发。
                let signature = serde_json::to_string(&targets).unwrap_or_default();
                if signature != last {
                    last = signature;
                    let event = UserEvent::Emit {
                        channel: "app:event".into(),
                        payload: json!({ "kind": "targets", "payload": { "targets": targets } }),
                    };
                    if scan_proxy.send_event(event).is_err() {
                        break;
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(2500));
            }
        });
    }

    // Versions before this one left their unpacked copies behind, and a stale copy of an old
    // launcher is both wasted space and a way to run the wrong build by accident. The Electron build
    // swept `app\*` on every start; this is the same sweep, on a thread so it never delays the window.
    // 之前的版本会把解出来的副本留在原地，既占空间，也给了"不小心运行了旧构建"一条路。Electron 版
    // 每次启动都会清扫 `app\*`；这里是同一条清扫，放在线程里，不拖慢窗口。
    {
        let local = app.lock().unwrap().local.clone();
        let current = env!("CARGO_PKG_VERSION").to_string();
        std::thread::spawn(move || {
            maintenance::purge_stale_helpers();
            maintenance::sweep_old_versions(&local, &current);
        });
    }

    // A page that never reports `Finished` (a stalled loopback server, a broken install) must not
    // leave an invisible application behind: after 2.5 s the window is shown regardless, and what is
    // showing is still the theme background rather than white.
    // 如果页面永远不报 `Finished`（回环服务卡住、安装损坏），也不能留下一个看不见的程序：2.5 秒后
    // 无条件显示窗口，那时铺着的仍然是主题底色而不是白色。
    if !start_hidden {
        let fallback = proxy.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(2500));
            if !WINDOW_SHOWN.load(Ordering::Relaxed) {
                let _ = fallback.send_event(UserEvent::Show);
            }
        });
    }

    if app.lock().unwrap().settings["discordPresence"].as_bool() != Some(false) {
        let text = {
            let state = app.lock().unwrap();
            presence_text(&state, &state.presence_key)
        };
        if !presence::start(&text) {
            sys::log("presence: discord not reachable, card disabled for this run");
        }
    }

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        // Tray clicks arrive as thread messages, not tao events; drain before parking.
        // 托盘点击是线程消息而不是 tao 事件；睡下之前先排空。
        sys::drain_messages();

        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => match close_action(&app) {
                // The setting decides, not the existence of a tray icon. "Minimise to tray" without a
                // tray would hide the window with nothing left to click, so it falls back to quitting
                // rather than making the launcher unreachable.
                // 由设置决定，而不是由托盘图标在不在决定。"最小化到托盘"而托盘不存在，会把窗口藏起来
                // 却没有任何东西可以点，所以退回退出，而不是让启动器再也叫不出来。
                CloseAction::Tray if sys::tray_exists() => {
                    window.set_visible(false);
                    sys::log("window: hidden to tray (closeAction=tray)");
                }
                other => {
                    sys::log(&format!("window: closing ({other:?})"));
                    mcp::shutdown();
                    presence::stop();
                    sys::destroy_tray();
                    *control_flow = ControlFlow::Exit;
                }
            },
            Event::WindowEvent {
                event: WindowEvent::Resized(_),
                ..
            } => {
                // Losing the window mid-drag must restore its opacity, or the next drag never sends
                // a fresh start edge. The Electron build did this in the main process for the same
                // reason; here it also has to tell the page.
                // 拖到一半窗口消失必须把窗口透明度还原，否则下一次拖动不会发新的开始边沿。Electron 版
                // 出于同样的理由在主进程做这件事；这里还得告诉页面。
                if DIMMED.swap(false, Ordering::Relaxed) {
                    set_window_glass(&window, surface_color(&app), false, 0);
                    let _ = proxy.send_event(UserEvent::Emit {
                        channel: "window:opacity-reset".into(),
                        payload: Value::Null,
                    });
                }
                let _ = proxy.send_event(UserEvent::Emit {
                    channel: "window:state".into(),
                    payload: json!(window.is_maximized()),
                });
            }
            Event::UserEvent(UserEvent::Show) => {
                WINDOW_SHOWN.store(true, Ordering::Relaxed);
                // Restore before showing, and pull the window to the front with the window manager
                // rather than only with `set_focus`. `set_focus` alone is refused whenever this
                // process is not already the foreground one, and a window that is technically
                // visible but still behind the app the user is looking at reads as "nothing
                // happened" — which is exactly how a dead tray double-click was reported.
                // 先还原再显示，并且用窗口管理器把窗口提到前面，而不是只靠 `set_focus`。当本进程还不
                // 是前台进程时，单独 `set_focus` 会被拒绝；而一个技术上可见、却仍然停留在用户正在看的
                // 应用后面的窗口，读起来就是"什么都没发生"——托盘双击失灵正是这么被报告的。
                window.set_minimized(false);
                window.set_visible(true);
                raise_window(&window);
                force_foreground(&window);
                window.set_focus();
            }
            Event::UserEvent(UserEvent::Quit) => {
                mcp::shutdown();
                presence::stop();
                sys::destroy_tray();
                *control_flow = ControlFlow::Exit;
            }
            Event::UserEvent(UserEvent::Reply { id, payload }) => {
                reply(&webview, id, &payload);
            }
            Event::UserEvent(UserEvent::Ipc { id, channel, args }) => {
                handle_ipc(&app, &webview, &proxy, &window, id, &channel, &args);
            }
            Event::UserEvent(UserEvent::Emit { channel, payload }) => {
                mcp::publish_event(channel.as_str(), payload.clone());
                if channel == "app:event" {
                    note_presence(&app, &payload);
                }
                let script = format!(
                    "window.__bt_emit({}, {})",
                    serde_json::to_string(&channel).unwrap_or_else(|_| "\"\"".into()),
                    serde_json::to_string(&payload).unwrap_or_else(|_| "null".into())
                );
                let _ = webview.evaluate_script(&script);
            }
            _ => {}
        }
    });
}

/// What the close button does, as a setting rather than as an inference from whether a tray exists.
///
/// <p>`tray` hides the window and leaves the process running; `quit` ends it. Both the caption's
/// close button and the page's own close control go through this, so the two cannot disagree.
///
/// 关闭按钮做什么，是一项设置，而不是从"托盘在不在"推断出来的结论。
///
/// <p>`tray` 把窗口藏起来、进程继续跑；`quit` 结束进程。标题栏的关闭按钮和页面自己的关闭控件都走
/// 这里，两处不可能不一致。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CloseAction {
    Tray,
    Quit,
}

fn close_action(app: &Shared) -> CloseAction {
    match app.lock().map(|state| state.settings["closeAction"].clone()) {
        Ok(Value::String(mode)) if mode == "tray" => CloseAction::Tray,
        // Explicit "tray" is the only opt-in to backgrounding. Missing or malformed values follow
        // the default close behaviour and terminate the application.
        // 只有显式 "tray" 才选择后台驻留；缺失或非法值都遵循默认，直接退出应用程序。
        _ => CloseAction::Quit,
    }
}

/// Keep the Discord card in step with the injection phase.
fn note_presence(app: &Shared, payload: &Value) {
    if payload["kind"].as_str() != Some("phase") {
        return;
    }
    let phase = payload["payload"]["phase"].as_str().unwrap_or("idle");
    let detail = payload["payload"]["detail"].as_str().unwrap_or("");
    let key = presence_key(phase, detail);
    let state = app
        .lock()
        .map(|mut app| {
            // Remembered before rendering: a language change re-renders this same key.
            // 先记下来再渲染：换语言时重画的正是这个键。
            app.presence_key = key.to_string();
            presence_text(&app, key)
        })
        .unwrap_or_default();
    presence::update(&state);
}

/// Re-render the Discord card in whatever language the settings now say.
///
/// <p>Called right after `appLanguage` is written. The card was rendered from a dictionary lookup
/// at the moment the last phase event arrived, so without this it keeps the old language until the
/// next injection — the window and the card disagreeing is exactly what "the language setting only
/// half worked" looks like.
///
/// 按设置里现在的语言把状态卡重画一遍。
///
/// <p>在 `appLanguage` 落盘之后立刻调用。卡片是上一次阶段事件到达时查字典画出来的，不重画就会一直用
/// 旧语言直到下次注入——窗口与卡片说的不是同一门语言，正是"语言设置只生效了一半"的样子。
fn refresh_presence(app: &Shared) {
    let state = app
        .lock()
        .map(|app| presence_text(&app, &app.presence_key))
        .unwrap_or_default();
    presence::update(&state);
}

fn presence_key<'a>(phase: &'a str, detail: &str) -> &'a str {
    match phase {
        "failed" => "failed",
        "attached" => "attached",
        "injecting" => "injecting",
        "scanning" => "scanning",
        _ if detail == "no-targets" => "idle",
        _ => "ready",
    }
}

/// Resolve the app's language setting to a code that has a dictionary.
///
/// <p>`auto` means "whatever the default locale is", and the default locale is a property of the
/// asset bundle (`i18n/index.json`), not a constant. Spelling `"zh-CN"` here is what made the card
/// disagree with the window the moment the default changed.
///
/// 把设置里的语言解析成一个真有字典的代码。
///
/// <p>`auto` 的意思是"跟着默认语言走"，而默认语言是资源包（`i18n/index.json`）的属性，不是常量。
/// 在这里写死 `"zh-CN"`，正是默认值一改卡片就跟窗口对不上的原因。
fn resolved_language(app: &state::App) -> String {
    if app.language != "auto" {
        return app.language.clone();
    }
    state::i18n_index()["default"]
        .as_str()
        .unwrap_or("zh-CN")
        .to_string()
}

fn presence_text(app: &state::App, key: &str) -> String {
    let pack = state::i18n_pack(&resolved_language(app));
    pack[&format!("presence.{}", key)]
        .as_str()
        .unwrap_or("Xelun Launcher")
        .to_string()
}

fn handle_ipc(
    app: &Shared,
    webview: &wry::WebView,
    proxy: &EventLoopProxy<UserEvent>,
    window: &tao::window::Window,
    id: u64,
    channel: &str,
    args: &[Value],
) {
    match channel {
        "window:control" => {
            match args.first().and_then(|v| v.as_str()).unwrap_or("") {
                "minimize" => window.set_minimized(true),
                "maximize" => window.set_maximized(!window.is_maximized()),
                "close" => {
                    if close_action(app) == CloseAction::Tray && sys::tray_exists() {
                        window.set_visible(false);
                        sys::log("window: hidden to tray (closeAction=tray)");
                    } else {
                        // Telling the shell to drop the icon before the process ends is what keeps a
                        // ghost tray icon from sitting there until the pointer happens to hover it:
                        // an icon is only removed by `NIM_DELETE`.
                        // 在进程结束前告诉外壳删掉图标，才不会留下一个幽灵托盘图标一直挂到指针偶然扫过：
                        // 图标只会被 `NIM_DELETE` 移除。
                        mcp::shutdown();
                        presence::stop();
                        sys::destroy_tray();
                        std::process::exit(0);
                    }
                }
                _ => {}
            }
            reply(webview, id, &json!({ "ok": true }));
        }
        "window:drag-start" => {
            let x = args.first().and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let y = args.get(1).and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            begin_window_drag(&window, x, y);
        }
        "window:drag-move" => {
            let x = args.first().and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let y = args.get(1).and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            apply_window_drag(&window, x, y);
        }
        "window:drag-end" => end_window_drag(),
        // Electron dimmed the whole window with `setOpacity` while the HUD stick was being dragged,
        // so the HUD in the game stayed visible *through* the launcher. A layered-window alpha cannot
        // reproduce that here: WebView2 draws into the window through DirectComposition, which the
        // window's own `LWA_ALPHA` never touches (measured: `WS_EX_LAYERED` set, alpha 1, pixels
        // unchanged). What does work is making the window's *surface* transparent and letting the
        // window-manager backdrop through: the app's background brush is detached, the accent policy
        // paints a translucent sheet, and the page's own shell steps aside so the game shows.
        // Electron 拖 HUD 摇杆时用 `setOpacity` 让整个窗口变淡，于是游戏里的 HUD 能**透过**启动器看见。
        // 分层窗口的 alpha 在这里复现不了：WebView2 通过 DirectComposition 往窗口里画，窗口自己的
        // `LWA_ALPHA` 碰不到那层（实测：`WS_EX_LAYERED` 已置位、alpha=1，像素一点没变）。真正管用的是把
        // 窗口的**表面**变透明、让窗口管理器的底衬透出来：摘掉窗口的背景刷子、用 accent 策略铺一层半透明，
        // 再让页面自己的外壳让开，游戏就露出来了。
        "window:opacity" => {
            let dim = args.first().and_then(|v| v.as_bool()).unwrap_or(false);
            DIMMED.store(dim, Ordering::Relaxed);
            let tint = if dim { GLASS_TINT } else { 0 };
            set_window_glass(&window, surface_color(&app), dim, tint);
            reply(webview, id, &json!({ "ok": true, "dimmed": dim }));
        }
        // A file has just been dragged over the window: bring it to the front once. Not "keep it on
        // top" — that would cover the window the file is being dragged out of for as long as the
        // drag lasts, and leave the launcher pinned over everything if the drag never reported an end.
        // 文件刚被拖到窗口上：把它提到最前一次。不是"保持置顶"——那会在整个拖拽期间挡住文件正被拖出来的
        // 那个窗口，而且一旦拖拽没有报告结束，启动器就会一直钉在所有东西之上。
        "window:raise" => {
            raise_window(&window);
            reply(webview, id, &json!({ "ok": true }));
        }
        "app:elevate" => {
            let relaunched = winutil::relaunch_elevated();
            reply(webview, id, &json!({ "ok": relaunched }));
            if relaunched {
                mcp::shutdown();
                std::process::exit(0);
            }
        }
        // Two audiences, two shapes. `runScan()` in the page reads the *return value* as an array to
        // decide its polling cadence (`Array.isArray(targets)`), while the list itself is painted from
        // the pushed event above. Returning `{targets, ok}` — the obvious shape — made `runScan` fall
        // back to "found nothing" forever.
        // 两个受众、两种形状。页面里的 `runScan()` 把**返回值**当数组读，用来决定轮询节奏
        // （`Array.isArray(targets)`）；而列表本身是由上面那个被推送的事件画出来的。返回
        // `{targets, ok}` 这种"想当然"的形状，会让 `runScan` 永远退回"什么也没找到"。
        "inject:list-targets" => {
            let targets = inject::scan();
            let _ = proxy.send_event(UserEvent::Emit {
                channel: "app:event".into(),
                payload: json!({ "kind": "targets", "payload": { "targets": targets } }),
            });
            reply(webview, id, &Value::Array(targets));
        }
        "log:export" => {
            let local = app.lock().unwrap().local.clone();
            reply(webview, id, &maintenance::export_logs(&local));
        }
        "app:uninstall" => {
            let keep = args
                .first()
                .and_then(|v| v["keepConfig"].as_bool())
                .unwrap_or(false);
            let (user_data, local) = {
                let state = app.lock().unwrap();
                (state.user_data.clone(), state.local.clone())
            };
            let result = maintenance::uninstall(&user_data, &local, keep);
            reply(webview, id, &result);
            mcp::shutdown();
            presence::stop();
            let _ = sys::sync_autostart(false, &sys::launch_target());
            sys::destroy_tray();
            std::thread::spawn(|| {
                std::thread::sleep(std::time::Duration::from_secs(3));
                std::process::exit(0);
            });
        }
        // The three slow channels: HTTP must not run on the event-loop thread, so the reply is
        // delivered later through `UserEvent::Reply` while the window keeps painting.
        // 三个慢通道：HTTP 不能跑在事件循环线程上，回应稍后通过 `UserEvent::Reply` 送达，期间窗口照常绘制。
        "update:check" | "update:probe-mirrors" | "update:download" => {
            let channel = channel.to_string();
            let args = args.to_vec();
            let version = app.lock().unwrap().version.clone();
            let sender = proxy.clone();
            std::thread::spawn(move || {
                let payload = run_update(&channel, &args, &version, &sender);
                let _ = sender.send_event(UserEvent::Reply { id, payload });
            });
        }
        // Publishing a replay is an upload: it hands the whole file to a remote service and then
        // opens the link it gets back. Off the loop for the same reason as the two below — the
        // window must keep painting while the bytes travel.
        // 发布回放是一次上传：把整份文件交给远端服务，再打开换回来的链接。与下面两个通道同样的理由挪出
        // 事件循环——字节在路上时窗口得照常绘制。
        "media:share" | "media:web-viewer" => {
            let file = args.first().and_then(|v| v.as_str()).unwrap_or("").to_string();
            let sender = proxy.clone();
            std::thread::spawn(move || {
                let payload = media::share(&file);
                let _ = sender.send_event(UserEvent::Reply { id, payload });
            });
        }
        // Three HTTP channels, off the loop for the same reason: a catalogue fetch is a round trip
        // to GitHub, a download is a file transfer, and the version pass is one request per plugin.
        // On the event-loop thread any of them freezes the window for as long as the network takes.
        // 三个 HTTP 通道，同样不在事件循环上跑：取目录是一次到 GitHub 的往返，下载是一次文件传输，而
        // 版本那一轮是每个插件一次请求。放在事件循环线程上，其中任何一个都会让窗口冻住网络那么久。
        "store:catalog" | "store:install" | "store:versions" => {
            let channel = channel.to_string();
            let url = args.first().and_then(|v| v.as_str()).unwrap_or("").to_string();
            let links: Vec<String> = args
                .first()
                .and_then(|v| v.as_array())
                .map(|list| {
                    list.iter()
                        .filter_map(|entry| entry.as_str().map(|text| text.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            // Opening the store asks for the cloud's state now, not the state this process happened
            // to remember. The page passes `fresh` on every open and on "refresh"; a repaint inside
            // the same visit passes nothing and reuses the answers it already has.
            // 打开商店要的是云端此刻的状态，不是这个进程碰巧记住的状态。页面在每次打开和"刷新"时传
            // `fresh`；同一次访问里的重绘不传，复用它已经拿到的答案。
            let fresh = args.get(1).and_then(|v| v.as_bool()).unwrap_or(false);
            let sender = proxy.clone();
            let emitter = proxy.clone();
            std::thread::spawn(move || {
                // Install is the only store call that streams: it reports bytes so the card can put a
                // progress bar where its button was. The catalogue and the version pass answer once.
                // 安装是商店里唯一一次流式传输：它报字节数，好让卡片把按钮的位置换成进度条。目录和
                // 版本那一轮都只应答一次。
                let emit = |received: u64, total: u64| {
                    let _ = emitter.send_event(UserEvent::Emit {
                        channel: "store:progress".into(),
                        payload: json!({ "received": received, "total": total }),
                    });
                };
                let payload = match channel.as_str() {
                    "store:catalog" => store::catalog(),
                    "store:versions" => store::versions(&links, fresh),
                    _ => store::install(&url, &emit),
                };
                let _ = sender.send_event(UserEvent::Reply { id, payload });
            });
        }
        // The last step of an update: hand the session over to the downloaded build.
        //
        // <p>The downloaded file *is* the new launcher, so "installing" means "become it" — there is
        // no separate installer to hand the job to. Two things have to happen in this order:
        // the single-instance mutex is released, then the new build is started, then this process
        // exits. Start first and the child finds the lock, focuses our window and quits; exit first
        // and nothing is left to start it. The 500 ms after the spawn is what lets the reply reach
        // the page before the window disappears.
        //
        // 更新的最后一步：把这一场会话交给下载下来的构建。
        //
        // <p>下载下来的是新启动器本身，所以"安装"就是"变成它"——没有单独的安装器可以托付。两件事必须
        // 按这个顺序发生：先放掉单实例互斥体、再拉起新构建、最后本进程退出。先拉起，子进程会查到锁、
        // 把我们的窗口提到前面然后自己退出；先退出，就没有东西去拉起它了。拉起之后那 500 毫秒，是让
        // 回应在窗口消失之前送到页面。
        "update:apply" => {
            let file = args.first().and_then(|v| v.as_str()).unwrap_or("").to_string();
            let sender = proxy.clone();
            // Off the event loop: when the update needs administrator, `runas` blocks until the
            // consent dialog is answered, and a frozen window during a UAC prompt reads as a crash.
            // 不在事件循环上：更新需要管理员时，`runas` 会一直阻塞到同意框被回答，而 UAC 期间窗口冻住
            // 看起来就是崩了。
            std::thread::spawn(move || {
                release_single_instance();
                let result = updater::apply(&file);
                let started = result["ok"].as_bool() == Some(true);
                if !started {
                    reacquire_single_instance();
                }
                let _ = sender.send_event(UserEvent::Reply { id, payload: result });
                if started {
                    presence::stop();
                    mcp::shutdown();
                    std::thread::sleep(std::time::Duration::from_millis(500));
                    std::process::exit(0);
                }
            });
        }
        "inject:start" => {
            let pid = args.first().and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let exe_dir = app.lock().unwrap().exe_dir.clone();
            reply(webview, id, &json!({ "accepted": pid != 0 }));
            if pid == 0 {
                return;
            }
            let emitter = proxy.clone();
            let phase = |name: &str, detail: Option<&str>| {
                let mut payload = json!({ "phase": name });
                if let Some(detail) = detail {
                    payload["detail"] = json!(detail);
                }
                let _ = emitter.send_event(UserEvent::Emit {
                    channel: "app:event".into(),
                    payload: json!({ "kind": "phase", "payload": payload }),
                });
            };
            phase("injecting", Some("attach"));
            let probe = proxy.clone();
            std::thread::spawn(move || {
                let emitter = probe.clone();
                let result = inject::inject(pid, &exe_dir, |stream, line| {
                    let _ = emitter.send_event(UserEvent::Emit {
                        channel: "app:event".into(),
                        payload: json!({ "kind": "output", "payload": { "stream": stream, "line": line } }),
                    });
                });
                let ok = result["accepted"].as_bool() == Some(true);
                // The failure carries enough for the page to say something useful: the error code
                // picks the sentence, and `plugins` fills in which plugin is stuck so the player
                // knows what to close. A bare code would only grey the button out.
                // 失败里带够页面能说人话的信息：错误码决定用哪一句，`plugins` 补上卡住的是哪个插件，
                // 玩家才知道该关什么。只给一个码，页面上就只是按钮变灰。
                let failed = json!({
                    "phase": "failed",
                    "detail": result["error"],
                    "plugins": result["plugins"].clone()
                });
                let _ = probe.send_event(UserEvent::Emit {
                    channel: "app:event".into(),
                    payload: json!({
                        "kind": "phase",
                        "payload": if ok { json!({ "phase": "attached", "detail": "agent-loaded" }) }
                                  else { failed }
                    }),
                });
            });
        }
        other => {
            let payload = ipc::dispatch(app, other, args);
            if matches!(
                other,
                "settings:write-app"
                    | "settings:write-mod"
                    | "plugin:set-enabled"
                    | "plugin:config-write"
                    | "plugin:import"
                    | "plugin:remove"
            ) {
                mcp::publish_event(
                    "launcher.ipc.changed",
                    json!({ "channel": other, "args": args, "result": payload }),
                );
            }
            reply(webview, id, &payload);
        }
    }
}

/// The update channels, run off the UI thread. `emit` is how progress and per-route results reach the
/// page while the request is still in flight.
/// 更新通道，跑在界面线程之外。`emit` 是请求还在进行时进度与逐线路结果抵达页面的方式。
fn run_update(channel: &str, args: &[Value], version: &str, proxy: &EventLoopProxy<UserEvent>) -> Value {
    let emit = |name: &str, payload: Value| {
        let _ = proxy.send_event(UserEvent::Emit {
            channel: name.into(),
            payload,
        });
    };
    match channel {
        "update:check" => {
            let via_mirror = args
                .first()
                .and_then(|options| options["via"].as_str())
                .map(|via| via == "mirror")
                .unwrap_or(false);
            updater::check(via_mirror, version)
        }
        "update:probe-mirrors" => {
            let url = args.first().and_then(|v| v.as_str()).unwrap_or("").to_string();
            updater::probe(&url, version, &|result| emit("update:mirror", result))
        }
        "update:download" => {
            let update = args.first().cloned().unwrap_or(Value::Null);
            let mirror = args.get(1).and_then(|v| v.as_str()).map(|v| v.to_string());
            updater::download(&update, mirror.as_deref(), &|received, total| {
                emit("update:progress", json!({ "received": received, "total": total }))
            })
        }
        _ => json!({ "ok": false, "error": "unknown update channel" }),
    }
}

fn reply(webview: &wry::WebView, id: u64, payload: &Value) {
    if id == 0 {
        return;
    }
    let body = serde_json::to_string(payload).unwrap_or_else(|_| "null".into());
    let _ = webview.evaluate_script(&format!("window.__bt_reply({}, {})", id, body));
}

/// The colour the window paints before anything else exists, in the theme the app is about to use.
///
/// <p>These two literals are `--bg` from `styles/tokens.css` (`#0a0a0a` dark, `#f4f4f4` light). They
/// have to match, or the seam between "window surface" and "first painted document" becomes visible
/// as a colour step — a different flash, not a smaller one.
///
/// 在所有东西存在之前窗口要铺的颜色，取的是应用即将使用的主题。
///
/// <p>这两个字面量就是 `styles/tokens.css` 里的 `--bg`（深色 `#0a0a0a`、浅色 `#f4f4f4`）。它们必须
/// 一致，否则"窗口表面"与"文档首帧"之间会出现一道颜色台阶——那是另一种闪，不是更小的闪。
fn surface_color(app: &Shared) -> (u8, u8, u8, u8) {
    let mode = app.lock().unwrap().theme.clone();
    match state::resolved_theme(&mode) {
        "dark" => (10, 10, 10, 255),
        _ => (244, 244, 244, 255),
    }
}

/// Pin `data-theme` before the first stylesheet resolves, so the document never paints in the wrong
/// scheme.
///
/// <p>The page has a `prefers-color-scheme` fallback, but WebView2 answers that query from its own
/// default, which does not know about the launcher's setting. An initialization script runs at
/// document start — earlier than any page script — so the attribute is there before the first layout.
///
/// 在首张样式表生效之前就把 `data-theme` 钉住，文档于是不会用错配色画第一帧。
///
/// <p>页面自带 `prefers-color-scheme` 兜底，但 WebView2 对这条查询的回答来自它自己的默认值，它不知道
/// 启动器的设置。初始化脚本在 document start 运行——早于页面自己的任何脚本——所以首帧布局之前这个
/// 属性就已经在了。
fn boot_theme_script(theme: &str) -> String {
    // Re-applied on DOMContentLoaded because the HTML element is not guaranteed to exist at
    // document start; `setAttribute` on a null element would be the one silent failure here.
    // 在 DOMContentLoaded 时再设一次，因为 document start 阶段不保证 HTML 元素已经存在；对 null
    // 元素调 `setAttribute` 会是这里唯一一种静默失败。
    let template = "(function(){var t='__THEME__';function a(){var d=document.documentElement;if(d&&d.getAttribute('data-theme')!==t){d.setAttribute('data-theme',t);}}a();document.addEventListener('DOMContentLoaded',a,{once:true});})();";
    template.replace("__THEME__", theme)
}

/// Window drag, driven by the page instead of by the window manager.
///
/// <p>Every caption route the system offers shares one click record: `WM_NCLBUTTONDOWN` +
/// `HTCAPTION` obviously, and `WM_SYSCOMMAND` + `SC_MOVE` too — user32 ends up sending the former
/// itself once the move loop starts. A caption click that follows the click which *activated* the
/// window inside the double-click interval is then read as the second half of a double click, and
/// the window maximises on what the user experienced as a single click. There is no flag to turn
/// that pairing off, so the drag stops borrowing caption semantics at all: the page reports where
/// the pointer is, the host moves the window by the same delta. "Double click = maximise" is left
/// with exactly one owner — the page's `dblclick` handler.
///
/// <p>State is a cursor origin and a window origin, captured once per drag. `id` 0 is the page's
/// fire-and-forget call, so none of these three channels reply.
///
/// 窗口拖动由页面驱动，不再借窗口管理器的手。
///
/// <p>系统提供的每一条标题栏路径都共用同一份点击记录：`WM_NCLBUTTONDOWN` + `HTCAPTION` 明摆着，
/// `WM_SYSCOMMAND` + `SC_MOVE` 也一样——移动循环一开，user32 自己就把前一条发了出去。于是落在"激活
/// 这块窗口的那一次点击"双击间隔内的标题栏点击被当成双击的后半，用户只点了一下，窗口却最大化了。
/// 这个配对没有开关可关，所以拖动干脆不再借标题栏语义：页面报指针在哪，宿主按同样的位移移动窗口。
/// "双击 = 最大化"因此只剩一个主人——页面的 `dblclick` 处理器。
///
/// <p>状态是一组"指针原点 + 窗口原点"，每次拖动只取一次。`id` 0 是页面的即发即忘调用，这三个通道
/// 都不回复。
fn drag_state() -> std::sync::MutexGuard<'static, Option<(i32, i32, i32, i32)>> {
    static DRAG: Mutex<Option<(i32, i32, i32, i32)>> = Mutex::new(None);
    DRAG.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn begin_window_drag(window: &tao::window::Window, x: i32, y: i32) {
    // Dragging a maximised window restores it, the way a caption drag does — otherwise the window
    // would stay maximised while its restored position silently walks off with the pointer. The
    // grab point keeps its horizontal ratio across the window and sits `GRAB_Y` below the top edge.
    // 拖动最大化的窗口先还原，与标题栏拖动一致——否则窗口一直最大着，还原后的位置却在跟着指针悄悄跑。
    // 抓取点沿用它在窗口宽度上的比例，并落在顶边下方 `GRAB_Y` 处。
    const GRAB_Y: i32 = 14;
    if window.is_maximized() {
        let screen = window
            .current_monitor()
            .map(|monitor| monitor.size().width as f64)
            .unwrap_or(0.0);
        let maximised = window.outer_position().unwrap_or(PhysicalPosition::new(0, 0));
        let ratio = if screen > 0.0 {
            ((x - maximised.x) as f64 / screen).clamp(0.0, 1.0)
        } else {
            0.5
        };
        window.set_maximized(false);
        let width = window.outer_size().width as f64;
        let left = x - (ratio * width) as i32;
        let _ = window.set_outer_position(PhysicalPosition::new(left, y - GRAB_Y));
    }
    let origin = window.outer_position().unwrap_or(PhysicalPosition::new(0, 0));
    *drag_state() = Some((x, y, origin.x, origin.y));
}

fn apply_window_drag(window: &tao::window::Window, x: i32, y: i32) {
    let Some((from_x, from_y, win_x, win_y)) = *drag_state() else {
        return;
    };
    let _ = window.set_outer_position(PhysicalPosition::new(
        win_x + (x - from_x),
        win_y + (y - from_y),
    ));
}

fn end_window_drag() {
    *drag_state() = None;
}

/// Bring the window to the front of the ordinary stack without leaving it above everything.
///
/// <p>Two `SetWindowPos` calls, back to back, and the second one is not a correction — it is the
/// point. Entering the topmost band is the only way a window owned by a background-ish process can
/// reorder itself: `SetForegroundWindow` is refused by the foreground lock exactly while the user is
/// holding the mouse down in another process, which is the only moment this feature runs. Leaving the
/// band immediately afterwards keeps the result: the window is now the frontmost *ordinary* window,
/// so it is visible during the drag, other topmost windows still cover it, and clicking anywhere else
/// puts it back where it was.
///
/// <p>No delay between the two: any gap is time spent covering the window the file is being dragged
/// out of, and the user asked for a raise, not for a moment of being on top.
///
/// <p>`SWP_NOACTIVATE` on both calls: raising must not take focus from whatever the drag started in —
/// some source applications cancel the drag when that happens.
///
/// 把窗口提到普通层级的最前面，但不留在所有窗口之上。
///
/// <p>两次 `SetWindowPos`，背靠背，第二次不是纠正——它才是重点。进入 topmost 组是一个后台进程拥有的
/// 窗口唯一能重排自己的办法：`SetForegroundWindow` 会在用户鼠标按在别的进程里时被前台锁拒绝，而这正是
/// 这个功能唯一运行的时刻。紧接着退出该组保住了结果：此刻它是**普通**窗口里最前面的一个，所以拖拽期间
/// 看得见，别的置顶窗口照样能盖住它，点一下别处它就回到原来的位置。
///
/// <p>两次之间没有延迟：任何间隙都是在挡着文件正被拖出来的那个窗口，而用户要的是"抬一下"，不是
/// "在上面待一会儿"。
///
/// <p>两次调用都带 `SWP_NOACTIVATE`：抬升不能把焦点从拖拽起始的地方抢走——有些来源程序一旦如此就
/// 取消这次拖拽。
/// Take the foreground even when the shell did not hand it to us.
///
/// <p>`SetForegroundWindow` is refused for a process that does not already own the foreground, and
/// that is the normal case here: the window is restored by a second copy of the launcher, a tray
/// click, or a logon start — none of which are "the user just clicked this app". Showing the window
/// without focus is not a fix; it lands behind whatever the user is looking at, which is
/// indistinguishable from nothing happening.
///
/// <p>The way through is `AttachThreadInput`: a thread that shares the foreground thread's input
/// queue is treated as that thread for the purpose of the foreground rule, so the call goes through.
/// It is detached immediately afterwards — leaving the two queues joined would make this process
/// depend on a foreign thread's message loop for its own keyboard handling.
///
/// 把前台拿过来，即使外壳并没有把它交给我们。
///
/// <p>对一个本来不拥有前台的进程，`SetForegroundWindow` 会被拒绝，而这在这里是常态：窗口是由启动器的
/// 第二个副本、一次托盘点击、或开机启动恢复的——没有一个是"用户刚点了这个应用"。只把窗口显示出来却
/// 没有焦点不算修好：它会落在用户正在看的东西后面，与什么都没发生无法区分。
///
/// <p>走法是用 `AttachThreadInput`：与前台线程共用输入队列的线程，在前台规则眼里就是那个线程，于是调用
/// 能通过。随后立刻断开——把两个队列一直连着，会让本进程的键盘处理依赖一个外来线程的消息循环。
fn force_foreground(window: &tao::window::Window) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow,
    };

    let hwnd = HWND(window.hwnd() as *mut std::ffi::c_void);
    unsafe {
        let foreground = GetForegroundWindow();
        if foreground != HWND::default() && foreground != hwnd {
            let owner = GetWindowThreadProcessId(foreground, None);
            let mine = GetCurrentThreadId();
            if owner != 0 && owner != mine && AttachThreadInput(owner, mine, true).as_bool() {
                let _ = SetForegroundWindow(hwnd);
                let _ = AttachThreadInput(owner, mine, false);
                sys::log("window: foreground taken via AttachThreadInput");
                return;
            }
        }
        if SetForegroundWindow(hwnd).as_bool() {
            sys::log("window: foreground taken directly");
        } else {
            sys::log("window: SetForegroundWindow refused");
        }
    }
}

fn raise_window(window: &tao::window::Window) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    };

    let hwnd = HWND(window.hwnd() as *mut std::ffi::c_void);
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    unsafe {
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
        let _ = SetWindowPos(hwnd, Some(HWND_NOTOPMOST), 0, 0, 0, 0, flags);
    }
}

/// Turn the window into a sheet of glass, or put its surface back.
///
/// <p>Three things have to move together, and each was found by measuring rather than by reading:
///
/// <p>1. The window's **background brush** is detached (`GCLP_HBRBACKGROUND`). Class brushes are
/// painted before the webview child draws, and a transparent webview pixel would otherwise reveal
/// that brush — an opaque sheet of the theme colour, which is exactly what the user was looking at.
/// <p>2. An **accent policy** paints the window surface translucent. `LWA_ALPHA` cannot do this:
/// WebView2 composites through DirectComposition, so a layered window's alpha never reaches those
/// pixels (measured: style applied, alpha 1, screenshot unchanged).
/// <p>3. The page's own shell steps aside (`.is-glass` in the stylesheet) so the glass is glass and
/// not a card painted over it.
///
/// <p>The tint is deliberately a plain colour, not a blur: the whole point is watching the HUD in the
/// game move behind the panel, and a blurred backdrop blurs the thing being aimed at.
///
/// 把窗口变成一片玻璃，或者把表面还回去。
///
/// <p>三件事必须一起动，每一件都是量出来的，不是读文档读出来的：
///
/// <p>1. 摘掉窗口的**背景刷子**（`GCLP_HBRBACKGROUND`）。类刷子先于 webview 子窗口绘制，透明的 webview
/// 像素会露出它——一整片主题色的不透明板子，正是用户当时看到的东西。
/// <p>2. 用 **accent 策略**把窗口表面铺成半透明。`LWA_ALPHA` 做不到：WebView2 走 DirectComposition
/// 合成，分层窗口的 alpha 根本到不了那些像素（实测：样式已置位、alpha=1，截图毫无变化）。
/// <p>3. 页面自己的外壳让开（样式表里的 `.is-glass`），否则玻璃上面还盖着一张卡片。
///
/// <p>染色刻意用纯色而不是模糊：这效果的全部意义就是隔面板看游戏里的 HUD 在动，模糊背景正好糊掉正在
/// 对准的东西。
fn set_window_glass(window: &tao::window::Window, surface: (u8, u8, u8, u8), glass: bool, tint: u32) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{CreateSolidBrush, HBRUSH};
    use windows::Win32::UI::WindowsAndMessaging::{SetClassLongPtrW, GCLP_HBRBACKGROUND};

    /// `WCA_ACCENT_POLICY` from `user32`'s private enum; the struct below is its payload.
    /// `user32` 私有枚举里的 `WCA_ACCENT_POLICY`；下面那个结构是它的载荷。
    const WCA_ACCENT_POLICY: u32 = 19;
    /// `ACCENT_ENABLE_TRANSPARENTGRADIENT`: a translucent sheet, no blur.
    /// `ACCENT_ENABLE_TRANSPARENTGRADIENT`：一层半透明，不模糊。
    const ACCENT_TRANSPARENT_GRADIENT: u32 = 2;

    #[repr(C)]
    struct AccentPolicy {
        state: u32,
        flags: u32,
        gradient_color: u32,
        animation_id: u32,
    }

    #[repr(C)]
    struct WindowCompositionAttributeData {
        attribute: u32,
        data: *mut std::ffi::c_void,
        size_of_data: usize,
    }

    // Undocumented, so it has to be declared by hand; `user32` exports it on every Windows 10+.
    // 没有文档，只能自己声明；Windows 10 以上的 `user32` 都导出它。
    #[link(name = "user32")]
    extern "system" {
        fn SetWindowCompositionAttribute(
            hwnd: isize,
            data: *mut WindowCompositionAttributeData,
        ) -> i32;
    }

    let hwnd = HWND(window.hwnd() as *mut std::ffi::c_void);
    unsafe {
        // Detach the class brush while the glass is up; put a solid one back afterwards, because it
        // is also the first frame's paint on a cold start.
        // 玻璃挂着的时候摘掉类刷子；之后补回一把实心刷子，冷启动的第一帧也靠它。
        let brush: HBRUSH = if glass {
            HBRUSH(std::ptr::null_mut())
        } else {
            CreateSolidBrush(windows::Win32::Foundation::COLORREF(
                (surface.0 as u32) | ((surface.1 as u32) << 8) | ((surface.2 as u32) << 16),
            ))
        };
        SetClassLongPtrW(hwnd, GCLP_HBRBACKGROUND, brush.0 as isize);

        let mut policy = AccentPolicy {
            state: ACCENT_TRANSPARENT_GRADIENT,
            flags: 2,
            // The tint's alpha *is* the window's translucency, and it only reaches the surface
            // behind the page — measured: with the page opaque the centre pixel stays (9,9,9) at
            // 45 %, so the panel keeps its contrast while the area around it becomes glass.
            // Clearing the policy works less well than leaving it applied with an opaque tint.
            // 染色的 alpha **就是**窗口的透明程度，而且只作用于页面背后那层表面——实测：页面不透明时，
            // 45% 的染色下中心像素仍是 (9,9,9)，所以面板的对比度不变，周围那一圈才变成玻璃。把策略整个
            // 撤掉不如留着它、把染色调成全不透明。
            gradient_color: if glass { tint } else { 0xFF00_0000 },
            animation_id: 0,
        };
        let mut data = WindowCompositionAttributeData {
            attribute: WCA_ACCENT_POLICY,
            data: &mut policy as *mut AccentPolicy as *mut std::ffi::c_void,
            size_of_data: std::mem::size_of::<AccentPolicy>(),
        };
        let _ = SetWindowCompositionAttribute(hwnd.0 as isize, &mut data);
    }
}

/// Remove the 1 px frame Windows 11 composites around every window.
///
/// <p>`DwmSetWindowAttribute(DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE)` is the documented way to say "no
/// border"; the frame is drawn by DWM, not by the window, so there is nothing in the window's own
/// styles to turn off. The app draws its own rounded card and does not want an outline around it.
///
/// <p>Older Windows rejects the attribute with `E_INVALIDARG`; that is fine and expected — those
/// versions do not draw the frame in the first place.
///
/// 去掉 Windows 11 给每个窗口合成出来的那一像素边框。
///
/// <p>`DwmSetWindowAttribute(DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE)` 是"不要边框"的官方说法；这圈线是
/// DWM 画的，不在窗口自己的样式里，所以没有别的开关可以关掉它。这个应用自己画的是一张圆角卡片，不需要
/// 外面再套一圈描边。
///
/// <p>更老的 Windows 会用 `E_INVALIDARG` 拒绝这个属性，这是正常的——那些版本本来也不画这圈线。
fn drop_window_frame(window: &tao::window::Window) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_BORDER_COLOR};

    /// `DWMWA_COLOR_NONE` from `dwmapi.h`: "do not draw this part".
    /// `dwmapi.h` 里的 `DWMWA_COLOR_NONE`：这一部分不要画。
    const COLOR_NONE: u32 = 0xFFFF_FFFE;

    let hwnd = HWND(window.hwnd() as *mut std::ffi::c_void);
    let value = COLOR_NONE;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &value as *const u32 as *const std::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        );
    }
}

/// Put the window in the middle of the primary monitor's **work area**, in physical pixels.
///
/// <p>Work area rather than full screen: the taskbar can be on any edge, and a window centred on the
/// screen it never shares with the taskbar lands visibly off-centre on the one the user looks at.
/// Physical pixels throughout — mixing logical and physical is how a 150% display ends up with a
/// window hanging half off the right edge.
///
/// 把窗口放在主显示器**工作区**的正中，按物理像素算。
///
/// <p>用工作区而不是全屏：任务栏可以在任意一边，对着"屏幕"居中而与任务栏共处的那一块并不居中。
/// 全程物理像素——混用逻辑与物理，就是 150% 缩放时窗口挂着半个在屏幕外的原因。
fn center_on_work_area(window: &tao::window::Window) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
    };

    let size = window.outer_size();
    let raw = HWND(window.hwnd() as *mut std::ffi::c_void);
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let work = unsafe {
        let monitor = MonitorFromWindow(raw, MONITOR_DEFAULTTOPRIMARY);
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return;
        }
        info.rcWork
    };

    let area_w = work.right - work.left;
    let area_h = work.bottom - work.top;
    // A window larger than the work area is pinned to its top-left corner instead of being pushed
    // off-screen by a negative offset.
    // 比工作区还大的窗口贴到左上角，而不是被一个负偏移推到屏幕外面。
    let x = work.left + ((area_w - size.width as i32).max(0)) / 2;
    let y = work.top + ((area_h - size.height as i32).max(0)) / 2;
    window.set_outer_position(PhysicalPosition::new(x, y));
}

fn window_icon() -> Option<Icon> {
    let bytes = assets::read("icon.png")?;
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buffer).ok()?;
    let rgba = buffer[..info.buffer_size()].to_vec();
    Icon::from_rgba(rgba, info.width, info.height).ok()
}
