//! Model Context Protocol (MCP) server for launcher and plugin development automation.
//!
//! The server implements the Streamable HTTP transport without an external async runtime:
//! `POST /mcp` carries JSON-RPC requests, `GET /mcp` is an SSE stream for server notifications and
//! `DELETE /mcp` closes a session. All tools reuse the launcher's existing plugin/config code, so
//! MCP and the settings UI see the same files and validation rules.

use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value};

use crate::state::{self, Shared};
use crate::{plugins, sys};

pub const DEFAULT_PORT: u16 = 39273;
pub const DEFAULT_ADDRESS: &str = "127.0.0.1";
const MCP_PATH: &str = "/mcp";
const LATEST_PROTOCOL: &str = "2025-06-18";
const KNOWN_PROTOCOLS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
const MAX_HEADER_BYTES: usize = 64 * 1024;
const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;
const RECENT_EVENT_CAPACITY: usize = 128;
const SESSION_IDLE_SECS: u64 = 24 * 60 * 60;
const REQUEST_CACHE_TTL_SECS: u64 = 5 * 60;
const REQUEST_CACHE_MAX: usize = 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Config {
    enabled: bool,
    address: String,
    port: u16,
}

impl Config {
    fn from_settings(settings: &Value) -> Config {
        let address = settings["mcpAddress"]
            .as_str()
            .map(normalize_address)
            .unwrap_or_else(|| DEFAULT_ADDRESS.to_string());
        let port = settings["mcpPort"]
            .as_u64()
            .filter(|port| (1..=65535).contains(port))
            .unwrap_or(DEFAULT_PORT as u64) as u16;
        Config {
            enabled: settings["mcpEnabled"].as_bool() == Some(true),
            address,
            port,
        }
    }
}

fn normalize_address(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches(['[', ']']);
    if trimmed.is_empty()
        || trimmed.len() > 253
        || trimmed
            .chars()
            .any(|c| c.is_whitespace() || c == '/' || c == '\\')
    {
        DEFAULT_ADDRESS.to_string()
    } else {
        trimmed.to_string()
    }
}

struct Runtime {
    server: Option<Server>,
    config: Option<Config>,
    last_error: Option<String>,
}

static RUNTIME: OnceLock<Mutex<Runtime>> = OnceLock::new();

fn runtime() -> &'static Mutex<Runtime> {
    RUNTIME.get_or_init(|| {
        Mutex::new(Runtime {
            server: None,
            config: None,
            last_error: None,
        })
    })
}

struct Server {
    inner: Arc<ServerInner>,
    accept: JoinHandle<()>,
    endpoint: String,
}

struct ServerInner {
    stop: AtomicBool,
    sessions: Mutex<HashMap<String, Instant>>,
    responses: Mutex<HashMap<String, CachedResponse>>,
    // Serializes tools/call while its idempotency entry is absent so two transport retries that
    // arrive at the same instant cannot both execute the same mutation before the first response
    // is cached. The cache lock itself is never held while a tool handler runs.
    tool_calls: Mutex<()>,
    endpoint: String,
    address: String,
    port: u16,
}

#[derive(Clone)]
struct CachedResponse {
    response: Value,
    stored: Instant,
}

static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);

impl Server {
    fn start(app: Shared, config: &Config) -> Result<Server, String> {
        let bind = resolve_address(&config.address, config.port)?;
        let listener = TcpListener::bind(bind).map_err(|error| format!("bind {bind}: {error}"))?;
        listener
            .set_nonblocking(true)
            .map_err(|error| format!("nonblocking listener: {error}"))?;
        let actual_port = listener
            .local_addr()
            .map_err(|error| format!("listener address: {error}"))?
            .port();
        let endpoint = format_endpoint(&config.address, actual_port);
        let inner = Arc::new(ServerInner {
            stop: AtomicBool::new(false),
            sessions: Mutex::new(HashMap::new()),
            responses: Mutex::new(HashMap::new()),
            tool_calls: Mutex::new(()),
            endpoint: endpoint.clone(),
            address: config.address.clone(),
            port: actual_port,
        });
        let workers: Arc<Mutex<Vec<JoinHandle<()>>>> = Arc::new(Mutex::new(Vec::new()));
        let accept_inner = inner.clone();
        let accept_workers = workers.clone();
        let accept_app = app;
        let accept = thread::Builder::new()
            .name("xelun-mcp".into())
            .spawn(move || accept_loop(listener, accept_inner, accept_app, accept_workers))
            .map_err(|error| format!("spawn MCP listener: {error}"))?;
        Ok(Server {
            inner,
            accept,
            endpoint,
        })
    }

    fn stop(self) {
        self.inner.stop.store(true, Ordering::SeqCst);
        let _ = self.accept.join();
        sys::log("mcp: listener stopped");
    }
}

fn resolve_address(host: &str, port: u16) -> Result<SocketAddr, String> {
    let normalized = host.trim().trim_matches(['[', ']']);
    (normalized, port)
        .to_socket_addrs()
        .map_err(|error| format!("resolve {host}:{port}: {error}"))?
        .next()
        .ok_or_else(|| format!("{host}:{port} resolved no address"))
}

fn format_endpoint(host: &str, port: u16) -> String {
    if host.contains(':') && !host.starts_with('[') {
        format!("http://[{host}]:{port}{MCP_PATH}")
    } else {
        format!("http://{host}:{port}{MCP_PATH}")
    }
}

/// Reconcile the live server with the persisted launcher settings. Calling this repeatedly is safe.
pub fn sync(app: &Shared) -> Value {
    let config = Config::from_settings(&app.lock().unwrap().settings);
    let mut guard = runtime().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if guard.config.as_ref() == Some(&config) && (!config.enabled || guard.server.is_some()) {
        return status_locked(&guard);
    }

    if let Some(server) = guard.server.take() {
        server.stop();
    }
    guard.last_error = None;

    if config.enabled {
        match Server::start(app.clone(), &config) {
            Ok(server) => {
                sys::log(&format!("mcp: listening on {}", server.endpoint));
                if !is_loopback_host(&config.address) {
                    sys::log("mcp: warning: non-loopback listener exposes local plugin/config tools without authentication");
                }
                guard.server = Some(server);
            }
            Err(error) => {
                sys::log(&format!("mcp: cannot start server: {error}"));
                guard.last_error = Some(error);
            }
        }
    }
    guard.config = Some(config);
    status_locked(&guard)
}

/// Stop the server during application shutdown.
pub fn shutdown() {
    let mut guard = runtime().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(server) = guard.server.take() {
        server.stop();
    }
    if let Some(config) = guard.config.as_mut() {
        config.enabled = false;
    }
}

/// Current listener state, returned to the settings page and diagnostic callers.
pub fn status() -> Value {
    let guard = runtime().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    status_locked(&guard)
}

fn status_locked(runtime: &Runtime) -> Value {
    let config = runtime.config.as_ref();
    let enabled = config.map(|cfg| cfg.enabled).unwrap_or(false);
    let (address, port) = config
        .map(|cfg| (cfg.address.clone(), cfg.port))
        .unwrap_or_else(|| (DEFAULT_ADDRESS.to_string(), DEFAULT_PORT));
    match (&runtime.server, config) {
        (Some(server), Some(cfg)) => json!({
            "enabled": enabled,
            "running": true,
            "address": cfg.address,
            "port": server.inner.port,
            "endpoint": server.endpoint,
            "error": Value::Null
        }),
        _ => json!({
            "enabled": enabled,
            "running": false,
            "address": address,
            "port": port,
            "endpoint": Value::Null,
            "error": runtime.last_error
        }),
    }
}

fn is_loopback_host(host: &str) -> bool {
    let trimmed = host.trim().trim_matches(['[', ']']);
    trimmed.eq_ignore_ascii_case("localhost")
        || trimmed == "::1"
        || trimmed.starts_with("127.")
}

fn accept_loop(
    listener: TcpListener,
    inner: Arc<ServerInner>,
    app: Shared,
    workers: Arc<Mutex<Vec<JoinHandle<()>>>>,
) {
    while !inner.stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, peer)) => {
                let inner_now = inner.clone();
                let app_now = app.clone();
                if let Ok(mut list) = workers.lock() {
                    list.retain(|handle| !handle.is_finished());
                    match thread::Builder::new()
                        .name(format!("xelun-mcp-{}", peer.port()))
                        .spawn(move || handle_connection(stream, inner_now, app_now))
                    {
                        Ok(handle) => list.push(handle),
                        Err(error) => sys::log(&format!("mcp: cannot spawn request worker: {error}")),
                    }
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(10));
            }
            Err(error) => {
                sys::log(&format!("mcp: accept failed: {error}"));
                thread::sleep(Duration::from_millis(50));
            }
        }
    }
    if let Ok(mut list) = workers.lock() {
        for handle in list.drain(..) {
            let _ = handle.join();
        }
    }
}

