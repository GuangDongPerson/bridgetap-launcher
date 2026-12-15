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

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    fn js_files(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                js_files(&path, out);
            } else if path.extension().and_then(|value| value.to_str()) == Some("js") {
                out.push(path);
            }
        }
    }

    #[test]
    fn every_switch_is_built_by_the_shared_control() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/renderer/scripts");
        let mut files = Vec::new();
        js_files(&root, &mut files);
        let mut owners = Vec::new();
        for file in files {
            let text = fs::read_to_string(&file).unwrap();
            if text.contains("switch__knob")
                || text.contains("setAttribute('role', 'switch')")
                || text.contains("setAttribute(\"role\", \"switch\")")
            {
                owners.push(
                    file.strip_prefix(&root)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
        }
        owners.sort();
        assert_eq!(owners, vec!["ui/switch-control.js"]);

        for consumer in ["ui/settings-view.js", "ui/plugins-view.js", "ui/onboarding.js"] {
            let text = fs::read_to_string(root.join(consumer)).unwrap();
            assert!(
                text.contains("createSwitchControl"),
                "{consumer} bypasses the shared switch component"
            );
        }
        let css = fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/renderer/styles/components.css"),
        )
        .unwrap();
        assert!(css.contains(".switch__knob"));
        assert!(css.contains("transform 300ms"));
        assert!(css.contains(".switch[aria-checked=\"true\"] .switch__knob"));
    }
}
