//! Tray icon, single-instance lock, logon task and the diagnostic log — the four things Electron's
//! main process provided through its own APIs and which have direct Win32 equivalents.
//!
//! The tray is the only one where the *shape* differs. Electron builds a `Menu` from JS and hands it
//! over; here the menu is a Win32 popup built when the user right-clicks. Same two items, same order,
//! same actions — different plumbing.
//!
//! 托盘图标、单实例锁、登录任务、诊断日志——Electron 主进程用自己的 API 提供的四样东西，都有直接的
//! Win32 对应物。
//!
//! 只有托盘的**形状**不同：Electron 从 JS 构建一个 `Menu` 交过去，这里是在用户右键时构建的 Win32
//! 弹出菜单。同样两项、同样顺序、同样动作，只是管道不同。

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_SETVERSION,
    NIN_SELECT, NOTIFYICONDATAW, NOTIFYICON_VERSION_4,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW,
    GetCursorPos, LoadImageW, PeekMessageW, RegisterClassW, SetForegroundWindow, TrackPopupMenu,
    TranslateMessage, MF_STRING, MSG, PM_REMOVE, SW_HIDE, SW_SHOW, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
    TPM_RETURNCMD, WNDCLASSW, WS_OVERLAPPED, IMAGE_ICON, LR_LOADFROMFILE, WM_APP, WM_CONTEXTMENU,
    WM_DESTROY, WM_LBUTTONDBLCLK, WM_LBUTTONUP,
};

const TRAY_CALLBACK: u32 = WM_APP + 1;
const MENU_SHOW: usize = 1;
const MENU_QUIT: usize = 2;

/// `NIN_KEYSELECT` from `shellapi.h`. The `windows` crate exposes `NIN_SELECT` but not this sibling,
/// and it is the notification a keyboard activation of the tray icon arrives as — dropping it would
/// leave the icon reachable by mouse and dead to the keyboard.
/// `shellapi.h` 里的 `NIN_KEYSELECT`。`windows` crate 导出了 `NIN_SELECT` 却没有这个兄弟，而键盘
/// 激活托盘图标到达的正是它——漏掉它会让图标能用鼠标点到、却对键盘无效。
const NIN_KEYSELECT: u32 = 0x0401;

static TRAY: Mutex<Option<TrayState>> = Mutex::new(None);
static LOG_FILE: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Handles are stored as `isize` so the state can live in a `static Mutex`.
///
/// `HWND` and `HICON` are raw pointers and therefore not `Send`; the values are only ever used on the
/// thread that created them (the tray window and the menu both live on the UI thread), so keeping the
/// numbers and rebuilding the handles on use is honest about that rather than fighting the compiler.
///
/// 句柄以 `isize` 保存，这样这份状态能放进 `static Mutex`。
///
/// `HWND` 与 `HICON` 是裸指针、不是 `Send`；这些值只在创建它们的线程上使用（托盘窗口与菜单都在界面
/// 线程），所以存数字、用时重建句柄，比跟编译器较劲更诚实。
struct TrayState {
    window: isize,
    icon: isize,
    show_label: String,
    quit_label: String,
}

fn wide(text: &str) -> Vec<u16> {
    OsStr::new(text).encode_wide().chain(std::iter::once(0)).collect()
}

/* ── Tray ────────────────────────────────────────────────── */

