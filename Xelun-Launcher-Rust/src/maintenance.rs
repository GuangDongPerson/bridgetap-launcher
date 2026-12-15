//! Log export and uninstall — the two "housekeeping" actions.
//!
//! Log export: the Electron build opened a save dialog and zipped into the chosen path. There is no
//! native save dialog here (that needs `IFileSaveDialog` + COM initialisation), so the archive is
//! written straight to the Desktop with a timestamped name and the path is returned — the renderer
//! already shows it in a toast. One less click, one less way to fail.
//!
//! Uninstall: delete what the launcher owns, then hand the deletion of its own directory to a detached
//! shell command that runs after this process exits. Deleting the running application's folder from
//! inside it fails on Windows; the Electron build used the same three-second trick.
//!
//! 日志导出与卸载——两个"收尾"动作。
//!
//! 日志导出：Electron 版弹保存对话框再压缩到选定路径。这里没有原生保存对话框（要 `IFileSaveDialog`
//! 加 COM 初始化），所以直接写到桌面、文件名带时间戳，并把路径返回——渲染层本来就会用 toast 显示它。
//! 少一次点击，也少一种失败方式。
//!
//! 卸载：删掉启动器自己的东西，然后把"删自己所在目录"交给一条脱离的 shell 命令，在本进程退出后执行。
//! 在 Windows 上从运行中的应用内部删它自己的目录会失败；Electron 版用的是同一个延迟三秒的办法。

use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

fn stamp() -> String {
    // Local time without pulling in a date crate: the file name only needs to sort and be unique.
    // 不引日期库的本地时间：文件名只要能排序、能唯一就够了。
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{}", secs)
}

fn desktop() -> PathBuf {
    let profile = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default();
    let desktop = profile.join("Desktop");
    if desktop.exists() {
        desktop
    } else {
        profile
    }
}

/// Collect the files of `dir` into `(name-in-archive, path)` pairs, skipping archives.
/// 把 `dir` 里的文件收成 `(包内名, 路径)` 对，跳过压缩包。
fn collect_files(dir: &Path, prefix: &str, out: &mut Vec<(String, PathBuf)>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = match path.file_name().and_then(|n| n.to_str()) {
            Some(name) => name.to_string(),
            None => continue,
        };
        // Skip the archive itself and anything the launcher is still writing to.
        // 跳过压缩包自己，以及启动器可能还在写的文件。
        if name.ends_with(".zip") {
            continue;
        }
        out.push((format!("{}{}", prefix, name), path));
    }
}

/// Collect a directory tree while retaining its relative path inside the archive.
/// 递归收集目录，并在压缩包里保留它的相对路径。
fn collect_tree(dir: &Path, prefix: &str, out: &mut Vec<(String, PathBuf)>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        let name = match path.file_name().and_then(|n| n.to_str()) {
            Some(name) => name,
            None => continue,
        };
        if entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
            collect_tree(&path, &format!("{}{}/", prefix, name), out);
        } else if path.is_file() && !name.ends_with(".zip") {
            out.push((format!("{}{}", prefix, name), path));
        }
    }
}

/// Plugin diagnostics stay in each plugin's own `logs/`; include them without flattening them into
/// the shared runtime logs.
/// 插件诊断留在各自的 `logs/`；导出时收进来，但不与共享运行日志摊在同一层。
fn collect_plugin_logs(local: &Path, out: &mut Vec<(String, PathBuf)>) {
    let root = local.join("plugin");
    for entry in std::fs::read_dir(root).into_iter().flatten().flatten() {
        let path = entry.path();
        if !entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
            continue;
        }
        let Some(id) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        collect_tree(
            &path.join("logs"),
            &format!("plugin/{}/logs/", id),
            out,
        );
    }
}