// ── event bus ───────────────────────────────────────────────────────────────

struct EventBus {
    recent: Mutex<VecDeque<Value>>,
    subscribers: Mutex<Vec<Sender<Value>>>,
    sequence: AtomicU64,
}

static EVENTS: OnceLock<EventBus> = OnceLock::new();

fn events() -> &'static EventBus {
    EVENTS.get_or_init(|| EventBus {
        recent: Mutex::new(VecDeque::new()),
        subscribers: Mutex::new(Vec::new()),
        sequence: AtomicU64::new(1),
    })
}

/// Publish a launcher event to MCP SSE subscribers and keep it for `get_recent_events`.
pub fn publish_event(kind: &str, data: Value) -> u64 {
    let bus = events();
    let sequence = bus.sequence.fetch_add(1, Ordering::SeqCst);
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0);
    let kind = english_text(kind, Some("type"));
    let data = english_only(data);
    let event = json!({
        "seq": sequence,
        "timestamp": timestamp,
        "type": kind,
        "data": data
    });
    if let Ok(mut recent) = bus.recent.lock() {
        recent.push_back(event.clone());
        while recent.len() > RECENT_EVENT_CAPACITY {
            recent.pop_front();
        }
    }
    let notification = json!({
        "jsonrpc": "2.0",
        "method": "notifications/message",
        "params": {
            "level": "info",
            "logger": "xelun",
            "data": event
        }
    });
    if let Ok(mut subscribers) = bus.subscribers.lock() {
        subscribers.retain(|sender| sender.send(notification.clone()).is_ok());
    }
    sequence
}

fn subscribe_events() -> Receiver<Value> {
    let (sender, receiver) = mpsc::channel();
    if let Ok(mut subscribers) = events().subscribers.lock() {
        subscribers.push(sender);
    }
    receiver
}

fn recent_events(limit: usize) -> Vec<Value> {
    let limit = limit.clamp(1, RECENT_EVENT_CAPACITY);
    let recent = events().recent.lock().ok();
    recent
        .map(|queue| {
            let skip = queue.len().saturating_sub(limit);
            queue.iter().skip(skip).cloned().collect()
        })
        .unwrap_or_default()
}

