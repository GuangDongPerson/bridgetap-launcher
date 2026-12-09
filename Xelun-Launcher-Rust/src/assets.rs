//! Embedded UI assets.
//!
//! The renderer is **not** rewritten: the same HTML/CSS/JS that Electron loaded is compiled into the
//! executable and served over a loopback HTTP server (see `http.rs`). Two reasons, both practical:
//!
//!   · Requirement 2 says the appearance and the flow must not change. Reusing the files makes that
//!     true by construction instead of by careful imitation.
//!   · Everything that made the UI feel like this app — the grid backdrop, the glow, the motion
//!     timings, the HUD stick — lives in CSS and DOM. None of it has anything to do with Electron.
//!
//! 内嵌的界面资源。
//!
//! 渲染层**没有**重写：Electron 加载的那份 HTML/CSS/JS 原样编进可执行文件，由回环 HTTP 服务
//! （见 `http.rs`）提供。两个理由都很实际：
//!
//!   · 需求 2 要求外观与操作流程不变。复用这些文件让这件事在结构上成立，而不是靠小心模仿。
//!   · 让界面像这个应用的一切——网格背景、辉光、动效时长、HUD 摇杆——都在 CSS 和 DOM 里，
//!     与 Electron 无关。

use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "assets/"]
pub struct Assets;

/// Raw bytes of one asset path, relative to `assets/`.
/// 一个资源的原始字节，路径相对于 `assets/`。
pub fn read(path: &str) -> Option<Vec<u8>> {
    Assets::get(path).map(|file| file.data.into_owned())
}

/// The page the window opens on.
pub const INDEX: &str = "renderer/index.html";

/// Mapping from extension to the MIME type the page needs. Only these six types exist in the bundle,
/// and a wrong one breaks the page in a way that looks like a missing file.
pub fn mime_for(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        _ => "application/octet-stream",
    }
}