/// Zip the log directory into `Desktop\Xelun-Logs-<stamp>.zip`.
/// 把日志目录压到 `桌面\Xelun-Logs-<时间戳>.zip`。
pub fn export_logs(local: &Path) -> Value {
    let dir = local.to_path_buf();
    if !dir.exists() {
        return json!({ "ok": false, "error": "no log directory yet" });
    }
    let target = desktop().join(format!("Xelun-Logs-{}.zip", stamp()));
    let file = match std::fs::File::create(&target) {
        Ok(file) => file,
        Err(error) => return json!({ "ok": false, "error": error.to_string() }),
    };
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);

    let mut count = 0;
    // The top level holds `agent.log` and its rotation; `logs/` holds the shared runtime logs; each
    // plugin's own `logs/` is included under its plugin id. Keeping those prefixes prevents the
    // three owners from flattening into one pile.
    // 顶层放着 `agent.log` 和它的轮转；`logs/` 放着共享运行日志；各插件自己的 `logs/` 按插件 id
    // 收进包里。保留这些前缀，免得三处日志摊成一堆。
    let mut sources: Vec<(String, PathBuf)> = Vec::new();
    collect_files(&dir, "", &mut sources);
    collect_tree(&dir.join("logs"), "logs/", &mut sources);
    collect_plugin_logs(&dir, &mut sources);
    for (name, path) in sources {
        let Ok(mut source) = std::fs::File::open(&path) else { continue };
        if zip.start_file(name, options).is_err() {
            continue;
        }
        if std::io::copy(&mut source, &mut zip).is_ok() {
            count += 1;
        }
    }
    if zip.finish().is_err() || count == 0 {
        let _ = std::fs::remove_file(&target);
        return json!({ "ok": false, "error": "nothing to export" });
    }
    let _ = std::fs::File::open(&target).and_then(|mut f| f.flush());
    json!({ "ok": true, "file": target.to_string_lossy(), "count": count })
}

/// Remove the launcher's data. `keepConfig` keeps settings and logs, only dropping the extracted copy.
/// 删除启动器的数据。`keepConfig` 保留设置与日志，只删解包出来的副本。
pub fn uninstall(app_data: &Path, local: &Path, keep_config: bool) -> Value {
    let mut removed = Vec::new();
    let mut failed = Vec::new();

    let mut drop_tree = |path: &Path| {
        if !path.exists() {
            return;
        }
        // Retry once: antivirus and the extractor both hold handles for a moment after a write.
        // 重试一次：杀软和解包器在写完之后的短暂时间里都会持有句柄。
        for attempt in 0..3 {
            match std::fs::remove_dir_all(path) {
                Ok(_) => {
                    removed.push(path.to_string_lossy().into_owned());
                    return;
                }
                Err(error) if attempt == 2 => {
                    failed.push(format!("{}: {}", path.display(), error));
                }
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(300)),
            }
        }
    };

    if keep_config {
        drop_tree(&local.join("app"));
    } else {
        // Only what can actually go right now. `local\app\<version>` holds the exe running this
        // code, so deleting it here is guaranteed to fail and would report a "failed" entry to the
        // UI for something the helper is about to do correctly.
        // 只删现在真的能删的。`local\app\<version>` 里是正在运行这段代码的 exe，在这里删必然失败，
        // 还会把一个"失败"条目报给界面——而助手马上会把这件事做对。
        drop_tree(app_data);
    }

    if !keep_config {
        // The helper owns the last mile: it waits for this process to die, then deletes the local
        // tree (app, plugin, webview, logs) and the settings folder with retries. Doing it inline
        // cannot work — the `app\<version>\Xelun.exe` holding this code open lives in that tree.
        // 最后一段交给助手：它等本进程死透，再带重试地删掉本地那棵树（app、plugin、webview、日志）与
        // 设置目录。就地删是不可能的——占着这段代码的 `app\<version>\Xelun.exe` 就在那棵树里。
        if !spawn_cleanup(local, Some(app_data)) {
            failed.push("could not start the cleanup helper".into());
        }
    }

    json!({
        "ok": true,
        "removed": removed,
        "failed": failed,
        "deferred": if keep_config { Value::Null } else { json!(local.to_string_lossy()) }
    })
}