/// Create the tray icon.
///
/// The icon image comes from the `.ico` this crate embeds: `LoadImageW` wants a file, so `prepare_icon`
/// has already written it to the user directory. Loading from a decoded PNG would need a DIB dance for
/// no benefit — the `.ico` is the same artwork the exe and the window already use.
///
/// 创建托盘图标。图标来自本 crate 内嵌的 `.ico`：`LoadImageW` 要的是文件，所以 `prepare_icon` 先把它
/// 写到用户目录。从解码后的 PNG 加载要绕一圈 DIB，没有任何好处——那个 `.ico` 就是 exe 与窗口已经在用的
/// 同一幅图。
pub fn create_tray(show_label: &str, quit_label: &str) -> bool {
    let icon_path = icon_file();
    unsafe {
        let instance = GetModuleHandleW(None).unwrap_or_default();
        let class_name = wide("XelunTrayWindow");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(tray_proc),
            hInstance: instance.into(),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let Ok(window) = CreateWindowExW(
            Default::default(),
            PCWSTR(class_name.as_ptr()),
            PCWSTR(wide("Xelun").as_ptr()),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        ) else {
            log("tray: message window could not be created");
            return false;
        };

        let wide_icon: Vec<u16> = OsStr::new(&icon_path)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let loaded = LoadImageW(
            None,
            PCWSTR(wide_icon.as_ptr()),
            IMAGE_ICON,
            16,
            16,
            LR_LOADFROMFILE,
        );
        let icon = match loaded {
            Ok(handle) => windows::Win32::UI::WindowsAndMessaging::HICON(handle.0),
            Err(_) => {
                log("tray: icon file could not be loaded, falling back to the system icon");
                windows::Win32::UI::WindowsAndMessaging::HICON::default()
            }
        };

        let mut data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: window,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: TRAY_CALLBACK,
            hIcon: icon,
            ..Default::default()
        };
        let tip: Vec<u16> = OsStr::new("Xelun").encode_wide().take(127).collect();
        data.szTip[..tip.len()].copy_from_slice(&tip);

        if !Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
            log("tray: Shell_NotifyIcon(NIM_ADD) refused");
            return false;
        }
        // `uVersion` shares storage with `uTimeout` through an anonymous union in the SDK struct.
        // `uVersion` 与 `uTimeout` 在 SDK 结构体里通过匿名联合体共用存储。
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);

        if let Ok(mut slot) = TRAY.lock() {
            *slot = Some(TrayState {
                window: window.0 as isize,
                icon: icon.0 as isize,
                show_label: show_label.to_string(),
                quit_label: quit_label.to_string(),
            });
        }
        log("tray: icon created");
        true
    }
}

pub fn tray_exists() -> bool {
    TRAY.lock().map(|slot| slot.is_some()).unwrap_or(false)
}

pub fn destroy_tray() {
    if let Ok(mut slot) = TRAY.lock() {
        if let Some(state) = slot.take() {
            unsafe {
                let window = HWND(state.window as *mut std::ffi::c_void);
                let icon = windows::Win32::UI::WindowsAndMessaging::HICON(state.icon as *mut std::ffi::c_void);
                let data = NOTIFYICONDATAW {
                    cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                    hWnd: window,
                    uID: 1,
                    ..Default::default()
                };
                let _ = Shell_NotifyIconW(NIM_DELETE, &data);
                let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(window);
                let _ = windows::Win32::UI::WindowsAndMessaging::DestroyIcon(icon);
            }
        }
    }
}

unsafe extern "system" fn tray_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        TRAY_CALLBACK => {
            // With `NOTIFYICON_VERSION_4` the low word of `lParam` is the *notification*, not the raw
            // mouse message: a click arrives as `NIN_SELECT`, a keyboard activation as
            // `NIN_KEYSELECT`, and only the second press of a double click still comes through as
            // `WM_LBUTTONDBLCLK`. Handling just `NIN_SELECT` left double-clicking dead, because the
            // extra press was the one event nothing listened for.
            // 用 `NOTIFYICON_VERSION_4` 时 `lParam` 低字是**通知**而不是原始鼠标消息：单击到达为
            // `NIN_SELECT`，键盘激活为 `NIN_KEYSELECT`，只有双击的第二次按下仍是 `WM_LBUTTONDBLCLK`。
            // 只处理 `NIN_SELECT` 就是双击没反应的原因——多出来的那一次按下没有任何人在听。
            let event = (lparam.0 as u32) & 0xFFFF;
            if event == WM_CONTEXTMENU {
                show_menu(window);
            } else if event == NIN_SELECT
                || event == NIN_KEYSELECT
                || event == WM_LBUTTONUP
                || event == WM_LBUTTONDBLCLK
            {
                log(&format!("tray: activation 0x{event:04X}"));
                crate::request_show();
            }
            LRESULT(0)
        }
        WM_DESTROY => LRESULT(0),
        _ => DefWindowProcW(window, message, wparam, lparam),
    }
}

