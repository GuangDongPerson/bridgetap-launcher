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

//!
//! <h2>Why the proxy lives here too</h2>
//!
//! <p>`ureq` does not read the proxy settings the operating system and every browser use. It connects
//! directly unless a proxy is handed to it, and a direct connection is the wrong answer on any network
//! where a name resolves to somewhere it should not. Measured on the machine this was reported from:
//! `bridgetap.vercel.app` resolved to `199.16.156.71` - a Twitter address - and a direct TCP connect
//! there never answers, so publishing a replay failed with `Connect error: connection timed out` while
//! the same request through the local proxy took 0.6 s and returned 200. The setting the user had
//! already configured was being ignored.
//!
//! <p>So: environment variables first (they win, and they are what a script or a wrapper sets), then the
//! Windows per-user proxy, which is what the Settings app and every browser write. `NO_PROXY` and
//! `ProxyOverride` are honoured per host, because a proxy meant for the internet should not be applied
//! to a host the user listed as reachable directly.
//!
//! 代理为什么也在这里：`ureq` **不读**系统与每个浏览器都在用的代理设置。不显式交给它，它就直连，而在
//! 「某个域名被解析到别处」的网络上，直连就是错的答案。在报告这个问题的机器上实测：
//! `bridgetap.vercel.app` 解析到 `199.16.156.71`——一个 Twitter 的地址——往那儿直连 TCP 永远没有回应，
//! 所以上传回放报 `Connect error: connection timed out`；同一个请求走本机代理 0.6 秒返回 200。用户早就
//! 配好的设置一直被忽略。所以：环境变量优先，其次是 Windows 当前用户代理（「设置」应用和每个浏览器写的
//! 那一份）。`NO_PROXY` 与 `ProxyOverride` 按 host 生效——为公网准备的代理不该套到用户明确列为可直连的主机上。

use std::sync::Arc;
use std::time::Duration;

/// A `ureq` agent for requests to `host`: the OS TLS stack, the given timeouts, and the system proxy
/// unless `host` is excluded from it.
///
/// <p>Falls back to the default agent if the system connector cannot be created at all. That case is
/// a broken Windows rather than a broken network, and the fallback keeps the error message about
/// HTTPS instead of turning it into a panic on start-up.
///
/// 一个用于访问 `host` 的 `ureq` agent：系统 TLS 栈、指定超时，以及系统代理（除非 `host` 被排除在外）。
///
/// <p>系统连接器完全创建不出来时退回默认 agent。那种情况是 Windows 坏了而不是网络坏了，退回之后
/// 报的仍然是 HTTPS 的错，而不是在启动时 panic。
pub fn agent(host: &str, connect: Duration, read: Duration, user_agent: &str) -> ureq::Agent {
    agent_with(host, connect, read, user_agent, 5)
}

/// The same agent, with the redirect budget spelled out.
///
/// <p>`0` means "hand me the 3xx". That is how the store reads a release version: GitHub answers
/// `/releases/latest` with `302 Location: …/releases/tag/<tag>`, so one empty response carries the
/// answer, where following it would download a whole release page to read the same string out of the
/// HTML — and would do it once per plugin in the catalogue.
///
/// 同样的 agent，只是把重定向预算写出来。
///
/// <p>`0` 的意思是"把 3xx 原样给我"。商店就是这样读发行版的版本号：GitHub 对 `/releases/latest`
/// 回 `302 Location: …/releases/tag/<tag>`，一个空响应就带着答案；跟着跳转则要下载整张发行版页面，
/// 再从那堆 HTML 里认出同一个字符串——而且目录里每个插件都要来一遍。
pub fn agent_with(
    host: &str,
    connect: Duration,
    read: Duration,
    user_agent: &str,
    redirects: u32,
) -> ureq::Agent {
    let builder = ureq::AgentBuilder::new()
        .timeout_connect(connect)
        .timeout_read(read)
        .redirects(redirects)
        .user_agent(user_agent);
    let builder = match proxy_for(host) {
        Some(url) => match ureq::Proxy::new(&url) {
            Ok(proxy) => builder.proxy(proxy),
            // A malformed proxy string is not worth failing the request over: going direct is what
            // this build did before proxies were supported, and a broken setting should not be worse
            // than no setting at all.
            // 代理串格式不对不值得让请求失败：在有代理支持之前，这个构建本来就直连；一个坏掉的设置不该
            // 比根本没有设置更糟。
            Err(_) => builder,
        },
        None => builder,
    };
    match ureq::native_tls::TlsConnector::new() {
        Ok(connector) => builder.tls_connector(Arc::new(connector)).build(),
        Err(_) => builder.build(),
    }
}