/// Delete the launcher's own directories after this process is gone.
///
/// <p>Two things have to be true at once: the process must be **dead** before its own `exe` can be
/// removed, and the removal must be **retried**, because WebView2's helper processes keep their
/// profile open for a moment after the browser process exits. A single `rmdir` gets one chance to
/// lose that race and then reports success anyway.
///
/// <p>So the work is handed to a copy of this executable in `%TEMP%` — it cannot be the running one,
/// which lives inside the tree being deleted. That helper waits on the parent's process handle,
/// then retries the whole tree until it is gone, and finally schedules its own removal.
///
/// <p>进程必须**已经退出**，它自己的 `exe` 才删得掉；删除又必须**重试**，因为 WebView2 的辅助进程在
/// 浏览器进程退出后还会继续占用一会儿配置目录。一次 `rmdir` 只要在这场比赛里输一次，就会在什么都没删
/// 的情况下报成功。
///
/// <p>所以活交给 `%TEMP%` 里的一份本程序副本——不能是正在运行的那个，它就住在要被删掉的树里。这个
/// 助手等待父进程句柄，然后反复重试整棵树直到它消失，最后安排删除自己。
pub fn spawn_cleanup(local: &Path, user_data: Option<&Path>) -> bool {
    use std::os::windows::process::CommandExt;

    let Some(self_exe) = std::env::current_exe().ok() else { return false };
    // Its own folder, and `WebView2Loader.dll` comes along: this binary links that DLL at load time,
    // so a copy without it does not fail loudly — it puts up the system's "missing DLL" dialog, which
    // nobody sees, and the process sits there forever. That is exactly how the first version of this
    // helper "hung".
    // 自己的文件夹，并且要带上 `WebView2Loader.dll`：这个二进制在加载时就链接那个 DLL，少了它并不会
    // 大声失败——它会弹出系统的"缺少 DLL"对话框，而没人看得见，进程就那么一直坐着。这正是一开始这
    // 个助手"卡住"的真实原因。
    let folder = std::env::temp_dir().join(format!("xelun-cleanup-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    if std::fs::create_dir_all(&folder).is_err() {
        return false;
    }
    let helper = folder.join("Xelun.exe");
    if std::fs::copy(&self_exe, &helper).is_err() {
        return false;
    }
    if let Some(parent) = self_exe.parent() {
        let loader = parent.join("WebView2Loader.dll");
        if loader.exists() {
            let _ = std::fs::copy(&loader, folder.join("WebView2Loader.dll"));
        }
    }

    let mut command = std::process::Command::new(&helper);
    command
        .arg("--cleanup-tree")
        .arg(std::process::id().to_string())
        .arg(local);
    match user_data {
        Some(path) => command.arg(path),
        None => command.arg("-"),
    };
    // **A working directory outside the tree.** The portable shell starts the app with its cwd set to
    // the extracted folder, so a helper that inherits it makes that folder undeletable: Windows
    // refuses to remove a directory that is any process's current directory. The symptom is brutal —
    // every file inside is deleted, the directories stay, and nothing reports an error.
    // **工作目录必须在被删的树之外。** 便携外壳把应用的 cwd 设成解出来的目录，助手如果继承它，那个
    // 目录就永远删不掉：Windows 不会删除任何一个进程的当前目录。症状很干脆——里面的文件全被删掉，
    // 目录留着，而且不报错。
    command.current_dir(std::env::temp_dir());
    // DETACHED_PROCESS: no console, no window, and it must outlive the parent.
    command.creation_flags(0x0000_0008 | 0x0800_0000);

    // Elevate. Plugins ship their own executables (Limoo Player is one), and those run at whatever
    // integrity their manifest asks for — often higher than the launcher's `asInvoker`. A running
    // image cannot be deleted, and Windows reports that as `ACCESS_DENIED` (5), not "file in use"
    // (32), which is why the old helper burned all 720 retries on the same error and left 879 files
    // behind. An unelevated helper can neither terminate such a process nor schedule the leftovers
    // for reboot.
    //
    // 提权。插件会带自己的可执行文件（Limoo Player 就是），它们按自己的 manifest 运行，完整性级别
    // 常常高于启动器的 `asInvoker`。运行中的映像删不掉，而 Windows 报的是"拒绝访问"（5）而不是
    // "文件被占用"（32）——旧助手正是把 720 次重试全耗在同一个错误上，留下 879 个文件。
    // 未提权的助手既杀不掉这种进程，也没法把残留登记成重启删除。
    if spawn_elevated(&helper, local, user_data) {
        return true;
    }

    // Fall back to the unelevated path: it still clears everything that is not held by a
    // higher-integrity process.
    // 退回未提权路径：仍然能清掉所有没被更高完整性进程占住的东西。
    match command.spawn() {
        Ok(_) => true,
        Err(_) => {
            let _ = std::fs::remove_file(&helper);
            false
        }
    }
}

/// Start the cleanup helper elevated through `ShellExecuteExW` + `runas`.
///
/// <p>Returns false when the user declines the UAC prompt or the shell refuses, in which case the
/// caller falls back to an ordinary spawn. The helper takes no visible window either way.
///
/// 通过 `ShellExecuteExW` + `runas` 以管理员身份启动清理助手。
///
/// <p>用户拒绝 UAC 或被外壳拒绝时返回 false，调用方会退回普通启动。两种情况下助手都不显示窗口。
fn spawn_elevated(helper: &Path, local: &Path, user_data: Option<&Path>) -> bool {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};

    let params = match user_data {
        Some(path) => format!("--cleanup-tree {} \"{}\" \"{}\"", std::process::id(), local.display(), path.display()),
        None => format!("--cleanup-tree {} \"{}\" -", std::process::id(), local.display()),
    };

    let verb = HSTRING::from("runas");
    let file = HSTRING::from(helper.as_os_str());
    let args = HSTRING::from(params.as_str());
    let dir = HSTRING::from(std::env::temp_dir().as_os_str());

    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        lpDirectory: PCWSTR(dir.as_ptr()),
        nShow: 0, // SW_HIDE
        ..Default::default()
    };

    unsafe { ShellExecuteExW(&mut info) }.is_ok()
}