fn events_after(sequence: u64) -> Vec<Value> {
    events()
        .recent
        .lock()
        .map(|queue| {
            queue
                .iter()
                .filter(|event| event["seq"].as_u64().unwrap_or(0) > sequence)
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

// ── HTTP / Streamable MCP transport ─────────────────────────────────────────

struct HttpRequest {
    method: String,
    path: String,
    http11: bool,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

fn handle_connection(mut stream: TcpStream, inner: Arc<ServerInner>, app: Shared) {
    // The listener is non-blocking so shutdown can wake it; accepted sockets must be explicitly
    // switched back. On Windows a non-blocking accepted stream can return WouldBlock after only the
    // headers arrived, closing the connection while the client is still sending its JSON body
    // (WinError 10053). This line, plus the deadline-aware reader below, removes that race.
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    // A peer that stops reading must not pin a worker (and launcher shutdown) forever.
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let mut pending = Vec::with_capacity(8192);
    loop {
        if inner.stop.load(Ordering::SeqCst) {
            break;
        }
        let request = match read_request(&mut stream, &mut pending) {
            Ok(request) => request,
            Err(error) if error == "idle-timeout" || error == "connection closed before headers" => break,
            Err(error) => {
                let _ = write_json_error(&mut stream, 400, "Bad Request", -32700, &error);
                break;
            }
        };
        let connection = request
            .headers
            .get("connection")
            .map(|value| value.to_ascii_lowercase())
            .unwrap_or_default();
        let keep_alive = !connection.contains("close") && (request.http11 || connection.contains("keep-alive"));

        if request.path != MCP_PATH && request.path != "/mcp/" {
            let _ = write_response_mode(
                &mut stream,
                404,
                "Not Found",
                "application/json",
                b"{\"error\":\"not found\"}",
                &[],
                keep_alive,
            );
            if !keep_alive {
                break;
            }
            continue;
        }

        match request.method.as_str() {
            "OPTIONS" => {
                let _ = write_response_mode(
                    &mut stream,
                    204,
                    "No Content",
                    "text/plain",
                    b"",
                    &[("Allow".into(), "GET, POST, DELETE, OPTIONS".into())],
                    keep_alive,
                );
            }
            "GET" => {
                handle_sse(stream, inner.clone(), request);
                break;
            }
            "DELETE" => {
                if let Some(session) = request.headers.get("mcp-session-id") {
                    remove_session(&inner, session.trim());
                }
                let _ = write_response_mode(&mut stream, 204, "No Content", "text/plain", b"", &[], keep_alive);
            }
            "POST" => handle_post(&mut stream, inner.clone(), app.clone(), request, keep_alive),
            _ => {
                let _ = write_json_error_mode(
                    &mut stream,
                    405,
                    "Method Not Allowed",
                    -32600,
                    "use POST, GET or DELETE",
                    keep_alive,
                );
            }
        }
        if !keep_alive || inner.stop.load(Ordering::SeqCst) {
            break;
        }
    }
}

fn handle_post(
    stream: &mut TcpStream,
    inner: Arc<ServerInner>,
    app: Shared,
    request: HttpRequest,
    keep_alive: bool,
) {
    let session_opt = request.headers.get("mcp-session-id").map(|value| value.trim().to_string());
    if let Some(session) = &session_opt {
        if !touch_session(&inner, session) {
            let _ = write_json_error_mode(
                stream,
                404,
                "Not Found",
                -32600,
                "MCP session expired or unknown; initialize a new session",
                keep_alive,
            );
            return;
        }
    }
    let payload: Value = match serde_json::from_slice(&request.body) {
        Ok(value) => value,
        Err(error) => {
            let _ = write_json_error_mode(
                stream,
                400,
                "Bad Request",
                -32700,
                &format!("invalid JSON: {error}"),
                keep_alive,
            );
            return;
        }
    };
    let initializes = contains_initialize(&payload);
    let session = if initializes {
        let id = format!(
            "xelun-{}-{}",
            std::process::id(),
            NEXT_SESSION.fetch_add(1, Ordering::SeqCst)
        );
        if let Ok(mut sessions) = inner.sessions.lock() {
            sessions.insert(id.clone(), Instant::now());
        }
        id
    } else {
        session_opt.unwrap_or_else(|| "stateless".into())
    };

    let cache_key = request_cache_key(&payload, &session);
    let response = dispatch_idempotent(&inner, cache_key.as_deref(), || match payload {
        Value::Array(items) => {
            let mut replies = Vec::new();
            for item in items {
                if let Some(reply) = handle_message(&inner, &app, item) {
                    replies.push(reply);
                }
            }
            if replies.is_empty() {
                None
            } else {
                Some(Value::Array(replies))
            }
        }
        item => handle_message(&inner, &app, item),
    });
    let Some(response) = response else {
        let _ = write_response_mode(
            stream,
            202,
            "Accepted",
            "application/json",
            b"",
            &[("Mcp-Session-Id".into(), session)],
            keep_alive,
        );
        return;
    };
    let body = serde_json::to_vec(&response).unwrap_or_else(|_| b"{}".to_vec());
    let _ = write_response_mode(
        stream,
        200,
        "OK",
        "application/json; charset=utf-8",
        &body,
        &[("Mcp-Session-Id".into(), session)],
        keep_alive,
    );
}

fn contains_initialize(payload: &Value) -> bool {
    match payload {
        Value::Array(items) => items
            .iter()
            .any(|item| item.get("method").and_then(Value::as_str) == Some("initialize")),
        Value::Object(_) => payload.get("method").and_then(Value::as_str) == Some("initialize"),
        _ => false,
    }
}

fn touch_session(inner: &ServerInner, session: &str) -> bool {
    let Ok(mut sessions) = inner.sessions.lock() else {
        return false;
    };
    let idle = Duration::from_secs(SESSION_IDLE_SECS);
    let now = Instant::now();
    sessions.retain(|_, seen| now.duration_since(*seen) < idle);
    if let Some(seen) = sessions.get_mut(session) {
        *seen = now;
        true
    } else {
        false
    }
}

fn remove_session(inner: &ServerInner, session: &str) {
    if let Ok(mut sessions) = inner.sessions.lock() {
        sessions.remove(session);
    }
    if let Ok(mut responses) = inner.responses.lock() {
        let prefix = format!("{session}\0");
        responses.retain(|key, _| !key.starts_with(&prefix));
    }
}

fn request_cache_key(payload: &Value, session: &str) -> Option<String> {
    if session == "stateless" || contains_initialize(payload) {
        return None;
    }
    let object = payload.as_object()?;
    if object.get("method").and_then(Value::as_str) != Some("tools/call") {
        return None;
    }
    let id = object.get("id")?;
    let encoded = serde_json::to_string(id).ok()?;
    Some(format!("{session}\0{encoded}"))
}

fn cached_response(inner: &ServerInner, key: &str) -> Option<Value> {
    let mut responses = inner.responses.lock().ok()?;
    let ttl = Duration::from_secs(REQUEST_CACHE_TTL_SECS);
    let now = Instant::now();
    responses.retain(|_, cached| now.duration_since(cached.stored) < ttl);
    responses.get(key).map(|cached| cached.response.clone())
}

fn remember_response(inner: &ServerInner, key: String, response: Value) {
    let Ok(mut responses) = inner.responses.lock() else {
        return;
    };
    let ttl = Duration::from_secs(REQUEST_CACHE_TTL_SECS);
    let now = Instant::now();
    responses.retain(|_, cached| now.duration_since(cached.stored) < ttl);
    if responses.len() >= REQUEST_CACHE_MAX {
        if let Some(oldest) = responses
            .iter()
            .min_by_key(|(_, cached)| cached.stored)
            .map(|(key, _)| key.clone())
        {
            responses.remove(&oldest);
        }
    }
    responses.insert(
        key,
        CachedResponse {
            response,
            stored: now,
        },
    );
}

fn dispatch_idempotent<F>(inner: &ServerInner, key: Option<&str>, dispatch: F) -> Option<Value>
where
    F: FnOnce() -> Option<Value>,
{
    let Some(key) = key else {
        return dispatch();
    };
    let _in_flight = inner.tool_calls.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(cached) = cached_response(inner, key) {
        return Some(cached);
    }
    let response = dispatch();
    if let Some(response) = &response {
        remember_response(inner, key.to_string(), response.clone());
    }
    response
}

fn handle_sse(mut stream: TcpStream, inner: Arc<ServerInner>, request: HttpRequest) {
    let accepts_sse = request
        .headers
        .get("accept")
        .map(|value| value.contains("text/event-stream"))
        .unwrap_or(false);
    if !accepts_sse {
        let _ = write_json_error(&mut stream, 406, "Not Acceptable", -32600, "Accept must include text/event-stream");
        return;
    }
    if let Some(session) = request.headers.get("mcp-session-id") {
        if !touch_session(&inner, session.trim()) {
            let _ = write_json_error(
                &mut stream,
                404,
                "Not Found",
                -32600,
                "MCP session expired or unknown; initialize a new session",
            );
            return;
        }
    }
    let last_event_id = request
        .headers
        .get("last-event-id")
        .and_then(|value| value.trim().parse::<u64>().ok());
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: keep-alive\r\nX-Accel-Buffering: no\r\nMcp-Protocol-Version: {LATEST_PROTOCOL}\r\n\r\n"
    );
    if stream.write_all(head.as_bytes()).is_err() || stream.flush().is_err() {
        return;
    }
    let receiver = subscribe_events();
    if stream
        .write_all(b"retry: 3000\n\n")
        .and_then(|_| stream.flush())
        .is_err()
    {
        return;
    }
    let mut last_sequence = last_event_id.unwrap_or(0);
    if let Some(last) = last_event_id {
        for event in events_after(last) {
            let sequence = event["seq"].as_u64().unwrap_or(0);
            let notification = json!({
                "jsonrpc": "2.0",
                "method": "notifications/message",
                "params": {
                    "level": "info",
                    "logger": "xelun",
                    "data": event
                }
            });
            if !write_sse_notification(&mut stream, sequence, &notification) {
                return;
            }
            last_sequence = last_sequence.max(sequence);
        }
    }
    let mut last_ping = Instant::now();
    while !inner.stop.load(Ordering::SeqCst) {
        match receiver.recv_timeout(Duration::from_millis(250)) {
            Ok(notification) => {
                let sequence = notification["params"]["data"]["seq"].as_u64().unwrap_or(0);
                if sequence <= last_sequence {
                    continue;
                }
                if !write_sse_notification(&mut stream, sequence, &notification) {
                    break;
                }
                last_sequence = sequence;
                last_ping = Instant::now();
            }
            Err(RecvTimeoutError::Timeout) => {
                if last_ping.elapsed() >= Duration::from_secs(10) {
                    if stream.write_all(b": keep-alive\n\n").is_err() || stream.flush().is_err() {
                        break;
                    }
                    last_ping = Instant::now();
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

fn write_sse_notification(stream: &mut TcpStream, sequence: u64, notification: &Value) -> bool {
    let data = serde_json::to_string(notification).unwrap_or_else(|_| "{}".into());
    stream
        .write_all(format!("id: {sequence}\nevent: message\ndata: {data}\n\n").as_bytes())
        .and_then(|_| stream.flush())
        .is_ok()
}

fn read_request(stream: &mut TcpStream, pending: &mut Vec<u8>) -> Result<HttpRequest, String> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let header_end = loop {
        if let Some(position) = find_bytes(pending, b"\r\n\r\n") {
            break position;
        }
        if pending.len() > MAX_HEADER_BYTES {
            return Err("request headers too large".into());
        }
        read_more(stream, pending, deadline)?;
    };
    let header_text = String::from_utf8_lossy(&pending[..header_end]).into_owned();
    let mut lines = header_text.split("\r\n");
    let request_line = lines.next().unwrap_or("");
    let mut request_parts = request_line.split_whitespace();
    let method = request_parts.next().unwrap_or("").to_ascii_uppercase();
    let target = request_parts.next().unwrap_or("/");
    let http11 = request_parts.next().map(|value| value.eq_ignore_ascii_case("HTTP/1.1")).unwrap_or(true);
    let path = target.split('?').next().unwrap_or("/").to_string();
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }
    if headers.get("expect").map(|value| value.eq_ignore_ascii_case("100-continue")).unwrap_or(false) {
        let _ = stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
        let _ = stream.flush();
    }
    pending.drain(..header_end + 4);
    let chunked = headers
        .get("transfer-encoding")
        .map(|value| value.to_ascii_lowercase().contains("chunked"))
        .unwrap_or(false);
    let body = if chunked {
        loop {
            if pending.ends_with(b"\r\n0\r\n\r\n") || pending == b"0\r\n\r\n" {
                break;
            }
            if pending.len() > MAX_BODY_BYTES + 4096 {
                return Err("request body too large".into());
            }
            read_more(stream, pending, deadline)?;
        }
        let (decoded, used) = decode_chunked(pending)?;
        pending.drain(..used);
        decoded
    } else {
        let wanted = headers
            .get("content-length")
            .and_then(|value| value.parse::<usize>().ok())
            .unwrap_or(0);
        if wanted > MAX_BODY_BYTES {
            return Err("request body too large".into());
        }
        while pending.len() < wanted {
            read_more(stream, pending, deadline)?;
        }
        pending.drain(..wanted).collect()
    };
    Ok(HttpRequest {
        method,
        path,
        http11,
        headers,
        body,
    })
}

/// Fill from a blocking socket with a total request deadline. The short socket timeout lets the
/// accept/request worker observe server shutdown; WouldBlock/TimedOut are retried until the deadline
/// instead of turning into a spurious connection abort.
fn read_more(stream: &mut TcpStream, buffer: &mut Vec<u8>, deadline: Instant) -> Result<(), String> {
    let mut chunk = [0u8; 8192];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => {
                return Err(if buffer.is_empty() {
                    "idle-timeout".into()
                } else {
                    "connection closed before request body".into()
                })
            }
            Ok(read) => {
                buffer.extend_from_slice(&chunk[..read]);
                return Ok(());
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error)
                if error.kind() == std::io::ErrorKind::WouldBlock
                    || error.kind() == std::io::ErrorKind::TimedOut =>
            {
                if Instant::now() >= deadline {
                    return Err(if buffer.is_empty() {
                        "idle-timeout".into()
                    } else {
                        "request timeout".into()
                    });
                }
            }
            Err(error) => return Err(error.to_string()),
        }
    }
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|window| window == needle)
}

fn decode_chunked(input: &[u8]) -> Result<(Vec<u8>, usize), String> {
    let mut output = Vec::new();
    let mut cursor = 0usize;
    loop {
        let line_end = find_from(input, cursor, b"\r\n").ok_or_else(|| "bad chunk header".to_string())?;
        let size_text = String::from_utf8_lossy(&input[cursor..line_end]);
        let size = usize::from_str_radix(size_text.split(';').next().unwrap_or("").trim(), 16)
            .map_err(|_| "bad chunk size".to_string())?;
        cursor = line_end + 2;
        if size == 0 {
            // Consume the CRLF that terminates the zero-size chunk (and therefore the body).
            cursor = (cursor + 2).min(input.len());
            break;
        }
        if cursor + size > input.len() {
            return Err("truncated chunk".into());
        }
        output.extend_from_slice(&input[cursor..cursor + size]);
        cursor += size;
        if input.get(cursor..cursor + 2) != Some(b"\r\n") {
            return Err("bad chunk terminator".into());
        }
        cursor += 2;
        if output.len() > MAX_BODY_BYTES {
            return Err("request body too large".into());
        }
    }
    Ok((output, cursor))
}

fn find_from(haystack: &[u8], start: usize, needle: &[u8]) -> Option<usize> {
    haystack
        .get(start..)?
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|offset| start + offset)
}

fn write_response_mode(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    content_type: &str,
    body: &[u8],
    extra: &[(String, String)],
    keep_alive: bool,
) -> std::io::Result<()> {
    let mut head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nMcp-Protocol-Version: {LATEST_PROTOCOL}\r\nConnection: {}\r\n",
        body.len(),
        if keep_alive { "keep-alive" } else { "close" }
    );
    for (name, value) in extra {
        head.push_str(name);
        head.push_str(": ");
        head.push_str(value);
        head.push_str("\r\n");
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

fn write_json_error(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    code: i64,
    message: &str,
) -> std::io::Result<()> {
    write_json_error_mode(stream, status, reason, code, message, false)
}

fn write_json_error_mode(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    code: i64,
    message: &str,
    keep_alive: bool,
) -> std::io::Result<()> {
    let body = serde_json::to_vec(&rpc_error(Value::Null, code, message, None)).unwrap_or_default();
    write_response_mode(
        stream,
        status,
        reason,
        "application/json; charset=utf-8",
        &body,
        &[],
        keep_alive,
    )
}

// ── JSON-RPC / MCP methods ──────────────────────────────────────────────────

fn handle_message(inner: &ServerInner, app: &Shared, message: Value) -> Option<Value> {
    let object = message.as_object()?;
    let method = object.get("method").and_then(Value::as_str).unwrap_or("");
    let id = object.get("id").cloned();
    let params = object.get("params").cloned().unwrap_or_else(|| json!({}));
    if id.is_none() {
        // notifications/initialized, notifications/cancelled, etc. are intentionally one-way.
        return None;
    }
    let id = id.unwrap_or(Value::Null);
    let response = match method {
        "initialize" => initialize(inner, app, &params),
        "ping" => Ok(json!({})),
        "logging/setLevel" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tool_definitions() })),
        "tools/call" => call_tool(inner, app, &params),
        unknown => Err(JsonRpcError::method_not_found(unknown)),
    };
    Some(match response {
        Ok(result) => rpc_result(id, result),
        Err(error) => rpc_error(id, error.code, &error.message, error.data),
    })
}

