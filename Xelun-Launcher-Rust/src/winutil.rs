//! The two shell actions the launcher needs: open a folder in Explorer, and restart itself elevated.
//!
//! Both are `ShellExecuteW`, which is what the old `shell.openPath` and the elevation path ended up
//! calling anyway. No new dependency, and the same UAC prompt as before.
//!
//! 启动器需要的两个外壳动作：在资源管理器里打开目录，以及以管理员身份重启自己。
//!
//! 两者都是 `ShellExecuteW`——旧代码的 `shell.openPath` 与提权路径最终也是调它。不引新依赖，
//! UAC 提示与以前一样。

use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

fn wide(text: &str) -> Vec<u16> {
    std::ffi::OsStr::new(text)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

pub fn open_path(path: &Path) {
    let target = wide(&path.to_string_lossy());
    let verb = wide("open");
    unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(target.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

/// Open a URL in the user's default browser.
///
/// <p>Same `ShellExecuteW` as {@link open_path}, different kind of target: a URL is resolved by the
/// shell's protocol handler. That is what Electron's `shell.openExternal` did, and it is why an
/// `https://` link must never be navigated inside the embedded view — the app would become a browser
/// with no address bar and no way back.
///
/// 用用户默认浏览器打开一个 URL。
///
/// <p>与 {@link open_path} 同一个 `ShellExecuteW`，只是目标不同：URL 由外壳的协议处理器解析。这正是
/// Electron 的 `shell.openExternal` 做的事，也是 `https://` 链接绝不能在嵌入式视图里导航的原因——
/// 那样应用就变成了一个没有地址栏、也退不回来的浏览器。
pub fn open_external(url: &str) {
    let target = wide(url);
    let verb = wide("open");
    unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(target.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

/// Show `path` in Explorer: the item itself when it exists, its folder otherwise.
///
/// <p>`explorer /select,` is how the shell highlights a file inside its folder, which is what the
/// "open the mod config" button is for — landing in a directory with a dozen files and no marker is
/// strictly less useful than landing on the one file the user was told about.
///
/// 在资源管理器里显示 `path`：存在就选中它本身，否则打开它所在的目录。
///
/// <p>`explorer /select,` 是外壳高亮某个文件的方式，也正是"打开模组配置"这个按钮的用途——落在一个
/// 有十几个文件的目录里、没有任何标记，比直接停在用户被告诉的那个文件上要没用得多。
pub fn reveal(path: &Path) {
    if path.is_file() {
        let mut command = std::process::Command::new("explorer.exe");
        command.arg(format!("/select,{}", path.display()));
        if command.spawn().is_ok() {
            return;
        }
    }
    if path.is_dir() {
        open_path(path);
        return;
    }
    if let Some(parent) = path.parent() {
        if parent.is_dir() {
            open_path(parent);
        }
    }
}

/// The shell's Open dialog, filtered to one extension. `None` means the user cancelled.
///
/// <p>Electron got this for free from `dialog.showOpenDialog`; the replacement is the same dialog
/// Windows has had since 1995, reached without COM initialisation on this thread (which matters —
/// the event loop thread never calls `CoInitializeEx`, so `IFileOpenDialog` would fail here).
///
/// 外壳的"打开"对话框，按扩展名过滤。`None` 表示用户取消。
///
/// <p>Electron 从 `dialog.showOpenDialog` 免费得到它；替代品是 Windows 从 1995 年就有的同一个对话框，
/// 而且不需要在这个线程上初始化 COM（这一点很要紧——事件循环线程从不调 `CoInitializeEx`，
/// `IFileOpenDialog` 在这里会直接失败）。
pub fn pick_file(owner: Option<HWND>, title: &str, extension: &str) -> Option<std::path::PathBuf> {
    let mut buffer = [0u16; 1024];
    // The filter is a run of NUL-terminated pairs ending in a double NUL: label, pattern, label,
    // pattern, then an empty string twice. Getting the count wrong here is how the dialog ends up
    // showing every file or no files at all.
    // 过滤器是若干 NUL 结尾的成对字符串，末尾再加一个空串：标签、模式、标签、模式……最后两个空串。
    // 这里的项数算错，就是对话框显示全部文件或者什么都不显示的原因。
    let filter_text: Vec<u16> = format!(
        "插件文件 (*.{ext})\0*.{ext}\0所有文件 (*.*)\0*.*\0\0",
        ext = extension
    )
    .encode_utf16()
    .collect();
    let title_wide = wide(title);

    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner.unwrap_or_default(),
        lpstrFilter: PCWSTR(filter_text.as_ptr()),
        lpstrFile: PWSTR(buffer.as_mut_ptr()),
        nMaxFile: buffer.len() as u32,
        lpstrTitle: PCWSTR(title_wide.as_ptr()),
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    let accepted = unsafe { GetOpenFileNameW(&mut ofn) };
    if !accepted.as_bool() {
        return None;
    }
    let end = buffer.iter().position(|c| *c == 0).unwrap_or(0);
    Some(std::path::PathBuf::from(String::from_utf16_lossy(&buffer[..end])))
}

/// Restart elevated, then let the caller exit. Returns false when UAC was refused.
/// 以管理员身份重启，然后由调用方退出。用户取消 UAC 时返回 false。
pub fn relaunch_elevated() -> bool {
    match std::env::current_exe() {
        Ok(exe) => run_elevated(&exe),
        Err(_) => false,
    }
}

/// Start `path` through the shell's `runas` verb — the only way to launch something whose manifest
/// demands administrator while this process is not elevated.
///
/// <p>A plain `CreateProcess` on such a file fails with `ERROR_ELEVATION_REQUIRED` (740), which is
/// what the update installer hit: the published launcher is marked `requireAdministrator`, this
/// process is not. Going through the shell is not a workaround — it is the request for consent, and
/// with consent refused the answer is an error rather than a half-finished update.
///
/// <p>The call blocks until the consent dialog is answered, so it must not run on the UI thread.
///
/// 用 shell 的 `runas` 动词启动 `path`——当本进程没有提权、而目标的清单要求管理员时，这是唯一的启动方式。
///
/// <p>直接 `CreateProcess` 这种文件会失败于 `ERROR_ELEVATION_REQUIRED`（740），这正是更新安装撞上的：
/// 已发布的启动器标着 `requireAdministrator`，而本进程没有。走 shell 不是绕路——那是在请求同意，
/// 用户拒绝时得到的是一个错误，而不是一个做到一半的更新。
///
/// <p>这个调用会一直阻塞到同意框被回答，所以不能跑在界面线程上。
pub fn run_elevated(path: &std::path::Path) -> bool {
    let target = wide(&path.to_string_lossy());
    let verb = wide("runas");
    let result = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(target.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // ShellExecuteW returns a value > 32 on success; anything below is an error code.
    // ShellExecuteW 成功时返回值大于 32，小于等于 32 都是错误码。
    result.0 as usize > 32
}