/// Entry point for the helper: returns true when this process *is* the helper.
///
/// <p>Called before anything else in `main`, so the helper never takes the single-instance lock, never
/// creates a window and never touches the state of the instance it is about to delete from disk.
///
/// 助手的入口：当本进程就是那个助手时返回 true。
///
/// <p>在 `main` 的最前面调用，于是助手不会去抢单实例锁、不会建窗口、也不会碰它马上要从磁盘上删掉的
/// 那个实例的状态。
pub fn run_cleanup_helper_if_requested() -> bool {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(|value| value.as_str()) != Some("--cleanup-tree") {
        return false;
    }
    let parent: u32 = args.get(2).and_then(|value| value.parse().ok()).unwrap_or(0);
    let targets: Vec<PathBuf> = args
        .iter()
        .skip(3)
        .filter(|value| value.as_str() != "-")
        .map(PathBuf::from)
        .collect();

    wait_for_process(parent, std::time::Duration::from_secs(30));
    // One more beat: the browser process is gone but its renderer/GPU children can still hold the
    // profile directory for a moment.
    // 再等一拍：浏览器进程没了，但它的渲染/GPU 子进程可能还占着配置目录一小会儿。
    std::thread::sleep(std::time::Duration::from_millis(500));

    // Anything still running from inside the tree blocks deletion; plugin executables are the usual
    // suspects and nothing else knows to stop them.
    // 还在这棵树里跑着的进程会挡住删除；插件自带的 exe 是最常见的那一类，而没有任何东西会去停它们。
    for target in &targets {
        end_processes_under(target);
    }
    std::thread::sleep(std::time::Duration::from_millis(400));

    // An unelevated helper cannot terminate a higher-integrity process and cannot write
    // `PendingFileRenameOperations`, so grinding through 720 retries only proves it. Give it a short
    // budget and report early instead of looking hung for three minutes.
    // 未提权的助手既杀不掉更高完整性的进程，也写不了 `PendingFileRenameOperations`，跑满 720 次重试
    // 只能证明这一点。给它一个短预算并尽早报告，而不是看起来卡了三分钟。
    let elevated = is_elevated();
    let budget: u32 = if elevated { 720 } else { 24 };

    let mut report = format!(
        "helper pid {} for parent {} (elevated: {})\n",
        std::process::id(),
        parent,
        elevated
    );
    for target in &targets {
        let mut attempts = 0;
        let mut last_error = String::new();
        // Three minutes at a quarter second. Slow antivirus, a stuck WebView2 child, a scan holding
        // one file — all of them finish inside that, and giving up earlier leaves a half-deleted app
        // that looks exactly like the bug this helper exists to fix.
        // 四分之一秒一次、共三分钟。慢吞吞的杀软、卡住的 WebView2 子进程、被扫描占着的某个文件——都会在
        // 这个窗口里结束；提前放弃只会留下一个删了一半的应用，看起来与这个助手要修的 bug 一模一样。
        while target.exists() && attempts < budget {
            match remove_tree(target) {
                Ok(_) => {}
                Err(error) => last_error = error.to_string(),
            }
            if !target.exists() {
                break;
            }
            // Every few seconds, re-scan: a plugin process can be started again while we delete.
            // 每隔几秒重扫一次：我们删的过程中，插件进程可能又被拉起来。
            if attempts % 8 == 0 {
                end_processes_under(target);
            }
            attempts += 1;
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        let status = if !target.exists() {
            "removed"
        } else if schedule_delete_on_reboot(target) {
            // Still held, but now it will be gone after a restart instead of staying forever.
            // 仍被占着，但已经登记成重启删除，而不是永久留着。
            "SCHEDULED FOR REBOOT"
        } else {
            // Even the registry write needs administrator rights, so this is the last resort.
            // 连写注册表都需要管理员权限，这是最后一档。
            "FAILED"
        };
        report.push_str(&format!(
            "{} -> {} (attempts {}, last error: {})\n",
            target.display(),
            status,
            attempts,
            if last_error.is_empty() { "none" } else { &last_error }
        ));
    }
    // Stays in `%TEMP%`, and that is deliberate. This runs in the help of a **separate process** that
    // was handed the paths to delete and nothing else: it has no logs folder to write to, and its
    // whole job is to delete the tree that folder lives in. Pointing this at the new directory would
    // mean either passing it another argument for a file nobody reads, or writing into a folder that
    // the same process is about to remove.
    // 仍然写在 `%TEMP%`，这是有意的。这段代码跑在一个**独立进程**里，它只拿到要删的路径：它没有可写的
    // 日志目录，而它的全部工作就是删掉那个目录所在的树。把它指到新目录，要么得多传一个"没人读的文件"的
    // 参数，要么往一个同一进程马上就要删掉的目录里写。
    let _ = std::fs::write(std::env::temp_dir().join("xelun-cleanup.log"), report);
    true
}

/// Remove a file or a directory tree, clearing the one attribute that stops deletion outright.
///
/// <p>`remove_dir_all` gives up on a read-only file. WebView2 marks some of its profile files that
/// way, and a single one of them is enough to keep the whole folder alive — with the failure reported
/// as "access denied", which sends everyone looking for a process that is not there.
///
/// 删除一个文件或一整棵树，顺手清掉那个会直接阻止删除的属性。
///
/// <p>`remove_dir_all` 遇到只读文件就放弃。WebView2 会给它的一些配置文件打上这个属性，只要有一个，
/// 整个目录就活下来——而错误还报成"拒绝访问"，把所有人引去找一个并不存在的进程。
fn remove_tree(target: &Path) -> std::io::Result<()> {
    if !target.is_dir() {
        let _ = clear_readonly(target);
        return std::fs::remove_file(target);
    }
    match std::fs::remove_dir_all(target) {
        Ok(_) => Ok(()),
        Err(first) => {
            clear_readonly_tree(target);
            let _ = clear_readonly(target);
            std::fs::remove_dir_all(target).map_err(|_| first)
        }
    }
}

/// Best-effort: drop `FILE_ATTRIBUTE_READONLY` from every file under `dir`.
/// 尽力而为：去掉 `dir` 下每个文件的 `FILE_ATTRIBUTE_READONLY`。
fn clear_readonly_tree(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            clear_readonly_tree(&path);
        } else {
            clear_readonly(&path);
        }
    }
}

