//! Portable shell: one exe that unpacks itself on first run and reuses the copy afterwards.
//!
//! The Electron build was a portable NSIS shell that released the app to
//! `%LOCALAPPDATA%\BridgeTap\app\<version>` and reused it on the next launch of the same version.
//! This is the same contract with none of the moving parts: the payload is a zip appended to this
//! executable, followed by a 32-byte footer. Windows ignores trailing bytes after a PE image, so the
//! file is still a valid executable — the loader never looks past the sections.
//!
//! Why not a self-extracting archive format: nothing else on the machine can run one without asking
//! the user to install something, and the "no installer" promise is the whole point.
//!
//! 便携外壳：一个 exe，首次运行自解压，之后复用那份副本。
//!
//! Electron 版是一个 portable NSIS 外壳，把应用释放到 `%LOCALAPPDATA%\BridgeTap\app\<version>`，
//! 同版本再次启动直接复用。这里遵守同一个约定，但没有任何活动部件：载荷是附加在本可执行文件后面的
//! 一个 zip，再加 32 字节尾注。Windows 会忽略 PE 映像之后的字节，所以文件仍然是合法可执行程序——
//! 加载器从不看节区之后的内容。
//!
//! 为什么不用自解压格式：机器上别的东西没法不经安装就跑起来，而"免安装"正是这个功能的意义。

#![windows_subsystem = "windows"]

use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Eight bytes at the very end of the file that say where the payload starts.
const MAGIC: &[u8; 8] = b"BTPORT\x01\x00";
const FOOTER: u64 = 32;

fn main() {
    // Any failure here has to be visible: this process has no window and no console, so a silent
    // return would look exactly like "double click did nothing".
    // 这里的任何失败都必须可见：这个进程没有窗口也没有控制台，静默返回和"双击没反应"一模一样。
    if let Err(error) = run() {
        show_error(&error);
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let payload = read_payload(&exe)?;
    let stamp = stamp_of(&payload);

    let root = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| "LOCALAPPDATA is not set".to_string())?
        .join("BridgeTap")
        .join("app");
    let version = env!("CARGO_PKG_VERSION");
    let target = root.join(version);
    let app = target.join("BridgeTap.exe");

    if !is_current(&target, &stamp) || !app.exists() {
        extract(&payload, &target, &stamp)?;
    }

    // The child gets this process's command line, so `--autostart` and friends keep working.
    // 子进程拿到本进程的命令行，于是 `--autostart` 之类的参数照常生效。
    let mut command = std::process::Command::new(&app);
    for arg in std::env::args().skip(1) {
        command.arg(arg);
    }
    // Where the file the user actually double-clicked lives. The updater needs it to put a newer
    // portable in its place: the running image is the unpacked copy, and that one is locked — this
    // shell has already exited by the time the app updates, so this file is free to be overwritten.
    // 用户真正双击的那个文件在哪。更新器需要它来把新的便携包放回原位：正在运行的映像解包后的副本，
    // 那个是锁着的——而应用更新时这个外壳早已退出，所以这个文件是可以覆盖的。
    command.env("BT_PORTABLE_PATH", &exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Detach the console too: a stray allocation here would bring back the very window this
        // binary was made windowless to avoid.
        // 顺便脱离控制台：这里反正要多一次分配，而分配回来的正是这个无窗口二进制想避免的东西。
        command.creation_flags(0x0000_0008 | 0x0800_0000);
    }
    command
        .current_dir(&target)
        .spawn()
        .map_err(|error| format!("cannot start the app: {error}"))?;
    Ok(())
}