/// The host part of an absolute URL, for the `NO_PROXY` decision.
///
/// <p>Returns an empty string when the URL has no authority — `file:` or a bare path — which reads as
/// "no host to exempt" and is the safe answer for a proxy decision.
///
/// 绝对 URL 里的 host 部分，供 `NO_PROXY` 判断用。
///
/// <p>URL 没有 authority（`file:` 或纯路径）时返回空串，读作"没有可豁免的主机"，对代理判断来说是安全的答案。
pub fn host_of(url: &str) -> String {
    let rest = match url.split_once("://") {
        Some((_, rest)) => rest,
        None => return String::new(),
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    // Strip userinfo and the port: neither matters to a NO_PROXY match.
    // 去掉 userinfo 与端口：两者都与 NO_PROXY 匹配无关。
    let host = match authority.rsplit_once('@') {
        Some((_, host)) => host,
        None => authority,
    };
    // An IPv6 literal is `[::1]:8080`; keep the brackets so the comparison stays textual.
    // IPv6 字面量是 `[::1]:8080`；保留方括号，让比较保持文本层面。
    let host = if host.starts_with('[') {
        match host.find(']') {
            Some(end) => &host[..=end],
            None => host,
        }
    } else {
        match host.split_once(':') {
            Some((before, _)) => before,
            None => host,
        }
    };
    host.to_ascii_lowercase()
}

/// The proxy to use for `host`, or `None` to connect directly.
///
/// 该给 `host` 用的代理，`None` 表示直连。
pub fn proxy_for(host: &str) -> Option<String> {
    if excludes(host) {
        return None;
    }
    from_env().or_else(system_proxy)
}

/// `HTTPS_PROXY` and friends, in the order browsers consult them.
///
/// `HTTPS_PROXY` 与它的同伴，按浏览器查它们的顺序。
fn from_env() -> Option<String> {
    const NAMES: [&str; 6] = [
        "HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy", "HTTP_PROXY", "http_proxy",
    ];
    for name in NAMES {
        if let Ok(value) = std::env::var(name) {
            let value = value.trim();
            if !value.is_empty() {
                return Some(with_scheme(value));
            }
        }
    }
    None
}

/// `NO_PROXY`/`no_proxy`, plus the Windows `ProxyOverride` list: hosts and suffixes to reach directly.
///
/// `NO_PROXY`/`no_proxy`，加上 Windows 的 `ProxyOverride` 列表：要直连的主机与后缀。
fn excludes(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    if host.is_empty() {
        return false;
    }
    let mut lists: Vec<String> = Vec::new();
    if let Ok(value) = std::env::var("NO_PROXY").or_else(|_| std::env::var("no_proxy")) {
        lists.push(value);
    }
    if let Some(value) = system_override() {
        lists.push(value);
    }
    for list in lists {
        for entry in list.split([';', ',']) {
            if matches_exclusion(&host, entry.trim()) {
                return true;
            }
        }
    }
    false
}

/// One `NO_PROXY` entry against a host: `*`, an exact host, or a domain suffix.
///
/// 一条 `NO_PROXY` 条目对上一台主机：`*`、精确主机，或域名后缀。
fn matches_exclusion(host: &str, entry: &str) -> bool {
    let entry = entry.to_ascii_lowercase();
    if entry.is_empty() {
        return false;
    }
    if entry == "*" {
        return true;
    }
    // `example.com:8080` — the port is part of the entry but not of the host we compare.
    // `example.com:8080` —— 端口是条目的一部分，但不在我们比较的主机里。
    let bare = entry.split_once(':').map(|(head, _)| head).unwrap_or(&entry);
    // A prefix wildcard is what Windows writes for a subnet: `127.*`, `192.168.*`, `10.*`. Treating
    // those as literal host names would leave every private address going through the proxy, which is
    // the opposite of what the box says.
    // 前缀通配是 Windows 给子网用的写法：`127.*`、`192.168.*`、`10.*`。把它们当字面主机名，会让每个
    // 内网地址都走代理——和那个框里写的意思正好相反。
    if let Some(prefix) = bare.strip_suffix('*') {
        return host.starts_with(prefix);
    }
    let bare = bare.trim_start_matches('.').trim_start_matches("*.");
    // Browsers treat `example.com` as covering `api.example.com`; so does this.
    // 浏览器把 `example.com` 视为覆盖 `api.example.com`；这里同样。
    host == bare || host.ends_with(&format!(".{bare}"))
}

/// A proxy string as ureq wants it: `http://host:port`, never a bare `host:port`.
///
/// ureq 需要的代理串：`http://host:port`，不能是裸的 `host:port`。
fn with_scheme(value: &str) -> String {
    if value.contains("://") {
        value.to_string()
    } else {
        format!("http://{value}")
    }
}

fn registry_key() -> Vec<u16> {
    wide(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings")
}

fn wide(text: &str) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    std::ffi::OsStr::new(text)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// One value out of the Internet Settings key, already NUL-trimmed.
///
/// Internet Settings 里的一个值，已经去掉尾部 NUL。
fn registry_read(name: &str) -> Option<Vec<u8>> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_NONE,
    };

    let key_name = registry_key();
    let value_name = wide(name);
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(key_name.as_ptr()),
            Some(0),
            KEY_READ,
            &mut key,
        ) != ERROR_SUCCESS
        {
            return None;
        }
        let mut kind = REG_NONE;
        let mut size: u32 = 0;
        let mut status = RegQueryValueExW(
            key,
            PCWSTR(value_name.as_ptr()),
            None,
            Some(&mut kind),
            None,
            Some(&mut size),
        );
        let mut buffer = vec![0u8; size as usize];
        if status == ERROR_SUCCESS && size > 0 {
            status = RegQueryValueExW(
                key,
                PCWSTR(value_name.as_ptr()),
                None,
                Some(&mut kind),
                Some(buffer.as_mut_ptr()),
                Some(&mut size),
            );
        }
        let _ = RegCloseKey(key);
        if status != ERROR_SUCCESS {
            return None;
        }
        buffer.truncate(size as usize);
        Some(buffer)
    }
}