fn clear_readonly(path: &Path) -> std::io::Result<()> {
    let mut permissions = std::fs::metadata(path)?.permissions();
    if permissions.readonly() {
        permissions.set_readonly(false);
        std::fs::set_permissions(path, permissions)?;
    }
    Ok(())
}

/// Whether this process holds an elevated token.
///
/// <p>Same check Explorer uses: `TokenElevation` on the current process token. It decides the retry
/// budget and what the report claims, nothing else.
///
/// 本进程是否持有提权令牌。
///
/// <p>资源管理器用的是同一个检查：取当前进程令牌的 `TokenElevation`。它只决定重试预算与报告口径。
fn is_elevated() -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    let mut token = Default::default();
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.is_err() {
        return false;
    }
    let mut elevation = TOKEN_ELEVATION::default();
    let mut size = 0u32;
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut _ as *mut _),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        )
    }
    .is_ok();
    let _ = unsafe { CloseHandle(token) };
    ok && elevation.TokenIsElevated != 0
}

/// Terminate every process whose image lives under `root`.
///
/// <p>Best effort by design: a higher-integrity process refuses `PROCESS_TERMINATE`, and that is not
/// an error worth reporting — `schedule_delete_on_reboot` covers what is left. The point is that the
/// common case (a plugin's own executable running from `plugin\<id>`) is resolved immediately
/// instead of costing three minutes of retries.
///
/// 结束所有映像位于 `root` 下面的进程。
///
/// <p>故意做成尽力而为：更高完整性的进程会拒绝 `PROCESS_TERMINATE`，这不算值得上报的错误——
/// 剩下的交给 `schedule_delete_on_reboot`。重点在于常见情况（插件自己的 exe 从 `plugin\<id>`
/// 里跑着）能立刻解决，而不是耗掉三分钟重试。
fn end_processes_under(root: &Path) {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, TerminateProcess, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
    };

    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return;
    };

    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut walking = unsafe { Process32FirstW(snapshot, &mut entry) }.is_ok();
    let self_pid = std::process::id();

    while walking {
        let pid = entry.th32ProcessID;
        if pid != 0 && pid != self_pid {
            if let Ok(process) = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
                let mut buffer = [0u16; 1024];
                let mut length = buffer.len() as u32;
                let queried = unsafe {
                    QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut length)
                };
                if queried.is_ok() && length > 0 {
                    let image = String::from_utf16_lossy(&buffer[..length as usize]);
                    if path_is_under(&image, root) {
                        if let Ok(killer) = unsafe { OpenProcess(PROCESS_TERMINATE, false, pid) } {
                            // A process that refuses is fine; it is handled downstream.
                            // 拒绝被杀的进程也没关系，下游有兜底。
                            let _ = unsafe { TerminateProcess(killer, 1) };
                            let _ = unsafe { CloseHandle(killer) };
                        }
                    }
                }
                let _ = unsafe { CloseHandle(process) };
            }
        }
        walking = unsafe { Process32NextW(snapshot, &mut entry) }.is_ok();
    }
    let _ = unsafe { CloseHandle(snapshot) };
}

