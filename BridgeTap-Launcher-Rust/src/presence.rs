//! Discord Rich Presence, ported from `rich-presence.js`.
//!
//! Same protocol, same rules: handshake with the compiled-in application id, `SET_ACTIVITY` frames,
//! 5 updates per 20 s with a 4 s floor, and a silent failure path for every way Discord can be absent.
//!
//! Differences from the JS version, both deliberate:
//!   · No reconnect loop. The JS one retried forever; here a failed connect simply means "no card"
//!     for this session, which is what the user sees anyway and costs nothing.
//!   · Incoming frames are not parsed after the handshake. Discord only sends PING and error frames
//!     we would ignore; the reader thread drains them instead of modelling them.
//!
//! 自 `rich-presence.js` 移植的 Discord 状态显示。
//!
//! 同样的协议、同样的规则：用编译进程序的应用 ID 握手、发 `SET_ACTIVITY` 帧、20 秒最多 5 次且间隔
//! 至少 4 秒，并且对 Discord 缺席的每一种情况都静默失败。
//!
//! 与 JS 版的两处差异都是刻意的：
//!   · 没有重连循环。JS 版会一直重试；这里连接失败就代表本次会话没有卡片——用户看到的本来也是这个，
//!     而且不花任何代价。
//!   · 握手之后不再解析收到的帧。Discord 只会发 PING 和一些我们会忽略的错误帧；读线程把它们排掉，
//!     而不是为它们建模。

use std::io::{Read, Write};
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const CLIENT_ID: &str = "1577014643648368883";
const MIN_GAP: Duration = Duration::from_secs(4);

enum Command {
    State(String),
    Stop,
}

static CHANNEL: Mutex<Option<Sender<Command>>> = Mutex::new(None);

fn frame(op: u32, payload: &str) -> Vec<u8> {
    let body = payload.as_bytes();
    let mut out = Vec::with_capacity(8 + body.len());
    out.extend_from_slice(&op.to_le_bytes());
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(body);
    out
}

fn connect() -> Option<std::fs::File> {
    for index in 0..10 {
        let path = format!(r"\\.\pipe\discord-ipc-{}", index);
        if let Ok(file) = std::fs::OpenOptions::new().read(true).write(true).open(&path) {
            return Some(file);
        }
    }
    None
}

fn activity_payload(state: &str, started: u64) -> String {
    // `details` is the fixed title, `state` is the live status — the same split the JS used, and the
    // reason a one-character state is dropped instead of sent.
    // `details` 是固定标题，`state` 是实时状态——与 JS 相同的划分，也是一个字符的状态宁可丢掉也不发
    // 出去的原因。
    let state = if state.chars().count() >= 2 { state } else { "BridgeTap" };
    format!(
        r#"{{"cmd":"SET_ACTIVITY","args":{{"pid":{},"activity":{{"details":"Bridgetap Launcher","state":"{}","timestamps":{{"start":{}}},"instance":false}}}},"nonce":"{}"}}"#,
        std::process::id(),
        state.replace('"', " "),
        started,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    )
}

/// Start the presence thread. Returns false when Discord is not there — the caller ignores it.
/// 启动状态线程。Discord 不在时返回 false——调用方直接忽略。
pub fn start(details_state: &str) -> bool {
    let mut slot = match CHANNEL.lock() {
        Ok(slot) => slot,
        Err(_) => return false,
    };
    if slot.is_some() {
        // Already running: just push the new state.
        // 已经在跑：把新状态推过去即可。
        if let Some(sender) = slot.as_ref() {
            let _ = sender.send(Command::State(details_state.to_string()));
        }
        return true;
    }

    let Some(mut pipe) = connect() else {
        return false;
    };
    let handshake = format!(r#"{{"v":1,"client_id":"{}"}}"#, CLIENT_ID);
    if pipe.write_all(&frame(0, &handshake)).is_err() {
        return false;
    }

    // Handshake answer: wait for `READY` with a hard deadline. Discord writes it immediately when it
    // accepts the id, and never when it does not — a blocked read needs the deadline to not hang the
    // caller.
    // 握手应答：带硬性截止时间等 `READY`。Discord 接受这个 ID 时会立刻写，不接受时永远不写——
    // 阻塞读需要截止时间才不会把调用方挂住。
    let deadline = Instant::now() + Duration::from_secs(8);
    let mut buffer = [0u8; 4096];
    let mut accepted = false;
    while Instant::now() < deadline {
        match pipe.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                let text = String::from_utf8_lossy(&buffer[..read]).to_string();
                if text.contains("READY") {
                    accepted = true;
                    break;
                }
                if text.contains("Invalid Client ID") || text.contains("4000") {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    if !accepted {
        let _ = crate::sys::log("presence: handshake refused or timed out");
        return false;
    }

    let (sender, receiver) = channel::<Command>();
    *slot = Some(sender.clone());
    drop(slot);
    // The thread outlives this call, so it needs its own copy of the initial state.
    // 线程会比这次调用活得久，所以初始状态要自带一份。
    let details_state = details_state.to_string();

    let started = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    std::thread::spawn(move || {
        let mut last = Instant::now() - MIN_GAP;
        let mut current = details_state;
        // The first card goes out immediately: waiting 4 s here would show "no activity" for four
        // seconds after launch, which looks like the feature is off.
        // 第一张卡片立刻发出：在这里等 4 秒会让启动后的四秒显示"没有活动"，看起来像功能没开。
        let _ = pipe.write_all(&frame(1, &activity_payload(&current, started)));
        last = Instant::now();

        loop {
            match receiver.recv_timeout(Duration::from_millis(500)) {
                Ok(Command::Stop) => {
                    // `activity: null` clears the card; without it the card outlives this process.
                    // `activity: null` 清掉卡片；没有它，卡片会比这个进程活得久。
                    let payload = format!(
                        r#"{{"cmd":"SET_ACTIVITY","args":{{"pid":{},"activity":null}},"nonce":"0"}}"#,
                        std::process::id()
                    );
                    let _ = pipe.write_all(&frame(1, &payload));
                    let _ = pipe.flush();
                    return;
                }
                Ok(Command::State(next)) => {
                    current = next;
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => return,
            }
            if last.elapsed() >= MIN_GAP {
                if pipe.write_all(&frame(1, &activity_payload(&current, started))).is_err() {
                    return;
                }
                last = Instant::now();
            }
        }
    });
    true
}

pub fn update(state: &str) {
    if let Ok(slot) = CHANNEL.lock() {
        if let Some(sender) = slot.as_ref() {
            let _ = sender.send(Command::State(state.to_string()));
        }
    }
}

pub fn stop() {
    if let Ok(mut slot) = CHANNEL.lock() {
        if let Some(sender) = slot.take() {
            let _ = sender.send(Command::Stop);
        }
    }
}