fn initialize(inner: &ServerInner, app: &Shared, params: &Value) -> Result<Value, JsonRpcError> {
    let requested = params
        .get("protocolVersion")
        .and_then(Value::as_str)
        .unwrap_or(LATEST_PROTOCOL);
    let negotiated = if KNOWN_PROTOCOLS.contains(&requested) {
        requested
    } else {
        LATEST_PROTOCOL
    };
    let version = app
        .lock()
        .map(|state| state.version.clone())
        .unwrap_or_else(|_| env!("CARGO_PKG_VERSION").to_string());
    Ok(json!({
        "protocolVersion": negotiated,
        "capabilities": {
            "tools": { "listChanged": false },
            "logging": {}
        },
        "serverInfo": {
            "name": "xelun-launcher",
            "version": version
        },
        "instructions": format!(
            "Xelun Launcher MCP endpoint {}. Use the tools to inspect plugins, read/write plugin and launcher configuration, and subscribe to events. Changes are persisted immediately.",
            inner.endpoint
        )
    }))
}

struct JsonRpcError {
    code: i64,
    message: String,
    data: Option<Value>,
}

impl JsonRpcError {
    fn invalid_params(message: impl Into<String>) -> JsonRpcError {
        JsonRpcError {
            code: -32602,
            message: message.into(),
            data: None,
        }
    }

    fn method_not_found(method: &str) -> JsonRpcError {
        JsonRpcError {
            code: -32601,
            message: format!("method not found: {method}"),
            data: None,
        }
    }

}

fn rpc_result(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn rpc_error(id: Value, code: i64, message: &str, data: Option<Value>) -> Value {
    let mut error = Map::new();
    error.insert("code".into(), json!(code));
    error.insert("message".into(), json!(message));
    if let Some(data) = data {
        error.insert("data".into(), data);
    }
    json!({ "jsonrpc": "2.0", "id": id, "error": Value::Object(error) })
}

fn call_tool(inner: &ServerInner, app: &Shared, params: &Value) -> Result<Value, JsonRpcError> {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| JsonRpcError::invalid_params("tools/call requires name"))?;
    let arguments = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
    let result = execute_tool(inner, app, name, &arguments);
    Ok(match result {
        Ok(value) => tool_result(value, false),
        Err(error) => tool_result(error.to_value(), true),
    })
}

fn tool_result(value: Value, is_error: bool) -> Value {
    let value = english_only(value);
    let text = serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string());
    json!({
        "content": [{ "type": "text", "text": text }],
        "structuredContent": value,
        "isError": is_error
    })
}

/// MCP is an English-only automation surface. Plugin descriptors may contain locale maps and the
/// launcher UI may emit localised strings, so every value that crosses the MCP boundary is projected
/// to English here. Known built-in copy is translated exactly; descriptor locale maps prefer `en`;
/// unknown CJK text gets an English placeholder rather than leaking into an agent prompt.
fn english_only(value: Value) -> Value {
    match value {
        Value::String(text) => Value::String(english_text(&text, None)),
        Value::Array(items) => Value::Array(items.into_iter().map(english_only).collect()),
        Value::Object(map) => sanitize_object(map, None),
        other => other,
    }
}

fn sanitize_object(map: Map<String, Value>, field: Option<&str>) -> Value {
    if is_locale_map(&map, field) {
        for key in ["en", "en-US", "en-GB"] {
            if let Some(Value::String(text)) = map.get(key) {
                return Value::String(english_text(text, None));
            }
        }
        for (_, value) in &map {
            if let Value::String(text) = value {
                return Value::String(english_text(text, field));
            }
        }
        return Value::String("Information is not available in English.".into());
    }
    let mut out = Map::new();
    for (key, value) in map {
        let key = if contains_cjk(&key) {
            known_translation(&key).unwrap_or("field").to_string()
        } else {
            key
        };
        let value = match value {
            Value::String(text) => Value::String(english_text(&text, Some(&key))),
            Value::Array(items) => Value::Array(items.into_iter().map(english_only).collect()),
            Value::Object(child) => sanitize_object(child, Some(&key)),
            other => other,
        };
        out.insert(key, value);
    }
    Value::Object(out)
}

fn is_locale_map(map: &Map<String, Value>, field: Option<&str>) -> bool {
    if map.is_empty() || !map.values().all(Value::is_string) {
        return false;
    }
    if matches!(
        field,
        Some("data" | "payload" | "result" | "values" | "config" | "settings" | "state" | "metadata")
    ) {
        return false;
    }
    map.keys().all(|key| {
        key == "en"
            || key == "en-US"
            || key == "en-GB"
            || key == "zh"
            || key == "zh-CN"
            || key == "zh-TW"
            || key == "zh_CN"
            || key == "zh_TW"
            || (key.len() == 2 && key.chars().all(|c| c.is_ascii_alphabetic()))
            || (key.len() == 5
                && key.as_bytes()[2] == b'-'
                && key[..2].chars().all(|c| c.is_ascii_alphabetic())
                && key[3..].chars().all(|c| c.is_ascii_alphabetic()))
    })
}

