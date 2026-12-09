//! Outbound HTTP: one place that decides which TLS stack the launcher uses.
//!
//! <p>Both network features — update checks and the plugin store — go through here so they cannot
//! end up on different stacks. The choice is `native-tls`, which on Windows is Schannel: the same
//! stack the system and every browser on the machine use. The alternative, rustls with a bundled
//! root store, handshakes with a fingerprint that some networks reset outright — measured on this
//! project's own machine, `https://raw.githubusercontent.com` answered `curl` in 200 ms and killed a
//! rustls handshake with `os error 10054`. A store that only works where the network is friendly is
//! not a store.
//!
//! <p>`native-tls` is never picked up as ureq's default; it has to be handed to the builder. That is
//! the second reason this file exists: one call site to get right, not one per feature.
//!
//! 出站 HTTP：启动器用哪套 TLS 栈，只在这里决定。
//!
//! <p>两个联网功能——更新检查和插件商店——都走这里，于是它们不会各用一套栈。选择是 `native-tls`，
//! 在 Windows 上就是 Schannel：系统与本机每个浏览器用的同一套。另一条路是自带根证书的 rustls，它的
//! 握手指纹会被某些网络直接重置——在本项目自己的机器上实测：`https://raw.githubusercontent.com`
//! 对 `curl` 200 毫秒返回，却把 rustls 的握手中断成 `os error 10054`。一个只在网络友善时才工作的
//! 商店不是商店。
//!
//! <p>`native-tls` 从来不是 ureq 的默认项，必须显式交给 builder。这是这个文件存在的第二个理由：
//! 只有一处要写对，而不是每个功能各写一遍。

use std::sync::Arc;
use std::time::Duration;

/// A `ureq` agent with the OS TLS stack, the given timeouts and user agent.
///
/// <p>Falls back to the default agent if the system connector cannot be created at all. That case is
/// a broken Windows rather than a broken network, and the fallback keeps the error message about
/// HTTPS instead of turning it into a panic on start-up.
///
/// 一个用系统 TLS 栈、带指定超时与 UA 的 `ureq` agent。
///
/// <p>系统连接器完全创建不出来时退回默认 agent。那种情况是 Windows 坏了而不是网络坏了，退回之后
/// 报的仍然是 HTTPS 的错，而不是在启动时 panic。
pub fn agent(connect: Duration, read: Duration, user_agent: &str) -> ureq::Agent {
    let builder = ureq::AgentBuilder::new()
        .timeout_connect(connect)
        .timeout_read(read)
        .user_agent(user_agent);
    match ureq::native_tls::TlsConnector::new() {
        Ok(connector) => builder.tls_connector(Arc::new(connector)).build(),
        Err(_) => builder.build(),
    }
}