fn show_menu(window: HWND) {
    let (show_label, quit_label) = TRAY
        .lock()
        .ok()
        .and_then(|slot| slot.as_ref().map(|s| (s.show_label.clone(), s.quit_label.clone())))
        .unwrap_or_else(|| ("Show".into(), "Quit".into()));

    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let show = wide(&show_label);
        let quit = wide(&quit_label);
        let _ = AppendMenuW(menu, MF_STRING, MENU_SHOW, PCWSTR(show.as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, MENU_QUIT, PCWSTR(quit.as_ptr()));
        let mut point = Default::default();
        let _ = GetCursorPos(&mut point);
        // A tray menu has no owner window, so it would stay on screen after a click elsewhere without
        // this line. It is the documented workaround, not a trick.
        // 托盘菜单没有属主窗口，少了这一句，用户点到别处后它会一直挂在屏幕上。这是文档里写明的做法。
        let _ = SetForegroundWindow(window);
        let command = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_LEFTALIGN | TPM_BOTTOMALIGN,
            point.x,
            point.y,
            None,
            window,
            None,
        );
        let _ = DestroyMenu(menu);
        match command.0 as usize {
            MENU_SHOW => crate::request_show(),
            MENU_QUIT => crate::request_quit(),
            _ => {}
        }
    }
}

/// Drain the thread's message queue.
///
/// tao's loop already calls `GetMessage` + `DispatchMessage`, which delivers messages for *any* window
/// on this thread — including the hidden tray window — to its own `WndProc`. This extra drain exists
/// because tao parks on `ControlFlow::Wait` and a tray click is not an event it knows about; draining
/// first means the click is handled before tao decides to sleep.
///
/// 排空本线程的消息队列。
///
/// tao 的循环本来就调 `GetMessage` + `DispatchMessage`，会把**本线程任意窗口**的消息——包括隐藏的托盘
/// 窗口——送到它自己的 `WndProc`。这个额外的排空是因为 tao 在 `ControlFlow::Wait` 上会停住，而托盘点击
/// 不是它认识的事件；先排空一次，点击就会在 tao 决定睡下之前被处理。
pub fn drain_messages() {
    unsafe {
        let mut message = MSG::default();
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&message);
            let _ = DispatchMessageW(&message);
        }
    }
}

/* ── Single instance ─────────────────────────────────────── */

/// Returns the mutex handle when this is the first instance, `None` when another one is running.
///
/// Electron's `requestSingleInstanceLock` also delivered a "second instance" event to the first
/// process. There is no shared channel here; instead the second process finds the first one's window
/// by its title and raises it, which produces the same visible result with no IPC.
///
/// 第一个实例返回互斥体句柄，已有实例在跑时返回 `None`。
///
/// Electron 的 `requestSingleInstanceLock` 还会给第一个进程送一个"第二实例"事件。这里没有共享通道；
/// 第二个进程按标题找到第一个的窗口并提到前面，效果相同，不需要 IPC。
pub fn acquire_single_instance() -> Option<HANDLE> {
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;
    unsafe {
        let name = wide("Local\\Xelun-Launcher-SingleInstance");
        let handle = CreateMutexW(None, true, PCWSTR(name.as_ptr())).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return None;
        }
        Some(handle)
    }
}

/// Message a second copy posts to the running instance to ask it to show itself.
///
/// <p>`WM_APP + 2`: `WM_APP + 1` is already the tray callback.
///
/// <p>Not the same job as `focus_existing_window`'s own `ShowWindow` calls. Those make the window
/// appear; this one asks the owner to run its normal "show me" path, so the window goes through the
/// same `set_minimized(false)` / `set_visible(true)` / `raise_window` sequence a tray click does.
/// Two ways in, one outcome.
///
/// 第二个副本用来请求正在运行的实例露出自己的消息。
///
/// <p>`WM_APP + 2`：`WM_APP + 1` 已经是托盘回调了。
///
/// <p>它与 `focus_existing_window` 里那几句 `ShowWindow` 不是同一件事。那几句让窗口出现；这一条请
/// 属主跑它自己那条"显示"路径，于是窗口走的和托盘单击完全相同的
/// `set_minimized(false)` / `set_visible(true)` / `raise_window` 序列。两条入口，一个结果。
pub const WAKE_MESSAGE: u32 = WM_APP + 2;