/// `ProxyOverride`: the "bypass the proxy for these" box in the Windows proxy dialog.
///
/// `ProxyOverride`：Windows 代理对话框里"对这些地址不使用代理"的那个框。
fn system_override() -> Option<String> {
    let bytes = registry_read("ProxyOverride")?;
    let text = utf16_string(&bytes);
    if text.trim().is_empty() {
        None
    } else {
        Some(text)
    }
}

/// Decodes a REG_SZ payload.
///
/// 解一个 REG_SZ 负载。
fn utf16_string(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .take_while(|unit| *unit != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

/// The per-user Windows proxy, as the Settings app writes it.
///
/// <p>`ProxyServer` has two shapes and both are in the wild: `host:port` for everything, or
/// `http=host:port;https=host:port;ftp=…`. The `https=` entry is the one that matters here, since
/// every request this launcher makes is HTTPS.
///
/// <p>Reading this is the whole point of the module change: a user who turned on a proxy in the Windows
/// UI had it honoured by their browser and silently ignored by this launcher, which is how a working
/// configuration produced `Connect error: connection timed out`.
///
/// Windows 当前用户代理，也就是「设置」应用写入的那一份。
///
/// <p>`ProxyServer` 有两种形状，两种都真实存在：`host:port` 表示全部走它，或者
/// `http=host:port;https=host:port;ftp=…`。这里要紧的是 `https=` 那条，因为启动器发出的每个请求都是 HTTPS。
///
/// <p>读这一份正是这个模块改动的全部意义：在 Windows 界面里打开代理的用户，浏览器照做、启动器却静默
/// 忽略——于是一份本来能用的配置产出了 `Connect error: connection timed out`。
fn system_proxy() -> Option<String> {
    let enabled = registry_read("ProxyEnable")
        .filter(|bytes| bytes.len() >= 4)
        .map(|bytes| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]));
    if enabled != Some(1) {
        return None;
    }
    let server = registry_read("ProxyServer")
        .map(|bytes| utf16_string(&bytes))
        .filter(|value| !value.trim().is_empty())?;
    Some(with_scheme(pick_protocol(&server, "https")))
}