fn english_text(text: &str, field: Option<&str>) -> String {
    if !contains_cjk(text) {
        return text.to_string();
    }
    if let Some(translated) = known_translation(text) {
        return translated.to_string();
    }
    let field = field.unwrap_or("");
    match field {
        "description" => "Description is not available in English.".into(),
        "label" => "Plugin setting".into(),
        "hint" => "Description is not available in English.".into(),
        "placeholder" => String::new(),
        "name" | "title" => "Unnamed".into(),
        "message" | "error" | "reason" | "detail" => "Error details are not available in English.".into(),
        _ => "Non-English text omitted.".into(),
    }
}

fn contains_cjk(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(
            c,
            '\u{2E80}'..='\u{9FFF}'
                | '\u{F900}'..='\u{FAFF}'
                | '\u{FE30}'..='\u{FE4F}'
                | '\u{FF00}'..='\u{FFEF}'
        )
    })
}

fn known_translation(text: &str) -> Option<&'static str> {
    match text {
        "游戏客户端未启动" => Some("Game client is not running"),
        "没有已启用的可注入插件" => Some("No enabled injectable plugins"),
        "插件注入失败" => Some("Plugin injection failed"),
        "插件注入完成" => Some("Plugins injected"),
        "操控指令发送失败" => Some("Failed to send game request"),
        "操控指令已发送" => Some("Game request sent"),
        "为 Lunar Client 与 Badlion Client 1.8.9 提供搭路速度分析：逐次起跳的坐标、增量、tick 数与转向点，直接画在游戏窗口上。通过 JVMTI 注入正在运行的客户端；不需要 Forge、不需要 Fabric，也不改动任何客户端文件。" => Some(
            "Bridge speed analysis for Lunar Client and Badlion Client 1.8.9: per-jump coordinates, increments, ticks and turn points, drawn over the game window. Loaded through JVMTI into the running client; no Forge, no Fabric, no client files touched.",
        ),
        "把每一次搭路尝试录成 BridgeTap .btreplay，并在游戏里回放：被录下的玩家以带皮肤和动画的幽灵出现，搭的路逐方块重建，支持自由视角、第一人称、跳转与变速。还可以在客户端放置自定义的 .btisland 岛屿。指令：/btr 与 /island。回放与 BridgeTap 模组（Forge / OneClient）以及网页查看器兼容。" => Some(
            "Records every bridge attempt as a BridgeTap .btreplay and plays it back in game: the recorded player as a ghost with skin and animations, the bridge rebuilt block by block, free camera, POV, seek and speed. Also places custom .btisland islands client-side. Commands: /btr and /island. Replays are compatible with the BridgeTap mod (Forge/OneClient) and the web viewer.",
        ),
        "控制顶部的「回放」和「岛屿」两个分段：关闭后它们从分段栏收起，插件本身与已录制的文件都不受影响，重新打开即恢复。" => Some(
            "Controls the Replays and Islands tabs: turning this off folds them out of the tab bar. The plugin and its files are untouched, and turning it back on restores both.",
        ),
        "相关功能开关" => Some("Related features"),
        "为所有游戏内斜杠指令提供唯一的一个监听器。插件把指令注册到这里，而不是自己去钩聊天框，因此两个插件永远不会抢同一条消息。" => Some(
            "One listener for every in-game slash command. Plugins register their commands here instead of hooking the chat box themselves, so two plugins can never fight over the same message.",
        ),
        "在 Minecraft 1.8.9 的文本输入界面切换 Windows 输入法上下文，避免聊天框关闭时 WASD 被中文输入法拦截。" => Some(
            "Switches the Windows IME context for Minecraft 1.8.9 text screens so an active IME does not intercept WASD while chat is closed.",
        ),
        "留空表示跟随系统。游戏里用 /snd 选择会写进这里；改这里也会立刻生效。" => Some(
            "Empty means follow the system. Picking with /snd writes it here; editing here applies right away.",
        ),
        "输出设备" => Some("Output device"),
        "跟随系统" => Some("Follow the system"),
        "仅在“输出设备”留空时生效：Windows 换默认设备后自动跟过去，不用再打指令。" => Some(
            "Only while the device is empty: follow when Windows moves its default endpoint, with no command needed.",
        ),
        "跟随系统变化" => Some("Follow system changes"),
        _ => None,
    }
}

/// Structured tool-level failure. `message` is also mirrored to `error` so existing clients that
/// only read one key still receive the exact user-facing text.
#[derive(Debug)]
struct ToolError {
    code: String,
    message: String,
    extra: Value,
}

impl ToolError {
    fn new(code: impl Into<String>, message: impl Into<String>, extra: Value) -> ToolError {
        ToolError {
            code: code.into(),
            message: message.into(),
            extra,
        }
    }

    fn to_value(&self) -> Value {
        let mut value = Map::new();
        value.insert("ok".into(), json!(false));
        value.insert("code".into(), json!(self.code));
        value.insert("message".into(), json!(self.message));
        value.insert("error".into(), json!(self.message));
        if let Value::Object(extra) = &self.extra {
            for (key, item) in extra {
                value.insert(key.clone(), item.clone());
            }
        }
        Value::Object(value)
    }
}

impl From<String> for ToolError {
    fn from(message: String) -> ToolError {
        ToolError::new("invalid-request", message, json!({}))
    }
}

fn foreground_gate() -> Result<crate::inject::ForegroundClient, ToolError> {
    crate::inject::foreground_client().map_err(|error| {
        ToolError::new(
            error.code,
            error.message,
            json!({
                "requiredClients": ["Badlion Client", "Lunar Client"],
                "foreground": error.foreground
            }),
        )
    })
}