/// Wake the instance that already owns the single-instance lock.
///
/// <p>Raising the window was not enough, and that is why a second copy used to do nothing at all.
/// Three states each need a different move:
///
/// <ul>
/// <li><b>Hidden to the tray.</b> `SetForegroundWindow` on an invisible window does nothing — there
///     is no window to bring forward. Something has to call `ShowWindow`.</li>
/// <li><b>Minimised.</b> Visible in the taskbar, not on screen. Only `SW_RESTORE` brings it back;
///     `SetForegroundWindow` leaves it exactly where it is.</li>
/// <li><b>Visible but not focused.</b> The window is right there and still ignores the call, because
///     a background process is not allowed to take the foreground.</li>
/// </ul>
///
/// <p>So this does not try to do the whole job from here. It hands its foreground rights to the first
/// process with `AllowSetForegroundWindow`, then posts `WAKE_MESSAGE` and lets that process show
/// itself — the one call it is now entitled to make. The direct `ShowWindow` pair underneath is the
/// floor: it needs no foreground rights, so even if the message never lands the window still comes
/// back on screen, just without focus.
///
/// 把已经持有单实例锁的那个实例叫醒。
///
/// <p>光把窗口提起来是不够的，这也是第二个副本以前完全没有反应的原因。三种状态各需要不同的动作：
///
/// <ul>
/// <li><b>藏在托盘里。</b> 对不可见的窗口调 `SetForegroundWindow` 什么也不会发生——没有窗口可以往
///     前带。必须有谁去调 `ShowWindow`。</li>
/// <li><b>最小化了。</b> 在任务栏里可见，屏幕上没有。只有 `SW_RESTORE` 能把它弄回来；
///     `SetForegroundWindow` 会让它原地不动。</li>
/// <li><b>可见但没有焦点。</b> 窗口就在眼前，调用照样被忽略，因为后台进程不允许抢前台。</li>
/// </ul>
///
/// <p>所以这里不打算自己把活干完。它用 `AllowSetForegroundWindow` 把自己的前台权限交给第一个进程，
/// 再投一条 `WAKE_MESSAGE`，让那个进程自己露出来——那是它此刻有权做的那一次调用。下面那一对直接的
/// `ShowWindow` 是地板：它不需要任何前台权限，所以即使消息没送到，窗口仍然会回到屏幕上，只是不带焦点。
pub fn focus_existing_window(title: &str) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        AllowSetForegroundWindow, FindWindowW, GetWindowThreadProcessId, IsIconic, PostMessageW,
        SW_RESTORE,
    };

    let wide_title = wide(title);

    // The first instance may still be inside its own start-up when the second copy appears — the
    // single-instance lock is taken before the window exists. A short retry covers that gap; without
    // it, double-clicking twice quickly would look like the launcher refusing to open.
    // 第二个副本出现时，第一个实例可能还在自己的启动流程里——单实例锁是在窗口存在之前拿的。短暂重试
    // 覆盖这段间隙；没有它，快速双击两次会看起来像启动器拒绝打开。
    let mut window = HWND::default();
    for attempt in 0..12 {
        unsafe {
            if let Ok(found) = FindWindowW(PCWSTR::null(), PCWSTR(wide_title.as_ptr())) {
                window = found;
                break;
            }
        }
        if attempt < 11 {
            std::thread::sleep(std::time::Duration::from_millis(120));
        }
    }
    if window == HWND::default() {
        log("wake: no existing window found after retrying");
        return false;
    }

    unsafe {
        // Hand the foreground right over before asking. `AllowSetForegroundWindow` grants it to the
        // *other* process — which is the point: the call that needs the right has to be the one made
        // by the process that will own the focused window.
        // 先把这个前台权限交出去。`AllowSetForegroundWindow` 授予的是**另一个**进程——这正是关键：
        // 需要这个权限的那次调用，必须由将来拥有焦点窗口的那个进程来做。
        let mut owner = 0u32;
        GetWindowThreadProcessId(window, Some(&mut owner));
        let granted = AllowSetForegroundWindow(owner).is_ok();
        log(&format!(
            "wake: window 0x{:X} owner pid {owner}, foreground grant {}",
            window.0 as usize,
            if granted { "ok" } else { "refused" }
        ));

        let _ = PostMessageW(Some(window), WAKE_MESSAGE, WPARAM(0), LPARAM(0));

        // The floor: no foreground rights needed. `SW_RESTORE` also shows a window that is merely
        // hidden, so one call covers both the minimised and the tray state; `SW_SHOW` afterwards
        // makes sure a window that was hidden while never being minimised comes back too.
        // 地板：不需要任何前台权限。`SW_RESTORE` 对"只是被隐藏"的窗口同样会显示，所以一次调用同时
        // 覆盖最小化与托盘两种状态；随后那次 `SW_SHOW` 保证"藏起来但从未最小化"的窗口也回来。
        let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(window, SW_RESTORE);
        let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(window, SW_SHOW);

        let minimized = IsIconic(window).as_bool();
        log(&format!("wake: restored (iconic before: {minimized})"));

        // Give the owner a beat to run its own show sequence — and, more importantly, to make the
        // `SetForegroundWindow` that only it is now permitted to make. This process is about to exit,
        // and the grant it just issued would go with it.
        // 给属主一点时间跑它自己的显示序列——更要紧的是让它做那次现在只有它能做的
        // `SetForegroundWindow`。本进程马上就要退出，它刚发出的授权会随之消失。
        std::thread::sleep(std::time::Duration::from_millis(180));
    }
    true
}


