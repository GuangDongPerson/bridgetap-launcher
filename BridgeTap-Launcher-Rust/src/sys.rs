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
    WM_DESTROY, WM_LBUTTONUP,
};

const TRAY_CALLBACK: u32 = WM_APP + 1;
const MENU_SHOW: usize = 1;
const MENU_QUIT: usize = 2;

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
        let class_name = wide("BridgeTapTrayWindow");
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
            PCWSTR(wide("BridgeTap").as_ptr()),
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
        let tip: Vec<u16> = OsStr::new("BridgeTap").encode_wide().take(127).collect();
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
            let event = (lparam.0 as u32) & 0xFFFF;
            if event == NIN_SELECT || event == WM_LBUTTONUP {
                crate::request_show();
            } else if event == WM_CONTEXTMENU {
                show_menu(window);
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
        let name = wide("Local\\BridgeTap-Launcher-SingleInstance");
        let handle = CreateMutexW(None, true, PCWSTR(name.as_ptr())).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return None;
        }
        Some(handle)
    }
}

pub fn focus_existing_window(title: &str) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
    unsafe {
        let wide_title = wide(title);
        if let Ok(window) = FindWindowW(PCWSTR::null(), PCWSTR(wide_title.as_ptr())) {
            let _ = SetForegroundWindow(window);
            return true;
        }
        false
    }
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
const RUN_VALUE: &str = "BridgeTap Launcher";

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
    use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    let subkey = wide(RUN_KEY);
    let name = wide(RUN_VALUE);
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
/// us its own path in `BT_PORTABLE_PATH`, so that is what wins when it is there and still exists.
///
/// 登录项该启动哪个文件。
///
/// <p>在便携包里，`current_exe()` 是 `app\<版本>` 下那份解包副本，不是用户双击的文件。把那个路径写进
/// 登录项，等于把它钉死在一个版本上：一次更新替换的是便携包，而登录项还在启动旧的解包副本。外壳通过
/// `BT_PORTABLE_PATH` 把自己的路径交给我们，只要它存在就用它。
pub fn launch_target() -> PathBuf {
    if let Ok(portable) = std::env::var("BT_PORTABLE_PATH") {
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

pub fn init_log(user_data: &Path) {
    let _ = std::fs::create_dir_all(user_data);
    let file = user_data.join("launcher.log");
    if file.metadata().map(|m| m.len()).unwrap_or(0) > 1024 * 1024 {
        let _ = std::fs::rename(&file, user_data.join("launcher.old.log"));
    }
    if let Ok(mut slot) = LOG_FILE.lock() {
        *slot = Some(file);
    }
}

pub fn log(line: &str) {
    if let Ok(slot) = LOG_FILE.lock() {
        if let Some(file) = slot.as_ref() {
            use std::io::Write;
            if let Ok(mut handle) = std::fs::OpenOptions::new().create(true).append(true).open(file) {
                let _ = writeln!(handle, "{}", line);
            }
        }
    }
}

/* ── Icon file ───────────────────────────────────────────── */

fn icon_file() -> PathBuf {
    let dir = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join("BridgeTap");
    let file = dir.join("icon.ico");
    if !file.exists() {
        if let Some(bytes) = crate::assets::read("icon.ico") {
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(&file, bytes);
        }
    }
    file
}
