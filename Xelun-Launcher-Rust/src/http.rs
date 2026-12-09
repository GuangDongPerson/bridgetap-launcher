//! Loopback HTTP server for the embedded UI.
//!
//! Why a server instead of `file://` or a custom protocol:
//!
//!   · `file://` gives the page an opaque origin, and the bundled CSP (`script-src 'self'`) then
//!     blocks the app's own scripts — the window comes up blank for a reason nobody would guess.
//!   · A custom scheme has to be answered through WebView2's resource-request pipeline, whose Rust
//!     binding differs between wry releases; a plain socket has no such surface.
//!
//! So: bind `127.0.0.1:0`, take whatever port the OS hands out, and require a random token as the
//! first path segment. Nothing else on the machine can guess it, the port is not fixed, and the
//! server answers GET for embedded files only — no directory listing, no writes, no proxying.
//!
//! 内嵌界面的回环 HTTP 服务。
//!
//! 为什么用服务而不是 `file://` 或自定义协议：
//!
//!   · `file://` 给页面的是一个不透明源，随包的 CSP（`script-src 'self'`）于是会拦掉应用自己的
//!     脚本——窗口一片空白，而且原因没人猜得到。
//!   · 自定义协议要走 WebView2 的资源请求管线，而它的 Rust 绑定在各 wry 版本之间不一样；
//!     裸套接字没有这个问题。
//!
//! 于是：绑 `127.0.0.1:0`、由系统分配端口、要求第一段路径是一个随机 token。机器上别的东西猜不到，
//! 端口不固定，服务只回答内嵌文件的 GET——不列目录、不写、不代理。

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;

use crate::assets;

/// Start serving. Returns the port and the URL the webview should open.
/// 启动服务。返回端口与 webview 应该打开的地址。
pub fn start(token: String) -> std::io::Result<(u16, String)> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let port = listener.local_addr()?.port();
    let listen_token = token.clone();
    thread::Builder::new()
        .name("xelun-http".into())
        .spawn(move || {
            for stream in listener.incoming() {
                if let Ok(stream) = stream {
                    let token = listen_token.clone();
                    // One short-lived thread per request: the page loads a dozen files once, and
                    // this keeps a slow client from blocking the next one.
                    // 每个请求一个短命线程：页面一次性取十几个文件，这样慢客户端不会挡住下一个。
                    thread::spawn(move || {
                        let _ = handle(stream, &token);
                    });
                }
            }
        })?;
    Ok((port, format!("http://127.0.0.1:{}/{}/{}", port, token, "index.html")))
}

fn handle(mut stream: TcpStream, token: &str) -> std::io::Result<()> {
    stream.set_read_timeout(Some(std::time::Duration::from_secs(5)))?;
    let mut buffer = [0u8; 8192];
    let read = stream.read(&mut buffer)?;
    let request = String::from_utf8_lossy(&buffer[..read]);
    let target = request
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .unwrap_or("/");

    let path = target.split('?').next().unwrap_or("/");
    let path = path.trim_start_matches('/');
    let (prefix, rest) = match path.split_once('/') {
        Some(parts) => parts,
        None => ("", ""),
    };
    if prefix != token {
        // Anything that does not know the token gets the same answer a missing file would.
        // 不知道 token 的请求，得到的回答与文件不存在完全一样。
        return respond(&mut stream, 404, "text/plain; charset=utf-8", b"not found");
    }

    let relative = percent_decode(rest);
    let relative = relative.trim_start_matches('/');
    if relative.is_empty() || relative.contains("..") {
        return respond(&mut stream, 404, "text/plain; charset=utf-8", b"not found");
    }
    // `renderer/…` is addressed as `/…` by the page's relative links, so the prefix is added here.
    // 页面用相对链接把 `renderer/…` 写成 `/…`，所以前缀在这里补上。
    let key = format!("renderer/{}", relative);
    match assets::read(&key) {
        Some(bytes) => respond(&mut stream, 200, assets::mime_for(relative), &bytes),
        None => respond(&mut stream, 404, "text/plain; charset=utf-8", b"not found"),
    }
}

fn respond(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let reason = if status == 200 { "OK" } else { "Not Found" };
    let head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        status,
        reason,
        content_type,
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

/// Just enough percent-decoding for file names; the bundle has no spaces, but a URL fetched by the
/// webview can still carry `%2e` style escapes.
fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
            if let Ok(value) = u8::from_str_radix(hex, 16) {
                out.push(value);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