/* ── Autostart ───────────────────────────────────────────── */

/// Where Windows runs a program at logon for this user.
///
/// <p>This used to be a scheduled task created with `/RL HIGHEST`, and that is why the switch did
/// nothing: registering such a task needs elevation, and the launcher runs `asInvoker`. `schtasks`
/// answered "拒绝访问" on every attempt, the setting had already been stored as `true`, and the boot
/// path swallowed the error with `let _ =`. The observable result is exactly the report — the toggle
/// reads on, nothing starts at boot, and no task exists in Task Scheduler.
///
/// <p>A Run value needs no elevation, runs in the user's session (where a tray icon can exist), and
/// is the mechanism that matches what this program is now: a per-user launcher that only elevates
/// when it has to inject.
///
/// 当前用户在登录时被运行的那个位置。
///
/// <p>这里原来是 `/RL HIGHEST` 的计划任务，也正是那个开关毫无作用的原因：注册这种任务需要提权，而启动器
/// 以 `asInvoker` 运行。`schtasks` 每次都回"拒绝访问"，设置却已经存成了 `true`，启动路径又用 `let _ =`
/// 把错误吞了。可观察到的结果就是那份报告——开关显示开着、开机什么都不启动、计划任务列表里也没有任务。
///
/// <p>Run 项不需要提权、跑在用户会话里（托盘图标才能存在），而且与这个程序现在的身份相符：一个按用户
/// 运行、只在需要注入时才提权的启动器。
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// Same value name and same `--autostart` flag as the Electron build, so uninstalling one does not
/// leave the other's entry behind under a different name.
/// 与 Electron 版相同的值名与 `--autostart` 参数，于是卸掉其中一个不会以另一个名字留下一份。
const RUN_VALUE: &str = "Xelun Launcher";

/// The logon value the pre-rename builds wrote, removed on sight.
/// 改名前的构建写下的登录值，看到就删。
const LEGACY_RUN_VALUE: &str = "BridgeTap Launcher";

/// Legacy scheduled task, from the builds that registered one.
/// 旧构建注册的计划任务。
const LEGACY_TASK: &str = "BridgeTap Launcher";

fn write_run_value(command: &str) -> Result<(), String> {
    let subkey = wide(RUN_KEY);
    let name = wide(RUN_VALUE);
    let mut key = HKEY::default();
    unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        )
    }
    .ok()
    .map_err(|error| error.to_string())?;

    let data = wide(command);
    let bytes = unsafe { std::slice::from_raw_parts(data.as_ptr().cast::<u8>(), data.len() * 2) };
    let result = unsafe { RegSetValueExW(key, PCWSTR(name.as_ptr()), None, REG_SZ, Some(bytes)) };
    unsafe {
        let _ = RegCloseKey(key);
    }
    result.ok().map_err(|error| error.to_string())
}

fn delete_run_value() -> Result<(), String> {
    delete_run_named(RUN_VALUE)?;
    // The rename left this one behind; deleting it is not an error if it was never there.
    let _ = delete_run_named(LEGACY_RUN_VALUE);
    Ok(())
}