/// Case-insensitive prefix test, with a separator on the boundary.
///
/// <p>`C:\a\Xelun` must not match `C:\a\Xelun2\app.exe`, so the compared prefix carries its own
/// trailing separator.
///
/// 不区分大小写的前缀判断，边界上带分隔符。
///
/// <p>`C:\a\Xelun` 不能匹配 `C:\a\Xelun2\app.exe`，所以比较用的前缀自带一个尾分隔符。
fn path_is_under(image: &str, root: &Path) -> bool {
    let image = image.replace('/', "\\").to_lowercase();
    let mut prefix = root.to_string_lossy().replace('/', "\\").to_lowercase();
    if !prefix.ends_with('\\') {
        prefix.push('\\');
    }
    image.starts_with(&prefix)
}

/// Queue `path` for deletion at the next boot through `PendingFileRenameOperations`.
///
/// <p>Needs administrator rights, and there is no lower-privilege alternative: a file held open by
/// another process cannot be deleted now by anyone. This is what every installer does with the files
/// it cannot take with it.
///
/// 把 `path` 登记到 `PendingFileRenameOperations`，下次开机时删除。
///
/// <p>需要管理员权限，也没有更低权限的替代：被别的进程独占的文件，此刻谁删都删不掉。所有安装程序
/// 对自己带不走的东西都是这么处理的。
fn schedule_delete_on_reboot(path: &Path) -> bool {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_DELAY_UNTIL_REBOOT};

    let target = HSTRING::from(path.as_os_str());
    unsafe { MoveFileExW(PCWSTR(target.as_ptr()), None, MOVEFILE_DELAY_UNTIL_REBOOT) }.is_ok()
}

/// Wait until the process is gone, but never longer than `limit`.
///
/// <p>Polling with a zero timeout rather than one long wait: a single `WaitForSingleObject` with a
/// minute on the clock is indistinguishable from a hang when something is wrong, and this thread has
/// nothing else to do but must still finish. A bounded loop always ends.
///
/// 等到进程消失，但绝不超过 `limit`。
///
/// <p>用零超时轮询，而不是一次长等待：给出整整一分钟的 `WaitForSingleObject` 出问题时和死锁没法区分，
/// 而这个线程除了等待没有别的事，却也必须结束。有上界的循环一定会结束。
fn wait_for_process(pid: u32, limit: std::time::Duration) {
    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};

    if pid == 0 {
        return;
    }
    let Ok(handle) = (unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }) else {
        // Already gone: `OpenProcess` on a dead pid fails. Nothing to wait for.
        // 已经没了：对已结束的 pid 调 `OpenProcess` 会失败，没有要等的。
        return;
    };
    let deadline = std::time::Instant::now() + limit;
    loop {
        let status = unsafe { WaitForSingleObject(handle, 0) };
        if status == WAIT_OBJECT_0 || std::time::Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
    unsafe {
        let _ = CloseHandle(handle);
    }
}

