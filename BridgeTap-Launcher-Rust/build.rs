//! Embeds the Windows icon and the version resource into both binaries.
//!
//! The window icon and the file icon are two different things. `main.rs` hands tao a PNG for the
//! window it opens; that does nothing for the file in Explorer, for a shortcut, or for the taskbar
//! entry before the window exists. Those read a resource out of the PE, and without one the exe wears
//! the blank sheet the linker leaves behind. `assets/icon.ico` is the designed icon, so it goes in
//! here.
//!
//! Both bins get it: the portable shell is the file people double-click, and the app extracted from
//! it is what the taskbar shows.
//!
//! The version resource is generated from `CARGO_PKG_VERSION` rather than written by hand, because a
//! hand-written one is a second place to forget to bump — and file properties would then disagree
//! with the launcher's own title bar.
//!
//! 把 Windows 图标与版本资源编进两个二进制。
//!
//! 窗口图标与文件图标是两回事。`main.rs` 给 tao 的是一张 PNG，那只管它开出来的窗口；对资源管理器里的
//! 那个文件、快捷方式、窗口出现之前的任务栏条目都没有用。那些读的是 PE 里的资源，没有资源的话 exe 就
//! 顶着链接器留下的空白图标。`assets/icon.ico` 就是设计好的那个，放进来。
//!
//! 两个 bin 都要：便携外壳是用户双击的文件，从它解出来的应用则是任务栏显示的那个。
//!
//! 版本资源从 `CARGO_PKG_VERSION` 生成，而不是手写——手写等于多一个会忘记改的地方，文件属性就会跟
//! 启动器自己标题栏里写的对不上。

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=build.rs");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = match env::var_os("OUT_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => return,
    };

    let windres = match find_windres() {
        Some(path) => path,
        None => {
            // Not fatal: a machine without a resource compiler must still be able to build. The exe
            // then has no icon and no version tab, which is visible and easy to notice.
            // 不致命：没有资源编译器的机器照样要能构建。那样 exe 既无图标也无版本页，看得见、好发现。
            println!(
                "cargo:warning=windres not found; the exe will carry no icon and no version resource"
            );
            return;
        }
    };

    let icon = Path::new("assets").join("icon.ico");
    if !icon.exists() {
        println!("cargo:warning=assets/icon.ico is missing; the exe will carry no icon");
        return;
    }

    let rc = out_dir.join("bridgetap.rc");
    if let Err(error) = fs::write(&rc, resource_script(&icon)) {
        println!("cargo:warning=could not write the resource script: {error}");
        return;
    }

    let object = out_dir.join("bridgetap-resource.o");
    let status = Command::new(&windres)
        .arg("-O")
        .arg("coff")
        .arg("-i")
        .arg(&rc)
        .arg("-o")
        .arg(&object)
        .status();

    match status {
        Ok(status) if status.success() && object.exists() => {
            println!("cargo:rustc-link-arg-bins={}", object.display());
        }
        Ok(status) => println!("cargo:warning=windres failed ({status}); building without an icon"),
        Err(error) => println!("cargo:warning=could not run windres: {error}"),
    }
}

/// The resource script: one icon group, one version block.
///
/// <p>Numeric constants on purpose — `winver.h` is not on the include path for every windres build,
/// and the symbolic names would only be spelling for values that never change here.
///
/// 资源脚本：一个图标组、一个版本块。
///
/// <p>故意用数字常量——不是每个 windres 都把 `winver.h` 放进包含路径，而那些符号名不过是在拼写几个
/// 这里永远不会变的值。
fn resource_script(icon: &Path) -> String {
    let version = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".into());
    let (major, minor, patch, build) = version_quad(&version);

    // windres wants the path quoted and accepts forward slashes; the absolute form keeps it working
    // no matter which directory the resource compiler is started from.
    // windres 要引号，也认正斜杠；用绝对路径则不管资源编译器从哪个目录启动都对。
    let icon = icon
        .canonicalize()
        .unwrap_or_else(|_| icon.to_path_buf())
        .to_string_lossy()
        .replace('\\', "/");

    format!(
        r#"1 ICON "{icon}"

1 VERSIONINFO
FILEVERSION {major},{minor},{patch},{build}
PRODUCTVERSION {major},{minor},{patch},{build}
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "FileDescription", "BridgeTap Launcher"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "BridgeTap"
      VALUE "OriginalFilename", "BridgeTap.exe"
      VALUE "ProductName", "BridgeTap"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    )
}

/// `2.0.0` → `(2, 0, 0, 0)`. Any pre-release or build suffix is dropped: the four numbers are the
/// tuple Windows compares, and it does not understand `-beta.1`.
/// `2.0.0` → `(2, 0, 0, 0)`。预发布或构建后缀一律丢掉：这四个数是 Windows 比较用的元组，它不认
/// `-beta.1`。
fn version_quad(version: &str) -> (u16, u16, u16, u16) {
    let core = version.split(['-', '+']).next().unwrap_or(version);
    let mut parts = core.split('.').map(|part| part.parse::<u16>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        0,
    )
}

/// The resource compiler, in the order that matches how this project is built.
///
/// <p>`WINDERS` first so a machine with a specific toolchain can point at it. The triple-prefixed
/// name is what llvm-mingw installs and what `.cargo/config.toml` already uses for the linker; plain
/// `windres` covers MSYS and mingw-w64 distributions.
///
/// 资源编译器，按本项目的构建方式排优先级。
///
/// <p>先看 `WINDERS`，装了特定工具链的机器可以指过去。带三元组前缀的那个名字是 llvm-mingw 装的，
/// 也正是 `.cargo/config.toml` 给链接器用的那个；裸 `windres` 覆盖 MSYS 与 mingw-w64 发行版。
fn find_windres() -> Option<PathBuf> {
    if let Some(explicit) = env::var_os("WINDERS") {
        let path = PathBuf::from(explicit);
        if path.exists() {
            return Some(path);
        }
    }
    let candidates = [
        "x86_64-w64-mingw32-windres",
        "x86_64-w64-mingw32-windres.exe",
        "windres",
        "windres.exe",
        "llvm-windres",
        "llvm-windres.exe",
    ];
    for name in candidates {
        if Command::new(name).arg("--version").output().is_ok() {
            return Some(PathBuf::from(name));
        }
    }
    None
}