fn delete_run_named(value: &str) -> Result<(), String> {
    use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    let subkey = wide(RUN_KEY);
    let name = wide(value);
    let mut key = HKEY::default();
    match unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            None,
            KEY_SET_VALUE,
            &mut key,
        )
    }
    .ok()
    {
        Ok(()) => {
            let result = unsafe { RegDeleteValueW(key, PCWSTR(name.as_ptr())) };
            unsafe {
                let _ = RegCloseKey(key);
            }
            match result.ok() {
                Ok(()) => Ok(()),
                // Already absent is the desired state, not a failure.
                // 本来就不在，就是想要的状态，不算失败。
                Err(error) if error.code() == ERROR_FILE_NOT_FOUND.to_hresult() => Ok(()),
                Err(error) => Err(error.to_string()),
            }
        }
        Err(_) => Ok(()),
    }
}

/// The command line currently registered, if any.
/// 当前登记的命令行，没有则 `None`。
pub fn autostart_command() -> Option<String> {
    let subkey = wide(RUN_KEY);
    let name = wide(RUN_VALUE);
    let mut key = HKEY::default();
    unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            None,
            KEY_READ,
            &mut key,
        )
    }
    .ok()
    .ok()?;

    let mut kind = REG_SZ;
    let mut size: u32 = 0;
    let status = unsafe {
        RegQueryValueExW(
            key,
            PCWSTR(name.as_ptr()),
            None,
            Some(&mut kind),
            None,
            Some(&mut size),
        )
    };
    if status.is_err() || size == 0 {
        unsafe {
            let _ = RegCloseKey(key);
        }
        return None;
    }

    let mut buffer = vec![0u8; size as usize];
    let read = unsafe {
        RegQueryValueExW(
            key,
            PCWSTR(name.as_ptr()),
            None,
            Some(&mut kind),
            Some(buffer.as_mut_ptr()),
            Some(&mut size),
        )
    };
    unsafe {
        let _ = RegCloseKey(key);
    }
    if read.is_err() {
        return None;
    }
    let text = String::from_utf16_lossy(
        &buffer[..(size as usize) / 2]
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<u16>>(),
    );
    Some(text.trim_end_matches('\0').to_string())
}

fn schtasks(args: &[&str]) -> (bool, String) {
    use std::os::windows::process::CommandExt;
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    let exe = Path::new(&root).join("System32").join("schtasks.exe");
    match std::process::Command::new(exe)
        .args(args)
        .creation_flags(0x0800_0000)
        .output()
    {
        Ok(output) => (
            output.status.success(),
            String::from_utf8_lossy(&output.stdout).trim().to_string(),
        ),
        Err(error) => (false, error.to_string()),
    }
}

fn clear_legacy_task() {
    // Best effort, and silent: an old task of this name may belong to a build that asked for
    // highest privileges, which is exactly what makes deleting it require the elevation we may
    // not have. If it cannot be removed, it is still harmless — the Run value is what starts us.
    // 尽力而为且不出声：同名的旧任务可能来自一个要求最高权限的构建，而这也正是删除它可能需要的、
    // 我们不一定有的提权。删不掉也不影响什么——真正启动我们的是 Run 项。
    let _ = schtasks(&["/Delete", "/F", "/TN", LEGACY_TASK]);
}

/// The file a logon entry should start.
///
/// <p>Inside a portable package `current_exe()` is the *unpacked* copy under `app\<version>`, not the
/// file the user double-clicked. Registering that path would pin the logon entry to one version: an
/// update replaces the portable, and the entry keeps starting the old unpacked build. The shell hands
/// us its own path in `XELUN_PORTABLE_PATH`, so that is what wins when it is there and still exists.
///
/// 登录项该启动哪个文件。
///
/// <p>在便携包里，`current_exe()` 是 `app\<版本>` 下那份解包副本，不是用户双击的文件。把那个路径写进
/// 登录项，等于把它钉死在一个版本上：一次更新替换的是便携包，而登录项还在启动旧的解包副本。外壳通过
/// `XELUN_PORTABLE_PATH` 把自己的路径交给我们，只要它存在就用它。
pub fn launch_target() -> PathBuf {
    if let Ok(portable) = std::env::var("XELUN_PORTABLE_PATH") {
        let path = PathBuf::from(&portable);
        if path.exists() {
            return path;
        }
    }
    std::env::current_exe().unwrap_or_default()
}