fn execute_tool(
    inner: &ServerInner,
    app: &Shared,
    name: &str,
    args: &Value,
) -> Result<Value, ToolError> {
    match name {
        "launcher_status" => {
            let state = app.lock().map_err(|_| "launcher state lock poisoned".to_string())?;
            let plugins = plugins::list();
            Ok(json!({
                "version": state.version,
                "language": state.language,
                "theme": state.theme,
                "modConfigPath": state.mod_file().map(|path| path.to_string_lossy().into_owned()),
                "pluginCount": plugins["plugins"].as_array().map(Vec::len).unwrap_or(0),
                "mcp": {
                    "endpoint": inner.endpoint,
                    "address": inner.address,
                    "port": inner.port,
                    "sessions": inner.sessions.lock().map(|sessions| sessions.len()).unwrap_or(0)
                }
            }))
        }
        "list_plugins" => Ok(plugins::list()),
        "inspect_plugin" => {
            let path = required_string(args, "path")?;
            Ok(plugins::inspect(std::path::Path::new(&path)))
        }
        "install_plugin" => {
            let path = required_string(args, "path")?;
            let result = plugins::import(std::path::Path::new(&path));
            if result["ok"].as_bool() == Some(true) {
                publish_event("plugin.installed", json!({ "result": result }));
            }
            Ok(result)
        }
        "remove_plugin" => {
            let id = required_string(args, "id")?;
            let result = plugins::remove(&id);
            if result["ok"].as_bool() == Some(true) {
                publish_event("plugin.removed", json!({ "id": id }));
            }
            Ok(result)
        }
        "set_plugin_enabled" => {
            let id = required_string(args, "id")?;
            let enabled = args
                .get("enabled")
                .and_then(Value::as_bool)
                .ok_or_else(|| "enabled must be a boolean".to_string())?;
            let version = app.lock().map(|state| state.version.clone()).unwrap_or_default();
            let result = plugins::set_enabled(&id, enabled, &version);
            if result["ok"].as_bool() == Some(true) {
                publish_event(
                    "plugin.enabled.changed",
                    json!({ "id": id, "enabled": enabled, "result": result }),
                );
            }
            Ok(result)
        }
        "read_plugin_config" => {
            let id = required_string(args, "id")?;
            let mod_file = app.lock().map_err(|_| "launcher state lock poisoned".to_string())?.mod_file();
            Ok(plugins::read_config(&id, mod_file))
        }
        "write_plugin_config" => {
            let id = required_string(args, "id")?;
            let patch = args
                .get("patch")
                .filter(|value| value.is_object())
                .ok_or_else(|| "patch must be an object".to_string())?;
            let mod_file = app.lock().map_err(|_| "launcher state lock poisoned".to_string())?.mod_file();
            let result = plugins::write_config(&id, patch, mod_file);
            if result["ok"].as_bool() == Some(true) {
                publish_event(
                    "plugin.config.changed",
                    json!({ "id": id, "patch": patch, "result": result }),
                );
            }
            Ok(result)
        }
        "get_launcher_settings" => {
            let state = app.lock().map_err(|_| "launcher state lock poisoned".to_string())?;
            let mut settings = state.settings.clone();
            if let Some(map) = settings.as_object_mut() {
                map.insert("theme".into(), json!(state.theme));
                map.insert("version".into(), json!(state.version));
            }
            Ok(settings)
        }
        "update_launcher_settings" => Ok(update_launcher_settings(app, args)?),
        "get_mod_config" => {
            let state = app.lock().map_err(|_| "launcher state lock poisoned".to_string())?;
            Ok(state::read_mod(&state))
        }
        "update_mod_config" => {
            let patch = args
                .get("patch")
                .filter(|value| value.is_object())
                .ok_or_else(|| "patch must be an object".to_string())?;
            let state = app.lock().map_err(|_| "launcher state lock poisoned".to_string())?;
            let result = state::write_mod(&state, patch).map_err(ToolError::from)?;
            drop(state);
            publish_event("mod.config.changed", json!({ "patch": patch, "result": result }));
            Ok(result)
        }
        "get_recent_events" => {
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(20) as usize;
            Ok(json!({ "events": recent_events(limit) }))
        }
        "get_foreground_game" => Ok(match crate::inject::foreground_client() {
            Ok(client) => json!({
                "ok": true,
                "detected": true,
                "client": client.client,
                "pid": client.pid,
                "title": client.title,
                "process": client.process,
                "requiredClients": ["Badlion Client", "Lunar Client"]
            }),
            Err(error) => json!({
                "ok": true,
                "detected": false,
                "client": Value::Null,
                "pid": Value::Null,
                "requiredClients": ["Badlion Client", "Lunar Client"],
                "foreground": error.foreground,
                "reason": error.message
            }),
        }),
        "inject_plugins" => inject_foreground_plugins(app),
        "send_game_request" => send_foreground_game_request(args),
        other => Err(ToolError::from(format!("unknown tool: {other}"))),
    }
}

fn inject_foreground_plugins(app: &Shared) -> Result<Value, ToolError> {
    // Mandatory gate: this must run before builtin seeding or inject.exe spawning.
    let target = foreground_gate()?;
    let listing = plugins::list();
    let enabled: Vec<String> = listing["plugins"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|plugin| {
            plugin["enabled"].as_bool() == Some(true)
                && plugin["runtime"].as_str() == Some("agent")
                && plugin["broken"].as_bool() != Some(true)
        })
        .filter_map(|plugin| plugin["id"].as_str().map(str::to_string))
        .collect();
    if enabled.is_empty() {
        return Err(ToolError::new(
            "no-enabled-plugins",
            "No enabled injectable plugins",
            json!({ "client": target.client, "pid": target.pid }),
        ));
    }
    let exe_dir = app.lock().map_err(|_| "launcher state lock poisoned".to_string())?.exe_dir.clone();
    let mut output = Vec::new();
    let result = crate::inject::inject(target.pid, &exe_dir, |stream, line| {
        output.push(json!({ "stream": stream, "line": line }));
    });
    if result["accepted"].as_bool() != Some(true) {
        return Err(ToolError::new(
            result["error"].as_str().unwrap_or("inject-failed"),
            "Plugin injection failed",
            json!({
                "client": target.client,
                "pid": target.pid,
                "injection": result,
                "output": output
            }),
        ));
    }
    let payload = json!({
        "ok": true,
        "message": "Plugins injected",
        "client": target.client,
        "pid": target.pid,
        "title": target.title,
        "process": target.process,
        "plugins": enabled,
        "injection": result,
        "output": output
    });
    publish_event("game.plugins.injected", payload.clone());
    Ok(payload)
}

fn send_foreground_game_request(args: &Value) -> Result<Value, ToolError> {
    // Game control is only permitted while a supported client owns the foreground window.
    let target = foreground_gate()?;
    let command = required_string(args, "command")?;
    let result = crate::media::request(&command);
    if result["ok"].as_bool() != Some(true) {
        return Err(ToolError::new(
            "game-request-failed",
            "Failed to send game request",
            json!({
                "client": target.client,
                "pid": target.pid,
                "command": command,
                "result": result
            }),
        ));
    }
    let payload = json!({
        "ok": true,
        "message": "Game request sent",
        "client": target.client,
        "pid": target.pid,
        "title": target.title,
        "process": target.process,
        "command": command,
        "result": result
    });
    publish_event("game.request.sent", payload.clone());
    Ok(payload)
}

fn required_string(args: &Value, key: &str) -> Result<String, String> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .ok_or_else(|| format!("{key} must be a non-empty string"))
}

fn update_launcher_settings(app: &Shared, args: &Value) -> Result<Value, String> {
    let patch = args
        .get("patch")
        .filter(|value| value.is_object())
        .ok_or_else(|| "patch must be an object".to_string())?;
    let allowed = [
        "logLines",
        "showLogTab",
        "autoInject",
        "autoInjectDelaySec",
        "launchOnStartup",
        "appLanguage",
        "autoUpdateCheck",
        "useMirrorCheck",
        "discordPresence",
        "closeAction",
    ];
    for key in patch.as_object().unwrap().keys() {
        if key.starts_with("mcp") {
            return Err("MCP transport settings are owned by the launcher settings page and cannot be changed over MCP".into());
        }
        if !allowed.contains(&key.as_str()) {
            return Err(format!("setting is not writable over MCP: {key}"));
        }
    }
    let wants_autostart = patch.get("launchOnStartup").and_then(Value::as_bool);
    let result = {
        let mut state = app.lock().map_err(|_| "launcher state lock poisoned".to_string())?;
        state::write_app_settings(&mut state, patch)
    };
    if let Some(enabled) = wants_autostart {
        if let Err(error) = sys::sync_autostart(enabled, &sys::launch_target()) {
            let _rolled_back = {
                let mut state = app.lock().map_err(|_| "launcher state lock poisoned".to_string())?;
                state::write_app_settings(&mut state, &json!({ "launchOnStartup": false }))
            };
            return Err(format!("startup registration failed: {error}; settings restored"));
        }
    }
    publish_event("launcher.settings.changed", json!({ "patch": patch, "result": result }));
    Ok(result)
}

// ── tool schemas ────────────────────────────────────────────────────────────