/// Delete helper copies left behind by previous uninstalls.
///
/// <p>An exe cannot delete itself while it runs, so every uninstall leaves one `xelun-cleanup-*.exe` in
/// `%TEMP%`. Cleaning them at the next start keeps the folder from accumulating; the age check keeps
/// this away from a helper that is still doing its job.
///
/// 清掉之前的卸载留下的助手副本。
///
/// <p>exe 运行时删不掉自己，所以每次卸载都会在 `%TEMP%` 里留下一个 `xelun-cleanup-*.exe`。下次启动时清掉
/// 它们，目录就不会越积越多；按时间过滤是为了不去碰还在干活的那个。
/// The prefix the pre-rename builds used for the same helper folder. Swept, never created.
/// 改名前的构建给同一个助手文件夹用的前缀。只清理，不再创建。
const LEGACY_CLEANUP_PREFIX: &str = "bt-cleanup-";

pub fn purge_stale_helpers() {
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        // A crashed store install leaves its half-downloaded jar behind under the temp folder. At
        // start-up nothing can be downloading (the store has not been opened yet), so every one of
        // these is a leftover by definition.
        // 崩溃的商店安装会把下了一半的 jar 留在临时目录里。启动时不可能有下载在跑（商店还没被打开过），
        // 所以这些目录按定义全是遗留物。
        if entry.path().is_dir() && crate::store::is_download_dir(&entry.path()) {
            let _ = std::fs::remove_dir_all(entry.path());
            continue;
        }
        // Both shapes ever used: the folder each helper now gets, and the bare exe from the first
        // version that never got this far.
        // 用过的两种形态：现在每个助手一个的文件夹，以及第一版直接丢在根上的裸 exe。
        // The old prefix is swept as well: this launcher's own earlier builds left helpers under
        // it, and nothing else will ever come along to remove them.
        // 旧前缀也一起扫：这个启动器改名前的构建在它底下留过助手，而再不会有别的东西来清它们。
        let matches = (name.starts_with("xelun-cleanup-") || name.starts_with(LEGACY_CLEANUP_PREFIX))
            && (entry.path().is_dir() || name.ends_with(".exe"));
        if !matches {
            continue;
        }
        // No age gate: a helper that is still running has its files locked, so the removal simply
        // fails, which is the same outcome as skipping it. Anything unlocked is a leftover.
        // 不按时间过滤：还在运行的助手会锁住自己的文件，删除自然失败，与跳过它结果相同。凡是没被锁住的
        // 都是遗留物。
        let path = entry.path();
        if path.is_dir() {
            let _ = std::fs::remove_dir_all(&path);
        } else {
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// Remove every unpacked copy except the one this build runs from.
///
/// <p>The Electron launcher did this on each start, and the reason is not disk space: an old copy is
/// a launcher with old behaviour, still double-clickable, still pointed at by whatever shortcut the
/// user made. Sweeping keeps exactly one build reachable.
///
/// 删掉除当前构建之外的所有解包副本。
///
/// <p>Electron 版每次启动都这么做，理由不是磁盘空间：一份旧副本就是一个行为过时的启动器，仍然可以
/// 双击，仍然被用户建的快捷方式指着。清扫之后，能碰到的构建只有一个。
pub fn sweep_old_versions(local: &Path, current: &str) {
    let root = local.join("app");
    let Ok(entries) = std::fs::read_dir(&root) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == current || name.starts_with('.') {
            continue;
        }
        match std::fs::remove_dir_all(&path) {
            Ok(_) => crate::sys::log(&format!("cleanup: removed old version {name}")),
            Err(error) => {
                crate::sys::log(&format!("cleanup: could not remove old version {name}: {error}"))
            }
        }
    }
}