/// Register or remove the logon entry.
///
/// 登记或移除登录启动项。
pub fn sync_autostart(enabled: bool, exe: &Path) -> Result<bool, String> {
    if enabled {
        let command = format!("\"{}\" --autostart", exe.display());
        write_run_value(&command)?;
        clear_legacy_task();
        return Ok(true);
    }
    delete_run_value()?;
    clear_legacy_task();
    Ok(true)
}

pub fn autostart_present() -> bool {
    autostart_command().is_some()
}

/* ── Diagnostic log ──────────────────────────────────────── */

/// Point the diagnostic log at `logs` — `%LOCALAPPDATA%\Xelun\logs`, created if missing.
///
/// <p>It took the *settings* folder before, which is why the launcher's own log lived next to
/// `settings.json` while everything else this program writes sat in the local folder or in `%TEMP%`.
///
/// 把诊断日志指向 `logs`——`%LOCALAPPDATA%\Xelun\logs`，不存在就建。
///
/// <p>它原来接的是**设置**目录，于是启动器自己的日志跟 `settings.json` 摆在一起，而这个程序写的
/// 其它东西分别在 local 目录和 `%TEMP%` 里。
pub fn init_log(logs: &Path) {
    let _ = std::fs::create_dir_all(logs);
    let file = logs.join("launcher.log");
    if file.metadata().map(|m| m.len()).unwrap_or(0) > 1024 * 1024 {
        let _ = std::fs::rename(&file, logs.join("launcher.old.log"));
    }
    if let Ok(mut slot) = LOG_FILE.lock() {
        *slot = Some(file);
    }
}

/// Current UTC time in the one log format every runtime component shares.
pub fn utc_now_iso() -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_secs() as i64)
        .unwrap_or(0);
    let days = seconds.div_euclid(86_400);
    let clock = seconds.rem_euclid(86_400);
    let hour = clock / 3_600;
    let minute = (clock % 3_600) / 60;
    let second = clock % 60;

    // Howard Hinnant's civil-from-days conversion, without adding a date dependency to the launcher.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    if month <= 2 {
        year += 1;
    }
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

pub fn log(line: &str) {
    if let Ok(slot) = LOG_FILE.lock() {
        if let Some(file) = slot.as_ref() {
            use std::io::Write;
            if let Ok(mut handle) = std::fs::OpenOptions::new().create(true).append(true).open(file) {
                let _ = writeln!(handle, "{} [launcher] INFO {}", utc_now_iso(), line);
            }
        }
    }
}

/* ── Icon file ───────────────────────────────────────────── */

fn icon_file() -> PathBuf {
    let dir = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join("Xelun");
    let file = dir.join("icon.ico");
    if !file.exists() {
        if let Some(bytes) = crate::assets::read("icon.ico") {
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(&file, bytes);
        }
    }
    file
}

/* ── Window edge guard ───────────────────────────────────── */

/// Subclass id for the edge guard. Distinct from tao's own so both can sit on the same window.
const EDGE_GUARD_ID: usize = 0x00B7_0001;

const WM_NCHITTEST: u32 = 0x0084;
const WM_NCLBUTTONDBLCLK: u32 = 0x00A3;

