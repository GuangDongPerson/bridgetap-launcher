//! Finding the client and handing it to the injector.
//!
//! The old launcher walked a three-rung ladder — WMI, `tasklist`, then the injector's own `--list` —
//! because a single WMI call failed silently on hardened machines. Here the enumeration is a direct
//! Win32 call (`CreateToolhelp32Snapshot`) which cannot be disabled the way WMI can, so the ladder
//! collapses to one rung plus a recorded failure. What the user sees is unchanged: a list of clients
//! with the same `{pid, title, client, injectable, note}` shape.
//!
//! 找到客户端并交给注入器。
//!
//! 旧启动器走三级梯子——WMI、`tasklist`、注入器自己的 `--list`——因为一条 WMI 调用在收紧过的机器上
//! 会静默失败。这里的枚举是一次直接的 Win32 调用（`CreateToolhelp32Snapshot`），它没法像 WMI 那样
//! 被关掉，所以梯子收成一级，另加一条记录下来的失败。用户看到的没有变：同样形状的
//! `{pid, title, client, injectable, note}` 列表。

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};

use serde_json::{json, Value};
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, MAX_PATH};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetWindowTextLengthW, GetWindowTextW,
    GetWindowThreadProcessId, IsWindowVisible,
};

/// A foreground window that has been confirmed as a supported game client.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForegroundClient {
    pub pid: u32,
    pub client: &'static str,
    pub title: String,
    pub process: String,
}

/// Structured foreground-gate refusal. The MCP layer maps this to `isError: true`.
#[derive(Clone, Debug, PartialEq)]
pub struct ForegroundError {
    pub code: &'static str,
    pub message: &'static str,
    pub foreground: Value,
}

/// Inspect the current foreground window and require that it belongs to a Java process whose title
/// identifies Badlion Client or Lunar Client. This is the single gate used before MCP injection and
/// post-injection game requests.
pub fn foreground_client() -> Result<ForegroundClient, ForegroundError> {
    unsafe {
        let window = GetForegroundWindow();
        if window == HWND::default() {
            return Err(not_foreground(json!(null)));
        }
        let mut pid = 0u32;
        if GetWindowThreadProcessId(window, Some(&mut pid)) == 0 || pid == 0 {
            return Err(not_foreground(json!(null)));
        }
        let title = window_title(window);
        let process = process_path(pid);
        classify_foreground(pid, &title, &process)
    }
}

/// Pure classification step kept separate so the foreground gate can be unit-tested without a
/// desktop session. Both supported clients run in `java.exe` / `javaw.exe`; the window title carries
/// the client identity, matching `inject::scan`.
pub fn classify_foreground(pid: u32, title: &str, process: &str) -> Result<ForegroundClient, ForegroundError> {
    let exe = process
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(process)
        .to_ascii_lowercase();
    let is_java = exe == "javaw.exe" || exe == "java.exe";
    let lower = title.to_lowercase();
    let client = if lower.contains("lunar") {
        Some("Lunar")
    } else if lower.contains("badlion") || lower.contains("blc") {
        Some("Badlion")
    } else {
        None
    };
    match (is_java, client) {
        (true, Some(client)) => Ok(ForegroundClient {
            pid,
            client,
            title: title.to_string(),
            process: exe,
        }),
        _ => Err(not_foreground(json!({
            "pid": pid,
            "title": title,
            "process": exe,
            "supportedProcess": is_java
        }))),
    }
}

fn not_foreground(foreground: Value) -> ForegroundError {
    ForegroundError {
        code: "game-client-not-running",
        message: "Game client is not running",
        foreground,
    }
}

unsafe fn window_title(window: HWND) -> String {
    let length = GetWindowTextLengthW(window);
    if length <= 0 {
        return String::new();
    }
    let mut buffer = [0u16; MAX_PATH as usize];
    let copied = GetWindowTextW(window, &mut buffer);
    String::from_utf16_lossy(&buffer[..copied.max(0) as usize])
}

unsafe fn process_path(pid: u32) -> String {
    let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
        return String::new();
    };
    let mut buffer = [0u16; 1024];
    let mut length = buffer.len() as u32;
    let queried = QueryFullProcessImageNameW(
        process,
        PROCESS_NAME_WIN32,
        PWSTR(buffer.as_mut_ptr()),
        &mut length,
    );
    let _ = CloseHandle(process);
    if queried.is_ok() && length > 0 {
        String::from_utf16_lossy(&buffer[..length as usize])
    } else {
        String::new()
    }
}

