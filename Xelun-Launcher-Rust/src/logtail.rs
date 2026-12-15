//! Live feed of the agent's own log file into the "运行日志" view.
//!
//! The page's log panel is a stream: the renderer appends whatever arrives as
//! `{kind: "output", payload: {stream, line}}`. Until now the only producer was the injector's stdout,
//! which is two lines long — `agent: <jar>` and `OK payload loaded at 0x…`. Everything the agent and
//! the plugins write went to `%LOCALAPPDATA%\Xelun\agent.log` and never reached the page, so the
//! panel showed an injection that appeared to say nothing.
//!
//! A follower thread reads the file, remembers where it stopped, and pushes every new line as an
//! `agent` stream entry. It also seeds the view with the tail that already exists, so opening the log
//! page shows the session that is already running instead of an empty box.
//!
//! 把 agent 自己的日志文件实时喂给"运行日志"视图。
//!
//! 页面的日志面板是一个流：渲染层把收到的 `{kind:"output", payload:{stream, line}}` 直接追加进去。
//! 在此之前唯一的来源是注入器的 stdout，而它只有两行——`agent: <jar>` 和 `OK payload loaded at 0x…`。
//! agent 与各插件写的一切都在 `%LOCALAPPDATA%\Xelun\agent.log` 里，从来没到过页面，于是那块面板
//! 看上去像"注入了但什么都没说"。
//!
//! 这里起一个跟随线程，记住读到哪、把每一行新内容作为 `agent` 流推过去；启动时先把已有的尾部灌进去，
//! 打开日志页看到的就是已经在跑的这一局，而不是一个空盒子。

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::json;
use tao::event_loop::EventLoopProxy;

use crate::UserEvent;

/// How often the file is checked. The panel is a reader's convenience, not a measurement device:
/// 300 ms is below the threshold where a person notices a lag, and costs one `stat` per tick.
/// 多久看一次文件。这块面板是给人看的，不是测量仪器：300ms 低于"肉眼觉得慢"的门槛，代价是每拍一次 stat。
const POLL: Duration = Duration::from_millis(300);

/// Lines handed to the page when the follower starts, so the panel opens with history.
/// 跟随线程启动时先交给页面的行数，好让面板一打开就有上下文。
const SEED_LINES: usize = 200;

/// Never push more than this in one tick, so a burst cannot flood the IPC channel.
/// 单次最多推这么多行，突发内容不至于淹掉 IPC 通道。
const BURST_LINES: usize = 400;

/// Start this launcher run with an empty `agent.log`.
///
/// <p>The agent appends forever, so the log page opened on launch 40 showed the history of launches
/// 1 through 39 first: the panel was a stream, but its first screenful was an archive. Rotating the
/// file at startup makes "this session" mean this session.
///
/// <p>Rotation, not truncation, and never a hard failure:
///
/// <ol>
///   <li>rename `agent.log` → `agent.log.1` (one generation kept for support; older one deleted);
///   <li>if the rename is refused — a game still running holds the file — truncate in place;
///   <li>if even that is refused, report the current length so the follower starts at the end and
///       the page shows only what this run writes.
/// </ol>
///
/// <p>Returns the offset the follower must start from.
///
/// 让本次启动从空的 `agent.log` 开始。
///
/// <p>agent 只追加、从不清理，于是在第 40 次启动时打开日志页，最先看到的全是第 1 到第 39 次的历史：
/// 面板是流式的，可第一屏是档案。启动时轮转一次，"本次"才真的是本次。
///
/// <p>轮转而不是截断，而且永不硬失败：
///
/// <ol>
///   <li>把 `agent.log` 改名为 `agent.log.1`（留一代给支持用，更老的一代删掉）；
///   <li>改名被拒——上一局游戏还占着文件——就地截断；
///   <li>连截断都被拒，就报出当前长度，让跟随线程从末尾开始，页面只显示这次运行写的内容。
/// </ol>
///
/// <p>返回跟随线程该从哪个偏移开始。
pub fn reset(local: &Path) -> u64 {
    let path = local.join("agent.log");
    let previous = local.join("agent.log.1");
    if !path.exists() {
        return 0;
    }
    let _ = std::fs::remove_file(&previous);
    if std::fs::rename(&path, &previous).is_ok() {
        return 0;
    }
    // A running game may hold the file without delete sharing; emptying it in place is the next
    // best thing and keeps the follower's offset honest.
    // 运行中的游戏可能占着文件且不共享删除；就地清空是次优解，而且让跟随线程的偏移仍然可信。
    match std::fs::OpenOptions::new().write(true).truncate(true).open(&path) {
        Ok(_) => 0,
        Err(_) => std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0),
    }
}

