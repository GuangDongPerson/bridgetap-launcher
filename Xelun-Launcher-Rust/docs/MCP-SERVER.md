# Xelun Launcher MCP Server

Xelun Launcher can expose its plugin and configuration APIs to AI agents through a local
[Model Context Protocol](https://modelcontextprotocol.io/) server.

## Transport

- Endpoint: `/mcp`
- Default URL: `http://127.0.0.1:39273/mcp`
- Transport: MCP Streamable HTTP
- `POST /mcp`: JSON-RPC 2.0 requests (`initialize`, `tools/list`, `tools/call`, `ping`)
- `GET /mcp` with `Accept: text/event-stream`: server-to-client event stream
- `DELETE /mcp`: close an MCP session
- Protocol versions negotiated: `2025-06-18`, `2025-03-26`, `2024-11-05`

The server is disabled by default. Enable **Enable MCP Server / 启用 MCP Server** on the launcher
settings page and save the listen address and port.

## Transport stability and reconnect contract

### Server-side behavior

- Accepted sockets are explicitly switched to blocking mode. The listener itself remains
  non-blocking only so settings changes/shutdown can stop it promptly.
- Request reads use a 10-second total deadline. `WouldBlock`, `TimedOut` and `Interrupted` are
  retried instead of being treated as malformed requests, so a header/body split across packets
  cannot abort the connection.
- HTTP/1.1 connections are persistent (`Connection: keep-alive`) and may carry sequential requests.
  HTTP/1.0 and `Connection: close` still close after one response.
- `tools/call` responses are cached for five minutes by `(Mcp-Session-Id, JSON-RPC id)`. A client
  that times out after the server executed a mutation can retry the identical request and receive
  the original result without executing the mutation twice. Concurrent copies that arrive while
  the first call is still running wait for that call and then reuse its cached response.
- Sessions expire after 24 hours without activity. An unknown/expired session returns HTTP 404 with
  `MCP session expired or unknown; initialize a new session`; the client must initialize again and
  must not reuse the old id.
- SSE sends `retry: 3000`, `id: <seq>` on every message and `: keep-alive` every 10 seconds.
  Reconnecting with `Last-Event-ID` replays missed events from the 128-entry ring before continuing
  the live stream without sending race duplicates.

### Client-side behavior

1. Reuse one HTTP keep-alive connection for sequential JSON-RPC requests when the client library
   supports it.
2. Retry network resets (`10053`, reset-by-peer, connection closed), timeouts and gateway failures
   with exponential backoff plus jitter: 250 ms, 500 ms, 1 s, 2 s, 4 s, capped at 8 s.
3. Retry a request with the **same JSON-RPC id, body and session id**. Do not allocate a new id for
   a transport retry of the same mutation; doing so bypasses the server idempotency cache.
4. On HTTP 404 for a session, discard the old session and call `initialize`. Reads may then be
   retried. Before resending a mutating tool call, read back its target state: the server cache is
   process-local, so a response lost across a launcher restart cannot be deduplicated.
5. For SSE, let the client send `Last-Event-ID`. Custom fetch clients must pass the last received
   `id` in the `Last-Event-ID` header when reconnecting. Treat `retry: 3000` as the server minimum
   reconnect delay and still apply jitter.

Minimal request-retry example for a custom MCP client:

```javascript
class NonRetryableError extends Error {}

async function rpcWithRetry(client, request) {
  const delays = [250, 500, 1000, 2000, 4000, 8000];
  for (let attempt = 0; attempt <= delays.length; attempt++) {
    let timer;
    try {
      const controller = new AbortController();
      timer = setTimeout(() => controller.abort(), 15000);
      // Reuse the HTTP client's keep-alive pool. Keep the same serialized body and JSON-RPC id.
      const res = await client.post('/mcp', request, { signal: controller.signal });
      if (res.status === 404 && request.method !== 'initialize') {
        await client.initialize(); // obtain a fresh Mcp-Session-Id
        if (request.params?.name === 'launcher_status' || request.method === 'ping') {
          continue;
        }
        throw new NonRetryableError('Session changed; verify target state before retrying a mutation');
      }
      if (res.status >= 500 || res.status === 429) throw new Error(`HTTP ${res.status}`);
      if (!res.ok) return await res.json(); // validation error: do not retry
      return await res.json();
    } catch (error) {
      if (error instanceof NonRetryableError) throw error;
      if (attempt === delays.length) throw error;
      const jitter = Math.floor(Math.random() * 101);
      await new Promise(resolve => setTimeout(resolve, delays[attempt] + jitter));
    } finally {
      clearTimeout(timer);
    }
  }
}
```

For the event stream, EventSource/browser MCP clients normally send `Last-Event-ID`
automatically. A custom fetch client must retain the most recent SSE `id` and `retry` fields and
reconnect with that header:

```javascript
async function openEventStream(client, onEvent) {
  let lastEventId = null;
  let serverDelay = 3000;
  let failures = 0;

  while (true) {
    try {
      const headers = {
        Accept: 'text/event-stream',
        'Mcp-Session-Id': client.sessionId,
      };
      if (lastEventId !== null) headers['Last-Event-ID'] = lastEventId;
      const res = await fetch('/mcp', { headers });
      if (res.status === 404) {
        await client.initialize();
        continue;
      }
      if (!res.ok) throw new Error(`SSE HTTP ${res.status}`);
      failures = 0;
      for await (const frame of parseSseFrames(res.body)) {
        if (frame.retry !== undefined) serverDelay = Math.max(3000, frame.retry);
        if (frame.id !== undefined) lastEventId = frame.id;
        if (frame.event === 'message') onEvent(JSON.parse(frame.data));
      }
      throw new Error('SSE stream ended');
    } catch (error) {
      failures++;
      const exponential = Math.min(8000, 250 * 2 ** Math.max(0, failures - 1));
      const jitter = Math.floor(Math.random() * 101);
      await new Promise(resolve => setTimeout(resolve, Math.max(serverDelay, exponential) + jitter));
    }
  }
}
```

`parseSseFrames` is the client library's SSE frame parser; the important recovery rule is to update
`lastEventId` only after a complete frame, not when the TCP connection opens.

## Configuration

Stored in `%APPDATA%\Xelun\settings.json`:

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `mcpEnabled` | boolean | `false` | Start the MCP listener while the launcher is running |
| `mcpAddress` | string | `127.0.0.1` | Bind address or host name |
| `mcpPort` | integer | `39273` | TCP port (`1..65535`) |

Changing any of these values persists the setting and reconciles the listener immediately. Turning
the switch off stops accepting connections and stops SSE workers. Quitting the launcher also shuts
the server down cleanly.

> Security: the MCP server has no authentication token. Keep the default loopback address unless
> the machine is on a trusted isolated network. A non-loopback address allows other network hosts to
> invoke the same plugin/config mutation tools exposed to local agents.

## Module Architecture

`src/mcp.rs` owns:

1. `Runtime` / `Server`: rejects are reconciled with persisted settings; `Server::stop` sets a stop
   flag, joins the accept loop, closes SSE streams and joins request workers.
2. Streamable HTTP transport: minimal HTTP/1.1 parser with Content-Length and chunked bodies,
   JSON-RPC dispatch, session management and SSE keep-alives.
3. MCP methods: initialization negotiation, tool discovery, tool execution, ping and logging level.
4. `EventBus`: bounded recent-event ring plus per-SSE `mpsc` subscribers. UI IPC mutations and MCP
   mutations publish structured events.
5. Tool handlers: thin adapters over `plugins.rs`, `state.rs`, `sys.rs` and existing validation.

`main.rs` calls `mcp::sync(&app)` at startup, `mcp::shutdown()` on quit/update/uninstall, and forwards
all `UserEvent::Emit` events into the MCP event bus. `ipc.rs` reconciles the server after settings
writes and injects live `mcp` status into the settings snapshot.

## Exposed Tools

| Tool | Access | Purpose |
| --- | --- | --- |
| `launcher_status` | read | Launcher version, paths, plugin count, MCP endpoint/session count |
| `list_plugins` | read | Installed plugin descriptors, versions, dependencies, enabled state |
| `inspect_plugin` | read | Inspect a JAR/plugin folder before installation |
| `install_plugin` | write | Install or replace a local JAR plugin |
| `remove_plugin` | write | Remove an installed plugin by id |
| `set_plugin_enabled` | write | Toggle a plugin with dependency gates |
| `read_plugin_config` | read | Declared fields, values and config path for a plugin |
| `write_plugin_config` | write | Validate and persist plugin properties |
| `get_launcher_settings` | read | Launcher settings, theme, language and version |
| `update_launcher_settings` | write | Update safe launcher settings; MCP listener fields are excluded |
| `get_mod_config` | read | Client BridgeTap configuration and located path |
| `update_mod_config` | write | Validate and persist client BridgeTap properties |
| `get_recent_events` | read | Last 1–128 launcher/plugin/config events |
| `get_foreground_game` | read | Inspect the foreground window and report whether it is Badlion/Lunar |
| `inject_plugins` | write | Inject all enabled agent plugins into the foreground Badlion/Lunar client |
| `send_game_request` | write | Send a post-injection replay/island request to the foreground client |

Every tool returns both MCP `content` text and `structuredContent`. Mutation tools publish events
such as `plugin.config.changed`, `plugin.enabled.changed`, `plugin.installed`,
`plugin.removed`, `mod.config.changed`, `launcher.settings.changed`,
`game.plugins.injected` and `game.request.sent`.

## English-only MCP output

The MCP boundary is English-only. Tool names, descriptions, input schemas, result text, structured
content, errors and SSE event payloads are projected to English before leaving `src/mcp.rs`:

- Descriptor locale maps use their `en` / `en-US` / `en-GB` value; `zh-CN` and other locale entries
  are not forwarded.
- Known launcher/plugin copy that lacks an English locale entry is mapped to its exact English
  translation.
- Unknown CJK-only description, label, hint, placeholder or message text is replaced with an
  explicit English fallback such as `Description is not available in English.` or
  `Non-English text omitted.`.
- Error codes and JSON keys remain stable ASCII identifiers for programmatic handling.

## Foreground Game Gate

Both `inject_plugins` and `send_game_request` apply one mandatory gate before doing any work:

1. `GetForegroundWindow` obtains the active window handle.
2. `GetWindowThreadProcessId` resolves its process id.
3. `GetWindowTextW` reads the window title; the title must identify `Lunar` or `Badlion`/`BLC`.
4. `OpenProcess` + `QueryFullProcessImageNameW` verifies that the process is `java.exe` or
   `javaw.exe` (the launcher window or another application is not a valid target).

If the foreground window is not a supported client, the call is refused with MCP `isError: true`
and this structured payload (also repeated as the text content):

```json
{
  "ok": false,
  "code": "game-client-not-running",
  "message": "Game client is not running",
  "error": "Game client is not running",
  "requiredClients": ["Badlion Client", "Lunar Client"],
  "foreground": {
    "pid": 1234,
    "title": "Visual Studio Code",
    "process": "code.exe",
    "supportedProcess": false
  }
}
```

If the gate passes, `inject_plugins` verifies that at least one enabled, non-broken `runtime: agent`
plugin exists, calls the normal `inject.exe --pid <foreground-pid>` path, collects injector
stdout/stderr lines, and publishes `game.plugins.injected`. `send_game_request` uses the same gate
before writing a replay/island request and publishes `game.request.sent`.

### Live Notifications

Open `GET /mcp` with `Accept: text/event-stream`. Events arrive as standard MCP
`notifications/message` JSON-RPC messages:

```json
{
  "jsonrpc": "2.0",
  "method": "notifications/message",
  "params": {
    "level": "info",
    "logger": "xelun",
    "data": {
      "seq": 4,
      "timestamp": 1760000000000,
      "type": "plugin.config.changed",
      "data": { "id": "bridgetap-replays" }
    }
  }
}
```

## Connecting an AI Agent

Use the launcher's configured URL. Most MCP clients accept a streamable-HTTP server entry:

```json
{
  "mcpServers": {
    "xelun-launcher": {
      "type": "http",
      "url": "http://127.0.0.1:39273/mcp"
    }
  }
}
```

For clients with a CLI, the equivalent setting is usually a URL/transport option; consult the
client's MCP command (`codex mcp add`, `claude mcp add`, or its JSON settings) and select
`streamable-http` / `http` for `http://127.0.0.1:39273/mcp`.

## Manual Verification with curl

1. Enable the switch in launcher settings and confirm the endpoint is listening.
2. Initialize and copy the `Mcp-Session-Id` response header:

```bash
curl -i -sS http://127.0.0.1:39273/mcp \
  -H "Content-Type: application/json" \
  -H "Accept: application/json, text/event-stream" \
  -d '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"curl","version":"1"}}}'
```

3. Send `notifications/initialized` (HTTP 202 is expected):

```bash
curl -i -sS http://127.0.0.1:39273/mcp \
  -H "Content-Type: application/json" \
  -H "Mcp-Session-Id: <SESSION_ID>" \
  -d '{"jsonrpc":"2.0","method":"notifications/initialized"}'
```

4. List tools and call a read-only tool:

```bash
curl -sS http://127.0.0.1:39273/mcp \
  -H "Content-Type: application/json" \
  -H "Mcp-Session-Id: <SESSION_ID>" \
  -d '{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}'

curl -sS http://127.0.0.1:39273/mcp \
  -H "Content-Type: application/json" \
  -H "Mcp-Session-Id: <SESSION_ID>" \
  -d '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"list_plugins","arguments":{}}}'
```

5. Bring Badlion Client or Lunar Client to the foreground, then inject or test the refusal:

```bash
curl -sS http://127.0.0.1:39273/mcp \
  -H "Content-Type: application/json" \
  -H "Mcp-Session-Id: <SESSION_ID>" \
  -d '{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"inject_plugins","arguments":{}}}'
```

When the game is not foreground, the tool result has `isError: true` and
`structuredContent.message == "Game client is not running"`.

6. Verify notifications by opening the SSE stream in another terminal, then changing a plugin
   setting or toggling a plugin in the launcher:

```bash
curl -N -H "Accept: text/event-stream" \
  -H "Mcp-Session-Id: <SESSION_ID>" \
  http://127.0.0.1:39273/mcp
```

7. Disable the switch and verify the port is closed; restart the launcher with the switch left on
   and verify the endpoint starts automatically.