fn tool_definitions() -> Vec<Value> {
    vec![
        tool(
            "launcher_status",
            "Read launcher version, paths, plugin count and MCP endpoint state.",
            json!({ "type": "object", "properties": {} }),
            json!([]),
            true,
        ),
        tool(
            "list_plugins",
            "List installed plugins with descriptors, versions, dependencies and enabled state.",
            json!({ "type": "object", "properties": {} }),
            json!([]),
            true,
        ),
        tool(
            "inspect_plugin",
            "Inspect a .jar or plugin folder without installing it.",
            json!({
                "type": "object",
                "properties": { "path": { "type": "string", "description": "Absolute path to a JAR or plugin directory." } },
                "required": ["path"]
            }),
            json!(["path"]),
            true,
        ),
        tool(
            "install_plugin",
            "Install or replace a plugin from a local JAR file.",
            json!({
                "type": "object",
                "properties": { "path": { "type": "string", "description": "Absolute path to the plugin JAR." } },
                "required": ["path"]
            }),
            json!(["path"]),
            false,
        ),
        tool(
            "remove_plugin",
            "Remove an installed plugin directory by plugin id.",
            json!({
                "type": "object",
                "properties": { "id": { "type": "string" } },
                "required": ["id"]
            }),
            json!(["id"]),
            false,
        ),
        tool(
            "set_plugin_enabled",
            "Enable or disable an installed plugin using the launcher's dependency checks.",
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string" },
                    "enabled": { "type": "boolean" }
                },
                "required": ["id", "enabled"]
            }),
            json!(["id", "enabled"]),
            false,
        ),
        tool(
            "read_plugin_config",
            "Read a plugin's declared settings, current values and properties-file path.",
            json!({
                "type": "object",
                "properties": { "id": { "type": "string" } },
                "required": ["id"]
            }),
            json!(["id"]),
            true,
        ),
        tool(
            "write_plugin_config",
            "Validate and write plugin settings using the same rules as the launcher UI.",
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string" },
                    "patch": { "type": "object", "additionalProperties": true }
                },
                "required": ["id", "patch"]
            }),
            json!(["id", "patch"]),
            false,
        ),
        tool(
            "get_launcher_settings",
            "Read launcher settings including theme, language, MCP and update preferences.",
            json!({ "type": "object", "properties": {} }),
            json!([]),
            true,
        ),
        tool(
            "update_launcher_settings",
            "Update safe launcher settings. MCP listener fields are excluded to avoid terminating the active transport.",
            json!({
                "type": "object",
                "properties": { "patch": { "type": "object", "additionalProperties": true } },
                "required": ["patch"]
            }),
            json!(["patch"]),
            false,
        ),
        tool(
            "get_mod_config",
            "Read client BridgeTap mod settings and their located path.",
            json!({ "type": "object", "properties": {} }),
            json!([]),
            true,
        ),
        tool(
            "update_mod_config",
            "Validate and write client BridgeTap mod settings.",
            json!({
                "type": "object",
                "properties": { "patch": { "type": "object", "additionalProperties": true } },
                "required": ["patch"]
            }),
            json!(["patch"]),
            false,
        ),
        tool(
            "get_recent_events",
            "Read recent launcher/plugin/config events. Live events are also sent over GET /mcp SSE.",
            json!({
                "type": "object",
                "properties": { "limit": { "type": "integer", "minimum": 1, "maximum": 128, "default": 20 } }
            }),
            json!([]),
            true,
        ),
        tool(
            "get_foreground_game",
            "Inspect the current foreground window and report whether it is a supported Badlion Client or Lunar Client Java process.",
            json!({ "type": "object", "properties": {} }),
            json!([]),
            true,
        ),
        tool(
            "inject_plugins",
            "Inject all enabled agent plugins into the foreground Badlion Client or Lunar Client. Refuses with 'Game client is not running' unless a supported client is foreground.",
            json!({ "type": "object", "properties": {} }),
            json!([]),
            false,
        ),
        tool(
            "send_game_request",
            "Send a post-injection replay/island request to the foreground Badlion Client or Lunar Client. Uses the same foreground-client gate before writing the request.",
            json!({
                "type": "object",
                "properties": {
                    "command": {
                        "type": "string",
                        "description": "One replay plugin request: play/play-here/island/island@N, stop, rec, pause, or island-clear."
                    }
                },
                "required": ["command"]
            }),
            json!(["command"]),
            false,
        ),
    ]
}