/// One candidate client.
pub fn scan() -> Vec<Value> {
    let mut targets = Vec::new();
    for (pid, exe) in java_processes() {
        let name = exe.to_ascii_lowercase();
        if !(name.ends_with("javaw.exe") || name.ends_with("java.exe")) {
            continue;
        }
        let title = window_title_of(pid);
        if title.is_empty() {
            // A JVM with no window is a build server, a tool, or a launcher that has not drawn yet.
            // 没有窗口的 JVM 是构建服务器、工具，或者还没画出来的启动器。
            continue;
        }
        let (client, note, injectable) = classify(&title);
        targets.push(json!({
            "pid": pid,
            "title": title,
            "client": client,
            "injectable": injectable,
            "note": note
        }));
    }
    targets.sort_by_key(|target| target["pid"].as_u64().unwrap_or(0));
    targets
}

fn classify(title: &str) -> (&'static str, &'static str, bool) {
    let lower = title.to_lowercase();
    if lower.contains("lunar") {
        ("Lunar", "verified", true)
    } else if lower.contains("badlion") || lower.contains("blc") {
        ("Badlion", "verified", true)
    } else if lower.contains("minecraft") {
        ("Minecraft", "vanilla", true)
    } else {
        ("Java", "unknown", true)
    }
}

fn java_processes() -> Vec<(u32, String)> {
    let mut out = Vec::new();
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return out;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                let name = String::from_utf16_lossy(
                    &entry.szExeFile[..entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(entry.szExeFile.len())],
                );
                out.push((entry.th32ProcessID, name));
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
    }
    out
}

struct TitleSearch {
    pid: u32,
    title: String,
}

fn window_title_of(pid: u32) -> String {
    let mut search = TitleSearch {
        pid,
        title: String::new(),
    };
    unsafe {
        let _ = EnumWindows(Some(enum_window), LPARAM(&mut search as *mut TitleSearch as isize));
    }
    search.title
}

unsafe extern "system" fn enum_window(window: HWND, lparam: LPARAM) -> windows::core::BOOL {
    let search = &mut *(lparam.0 as *mut TitleSearch);
    if !search.title.is_empty() {
        return true.into();
    }
    if IsWindowVisible(window).as_bool() {
        let mut owner = 0u32;
        GetWindowThreadProcessId(window, Some(&mut owner));
        if owner == search.pid {
            let length = GetWindowTextLengthW(window);
            if length > 0 {
                let mut buffer = [0u16; MAX_PATH as usize];
                let copied = GetWindowTextW(window, &mut buffer);
                if copied > 0 {
                    search.title = String::from_utf16_lossy(&buffer[..copied as usize]);
                }
            }
        }
    }
    true.into()
}

/// Where `inject.exe` sits in a packaged build.
pub fn injector_path(exe_dir: &Path) -> PathBuf {
    let candidates = [
        exe_dir.join("vendor").join("launcher").join("inject.exe"),
        exe_dir.join("launcher").join("inject.exe"),
        exe_dir.join("inject.exe"),
    ];
    candidates
        .iter()
        .find(|path| path.exists())
        .cloned()
        .unwrap_or_else(|| candidates[2].clone())
}

