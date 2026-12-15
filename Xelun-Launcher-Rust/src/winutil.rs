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
/// <p>Two things went wrong with the first version, and the second one is why the button opened
/// Documents instead of the replay folder.
///
/// <p>**It shelled out to `explorer.exe /select,<path>` with the path as a `Command::arg`.** Rust
/// quotes any argument that contains a space, and the quoting is applied to the *whole* argument —
/// `explorer.exe "/select,C:\…\Success 17.80s 2026-12-13 06-11-04.btreplay"`. Explorer looks for the
/// `/select,` switch at the start of the raw command line, and a leading quote means it does not find
/// one; it then treats what is left as a path it cannot resolve and falls back to its default folder.
/// On this machine that is Documents. A replay name containing a space is the normal case, not an
/// edge case — the plugin names them after the run.
///
/// <p>**There was no way to tell failure apart from success.** `Command::spawn` only says a process
/// started; `explorer.exe` exits 1 either way. The IPC handler answered `{"ok": true}` unconditionally,
/// so the UI could not report anything even if it had wanted to.
///
/// <p>So: `SHOpenFolderAndSelectItems` first — the API Explorer implements, which takes an ITEMIDLIST
/// instead of a command line string and therefore cannot be broken by a space, a quote or a `&`. When
/// that fails (an older shell, a path the shell cannot parse), the `explorer` fallback is kept but
/// built with `raw_arg` so only the path is quoted, never the switch.
///
/// 在资源管理器里显示 `path`：存在就选中它本身，否则打开它所在的目录。
///
/// <p>第一版有两处错，第二处正是那个按钮打开「文档」而不是回放目录的原因。
///
/// <p>**它用 `Command::arg` 拼了 `explorer.exe /select,<路径>`。** Rust 会给任何含空格的参数加引号，
/// 而引号加在**整个**参数外面——`explorer.exe "/select,C:\…\Success 17.80s 2026-12-13 06-11-04.btreplay"`。
/// 资源管理器是在原始命令行开头找 `/select,` 这个开关的，前面多一个引号它就找不着；于是把剩下的东西
/// 当成一个解析不了的路径，退回自己的默认目录。在这台机器上那就是「文档」。回放文件名里带空格是常态
/// 而不是边角情况——插件就是按这一局的信息给它们命名的。
///
/// <p>**失败与成功没法区分。** `Command::spawn` 只说明进程起来了；`explorer.exe` 两种情况都退 1。
/// IPC 处理函数无条件回 `{"ok": true}`，所以界面就算想报错也报不出来。
///
/// <p>所以：先用 `SHOpenFolderAndSelectItems`——资源管理器自己实现的那个 API，收的是 ITEMIDLIST
/// 而不是命令行字符串，因此不会被空格、引号或 `&` 弄坏。它失败时（旧外壳、外壳解析不了的路径）保留
/// `explorer` 兜底，但改用 `raw_arg`，只给路径加引号，绝不给开关加。
pub fn reveal(path: &Path) -> Result<(), String> {
    let target = if path.exists() {
        path.to_path_buf()
    } else if let Some(parent) = path.parent().filter(|p| p.is_dir()) {
        // The file is gone (deleted from another window, or renamed by the plugin). Landing in its
        // folder is still useful; the caller gets an error so it can say which happened.
        // 文件已经不在了（在别的窗口删掉，或被插件改名）。落到它所在的目录仍然有用；调用方会拿到一个
        // 错误，好据此说明是哪一种情况。
        let opened = shell_select(parent);
        return match opened {
            Ok(()) => Err("missing".into()),
            Err(error) => Err(error),
        };
    } else {
        return Err("missing".into());
    };

    if shell_select(&target).is_ok() {
        return Ok(());
    }
    if explorer_select(&target).is_ok() {
        return Ok(());
    }
    // Last resort: open the folder without a selection, so the user is at least in the right place.
    // 最后一招：只打开目录、不选中，至少人站在了对的地方。
    let folder = target.parent().unwrap_or(&target);
    if folder.is_dir() {
        open_path(folder);
        return Ok(());
    }
    Err("unavailable".into())
}