/// Stop the window's own frame from turning an edge touch into a resize.
///
/// <p>tao answers `WM_NCHITTEST` on an undecorated resizable window so the thin edge can be dragged,
/// which is right for a decorated window and wrong for this one: the frame is a single pixel of the
/// page's own pixels. Two symptoms followed.
///
/// <p>First, with the window in the background the pointer still turned into a vertical-resize caret
/// the moment it crossed the top edge — an unfocused window offering to resize itself is a promise it
/// should not make, because the click that follows is there to focus it.
///
/// <p>Second, that click *did* activate the window, but as a border click; Windows pairs it with the
/// next press inside the double-click interval, and "double-click a horizontal border" means maximise
/// vertically. The report — one click, window grows to full height — is exactly that pairing.
///
/// <p>So: an unfocused window answers `HTCLIENT` everywhere (the click focuses, nothing more), and a
/// focused window keeps its side edges but loses the double-click gesture on the top and bottom ones.
/// Maximising stays a page decision: the title bar's own `dblclick`.
///
/// 别让窗口自己的边框把"碰到边缘"变成一次调整大小。
///
/// <p>tao 会在无边框可缩放窗口上回答 `WM_NCHITTEST`，好让那条细边能被拖动。这对有边框的窗口是对的，
/// 对这个窗口是错的：边框就是页面自己的一个像素。由此出现两个症状。
///
/// <p>第一，窗口在后台时，指针一越过上边缘仍然变成垂直调整大小的光标——一个没有焦点的窗口主动提出
/// 调整自己，这个承诺它不该给，因为接下来那一下点击是为了给它焦点。
///
/// <p>第二，那一下点击**确实**激活了窗口，但是以"点边框"的方式；Windows 把它和双击间隔内的下一次
/// 按下配成一对，而"双击水平边框"的含义是垂直最大化。报告里"点了一下，窗口纵向拉满"就是这一配对。
///
/// <p>所以：没有焦点的窗口在任何位置都回答 `HTCLIENT`（点击只给焦点，仅此而已）；有焦点的窗口保留
/// 左右边，但丢掉上下边的双击手势。最大化仍由页面决定：标题栏自己的 `dblclick`。
pub fn guard_window_edges(hwnd: isize) {
    use windows::Win32::UI::Shell::SetWindowSubclass;

    let window = HWND(hwnd as *mut std::ffi::c_void);
    unsafe {
        if !SetWindowSubclass(window, Some(edge_guard_proc), EDGE_GUARD_ID, 0).as_bool() {
            log("edges: could not install the hit-test guard");
        }
    }
}

unsafe extern "system" fn edge_guard_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    use windows::Win32::UI::Shell::DefSubclassProc;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCLIENT, HTTOP, HTTOPLEFT,
        HTTOPRIGHT,
    };

    match message {
        WAKE_MESSAGE => {
            // The second copy asked this instance to show itself. Going through `request_show` rather
            // than showing the window from here keeps one code path: the event loop's `UserEvent::Show`
            // is what a tray click uses too. `AllowSetForegroundWindow` has already been granted to
            // this process by the caller, so the `SetForegroundWindow` inside that path will be
            // honoured — which is the whole reason the caller posted this instead of doing it itself.
            // 第二个副本请求本实例露出来。走 `request_show` 而不是在这里直接显示，是为了只有一条代码
            // 路径：事件循环里的 `UserEvent::Show` 也是托盘单击走的那条。调用方已经把
            // `AllowSetForegroundWindow` 授予了本进程，所以那条路径里的 `SetForegroundWindow` 会被
            // 接受——这正是调用方投这条消息、而不是自己动手的全部原因。
            log("wake: second instance asked for the window");
            crate::request_show();
            LRESULT(0)
        }
        WM_NCHITTEST => {
            // A window that is not in front is not a resize target. Answering HTCLIENT makes the click
            // an ordinary activation click, which cannot be paired into a border double click.
            // 不在前面的窗口不是调整大小的目标。回答 HTCLIENT 让它变成一次普通的激活点击，不可能被
            // 配成边框双击。
            if GetForegroundWindow() != window {
                return LRESULT(HTCLIENT as isize);
            }
            DefSubclassProc(window, message, wparam, lparam)
        }
        WM_NCLBUTTONDBLCLK => {
            let hit = wparam.0 as u32;
            if hit == HTTOP
                || hit == HTBOTTOM
                || hit == HTTOPLEFT
                || hit == HTTOPRIGHT
                || hit == HTBOTTOMLEFT
                || hit == HTBOTTOMRIGHT
            {
                // Windows' own "double-click a horizontal border maximises vertically" gesture.
                // Swallowed rather than forwarded: double click on this window belongs to the page.
                // Windows 自带的"双击水平边框 = 垂直最大化"。直接吃掉而不是转发：这个窗口的双击归
                // 页面管。
                return LRESULT(0);
            }
            DefSubclassProc(window, message, wparam, lparam)
        }
        _ => DefSubclassProc(window, message, wparam, lparam),
    }
}