/// Locate the appended zip.
fn read_payload(exe: &Path) -> Result<Vec<u8>, String> {
    let mut file = std::fs::File::open(exe).map_err(|e| e.to_string())?;
    let size = file.metadata().map_err(|e| e.to_string())?.len();
    if size < FOOTER {
        return Err("this executable carries no payload".into());
    }
    file.seek(SeekFrom::End(-(FOOTER as i64)))
        .map_err(|e| e.to_string())?;
    let mut footer = [0u8; FOOTER as usize];
    file.read_exact(&mut footer).map_err(|e| e.to_string())?;
    if &footer[..8] != MAGIC {
        return Err("this executable carries no payload".into());
    }
    let offset = u64::from_le_bytes(footer[8..16].try_into().unwrap());
    let length = u64::from_le_bytes(footer[16..24].try_into().unwrap());
    if offset + length > size {
        return Err("payload footer points past the end of the file".into());
    }
    file.seek(SeekFrom::Start(offset)).map_err(|e| e.to_string())?;
    let mut payload = vec![0u8; length as usize];
    file.read_exact(&mut payload).map_err(|e| e.to_string())?;
    Ok(payload)
}

/// FNV-1a over the payload plus the version: cheap, and enough to tell "same build" from "new build".
fn stamp_of(payload: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in payload {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{:016x}-{}", hash, payload.len())
}

fn is_current(target: &Path, stamp: &str) -> bool {
    std::fs::read_to_string(target.join("payload.stamp"))
        .map(|text| text.trim() == stamp)
        .unwrap_or(false)
}

/// Unpack into a staging directory, then rename into place.
///
/// Renaming a directory is atomic enough for the one case that matters: two copies started at the
/// same time. The loser of that race sees the rename fail and simply uses what the winner produced.
///
/// 先解到临时目录，再改名到最终位置。
///
/// 对唯一要紧的情况——同时启动两份——目录改名足够原子。竞争失败的那一份看到改名失败，直接用赢家
/// 产出的东西。
fn extract(payload: &[u8], target: &Path, stamp: &str) -> Result<(), String> {
    let parent = target.parent().ok_or_else(|| "bad target".to_string())?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;

    let staging = parent.join(format!(".staging-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging).map_err(|e| e.to_string())?;

    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(payload))
        .map_err(|e| format!("payload is not a zip: {e}"))?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|e| e.to_string())?;
        let Some(relative) = entry.enclosed_name() else { continue };
        let out_path = staging.join(relative);
        if entry.is_dir() {
            let _ = std::fs::create_dir_all(&out_path);
            continue;
        }
        if let Some(dir) = out_path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let mut out = std::fs::File::create(&out_path).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
    }
    {
        let mut stamp_file = std::fs::File::create(staging.join("payload.stamp"))
            .map_err(|e| e.to_string())?;
        let _ = stamp_file.write_all(stamp.as_bytes());
        // Dropped here on purpose: renaming a directory requires no open handles *inside* it, and a
        // handle that is still in scope at the `rename` below fails it with access-denied — which
        // looks exactly like a permissions problem and is not one.
        // 在这里就 drop 是有意的：重命名目录要求里面没有打开的句柄，把这个句柄留到下面的 `rename`
        // 就会得到一个"拒绝访问"——它长得像权限问题，但并不是。
    }

    // A previous version can only be replaced once nothing is running from it; if the rename fails,
    // fall through and use whatever is already there.
    // 只有没有任何东西在旧目录里运行时才能替换；改名失败就用已有的那份。
    if target.exists() {
        let _ = std::fs::remove_dir_all(target);
    }
    match std::fs::rename(&staging, target) {
        Ok(_) => Ok(()),
        Err(error) => {
            let _ = std::fs::remove_dir_all(&staging);
            if target.join("BridgeTap.exe").exists() {
                Ok(())
            } else {
                Err(format!("cannot unpack to {}: {error}", target.display()))
            }
        }
    }
}

/// A message box, because there is no console and no window at this point.
/// 一个消息框——此刻既没有控制台也没有窗口。
fn show_error(message: &str) {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
    let text = HSTRING::from(message);
    let title = HSTRING::from("BridgeTap");
    unsafe {
        MessageBoxW(None, PCWSTR(text.as_ptr()), PCWSTR(title.as_ptr()), MB_OK | MB_ICONERROR);
    }
}