/// One entry out of a `http=…;https=…` proxy list, or the whole string when it is a single address.
///
/// 从 `http=…;https=…` 里取一条，或者整串就是一个地址时原样返回。
fn pick_protocol<'a>(server: &'a str, want: &str) -> &'a str {
    if !server.contains('=') {
        return server.trim();
    }
    let mut fallback = None;
    for part in server.split(';') {
        if let Some((scheme, value)) = part.split_once('=') {
            let value = value.trim();
            if value.is_empty() {
                continue;
            }
            if scheme.trim().eq_ignore_ascii_case(want) {
                return value;
            }
            if fallback.is_none() {
                fallback = Some(value);
            }
        }
    }
    // No entry for this protocol: a list that only names `http=` still means "the proxy". Going direct
    // because one key is missing would be a silent downgrade nobody asked for.
    // 没有这个协议的那一条：一份只写了 `http=` 的列表仍然表示"那个代理"。因为缺一个键就直连，是没人要求过的
    // 静默降级。
    fallback.unwrap_or_else(|| server.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bare_host_port_gets_a_scheme() {
        assert_eq!(with_scheme("127.0.0.1:7890"), "http://127.0.0.1:7890");
        assert_eq!(with_scheme("http://127.0.0.1:7890"), "http://127.0.0.1:7890");
    }

    #[test]
    fn a_protocol_list_yields_the_https_entry() {
        assert_eq!(pick_protocol("http=10.0.0.1:3128;https=10.0.0.2:8080", "https"), "10.0.0.2:8080");
        assert_eq!(pick_protocol("10.0.0.1:3128", "https"), "10.0.0.1:3128");
        // Only http= is listed: still the proxy, not a silent direct connection.
        // 只列了 http=：仍然是那个代理，而不是静默直连。
        assert_eq!(pick_protocol("http=10.0.0.1:3128", "https"), "10.0.0.1:3128");
    }

    #[test]
    fn host_extraction_matches_what_no_proxy_needs() {
        assert_eq!(host_of("https://bridgetap.vercel.app/api/replay"), "bridgetap.vercel.app");
        assert_eq!(host_of("https://user:pw@Example.COM:8443/x"), "example.com");
        assert_eq!(host_of("http://[::1]:8080/x"), "[::1]");
        assert_eq!(host_of("not a url"), "");
    }

    #[test]
    fn exclusions_match_exact_and_suffix_forms() {
        assert!(matches_exclusion("example.com", "example.com"));
        assert!(matches_exclusion("api.example.com", ".example.com"));
        assert!(matches_exclusion("api.example.com", "example.com"));
        assert!(matches_exclusion("10.0.0.5", "10.0.0.5:80"));
        assert!(matches_exclusion("anything", "*"));
        assert!(!matches_exclusion("bridgetap.vercel.app", "example.com"));
        // A suffix match must not fire on a name that merely ends with the same letters.
        // 后缀匹配不能误命中"只是恰好以同样字母结尾"的名字。
        assert!(!matches_exclusion("notexample.com", "example.com"));
        // Windows writes private ranges as prefix wildcards.
        // Windows 把内网段写成前缀通配。
        assert!(matches_exclusion("127.0.0.1", "127.*"));
        assert!(matches_exclusion("192.168.1.5", "192.168.*"));
        assert!(!matches_exclusion("10.1.2.3", "192.168.*"));
    }
}