fn tool(name: &str, description: &str, schema: Value, _required: Value, read_only: bool) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": schema,
        "annotations": {
            "readOnlyHint": read_only,
            "destructiveHint": !read_only,
            "idempotentHint": read_only
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::App;
    use std::io::{BufRead, BufReader};

    fn test_app() -> Shared {
        let root = std::env::temp_dir().join(format!("xelun-mcp-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&root);
        Arc::new(Mutex::new(App {
            version: "test".into(),
            exe_dir: root.clone(),
            user_data: root.join("roaming"),
            local: root.join("local"),
            settings: state::default_app_settings(),
            theme: "auto".into(),
            language: "auto".into(),
            mod_path: None,
            presence_key: "idle".into(),
            migrated: None,
        }))
    }

    #[test]
    fn config_defaults_to_disabled_loopback() {
        let config = Config::from_settings(&state::default_app_settings());
        assert!(!config.enabled);
        assert_eq!(config.address, DEFAULT_ADDRESS);
        assert_eq!(config.port, DEFAULT_PORT);
    }

    #[test]
    fn mcp_settings_persist_and_invalid_transport_values_are_normalised() {
        let app = test_app();
        let mut guard = app.lock().unwrap();
        let saved = state::write_app_settings(
            &mut guard,
            &json!({
                "mcpEnabled": true,
                "mcpAddress": "  127.0.0.1  ",
                "mcpPort": 45678
            }),
        );
        assert_eq!(saved["mcpEnabled"], true);
        assert_eq!(saved["mcpAddress"], "127.0.0.1");
        assert_eq!(saved["mcpPort"], 45678);
        let on_disk: Value = serde_json::from_str(
            &std::fs::read_to_string(guard.settings_file()).unwrap(),
        )
        .unwrap();
        assert_eq!(on_disk["mcpEnabled"], true);
        assert_eq!(on_disk["schema"], 4);

        let repaired = state::write_app_settings(
            &mut guard,
            &json!({ "mcpAddress": "bad/path", "mcpPort": 999999 }),
        );
        assert_eq!(repaired["mcpAddress"], "127.0.0.1");
        assert_eq!(repaired["mcpPort"], 65535);
    }

    #[test]
    fn initialize_and_tools_list_are_valid_mcp() {
        let app = test_app();
        let inner = ServerInner {
            stop: AtomicBool::new(false),
            sessions: Mutex::new(HashMap::new()),
            responses: Mutex::new(HashMap::new()),
            tool_calls: Mutex::new(()),
            endpoint: "http://127.0.0.1:39273/mcp".into(),
            address: DEFAULT_ADDRESS.into(),
            port: DEFAULT_PORT,
        };
        let init = handle_message(
            &inner,
            &app,
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":LATEST_PROTOCOL}}),
        )
        .unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "xelun-launcher");
        let list = handle_message(
            &inner,
            &app,
            json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}),
        )
        .unwrap();
        let tools = list["result"]["tools"].as_array().unwrap();
        assert!(tools.iter().any(|tool| tool["name"] == "list_plugins"));
        assert!(tools.iter().any(|tool| tool["name"] == "write_plugin_config"));
        assert!(tools.iter().any(|tool| tool["name"] == "inject_plugins"));
        assert!(tools.iter().any(|tool| tool["name"] == "send_game_request"));
    }

    #[test]
    fn foreground_refusal_is_structured_english_mcp_error() {
        let error = ToolError::new(
            "game-client-not-running",
            "Game client is not running",
            json!({
                "requiredClients": ["Badlion Client", "Lunar Client"],
                "foreground": null
            }),
        )
        .to_value();
        let result = tool_result(error, true);
        assert_eq!(result["isError"], true);
        assert_eq!(result["structuredContent"]["ok"], false);
        assert_eq!(result["structuredContent"]["code"], "game-client-not-running");
        assert_eq!(result["structuredContent"]["message"], "Game client is not running");
        assert_eq!(result["structuredContent"]["error"], "Game client is not running");
        assert!(!contains_cjk(&result.to_string()));
    }

    #[test]
    fn mcp_projection_uses_english_locales_translations_and_safe_fallbacks() {
        let result = tool_result(
            json!({
                "description": {
                    "en": "Records and plays bridge attempts.",
                    "zh-CN": "把每一次搭路尝试录成回放。"
                },
                "settings": [{
                    "label": { "en": "Related features", "zh-CN": "相关功能开关" },
                    "hint": { "zh-CN": "控制回放与岛屿分段。" }
                }],
                "plugin": { "description": { "zh-CN": "仅中文描述" } },
                "message": "游戏客户端未启动",
                "opaque": "未知中文"
            }),
            false,
        );
        assert_eq!(result["structuredContent"]["description"], "Records and plays bridge attempts.");
        assert_eq!(result["structuredContent"]["settings"][0]["label"], "Related features");
        assert_eq!(
            result["structuredContent"]["settings"][0]["hint"],
            "Description is not available in English."
        );
        assert_eq!(result["structuredContent"]["message"], "Game client is not running");
        assert_eq!(result["structuredContent"]["opaque"], "Non-English text omitted.");
        assert!(!contains_cjk(&result.to_string()));
        assert!(!contains_cjk(&serde_json::to_string(&tool_definitions()).unwrap()));
    }

    #[test]
    fn event_notifications_have_standard_shape_and_recent_log() {
        let sequence = publish_event("test.event", json!({"ok": true}));
        assert!(sequence >= 1);
        let recent = recent_events(RECENT_EVENT_CAPACITY);
        assert!(recent
            .iter()
            .any(|event| event["seq"] == sequence && event["type"] == "test.event"));
    }

    #[test]
    fn session_ttl_and_idempotent_response_cache_work() {
        let inner = ServerInner {
            stop: AtomicBool::new(false),
            sessions: Mutex::new(HashMap::new()),
            responses: Mutex::new(HashMap::new()),
            tool_calls: Mutex::new(()),
            endpoint: "http://127.0.0.1:39273/mcp".into(),
            address: DEFAULT_ADDRESS.into(),
            port: DEFAULT_PORT,
        };
        inner.sessions.lock().unwrap().insert(
            "expired".into(),
            Instant::now() - Duration::from_secs(SESSION_IDLE_SECS + 1),
        );
        assert!(!touch_session(&inner, "expired"));
        inner.sessions.lock().unwrap().insert("live".into(), Instant::now());
        assert!(touch_session(&inner, "live"));

        let payload = json!({"jsonrpc":"2.0","id":42,"method":"tools/call","params":{"name":"launcher_status","arguments":{}}});
        let key = request_cache_key(&payload, "live").unwrap();
        let cached = json!({"jsonrpc":"2.0","id":42,"result":{"structuredContent":{"ok":true}}});
        remember_response(&inner, key.clone(), cached.clone());
        assert_eq!(cached_response(&inner, &key), Some(cached));
        remove_session(&inner, "live");
        assert_eq!(cached_response(&inner, &key), None);
    }

    #[test]
    fn concurrent_duplicate_tool_calls_execute_only_once() {
        use std::sync::atomic::AtomicUsize;
        use std::sync::Barrier;

        let inner = ServerInner {
            stop: AtomicBool::new(false),
            sessions: Mutex::new(HashMap::new()),
            responses: Mutex::new(HashMap::new()),
            tool_calls: Mutex::new(()),
            endpoint: "http://127.0.0.1:39273/mcp".into(),
            address: DEFAULT_ADDRESS.into(),
            port: DEFAULT_PORT,
        };
        let executions = AtomicUsize::new(0);
        let barrier = Barrier::new(8);
        let replies = thread::scope(|scope| {
            let handles: Vec<_> = (0..8)
                .map(|_| {
                    scope.spawn(|| {
                        barrier.wait();
                        dispatch_idempotent(&inner, Some("live\0id-1"), || {
                            executions.fetch_add(1, Ordering::SeqCst);
                            thread::sleep(Duration::from_millis(50));
                            Some(json!({"jsonrpc":"2.0","id":1,"result":{"ok":true}}))
                        })
                        .unwrap()
                    })
                })
                .collect();
            handles.into_iter().map(|handle| handle.join().unwrap()).collect::<Vec<_>>()
        });
        assert_eq!(executions.load(Ordering::SeqCst), 1);
        assert!(replies.iter().all(|reply| reply == &replies[0]));
    }

    #[test]
    fn event_ring_supports_last_event_id_replay() {
        let sequence = publish_event("test.replay", json!({"value": 1}));
        let replay = events_after(sequence.saturating_sub(1));
        assert!(replay.iter().any(|event| event["seq"] == sequence));
        let after = events_after(sequence);
        assert!(!after.iter().any(|event| event["seq"] == sequence));
    }

    #[test]
    fn split_headers_and_body_do_not_abort_the_connection() {
        let app = test_app();
        let server = Server::start(
            app,
            &Config {
                enabled: true,
                address: "127.0.0.1".into(),
                port: 0,
            },
        )
        .unwrap();
        let port = server.inner.port;
        for id in 1..=20 {
            let body = json!({"jsonrpc":"2.0","id":id,"method":"ping","params":{}}).to_string();
            let (_, reply) = http_post_split(port, &body, None);
            assert_eq!(reply["id"], id);
            assert_eq!(reply["result"], json!({}));
        }
        server.stop();
    }

    #[test]
    fn http_keep_alive_reuses_one_connection_for_sequential_requests() {
        let app = test_app();
        let server = Server::start(
            app,
            &Config {
                enabled: true,
                address: "127.0.0.1".into(),
                port: 0,
            },
        )
        .unwrap();
        let port = server.inner.port;
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        for id in 1..=2 {
            let body = json!({"jsonrpc":"2.0","id":id,"method":"ping","params":{}}).to_string();
            let request = format!(
                "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(request.as_bytes()).unwrap();
            let (headers, reply) = read_one_http(&mut stream);
            assert!(headers
                .iter()
                .any(|(name, value)| name.eq_ignore_ascii_case("connection") && value.eq_ignore_ascii_case("keep-alive")));
            assert_eq!(reply["id"], id);
        }
        drop(stream);
        server.stop();
    }

    #[test]
    fn streamable_http_round_trip_initializes_lists_tools_and_calls_one() {
        let app = test_app();
        let server = Server::start(
            app,
            &Config {
                enabled: true,
                address: "127.0.0.1".into(),
                port: 0,
            },
        )
        .unwrap();
        let port = server.inner.port;
        let (headers, init) = http_post(
            port,
            &json!({
                "jsonrpc":"2.0",
                "id":1,
                "method":"initialize",
                "params":{"protocolVersion":LATEST_PROTOCOL}
            })
            .to_string(),
            None,
        );
        assert_eq!(init["result"]["serverInfo"]["name"], "xelun-launcher");
        let session = headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("mcp-session-id"))
            .map(|(_, value)| value.clone())
            .expect("initialize returns a session id");
        let (_, listed) = http_post(
            port,
            &json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}).to_string(),
            Some(&session),
        );
        assert!(listed["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tool| tool["name"] == "launcher_status"));
        let (_, called) = http_post(
            port,
            &json!({
                "jsonrpc":"2.0",
                "id":3,
                "method":"tools/call",
                "params":{"name":"launcher_status","arguments":{}}
            })
            .to_string(),
            Some(&session),
        );
        assert_eq!(called["result"]["isError"], false);
        assert_eq!(called["result"]["structuredContent"]["version"], "test");
        server.stop();
        let rebound = TcpListener::bind(("127.0.0.1", port));
        assert!(rebound.is_ok(), "graceful stop must release the listening port");
    }

    fn http_post(port: u16, body: &str, session: Option<&str>) -> (Vec<(String, String)>, Value) {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut request = format!(
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n",
            body.len()
        );
        if let Some(session) = session {
            request.push_str(&format!("Mcp-Session-Id: {session}\r\n"));
        }
        request.push_str("\r\n");
        request.push_str(body);
        stream.write_all(request.as_bytes()).unwrap();
        let mut response = Vec::new();
        stream.read_to_end(&mut response).unwrap();
        let split = find_bytes(&response, b"\r\n\r\n").expect("response headers");
        let header_text = String::from_utf8_lossy(&response[..split]).into_owned();
        let headers: Vec<(String, String)> = header_text
            .lines()
            .skip(1)
            .filter_map(|line| line.split_once(':').map(|(n, v)| (n.trim().to_string(), v.trim().to_string())))
            .collect();
        let json = serde_json::from_slice(&response[split + 4..]).unwrap();
        (headers, json)
    }

    fn http_post_split(port: u16, body: &str, session: Option<&str>) -> (Vec<(String, String)>, Value) {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut headers = format!(
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n",
            body.len()
        );
        if let Some(session) = session {
            headers.push_str(&format!("Mcp-Session-Id: {session}\r\n"));
        }
        headers.push_str("\r\n");
        stream.write_all(headers.as_bytes()).unwrap();
        stream.flush().unwrap();
        thread::sleep(Duration::from_millis(15));
        stream.write_all(body.as_bytes()).unwrap();
        stream.flush().unwrap();
        read_one_http(&mut stream)
    }

    fn read_one_http(stream: &mut TcpStream) -> (Vec<(String, String)>, Value) {
        let mut reader = BufReader::new(&mut *stream);
        let mut headers = Vec::new();
        let mut content_length = 0usize;
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let trimmed = line.trim_end_matches(['\r', '\n']);
            if trimmed.is_empty() {
                break;
            }
            if let Some((name, value)) = trimmed.split_once(':') {
                let name = name.trim().to_string();
                let value = value.trim().to_string();
                if name.eq_ignore_ascii_case("content-length") {
                    content_length = value.parse().unwrap();
                }
                headers.push((name, value));
            }
        }
        let mut body = vec![0u8; content_length];
        reader.read_exact(&mut body).unwrap();
        let json = serde_json::from_slice(&body).unwrap_or(Value::Null);
        (headers, json)
    }
}