/// Opens the containing folder with `target` selected, through the shell API.
///
/// <p>Passing the item's own pidl with a count of zero is the documented way to say "select this item
/// in whatever folder holds it" — the shell resolves the parent itself, which is exactly the bit this
/// code should not be reimplementing.
///
/// 通过外壳 API 打开所在目录并选中 `target`。
///
/// <p>用条目自己的 pidl、计数传 0，是"在它所属的目录里选中它"的文档写法——父目录由外壳自己解析，
/// 而这正是这段代码不该重新实现的部分。
fn shell_select(target: &Path) -> Result<(), String> {
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::Common::ITEMIDLIST;
    use windows::Win32::UI::Shell::{ILFree, SHOpenFolderAndSelectItems, SHParseDisplayName};

    let name = wide(&target.to_string_lossy());
    unsafe {
        // The shell API needs an apartment. Several threads call `reveal` and the event loop never
        // initialises COM, so do it here; S_FALSE means "already initialised on this thread" and does
        // not need a matching uninitialise, while RPC_E_CHANGED_MODE means somebody else picked the
        // other model — both still work for this call.
        // 外壳 API 需要一个套间。多个线程都会调 `reveal`，而事件循环从不初始化 COM，所以在这里做；
        // S_FALSE 表示"本线程已初始化"、不需要配对的反初始化，RPC_E_CHANGED_MODE 表示别人选了另一种
        // 模型——这两种情况对本次调用都仍然可用。
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let owned = hr.is_ok() && hr != windows::Win32::Foundation::S_FALSE;
        let mut pidl: *mut ITEMIDLIST = std::ptr::null_mut();
        let parsed = SHParseDisplayName(PCWSTR(name.as_ptr()), None, &mut pidl, 0, None);
        let mut problem = None;
        if parsed.is_err() || pidl.is_null() {
            problem = Some("shell-parse".to_string());
        } else {
            // Passing the item's own pidl with a count of zero is the documented way to say "select
            // this item in whatever folder holds it" — the shell resolves the parent itself.
            // 用条目自己的 pidl、计数传 0，是"在它所属的目录里选中它"的文档写法——父目录由外壳自己解析。
            let result = SHOpenFolderAndSelectItems(pidl, None, 0);
            ILFree(Some(pidl));
            if result.is_err() {
                problem = Some("shell-open".to_string());
            }
        }
        if owned {
            CoUninitialize();
        }
        match problem {
            None => Ok(()),
            Some(error) => Err(error),
        }
    }
}

/// The `explorer.exe /select,"path"` fallback, with the quoting done by hand.
///
/// <p>`raw_arg` writes the argument into the command line verbatim, which is the only way to keep the
/// quote inside the argument instead of around it. That difference is the whole bug: the switch has to
/// be outside the quotes for Explorer to find it.
///
/// `explorer.exe /select,"path"` 兜底，引号自己写。
///
/// <p>`raw_arg` 把参数原样写进命令行，这是唯一能让引号**落在参数内部**而不是包在外面的办法。这个差别
/// 就是整个 bug：开关必须在引号外面，资源管理器才找得到它。
fn explorer_select(target: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;

    let text = target.to_string_lossy();
    // A path cannot contain a quote on Windows, so there is nothing to escape; the parentheses are
    // here only to keep the format string honest about that.
    // Windows 路径不可能含引号，所以没有要转义的东西；括号只是让这行格式串如实说明这一点。
    if text.contains('"') || text.contains('\n') {
        return Err("shell-open".into());
    }
    let arg = format!("/select,\"{text}\"");
    std::process::Command::new("explorer.exe")
        .raw_arg(arg)
        .spawn()
        .map(|_| ())
        .map_err(|_| "shell-open".to_string())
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
pub fn pick_file(
    owner: Option<HWND>,
    title: &str,
    label: &str,
    extension: &str,
) -> Option<std::path::PathBuf> {
    let mut buffer = [0u16; 1024];
    // The filter is a run of NUL-terminated pairs ending in a double NUL: label, pattern, label,
    // pattern, then an empty string twice. Getting the count wrong here is how the dialog ends up
    // showing every file or no files at all.
    // 过滤器是若干 NUL 结尾的成对字符串，末尾再加一个空串：标签、模式、标签、模式……最后两个空串。
    // 这里的项数算错，就是对话框显示全部文件或者什么都不显示的原因。
    //
    // The label is a parameter rather than a constant because this dialog now serves two unrelated
    // file kinds: a `.jar` is 插件文件, a `.btreplay` / `.btisland` is a recording. Hard-coding one
    // of them tells the user to pick the wrong thing.
    // 标签做成参数而不是常量，因为这个对话框现在服务两类互不相干的文件：`.jar` 是插件文件，
    // `.btreplay` / `.btisland` 是录像。写死其中一个，等于在让用户挑错东西。
    let filter_text: Vec<u16> = format!(
        "{label} (*.{ext})\0*.{ext}\0所有文件 (*.*)\0*.*\0\0",
        label = label,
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