pub fn spawn(local: PathBuf, proxy: EventLoopProxy<UserEvent>, start: u64) {
    let scan_local = local.clone();
    let scan_proxy = proxy.clone();
    std::thread::spawn(move || {
        let mut known = std::collections::HashSet::<PathBuf>::new();
        loop {
            if let Ok(plugins) = std::fs::read_dir(scan_local.join("plugin")) {
                for plugin in plugins.flatten() {
                    let id = plugin.file_name().to_string_lossy().to_string();
                    let path = plugin.path().join("logs").join("plugin.log");
                    if path.is_file() && known.insert(path.clone()) {
                        spawn_file(path, scan_proxy.clone(), 0, Some(id));
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    });
    spawn_file(local.join("agent.log"), proxy, start, None);
}

fn spawn_file(
    path: PathBuf,
    proxy: EventLoopProxy<UserEvent>,
    start: u64,
    owner: Option<String>,
) {
    std::thread::spawn(move || {
        let mut offset = start;
        let mut pending: Vec<u8> = Vec::new();
        // Starting at a non-zero offset means "the old bytes are not ours to show": skip the seed
        // read, which would otherwise hand the page exactly the history this reset exists to hide.
        // 从非零偏移开始意味着"前面那些字节不该给页面看"：跳过 seed 读取，否则它会把这次重置正要藏起来
        // 的历史原样交给页面。
        let mut seeded = start > 0;

        loop {
            std::thread::sleep(POLL);

            let Ok(meta) = std::fs::metadata(&path) else {
                // The agent has not written anything yet, or the game is not running. Reset so that
                // the next appearance of the file is read from the start instead of from a stale
                // offset that belongs to a file which no longer exists.
                // agent 还没写过东西，或者游戏没开。把偏移清掉，下一次文件出现时从头读，而不是沿用
                // 一个属于"已经不存在的文件"的旧偏移。
                offset = 0;
                pending.clear();
                seeded = false;
                continue;
            };

            let length = meta.len();
            if length < offset {
                // Truncated or replaced: start over.
                // 被清空或被替换：从头来。
                offset = 0;
                pending.clear();
            }

            if !seeded {
                // First sight of the file: hand the existing tail to the page.
                // 第一次看到这个文件：把已有的尾部交给页面。
                seeded = true;
                if let Some(lines) = read_tail(&path, SEED_LINES) {
                    if !lines.is_empty() {
                        emit(&proxy, &lines, owner.as_deref());
                    }
                }
                offset = length;
                continue;
            }

            if length == offset {
                continue;
            }

            let Ok(mut file) = File::open(&path) else {
                // The agent holds the file while it writes; a failed open is worth a retry, not a
                // reset — the offset still describes the same file.
                // agent 写入期间会占着文件；打不开就下一拍再试，不要重置——偏移描述的仍是同一个文件。
                continue;
            };
            if file.seek(SeekFrom::Start(offset)).is_err() {
                offset = 0;
                continue;
            }

            let mut chunk = Vec::new();
            if file.read_to_end(&mut chunk).is_err() {
                continue;
            }
            offset += chunk.len() as u64;
            pending.extend_from_slice(&chunk);

            // One message per tick, not one per line: a burst sent line-by-line reached the page out of
            // order (three lines arrived 2-3-1), and each line also cost a script evaluation.
            // 一拍一条消息，而不是一行一条：按行发送时这一撮到达页面是乱序的（三行到成 2-3-1），
            // 而且每行还要花一次脚本求值。
            let mut batch: Vec<String> = Vec::new();
            while let Some(newline) = pending.iter().position(|byte| *byte == b'\n') {
                let raw: Vec<u8> = pending.drain(..=newline).collect();
                if batch.len() >= BURST_LINES {
                    continue; // drop the rest of this tick's backlog, keep the stream honest
                }
                let text = String::from_utf8_lossy(&raw);
                let line = text.trim_end_matches(['\r', '\n']).to_string();
                if !line.is_empty() {
                    batch.push(line);
                }
            }
            if !batch.is_empty() {
                emit(&proxy, &batch, owner.as_deref());
            }
            // A partial line stays in `pending` until its newline arrives.
            // 半行留在 `pending` 里，等它的换行符到了再处理。
        }
    });
}

fn emit(proxy: &EventLoopProxy<UserEvent>, lines: &[String], owner: Option<&str>) {
    let lines: Vec<String> = lines
        .iter()
        .map(|line| match owner {
            Some(id) => format!("[{id}] {line}"),
            None => line.clone(),
        })
        .collect();
    let _ = proxy.send_event(UserEvent::Emit {
        channel: "app:event".into(),
        payload: json!({ "kind": "output-batch", "payload": { "stream": "agent", "lines": lines } }),
    });
}

/// The last `count` lines, decoded lossily — the JVM writes a few messages in the console codepage,
/// and a single such byte must not cost the whole view.
/// 最后 `count` 行，解码用容错方式——JVM 会把少数消息按控制台代码页写，不能因为一个字节丢掉整个视图。
fn read_tail(path: &PathBuf, count: usize) -> Option<Vec<String>> {
    let text = std::fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&text);
    let lines: Vec<String> = text
        .lines()
        .rev()
        .take(count)
        .map(|line| line.trim_end_matches('\r').to_string())
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    Some(lines)
}