/// Run one injection.
///
/// The resident `--serve` service is not started: it exists so Electron could request injections over
/// a named pipe, and this process can spawn `inject.exe --pid` directly and read its output. The
/// trade is documented in `docs/RUST-REWRITE.md` — the UI's service badge shows "not running".
///
/// 跑一次注入。
///
/// 不启动常驻的 `--serve` 服务：它的存在是为了让 Electron 能通过命名管道请求注入，而这个进程可以
/// 直接拉起 `inject.exe --pid` 并读它的输出。代价写在 `docs/RUST-REWRITE.md` 里——界面上的服务状态
/// 显示"未运行"。
pub fn inject(pid: u32, exe_dir: &Path, mut on_line: impl FnMut(&str, &str)) -> Value {
    if !crate::plugins::has_injectable() {
        return json!({
            "accepted": false,
            "error": "no-enabled-plugins",
            "detail": "No enabled, non-broken runtime=agent plugin is installed"
        });
    }
    // Re-seed before attaching, not only at start-up: the game may have been running when the
    // launcher opened, which is exactly when a stuck old jar is discovered. Doing it here means the
    // refusal lands on the click that caused it, with the plugin named, instead of the player
    // getting an agent from two versions ago and wondering why nothing new works.
    // 在挂接之前重新播种，而不是只在启动时做一次：启动器打开时游戏可能已经在跑，而那正是发现旧 jar
    // 卡住的时候。放在这里，拒绝会落在引发它的那次点击上、并且点名是哪个插件，而不是让玩家拿到两个
    // 版本之前的 agent、还在猜为什么新功能都不生效。
    let update = crate::builtin::seed(exe_dir);
    let failed: Vec<Value> = update["failed"]
        .as_array()
        .map(|entries| entries.clone())
        .unwrap_or_default();
    if !failed.is_empty() {
        let detail = failed
            .iter()
            .filter_map(|entry| entry["error"].as_str())
            .collect::<Vec<_>>()
            .join("\n");
        on_line("stderr", &detail);
        let plugins: Vec<String> = failed
            .iter()
            .filter_map(|entry| entry["id"].as_str().map(str::to_string))
            .collect();
        return json!({
            "accepted": false,
            "error": "plugin-update-failed",
            "plugins": plugins,
            "detail": detail
        });
    }
    let exe = injector_path(exe_dir);
    if !exe.exists() {
        return json!({ "accepted": false, "error": "injector-missing", "detail": exe.to_string_lossy() });
    }
    let child = Command::new(&exe)
        .arg("--pid")
        .arg(pid.to_string())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(0x0800_0000)
        .spawn();

    let mut child = match child {
        Ok(child) => child,
        Err(error) => {
            return json!({ "accepted": false, "error": "inject-failed", "detail": error.to_string() })
        }
    };

    if let Some(stdout) = child.stdout.take() {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            on_line("stdout", &line);
        }
    }
    let status = child.wait();
    match status {
        Ok(status) if status.success() => json!({ "accepted": true }),
        Ok(status) => json!({
            "accepted": false,
            "error": "inject-failed",
            "detail": format!("exit {}", status.code().unwrap_or(-1))
        }),
        Err(error) => json!({ "accepted": false, "error": "inject-failed", "detail": error.to_string() }),
    }
}

/// The last `count` lines of the agent log, shaped like the renderer's log lines.
/// agent 日志的最后 `count` 行，形状与渲染层的日志行一致。
pub fn tail_log(local: &Path, count: usize) -> Vec<Value> {
    let path = local.join("agent.log");
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(count);
    lines[start..]
        .iter()
        .map(|line| {
            // "[12:34:56] [BridgeTap] …" → time + text, which is what the log view colours by.
            // 把行首时间从正文里拆出来，日志视图靠它上色。
            let trimmed = line.trim_start_matches('[');
            if let Some(close) = trimmed.find(']') {
                let time = &trimmed[..close];
                if time.len() <= 12 && time.contains(':') {
                    let rest = line.trim_start_matches('[').splitn(2, ']').nth(1).unwrap_or("").trim();
                    return json!({ "time": time, "stream": "agent", "line": rest });
                }
            }
            json!({ "time": "", "stream": "agent", "line": line })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foreground_gate_accepts_lunar_and_badlion_java_windows() {
        let lunar = classify_foreground(42, "Minecraft 1.8.9 - Lunar Client", r"C:\jre\bin\javaw.exe")
            .expect("Lunar foreground");
        assert_eq!(lunar.client, "Lunar");
        assert_eq!(lunar.pid, 42);
        let badlion = classify_foreground(77, "Badlion Client - Minecraft 1.8.9", "java.exe")
            .expect("Badlion foreground");
        assert_eq!(badlion.client, "Badlion");
    }

    #[test]
    fn foreground_gate_refuses_non_game_or_non_java_windows_with_exact_message() {
        let other = classify_foreground(9, "Visual Studio Code", r"C:\Code.exe")
            .expect_err("editor must not pass");
        assert_eq!(other.code, "game-client-not-running");
        assert_eq!(other.message, "Game client is not running");

        let fake = classify_foreground(10, "Lunar Client Launcher", r"C:\LunarLauncher.exe")
            .expect_err("non-java process must not pass");
        assert_eq!(fake.message, "Game client is not running");
    }
}
