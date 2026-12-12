# Changelog

All notable changes to this project are documented in this file.
The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added — replays and custom islands

- **New built-in plugin `bridgetap-replays`** (`plugins/bridgetap-replays`, Java 8, Lunar and
  Badlion). It records every bridge run from the agent's tracker, keeping a second of run-up, and
  writes `.btreplay` files in the BridgeTap mod's format, so they open in the mod and in the web
  player. `/btr rec` makes a manual recording; 50 unprotected recordings are kept.
- **In-game playback, controlled like the mod and its web player**: a ghost player re-runs the
  recording with its blocks; the hotbar holds the replay tools (sticks to step 1 s / 1 tick, slime ball
  play / pause, clock for 0.25×–4× speed, book for the next jump, barrier to exit), the free camera
  flies with the movement keys, and left-clicking the player switches to their point of view. The
  screen shows the replay panel, the recorded keys and a timeline with jump marks. Recordings now
  store the keys held each tick, in the mod's format. A recording made far away is played in
  front of the player. Everything it changes is put back when it stops.
- **Custom islands**: `/island place|rotate|clear|save` with the seven BridgeTap default islands
  bundled. Placement is client-side and undone by `/island clear`.
- **Replays and Islands tabs** in the launcher: list, search, rename, keep, import, delete, open the
  web player, and send *Play*, *Play here*, *Place* (with rotation), *Record*, *Stop replay* and
  *Clear island* to the running game. The tabs show whether a game with the plugin is connected.

### Fixed

- The launcher did not link with the MSVC toolchain: `SetWindowCompositionAttribute` has no import in
  MSVC's `user32.lib`. It is now looked up at run time, which works with both toolchains.

## [2.0.5] - 2026-12-10

### Fixed — a third-party plugin's lines were stamped `[bridgetap]`

- **The logger had one fixed tag.** Every plugin shares `Log` through the core jar, and the tag was a
  constant, so `sound-device` opened with `[bridgetap] sound-device starting …` — the line named the
  wrong owner, which is worse than no prefix at all. The tag is now worked out from the frame that
  called in: our own packages map explicitly (`agent`/`hud` → `bridgetap`, `chat` → `chat-commands`),
  and anything else gets the last segment of its own package (`com.daoke.snddev` → `[snddev]`). The
  answer is cached per class; a Java 8 stack walk costs microseconds and this log runs at tens of
  lines per second.
- **Three hand-written lines still said `[BridgeTap]`** in capitals while everything else wrote
  `[bridgetap]` — `McTable` (writing straight into the file, bypassing `Log`) and two `System.out`
  lines in `GlHud`. Same casing everywhere now.

### Changed — the in-game chat prefix is `[Xelun]`

- `chat.prefix`, `chat.plg.header` and `chat.plg.empty` said `[BridgeTap]`. The launcher has been
  Xelun since 2.0.2 and `/plg` is the product talking, so the prefix follows. Both language packs and
  the built-in fallback tables move together — the fallback is what renders when the jar's resources
  cannot be read.

### Changed — built-in plugins to 1.1.3

- 1.1.2 was built and seeded before the stack walk was fixed, so it never shipped: taking frame 0 of
  `getStackTrace()` labelled every line `[lang]`, the last segment of `java.lang.Thread`. Skipping
  `java.*` frames fixed it, and the version moved again so the seeding logic would replace the jar
  that 1.1.2 had already left on disk.

## [2.0.4] - 2026-12-10

### Fixed — no HUD on Badlion Client

- **The agent looked for the overlay in the pre-rename folder.** `Bridge.hudJar()` resolved
  `%LOCALAPPDATA%\BridgeTap\inject` while the injector had been copying `bridgetap-hud-*.jar` into
  `%LOCALAPPDATA%\Xelun\inject` ever since the rename. `listFiles()` returned nothing, the agent
  logged `hud unavailable: no bridgetap-hud-*.jar in the deploy directory` on each of its four
  attempts and then gave up — the data kept running, only the panel was missing. `Bridge.logDir()`
  and five other paths (`dump/`, `hook.log`, the Java injector's deploy directory) had the same
  problem and are now on `Xelun` too.
- **A running client cannot pick this up.** The new jar loads, but `Bootstrap` sees that jvmti is
  already installed and returns early, so the instance that owns the cached "gave up" state keeps
  painting nothing. Restart the client once.

### Changed — built-in plugins to 1.1.1

- Version bump only in substance: the plugin jars carry the corrected paths. The descriptor still
  asks for `launcherVersion: ">=2.0.3"` — the fix lives in the plugin, not in the launcher.

## [2.0.3] - 2026-12-09

### Fixed — the runtime log page was reading a file nothing wrote

- **The agent kept writing to the pre-rename data folder.** The rename moved the
  launcher's data folder to `Xelun` and pointed `logtail` at `Xelun\agent.log`,
  but `Log.openLog()` in the plugin core was left on the old path. Every injection
  since 2.0.2 wrote to a folder the launcher no longer reads, so the runtime-log page
  had nothing to show. `Log` now resolves `Xelun`.
- **`Log.emit` no longer writes to `System.out`.** The client redirects stdout into its own log, where
  these lines read as somebody else's output. The per-launch mirror in `.minecraft\logs` stays.

### Changed — both built-in plugins to 1.1.0, per the v2.1 spec

- **`bridgetap` 1.0.0 → 1.1.0.** Descriptor gains the fields §3.2 requires: `javaVersion: 8`,
  `launcherVersion: ">=2.0.3"`, and `requires.recommended: { "chat-commands": ">=1.1.0" }` — the
  `/slotas` command is registered through that plugin, and everything else works without it.
- **`chat-commands` 1.0.0 → 1.1.0.** Descriptor gains `javaVersion` and `launcherVersion`; it declares
  no prerequisites, and `configSource: "none"` keeps it without a settings section, as §12.1 requires
  for anything whose entry is not the built-in agent.
- **Log prefixes are plugin ids now** (§7.3): `[bridgetap]` for the agent, `[chat-commands]` for the
  router, instead of both writing `[BridgeTap]`. The chat plugin's hand-written `chat: ` prefix is
  gone — the tag does that job now, and the launcher's config-path learning compares the tag without
  case so lines left by an older build still teach it.

### Notes

- `hud` moves to 1.1.0 with the others; it carries no descriptor and no log lines of its own.

## [2.0.2] - 2026-12-09

### Changed — the launcher is now Xelun Launcher · 启动器更名为 Xelun Launcher

- **Every launcher-side name moved.** Window title, tray tooltip, Discord presence, the logon entry,
  the single-instance lock, the version resource inside the exe, the data folders
  (`%APPDATA%\Xelun`, `%LOCALAPPDATA%\Xelun`), the source directory (`Xelun-Launcher-Rust/`) and
  the release assets (`Xelun-Launcher-<version>.exe`) all use the new name.
- **Existing installs carry over on first launch.** `%APPDATA%` holds nothing but settings, a theme
  file and a log, so that folder is renamed in one step. `%LOCALAPPDATA%` cannot be renamed — it
  contains the running executable — so only the installed plugins and the icon are moved across.
  Both are best-effort: a failed migration starts with defaults instead of failing to start.
- **Environment variables and temp prefixes moved with it.** `BT_DEBUG_PORT` to `XELUN_DEBUG_PORT`,
  `BT_MSGLOG` to `XELUN_MSGLOG`, `BT_PORTABLE_PATH` to `XELUN_PORTABLE_PATH`, `BT_STORE_URL` to
  `XELUN_STORE_URL`, and the `bt-*` folders under `%TEMP%` are now `xelun-*`. Old helper folders are
  still swept; nothing else ever refers to the old names.

- **The plugin keeps its own name.** `bridgetap` (the built-in plugin), `bridgetap.properties` (the
  file the agent reads in the game folder) and the `[BridgeTap]` chat prefix are untouched. They
  are a different component that happens to share the old name, and renaming them would break every
  agent that is already injected.

- **插件页卡片放大。** 卡片最小宽度 232 → 300 px（1180 宽窗口下实为 335），内边距 14 → 18，
  间距 12 → 16。**描述此前从未被渲染**——`renderPluginGrid` 一直没有建过那个节点，网格上只有
  名字和两个客户端图标。现在卡片显示三行描述（这个宽度下一行约 44 字符，真实描述 132–207 字符，
  两行会全部拦腰截断），详情页显示完整描述。禁用卡片的描述单独取一档更亮的墨色，否则父级 0.62
  的透明度会把它压到 4.2:1。

### Fixed

- A cached plugin descriptor from an older build was reused whenever the jar fingerprint matched, so
  fields added by a newer launcher (`javaVersion`, `requires`) read as missing and the dependency
  gate let everything through. The cache now carries a version and is rebuilt when it is stale.

## [2.0.0] - 2026-12-08

### Changed — 插件并入启动器，源码包不再带独立的插件工程

- **The two plugins belong to the launcher.** `BridgeTap` and `chat-commands` ship inside
  `vendor/launcher/` and are seeded into `%LOCALAPPDATA%\Xelun\plugin\` on first launch
  (`src/builtin.rs`); from then on they are ordinary plugins and can be disabled or replaced. This
  release does not change that mechanism — it changes what the **source archive** looks like, so the
  archive finally matches it: the launcher and nothing else.
- **`pack-source.py` no longer packs `BridgeTap-Compat/`, and no longer prunes `vendor/launcher/`.**
  The jars and the injector stopped being rebuildable from the archive the moment the plugin project
  stopped travelling with it, so they now ride along as they are. `.gitattributes` already marks
  `*.jar` and `*.exe` as binary, so committing them costs nothing.
- Version is 2.0.0 rather than 1.1.0 because the archive layout is a breaking change for anyone who
  unpacked 1.x and expected `BridgeTap-Compat/` beside the launcher.
- **`THIRD-PARTY.md` was rewritten from what the build actually links.** It still listed Electron
  45.2.3, electron-builder, Gradle and LWJGL as shipped — none of which are in the Rust launcher.
  What is in it now: the shaded ASM jars, MiSans, the WebView2 loader, and the fourteen Rust crates
  the binary really depends on, each with the license identifier its own manifest declares.
  `licenses/Electron-MIT.txt` is gone; `licenses/Apache-2.0.txt` and `licenses/MIT.txt` were added
  from the crate sources so the texts travel with the code.
- The version still has exactly one source of truth: `Xelun-Launcher-Rust/Cargo.toml`. The three
  places that print it (`App::new`, the stale-version sweep, the portable shell's extract path) all
  read `env!("CARGO_PKG_VERSION")`, and `Cargo.lock`'s own package entry was moved with it.

### Changed — exe 戴上设计好的图标，文件属性也终于有版本

- **The icon was always in the repo and never in the binary.** `assets/icon.ico` (7 sizes, 16–256 px)
  was only ever read as a PNG at runtime, for the window tao opens. That does nothing for the file in
  Explorer, a shortcut, or the taskbar entry before the window exists — those read a resource out of
  the PE, and `build.rs` was `fn main() { }`, so every build shipped the linker's blank sheet.
- **`build.rs` now compiles a resource script with `windres` and links it into both binaries**: the
  portable shell (the file people double-click) and the app inside it (what the taskbar shows). It
  finds the compiler by `WINDERS`, then `x86_64-w64-mingw32-windres`, then `windres`/`llvm-windres`,
  and degrades to a `cargo:warning` rather than failing the build on a machine that has none.
- **The same script carries a version block, generated from `CARGO_PKG_VERSION`.** Explorer's Details
  tab now reads `2.0.0` instead of nothing. Generated rather than written by hand on purpose: a
  hand-written block is a second place to forget to bump, and it would then disagree with the
  launcher's own title bar.
- Verified by parsing the PE resource directory: both exes carry `ICON` ×7, `GROUP_ICON` ×1,
  `VERSION` ×1 with the strings `2.0.0` / `Xelun` / `Xelun Launcher`, and all seven icon
  images are byte-identical to the ones in `assets/icon.ico`.

### Fixed — 内置插件标签显示旧版本号

- **A plugin could read `v2.6.0` while the jar beside it was `1.0.0`, and it never healed.** The
  plugin list shows the descriptor copy (`plugin.json`) that sits next to the jar — opening the zip
  on every listing is what that copy exists to avoid. `builtin::seed` decided whether to refresh a
  built-in plugin purely by comparing the installed jar's version with the shipped one, so once the
  two matched it stopped looking, and a copy left behind by an older build stayed on screen forever.
  On disk everything looked right: ledger `1.0.0`, jar `1.0.0`, label `2.6.0`.
- **The seeding decision now also checks the label.** If the version matches but the descriptor copy
  disagrees with the jar it sits beside — wrong version, or a fingerprint pointing at another file —
  the plugin is reinstalled under the reason `repair`, which rewrites the jar and its copy together.
  `cache_matches` requires both halves: the version *and* `plugins::fingerprint`, because the same
  version gets rebuilt with different contents.
- `seed` was split into `seed_at(exe_dir, root)` so the decision table can be driven against a
  scratch directory. Three tests cover it, including the exact case: first start writes `1.0.0`, an
  older label is planted, the next start reports `repair` and the label reads `1.0.0` again, and the
  start after that changes nothing — a repair must not turn into a rewrite on every launch.
- The built-in plugins' own version is `1.0.0` everywhere and did not need touching: `build.gradle`
  (root and subprojects), the jar filenames, the descriptor inside each jar, and
  `Implementation-Version` in both manifests.

### Fixed — 搭路刻数在 Badlion 上比实际多一或少一

- **The tick counter was derived from `world.getTotalWorldTime()`, and Badlion writes that field from
  two places at once.** `WorldClient.tick()` adds one locally; `SPacketTimeUpdate` overwrites it
  wholesale from the network thread. A server update landing **ahead** of the local counter read as a
  step of two, so one real tick was counted twice — a 9-tick tap reported 10 and got relabelled
  `Hold Speed`. One landing **behind** it was followed by the local increment returning the field to
  the value already seen, which the "same value, skip this one" test swallowed, so a real tick was
  lost — the same 9-tick tap reported 8 and got relabelled `Jump`.
- Field evidence, and the reason it read as a display bug rather than a clock bug: `sinceLastJump`
  came out `5,12,12,11,12,13`. Every `+1` was paid for by a `-1` and the sum was still exact, so the
  run's total time looked plausible while every individual verdict was off by one.
- **`Tracker.onTick` counts its own invocations now.** One call is one game tick, which is what
  `Minecraft.runTick()` is: the game calls it once per tick from inside a loop bounded by
  `Timer.elapsedTicks`, so a frame that catches up calls it twice and both calls really are ticks.
  The world clock is still read, but only to log a drift line (`world clock drift: …`) — it never
  advances the counter. Counting also handles a stall better than the old delta did: a hitch produces
  no calls at all, so it cannot stretch the run's timer.
- **The 20 Hz gate is decided from the injection table, not from a measured interval.** The gate
  exists for a client whose tick hook is a per-frame fallback. A real `runTick` is already at tick
  rate and must not be gated, or real ticks get dropped. The old test — "can the world clock be
  read?" — answered a different question entirely, and switched the gate off on every client that
  could read it.
- The label thresholds themselves were not touched (`12` → 4b Flat, `9` → Tap Speed, `10` → Hold
  Speed). Only the tick count fed into them changed, so Lunar Client's behaviour is untouched.

Verified offline (`bash tests/run.sh`, 324 assertions):

```
[21] a server-rewritten world clock cannot shift a jump's tick count
  后续那一跳是 9 tick                  → 9
  并且标签是 Tap Speed                 → true
  时钟值重复不丢 tick                  → 9
  于是仍是 Tap Speed 而不是 Jump        → true
  时钟往前跳不多算 tick                → 9
  于是不会被改标成 Hold Speed           → false
```

## [1.0.9] - 2026-12-05

### Fixed — 开机自启从来没能登记上

- **Root cause: the logon task needed elevation the launcher does not have.** Autostart was a
  scheduled task created with `/RL HIGHEST`; registering that requires administrator, and the
  launcher runs `asInvoker`. `schtasks` answered `拒绝访问` on every attempt. The setting had already
  been written as `true`, the boot path re-registered with `let _ =` and swallowed the error, so the
  observable state was exactly the report: **the switch reads on, Task Scheduler has no task, nothing
  starts at boot.**
- **It is a per-user `Run` value now** (`HKCU\…\CurrentVersion\Run`, name `Xelun Launcher`,
  command `"<exe>" --autostart`). No elevation, no task scheduler, and it runs in the user's session —
  which is where a tray icon can exist.
- **Re-registered on every launch**, not only when the switch is flipped: a portable exe gets moved,
  and a stale path is a switch that does nothing. Failures are logged (`autostart: …`) instead of
  dropped.
- **The portable registers itself, not the unpacked copy.** Inside a portable package `current_exe()`
  is `app\<version>\Xelun.exe`; registering that would pin the entry to one version and re-launch
  the old build after an update. `XELUN_PORTABLE_PATH` (the shell's own path) wins when it exists.
- **A refused registration now rolls the switch back.** If the OS refuses, the setting is put back to
  `false` and returned with `startupError`, so the toggle flips off in front of the user with a toast
  instead of claiming a feature that is not registered.
- The old scheduled task is deleted on the way (best effort: it may itself need elevation).

Verified on this machine (isolated profile, real HKCU):

```
启动（launchOnStartup=true）  Run 值出现："…\Xelun-Launcher-1.0.9.exe" --autostart
按登录命令启动              进程在、窗口不出现、tray ready、app\1.0.9 解包完成
IPC 关闭 → 值被删除；再打开 → 值回来，无 startupError
清理后                      HKCU Run 无 Xelun 项，计划任务列表无同名任务
```

### Fixed — the reply never reached the chat box on Badlion

- **Same root cause, second half.** Intercepting the line and printing the answer are two different
  lookups. Printing needs `addChatMessage` and a text component with a `(String)` constructor; on
  Badlion those are `a` and `fa`, so the plugin's MCP-name search found nothing, the command ran and
  the chat box stayed empty.
- **Names were the wrong currency.** The first fix published the two *names* and the field log showed
  why that cannot work: `argument type mismatch`, then `ClassCastException`. The player class has
  several one-argument `a` methods, and a component class the plugin loads itself is a different
  `Class` object to the one the method expects — type identity does not travel with a name across two
  loaders.
- **The agent now hands over the call, not the names** (`Hook.offerChatPrinter`): `WorldProbe`
  resolved both ends from live objects and already prints run results into chat on both clients —
  the one proven path in the project. `ChatOut.line` tries `Hook.chatPrint(text)` first and only falls
  back to its MCP search when no printer is installed.

Verified: `bash tests/run.sh` green, with new assertions — printer receives the line, readiness is
queryable, a withdrawn printer claims nothing. In-game check: `chat sink resolved: bew.a`, a command's
reply shows in chat, and `hinted path failed` no longer appears.

### Fixed — 日志页只显示本次会话

- **`agent.log` is rotated at launcher start** (`logtail::reset`). The agent appends forever, so the
  log page's first screenful on the 40th launch was the archive of launches 1–39: a stream whose
  history was the point. Rotation: `agent.log` → `agent.log.1` (one generation kept for support), the
  older generation deleted.
- **Three fallbacks, never a hard failure.** A running game may hold the file without delete sharing:
  then truncate in place; if even that is refused, the follower starts at the current length and the
  page shows only what this run writes.
- **The follower starts at the reset's offset** instead of seeding itself from whatever is on disk, so
  the "history" path cannot undo the reset it just performed.

Measured: a 30-line `agent.log` from a previous run → `agent.log.1` (681 B), page empty on open
(`readLog → 0`), then appending three lines → `readLog` returns exactly those three; the live batch
channel delivered `["LIVE-1…", "LIVE-2…"]` to the page.

### Fixed — chat commands were never intercepted on Badlion

- **Root cause: the hook moved into the plugin and lost the client-specific resolution.** The agent
  finds the chat sink by walking `Minecraft.thePlayer` reflectively; the plugin matched names only
  (`sendChatMessage`, or "class name contains player"). Badlion's Odin flattens `EntityPlayerSP` to
  `bew` and `sendChatMessage` to `e`, so neither rule matched, `transform` returned null every time,
  and the line went through the vanilla dispatcher to the server — which answered "Unknown command".
- **The agent now publishes its answer** (`Hook.offerChatSite` / `chatMethodFor`) and the plugin reads
  it. `Hook` lives in `boot`, which both jars carry; the bootstrap loader keeps one definition, so the
  static field is genuinely shared.
- **The plugin also recognises the shapes by itself** (`ChatSite.pick`): MCP name → `func_71165_d`
  (SRG) → `bew.e` (measured Badlion shape) → the old player-gated structural rule. The last rule stays
  gated so `Display.setTitle` and `GuiIngame.setRecordPlayingMessage` are not hooked.
- **Retransform already covers a running world:** the payload's target signatures include `Lbew;`, so
  injecting mid-game retransforms the chat class and the hook still installs.

Measured: `bash tests/run.sh` — 8 new offline assertions, all green (MCP name, SRG name, `bew.e`,
`bew` with a sibling overload, title setter rejected, another obfuscated class rejected, agent hint
wins, hint does not leak). In-game verification still needs Badlion: `agent.log` should show
`chat: hooked bew.e`.

### Changed — the portable is built under the release name, with a checksum

- **`make-portable.py` now writes `dist/Xelun-Launcher-<version>.exe`** plus
  `Xelun-Launcher-<version>.exe.sha256`. The old `Xelun-Portable-*` name is invisible to every
  user still on the Electron 1.1.0 build: its updater only accepts `/Xelun-(?:Injector|Launcher)-.*\.exe$/i`,
  so a release published under the old name would never reach the people it exists to move.
- **The checksum is part of the artifact, not an afterthought.** 1.1.0 refuses a download it cannot
  verify (`noChecksum`), so publishing without the sidecar breaks exactly the migration path.
- Publishing is now "upload the two files from `dist/`".

Verified against the Electron build's own logic (its `updater.js` from the v1.1.0 tag, run on our
artifact names): version `1.5.19 > 1.1.0` → update offered; `Xelun-Launcher-1.5.19.exe` accepted;
`Xelun-Portable-1.5.19.exe` rejected; trusted URL passes; the generated `.sha256` parses.

### Verified — a 1.1.0 install can be replaced by this build

The Electron updater swaps `PORTABLE_EXECUTABLE_FILE` — the file the user double-clicks — with the
downloaded asset, whatever build it is. Its swap script was reproduced statement for statement and
run with real files:

```
target   115,463,249 B Electron 1.1.0        →  6,956,992 B Rust 1.5.19 (md5 7db4abf9…)
backup   Xelun-Launcher-1.1.0.exe.old    115,463,249 B
result   app\1.5.19 unpacked, window「Xelun · 启动器」up
```

Not exercised: clicking 更新 inside a live 1.1.0 (it is `requireAdministrator`, so it needs a human to
answer UAC) and an actual Release publication.

### Fixed — "自动检查更新" was a switch that nothing read

- **The launch now checks by itself.** `autoUpdateCheck` was stored, painted, and never read: the only
  caller of `runUpdateCheck` was the button beside it, so the switch meant "there is a switch". Boot
  now schedules one check 1.8 s after the window is up, and finds an update → opens the same dialog
  the button does.
- **Silent by design.** A background check that cannot reach GitHub says nothing — a toast about it
  would be a report of the network, not of the app. Direct is tried first, then the mirror, still
  silently. No "checked recently" bookkeeping: one request per launch is nothing, and a timestamp is
  one more state that can go wrong.
- **Both edges are handled.** The tour owns the window on a first launch, so the check is deferred to
  `onDone` instead of shoving a modal over the overlay. Turning the switch **on** in settings asks for
  a check right then, after the write — otherwise it only took effect on the next launch.
- **Auto and manual share the `checkBusy` guard**, so a background check and a button press cannot
  race each other into two dialogs.

Measured:

```
开关开，启动      1.8 s 后弹窗「发现新版本 1.1.0」，无 toast
开关关，启动      不弹；设置里点开开关 → 4 s 内弹窗出现，保存值 autoUpdateCheck=true
```

### Changed — portable packages keep the launcher name

- **"Is this a portable?" is now read from the file, not its name.** Portable packages ship as
  `Xelun-Launcher-x.y.z.exe`, the same shape as the bare launcher they replaced, so a name test
  would either miss every real portable or bless a bare exe. `is_portable_file` reads the last 32
  bytes and looks for the `BTPORT\x01\x00` footer.
- **Asset picking is unchanged in effect**: the release still publishes `Xelun-Launcher-*.exe`,
  which remains the accepted shape; `Xelun-Portable-*` stays as a preference for hand-named tags.
- **The in-place replacement now works under the old name.** Verified: a `Xelun-Launcher-1.5.19.exe`
  that is really a portable replaced the 1.0.9 file the user launched (md5 `88c5…` → `7db4…`) and the
  new version came up.

Measured (9 unit tests pass, including footer-vs-name detection):

```
p.exe md5        88c5ebeabe8d1bc09281c85a5c4b29aa → 7db4abf963fcf3d4151fef8a6e3bb677
app 目录          1.5.19
窗口             Xelun · 启动器
```

### Changed — portable-first asset picking, and the hand-over path

A test build: the version is deliberately below **1.1.0** so the published release counts as an
update, which is what makes the pipeline testable by hand. The code below is what this build
carries, not a rollback of anything.

- **Portable packages are now the preferred asset.** `pick_asset` looks for a portable first and a
  bare `Xelun-Launcher-*` second, and it matches portable names loosely ("portable" anywhere,
  `.exe` at the end) for hand-named variants: `Xelun-Portable-1.5.19.exe`,
  `Xelun_1.5.19_portable.exe` and `Xelun-1.5.19-Portable.exe` all count. The published shape
  stays `Xelun-Launcher-*.exe`, which the launcher branch accepts. The `.exe.sha256` beside any of
  them still fails the suffix test, so the checksum is never downloaded as the build.
- **A portable update also replaces the file the user double-clicks.** The portable shell now hands
  its own path to the app (`XELUN_PORTABLE_PATH`); `apply` copies the downloaded portable over it. That
  file is not the running image — the shell unpacks to `app\<version>` and exits — so it is unlocked
  by the time an update lands. Without this, the desktop exe stays on the old version and offers the
  same update on every launch.
- **Only for portable assets.** A bare launcher asset is confirmed with the update but not written
  over the portable: that would replace a working package with half of one.

Measured (isolated `%APPDATA%`/`%LOCALAPPDATA%`, CDP driving the page):

```
1.0.9 便携包   首启 → app\1.0.9；检查更新直连/镜像均得 1.1.0（asset Xelun-Launcher-1.1.0.exe）
便携自替换     apply 1.5.19 便携包 → p.exe md5 变为 7db4abf9…（与更新包一致）
             app\1.5.19 解包完成，新进程建窗口「Xelun · 启动器」，旧进程退出
单元测试       9 passed（便携/裸启动器挑选、命名宽松匹配、740 判定、商店竞速）
```

## [1.5.19] - 2026-12-05

### Fixed — the update pipeline, tested end to end

Ran the whole thing for real: built a **1.0.9** instance so the published **1.1.0** counted as an
update, then checked, downloaded (115 MB) and installed it.

- **`update:apply` was never wired.** The renderer called it after every download; the host answered
  `not ported yet: update:apply`, which the page turned into "更新失败". Four of the five channels
  were ported and this one was missed — the kind of gap only a real download can find, because the
  check and the download both look perfect.
- **The hand-over raced the single-instance lock.** The new build is started while the old one is
  still alive, so it found the mutex, focused the old window and exited — after which the old one
  exited too, leaving nothing running. The launcher now closes its own mutex handle *before*
  starting the new build, and takes it back if the launch fails.
- **The downloaded build could not find `WebView2Loader.dll`.** The update folder holds one file; a
  launcher loads that DLL from beside itself, so the new build died on a hard-error dialog before
  any window existed. `apply` now copies the loader next to the download when the running build has
  one.
- **`ERROR_ELEVATION_REQUIRED` (740) is handled.** The published 1.1.0 carries a
  `requireAdministrator` manifest; a plain spawn stops with a number. That case goes through the
  shell's `runas` verb, which raises the consent dialog; a refusal is reported and the mutex is
  taken back instead of leaving the running launcher unguarded.

Measured (isolated `%APPDATA%`/`%LOCALAPPDATA%`, CDP driving the page, 1.0.9 build):

```
检查          direct 971 ms → 1.1.0；mirror 同样 1.1.0；notes 1342 字
线路测速      gh-proxy 229 KB/s / chenc 124 / keleyaa 49，三条全可用
下载          115,463,249 B，67 s，进度事件连续，sha256 f5083661… == 官方 .sha256
安装(交接)    旧进程 500 ms 后退出，新进程 1 s 内建窗口，标题「Xelun · 启动器」
             WebView2Loader.dll 自动出现在更新目录
单元测试      5 passed（竞速/镜像/文件名/740 判定）
```

未验证的一步：**真正安装 1.1.0 需要点一次 UAC**。本账号是管理员但令牌被过滤，`runas` 会弹同意框；
测试时刻意没有触发，以免在无人应答时把安全桌面弹窗留在屏幕上。

### Changed — version

This build is **1.5.19**; the 1.0.9 binary used for the test was built into a separate target
directory and never entered `dist/`.

## [1.5.18] - 2026-12-05

### Added — a plugin store behind a button

- **「插件商店」 sits first in the plugin toolbar** and opens a second-level page: back and refresh in
  the bar, one card per catalogue entry below (name, version, description, author, install). The
  Plugins tab stays lit while inside it, exactly like a plugin's settings page.
- **The catalogue is parsed by rule, not by schema.** `plugins.json` is hand-edited, so the same
  three facts turn up as `name` / `title`, `description` / `intro`, `url` / `downloadUrl` / `href`…
  A strict struct would reject a file a browser renders perfectly, and the failure would look like
  "the store is empty". Rows without a name are skipped; rows without a link still show, with the
  button stopped ("暂无下载地址").
- **Install downloads to `%TEMP%` and goes through the ordinary importer**, so a store install and a
  dragged jar are the same ten lines of filesystem work. The confirm card is skipped on purpose: the
  card already shows what is about to be installed.
- **Four states, four sentences**: loading, list, empty ("商店里还没有插件"), and error. The error
  splits in two — a placeholder catalogue says 「商店数据还没准备好」 and shows what the repository
  actually returned (`test`), while a dead network says 「无法读取插件商店」 with the failing URL.
  Telling someone to check their connection when the file is still `test` sends them the wrong way.
- **Three routes, raced in parallel.** Direct GitHub, then `gh-proxy.org` and `ghp.keleyaa.com` (the
  same two the updater ships). Sequential would be kinder to the proxies but wrong here: a reset
  does not return as an error, it hangs until the 10 s connect timeout — three routes in a row would
  be half a minute of "正在获取".

### Fixed — HTTPS now goes through Schannel

- **`ureq` switched from rustls to `native-tls`.** Measured on this machine: the same raw URL answered
  `curl` in 200 ms and, minutes later, every direct route was reset (`os error 10054`) while the two
  proxies kept answering `200 test`. rustls' handshake fingerprint is what gets reset; Schannel is
  what the system and every browser already use. The update checker shares the new stack (`src/net.rs`)
  and still answers `ok:true`.
- Side effect: the portable exe lost ~500 KB — the bundled root certificates are gone.

Measured (isolated `%APPDATA%`/`%LOCALAPPDATA%`, CDP driving the page, a local catalogue server with
four entries and two real jars):

```
入口        工具栏三个按钮：插件商店 / 打开目录 / 导入插件
目录        4 张卡；别名 title/intro/downloadUrl 全部命中；无链接的两张按钮停住
安装        Chat Commands → 下载 → 导入 → 「✓ 已安装 Chat Commands」→ 卡片变「已安装」
            Xelun Agent 同样成功；返回插件页，网格里已经出现新装的插件
坏 jar      hud 包（无 plugin.json）→「导入的插件不符合插件开发规范！」
占位符      sample=test → 「商店数据还没准备好」+ 等宽块显示 test
断网        →「无法读取插件商店」+ 具体 URL 与错误
空目录      →「商店里还没有插件」
英文        Plugin store / Back / Refresh / Nothing in the store yet
便携包      1.5.18 首启完成引导 → 商店 → 安装成功，插件目录出现 chat-commands
单元测试    race 取先到的成功线路 / 全失败 / 只对 GitHub 加镜像 / 只接受 .jar（4 passed）
```

## [1.5.17] - 2026-12-04

### Fixed — the skip link sat under the window controls

- **"跳过" moved below the title bar.** Since the overlay went edge to edge it had been anchored 8px
  from the top, which put it in the same strip as the theme button and `✕` — covered, and in places
  unclickable. It now starts at 56px, so it reads as part of the tour instead of as chrome. Measured:
  skip rect `y=56…86`, window controls `y=8…38`, and the hit test at the skip centre returns the skip
  button itself.

### Changed — the settings step says less

- **Three second lines removed**: under 界面语言 ("当前：zh-CN"), under 开机自启, and under the wait
  row. The controls already show their own state — a column of grey sentences under a list of
  switches was telling people what they could see.
- **Two labels renamed**: 自动注入 → 扫到进程后自动启动, 等待时长 → 自动启动等待时长. The old pair
  only made sense as a title plus a subtitle; with the subtitle gone the label has to carry the whole
  meaning.

### Changed — importing is closed during the tour

- **Drops and the import path are inert while the tour is up.** It covers the window completely, so a
  jar dragged at a first-time user would have flashed the drop frame, opened the confirm card behind
  the overlay, and installed into a page nobody could see. `setDragDropEnabled(false)` runs before the
  overlay paints; `onDone` reopens it unconditionally, so both finishing and skipping restore it — and
  a failed settings write cannot leave drag-and-drop dead until restart. Events are still
  `preventDefault`ed while closed, so the window never navigates to the dropped file.

Measured (isolated `%APPDATA%`/`%LOCALAPPDATA%`, CDP driving the page):

```
跳过位置      y=56…86；窗口按钮 y=8…38；命中测试首位是 BUTTON.onboard__skip
设置页       五行 label 无 hint：外观主题/界面语言/开机自启/扫到进程后自动启动/自动启动等待时长
英文          五个标签单行不换行，与控件间距 163–332px
引导中拖入     投放框不出现、无 toast、插件列表不变
跳过后拖入     确认框 → 隐藏 → 切插件页 → 「导入的插件不符合插件开发规范！」
完成引导后     同上，toast 正常；onboardingDone=true
便携包 1.5.17  同一条链路复现，插件播种正常
```

## [1.5.16] - 2026-12-04

### Changed — the tour owns the whole window, and its second step is a settings screen

- **The overlay covers the window edge to edge.** It used to start below the title bar, which left a
  strip of the launcher's own chrome showing above a full-screen-looking page. Now it is `inset: 0`;
  the brand block fades out for the duration and only the four window controls stay on top — a
  frameless window whose close button is hidden is a window you cannot get rid of. Dragging still
  works: the bar is still there, its left half just has nothing to say.
- **The logo tile is the same in both themes.** It used to be the inverse of the accent colour, so on
  a light background it was a black tile with a white mark — a hole punched in the page. It is now the
  white tile with the ink mark that the title bar already uses, hairline and soft drop included.
- **The second step is no longer just a language picker.** It is an inset grouped list with the four
  things a first install actually needs: appearance (system / light / dark), language, launch at
  logon, auto-inject and its wait time. Every choice applies at once and is written through on the
  spot — a tour abandoned halfway still leaves the launcher in the state the user last saw. The wait
  row dims while auto-inject is off.
- **Skipping asks first.** `Esc` and the corner link both open the confirm dialog; cancelling puts the
  tour back exactly where it was.
- **Copy changes**: the welcome line is now "为 Lunar Client 和 Badlion Client 设计的插件加载工具";
  the features step lost its paragraph, its drag line is down to one clause, its inject line ends
  with "插件即可加载进游戏", and "就地调整位置" became "未来可期的插件生态" with a shopping-bag icon;
  the ready step lost its tip line.

Measured (isolated `%APPDATA%`/`%LOCALAPPDATA%`, CDP driving the page):

```
浅色主题       logo rgb(255,255,255) + rgb(10,10,10) 线条，与标题栏标志一致
覆盖         #onboard rect = 0,0,1182,762；标题栏 brand opacity 0；只剩四个控制按钮
设置页       五行：主题/语言/自启/自动注入/等待时长；开关关闭时等待行 is-disabled
自动注入开     aria-checked true，等待行解除禁用，+5 两次 → 20s→25s，落盘 autoInject=true/25
切 English    标题、五行标签、hint、分段、三个按钮全部跟随；等待读数变 25s
跳过          弹「跳过引导？」→ 取消 → 仍停在当前步骤；确认 → 淡出并写 onboardingDone
完成          settings.json onboardingDone=true；重启不再出现
```

## [1.5.15] - 2026-12-03

### Added — a first-run tour, in the iOS idiom

- **Four steps**: welcome → language → what the launcher does → ready. Large title, one paragraph,
  capsule buttons, page-control dots, and enough whitespace that nothing competes.
- **Transitions are one vocabulary, not four effects.** The outgoing step fades while sliding a short
  distance and losing a hair of scale; the incoming step arrives from the opposite edge with the same
  fade. Both ride the long ease-out tail iOS uses for a push (`cubic-bezier(.32,.72,0,1)`, 380/520 ms);
  going back is the same pair with the directions swapped. Measured mid-transition: outgoing
  `opacity .47, translateX -17px, scale .986`, incoming `opacity .53, translateX +17px, scale .992`.
- **Language can be changed inside the tour, without a reload.** A reload would drop the user back on
  step one and read as a bug, so the tour re-inits the dictionary in place and repaints everything it
  owns — including its own Back/Skip labels, which `applyStatic` would otherwise leave in the old
  language after the first pass.
- **It knows who has already seen it.** `onboardingDone` lives in `settings.json`; an existing file
  that predates the field belongs to someone already using the launcher, so absence reads as "done".
  Only a missing file (a genuinely new install) shows the tour. A tour abandoned halfway leaves the
  field `false`, so it comes back — the difference between "old user" and "did not finish".
- **Skip any time**, `Esc` skips, `Enter`/`→` advance, `←` goes back. Finishing fades the overlay out
  while it grows a hair, and the launcher underneath comes forward from `scale(.992)`.
- **Started early on purpose**: a cheap settings probe right after the language is up puts the
  overlay on screen before the device scan paints a half-built launcher behind it. The end of boot
  retries with the settings it fetches anyway, and a guard makes the second attempt a no-op.
- `prefers-reduced-motion` collapses every duration to 1 ms.

Measured (isolated `%APPDATA%`/`%LOCALAPPDATA%`, CDP driving the page):

```
全新环境     welcome 首屏；4 个 dot，第 1 个激活；跳过可见、上一步隐藏
语言页       三张卡片同一行（157px 等宽），跟随系统高亮，副标题「当前：zh-CN」
切到 English  标题/正文/按钮全部英文，Back/Skip 同步；页头变 "Pick a client"
前进/返回     features ↔ language 双向正常，旧节点在 700 ms 后移除
完成          按钮「进入启动器」→ 遮罩淡出 → settings.json onboardingDone=true
重启          不再出现
老用户        已有 settings.json 无该字段 → 不打扰
中途退出      onboardingDone=false → 再次启动仍会引导
跳过          before=false → after=true，遮罩隐藏
```

## [1.5.14] - 2026-12-03

### Changed — the drag raise is a single lift, not a period of being on top

- **1.5.13 held the window topmost for the whole drag.** That made it visible, but it also covered the
  window the file was coming from for as long as the drag lasted, and any drag that never reported an
  end left the launcher pinned over everything until its 60 s watchdog.
- **Now it is one lift.** On the first `dragenter` the host runs two `SetWindowPos` calls back to
  back — into the topmost band, straight back out — with no delay and no state to undo. The window
  ends up the frontmost *ordinary* window: visible during the drag, still coverable by other topmost
  windows, and back to normal the moment the calls return.
- Everything that existed only to end the old state is gone: the `window:topmost` on/off channel, the
  controller's `setTopmost` dependency and `onTop` field, and the 60 s watchdog timer.

Measured (window covered by Chrome before the drag):

```
抬升前   launcher=covered-by: … - Google Chrome
拖入     launcher=frontmost
        exstyle 0x40110 — WS_EX_TOPMOST 未置位（没有被留在置顶层）
便携包 1.5.14 同一条链路复现
```

## [1.5.13] - 2026-12-03

### Changed — the credits page holds still, and a dragged-over window comes to the front

- **Nothing on the about page drags any more.** Both portraits and all five link buttons are
  decoration and navigation, but Chromium happily starts a native image/anchor drag on them and lifts
  a ghost thumbnail off the card, leaving it looking picked up. Three layers, because one is not
  enough across the elements involved: `draggable="false"` on the images, `-webkit-user-drag: none`
  + `user-select: none` on `.about-avatar` / `.about-link`, and a `dragstart` guard on the view.
- **A file dragged over the launcher raises the window until the drag ends.** The window is usually
  half covered by the very window the file is coming from, so the drop frame, the page it switches
  to and the confirmation card were all behind something else. `window:topmost` →
  `SetWindowPos(HWND_TOPMOST, SWP_NOACTIVATE)` on the first `dragenter`, and back to
  `HWND_NOTOPMOST` on `drop`, on `dragleave`, on a stale drag, or after 60 s with no events at all.
  `SWP_NOACTIVATE` matters: a drag must not take focus from the window it started in, or some source
  applications cancel it.
- The controller owns that lifetime (`setTopmost` is an injected dependency), so the opening and the
  closing of the window live in the same state machine that already knows whether a drag is real.

Measured (window extended style read with `GetWindowLongPtr(GWL_EXSTYLE)`):

```
关于页        img draggable=false，-webkit-user-drag=none，5 个链接 dragstart 均 defaultPrevented
拖入          exstyle 0x40110 → 0x40118（WS_EX_TOPMOST 置位）
松开 / 拖出    0x40118 → 0x40110
便携包 1.5.13  同一条链路在解压后的实例上复现
```

## [1.5.12] - 2026-12-03

### Changed — import feedback is a toast, and the toolbar carries one standing hint

- **`支持拖拽导入` sits on the left of the plugin toolbar.** It is the only permanent sentence on that
  page; the row used to hold nothing but two right-aligned buttons.
- **The result line under the toolbar is gone.** Install outcomes, "only .jar files", "busy", failures
  — all of them are toasts now, bottom-right, the same component the rest of the app uses. The old
  line was written by `showImportNote` and wiped by `loadPlugins`' own redraw on the very next frame.
- **A jar that is not a plugin now says so.** Dropping or picking a `.jar` whose descriptor cannot be
  read produces 「导入的插件不符合插件开发规范！」 instead of silence.
  - The silence had a cause: `importErrorText` was called from three places and **defined nowhere**.
    The inspect failure threw `ReferenceError` inside an async handler, so nothing was shown at all.
    It exists now and maps each host error to one of the sentences the user can act on.

Measured (isolated `%LOCALAPPDATA%`, CDP driving the page):

```
工具栏       "支持拖拽导入" x=73，两个按钮 x=969，同一行；#pluginNote 已不存在
拖入空 zip   toast「! 导入的插件不符合插件开发规范！」（右下、红色竖条）
拖入 txt     toast「! 只能安装 .jar 插件文件」
拖入合法 jar 确认框「Chat Commands v1.0.0 … 将被替换」→ toast「✓ 插件已导入」
便携包       1.5.12 首次运行：两个插件播种正常，hint 与 toast 都走新代码
```

## [1.5.11] - 2026-12-03

### Added — the two plugins ship with the launcher

- **Xelun and Chat Commands are now part of the package.** A first launch copies both jars out of
  `vendor\launcher` into `%LOCALAPPDATA%\Xelun\plugin\<id>\` before anything reads that folder —
  the plugin page, the injector's `*.jar` scan, and the "does this have settings" question all look
  there. Nobody has to drag a jar in to get a working overlay any more.
- **Both plugins are version 1.0.0.** They are the version a first-time user sees on the card, so the
  line restarts at 1.0.0 instead of continuing the agent's 2.x numbering. `build.gradle` is the single
  source of truth; `processResources` now declares the expanded version as an input, because without
  it a version bump rebuilt the jar with the *old* number baked into `plugin.json` and said nothing.
- **`plugin\.builtin.json` is the ledger.** It records the version this launcher last wrote per id,
  which is what separates "follow the launcher" from "the user has their own build":
  - never seeded → copy (this is also how a 2.6.0 install migrates)
  - seeded, installed version still ours → replace when the built-in version changes
  - seeded, then deleted → stays deleted
  - seeded, but the installed version is not ours → leave it alone
  The user's `enabled` switch survives every one of those paths, including a version bump.
- The copy removes stale jars from the folder first: the injector takes the first `*.jar` it finds, so
  a leftover 2.6.0 beside a fresh 1.0.0 would decide by directory listing which build reaches the game.

Measured:

```
便携包首次运行（干净 %LOCALAPPDATA%）
  解压      app\1.5.11\ 含 vendor\launcher 三个 jar + inject.exe
  播种      bridgetap 1.0.0 / chat-commands 1.0.0，state.json enabled=true
  插件页    两张卡片，均显示 v1.0.0；详情页 eyebrow "Xelun · v1.0.0"
  inject.exe --plugins → count=2，两个 entry 正确

2.6.0 旧安装 + 两个插件都被禁用
  迁移      reason=migrate，两个 jar 换成 1.0.0，state.json 原样保留（仍为 disabled）

用户把 bridgetap 换回自己的 2.6.0、删掉 chat-commands
  再启动    bridgetap 原样保留（不覆盖用户构建），chat-commands 没有复活
```

## [1.5.10] - 2026-12-02

### Fixed — the log page showed only the injector's two lines

- **The agent's own log never reached the page.** The panel is fed by a stream (`{kind:"output",
  payload:{stream,line}}`), and the only producer was `inject.exe`'s stdout — `agent: <jar>` and
  `OK payload loaded at 0x…`. Everything the agent and the plugins write goes to
  `%LOCALAPPDATA%\Xelun\agent.log`, a file nobody followed. The Electron build had a tailer for
  exactly this; the Rust port did not, so the panel showed an injection that appeared to say nothing.
  A follower thread (`src/logtail.rs`) now reads that file, remembers its offset, resets when the
  file shrinks or reappears, and pushes new lines as they land.
- **History on open.** Opening the page (or reloading it, which empties the page's buffer) now reads
  the file's tail through the existing `log:read` channel, so the panel shows the session that is
  already running instead of an empty box. Lines that arrive while that read is in flight are
  appended rather than overwritten.
- **Batches, not a line per message.** The first cut sent one message per line and a burst arrived out
  of order — three appended lines reached the page as 2-3-1. The follower now sends one message per
  tick carrying the whole batch, which is also one script evaluation instead of N.
- Nothing else moved: the write path, the atomic rename, the path re-learning, the glass and the
  panel's own styling are untouched.

Measured against the live `agent.log` (258 KB):

```
打开日志页      800 行（尾部），首行 [BridgeTap] jump t=263 …
追加 Y1/Y2/Y3   到达顺序 Y1 → Y2 → Y3
追加 40 行突发  40 行全到，编号 1…40 严格连续，无丢失
```

## [1.5.9] - 2026-12-02

### Changed — the adjustment panel is glass too

- While the stick is being dragged the window is transparent, and until now the panel sat on it as a
  solid card — a dark box floating on the game. The card, the stick well, the preview and the two
  value rows now go translucent with it, so the panel reads as one pane of smoked glass: the game is
  visible through it at roughly a fifth, and the title, the percentages and the buttons keep full
  contrast because only the backgrounds lost opacity.
- Density is one number per surface, not a wash: card `62 %`, stick well `60 %`, preview `58 %`,
  value rows `60 %`. The knob keeps its solid ink — it is the thing under the pointer.
- Colours are mixed from the theme's own tokens (`color-mix(in srgb, var(--surface) 62%,
  transparent)`), so the light theme gets white glass with dark text instead of a dark slab. Checked
  both ways: dark → `srgb(0.078 …) / 0.62` with white text, light → `srgb(1 1 1) / 0.62` with
  `rgb(10,10,10)` text.
- No `backdrop-filter` on the card: the page behind it is already empty in this state, so a blur would
  have nothing to sample and would only cost a composite pass while the pointer moves.
- Nothing outside `html.is-glass` changed — the opaque panel, the glass window, the drag, the writes
  and the 1.5.8 path/atomic-write fixes are untouched.

## [1.5.8] - 2026-12-02

### Fixed — the HUD jumped to the top-left mid-drag, the background plate came back, and after a game restart nothing synced

- **The config file is now replaced, not truncated.** `write_mod` used `fs::write`, which opens with
  `O_TRUNC` and fills afterwards. The agent polls this file every 8 ms while the stick is being
  dragged and reloads whenever its stamp (`lastModified * 31 + length`) changes — so it can read the
  file in the moment it is **empty**. An empty file means: `hudXPercent` falls back to `1.6`,
  `hudYPercent` to `2.8` (the top-left corner, the jump), `backgroundEnabled` to `true` (the plate),
  and — because `configRevision` is missing — `legacy = true`, which makes the agent
  **`save()` those defaults back to disk**. That is why the plate stayed on while the settings page
  still showed it off: the page was showing what it had read before the click, the game was drawing
  the defaults. The write is now a sibling `.injector.tmp` plus a rename (the same pair the Electron
  build used), which is atomic on NTFS: the agent only ever sees a complete file.
- **The client config path is re-learned when the agent log moves.** The path was learned once at
  start-up, and the launcher starts a second or two *before* the client — so the newest line it could
  see belonged to the **previous** client. A vanilla session leaves
  `…\.minecraft\config\bridgetap.properties` behind; the next Lunar session reads
  `…\Lunar Client\config\bridgetap.properties`; the cached path kept pointing at the file nobody was
  reading. `mod_file()` now re-checks on every call, keyed on the log's size + mtime (one stat, one
  96 KB read only when the log actually changed), and only accepts lines the agent itself wrote —
  `[autoswitch] … config=…\autoswitch\config.properties` was another way to pick the wrong file.
- **No more invented paths.** With nothing learned, the *newest existing* candidate wins instead of the
  first entry of a fixed list. That is how `…\.minecraft\config\bridgetap.properties` got created on a
  machine that only runs Lunar.
- Plugin settings (`write_config`) go through the same atomic write — it writes the same client file
  for the built-in plugin, so it had the same exposure.

Verified in an isolated `%APPDATA%`/`%LOCALAPPDATA%` with a fake `agent.log`:

```
启动时日志尾行 = .minecraft   → settings:read.path = …\.minecraft\config\bridgetap.properties
追加一行 Lunar 路径后重读      → …\Lunar Client\config\bridgetap.properties   （不重启，自动改口）
拖拽一次                      → hudXPercent=48.7 hudYPercent=31.8 hudStickUntil=<now+tail>
目录内容                      → 只有 bridgetap.properties，没有残留 .injector.tmp
按 agent 节奏读 84,610 次     → legacy/缺键读取 0 次
```

## [1.5.7] - 2026-12-02

### Fixed — the HUD stick could not save, dimmed instead of turning to glass, and lost its decimal

- **Dragging the stick now persists.** The page writes position *and* an epoch-ms lease
  (`hudStickUntil`) in one call so the agent can poll fast while the finger is moving. The Rust port
  validated every key against the settings table, found `hudStickUntil` missing from it, and answered
  `unknown key: hudStickUntil` — which aborted the whole batch, so the position never reached the disk
  either, and the page showed the red toast in the screenshot. `state::write_mod` now knows the lease
  keys: they are written verbatim (clamped to now + 60 s, the same ceiling the agent applies) and are
  never defaulted, so a normal save cannot re-create them. Unknown keys are skipped and reported in
  `ignored` instead of failing the batch — the Electron build did the same thing for the same reason.
- **The window turns to glass while dragging, instead of dimming.** The port had replaced Electron's
  `setOpacity` with the page's own CSS opacity, which fades the page against the window's *own*
  backdrop — a dimmed launcher, not the game behind it. `LWA_ALPHA` cannot fix that here: WebView2
  composites through DirectComposition, so a layered window's alpha never reaches those pixels
  (measured: `WS_EX_LAYERED` set, alpha 1, screenshot unchanged). What does work is three things
  together: the WebView2 controller gets a transparent background
  (`WebViewBuilder::with_transparent`), the window's background brush is detached and an accent policy
  (`ACCENT_ENABLE_TRANSPARENTGRADIENT`) paints the surface translucent, and the page drops its shell,
  stage and content column (`html.is-glass`) so only the panel is left. The panel keeps its own
  background and the scrim loses its blur, so the numbers stay readable while the game shows through.
  Tint: `0x73000000` (45 %). Restoring is a tint of `0xFF000000`, not a policy teardown — clearing the
  accent left the window stuck translucent.
- **HUD percentage boxes keep one decimal.** `numberControl` rounded every value with `Math.round`,
  which turned the joystick's `0.6 %` into `0`. It now snaps to the field's declared `step` and formats
  with that step's decimals: `12.36 → 12.4`, `61.04 → 61.0`, `3.14159 → 3.1`. Integer rows (step 1)
  are unchanged, and `hudScale` is a slider and never touched this path.

Verified on a real build, isolated `%APPDATA%`/`%LOCALAPPDATA%` with a fixture client config:

```
拖动摇杆   reads 43.4% → 38.0%     glass=true → false
落盘       hudXPercent=38  hudYPercent=9.4  hudStickUntil=<now+tail>
提示       无（toast 列表为空）
空格子     12.36→12.4  61.04→61.0  0.04→0.0  99.99→100.0  3.14159→3.1
玻璃态     面板不透明；面板外可见背后的资源管理器窗口（图标与文字可辨）
还原       松手后面板外的像素回到 (4,4,4)，窗口重新不透明
冷启动     61 次采样最大亮度 13（无白闪）
```

## [1.5.6] - 2026-12-02

### Fixed — the window behaved like a decorated one

Three window-level defects, all of them older than the Rust port and all of them outside the page.

- **No more 1 px outline around the window.** Windows 11 composites a frame around every top-level
  window; the frame is DWM's, so nothing in the window's styles could turn it off.
  `DwmSetWindowAttribute(DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE)` — `0xFFFFFFFE`, "do not draw this
  part" — is now applied right after the window is created and centred. Measured against 1.5.5 at the
  same desktop: 1.5.5 shows a solid `#343434` line on all four edges, 1.5.6 shows none.
- **Right-click no longer opens Chromium's menu.** The page had no `contextmenu` handler, so WebView2
  drew its own (Back / Refresh / Save as / Print / More tools) over the launcher's own layout. The
  webview is now built with `with_default_context_menus(false)`.
- **A single click on an unfocused title bar no longer maximises.** Root cause was not the window
  procedure's double-click handling, as the first attempt assumed: wry turns on WebView2's non-client
  region support (`ICoreWebView2Settings9::SetIsNonClientRegionSupportEnabled`), which turns
  `-webkit-app-region: drag` into *real* caption clicks (`WM_NCLBUTTONDOWN` + `HTCAPTION`) on the host
  window. A caption click inside the double-click interval of the click that just activated the window
  is read by `DefWindowProc` as the second half of a double click, so the window maximised on the
  first click. `WM_SYSCOMMAND` + `SC_MOVE` is no escape either — user32 sends the same caption click
  once the move loop starts (confirmed from a `XELUN_MSGLOG` trace: exactly one `WM_NCLBUTTONDOWN`,
  `wParam=2`, and the window zoomed). The caption region is therefore gone: `layout.css` no longer
  declares `-webkit-app-region: drag`, and the drag is done by the page — `bridge.js` follows the
  pointer, scales CSS pixels to physical pixels with `devicePixelRatio`, and the host moves the window
  by the same delta (`window:drag-start` / `-move` / `-end`). Dragging a maximised window still
  restores it, keeping the grab point's horizontal ratio. "Double click = maximise" now has exactly
  one owner, the page's `dblclick` handler.
- Verified on a real build, with the window unfocused behind a second window: 1.5.5 → single click
  maximises (`zoomed=True`), 1.5.6 → stays restored and only takes focus; double click still
  maximises; drag tracks the pointer 1:1 (`689,315` → `609,355` for a `-80,+40` pointer path).
- Other mouse bindings are untouched: the three window buttons still go through `window:control`, the
  tab bar and cards still receive their own clicks, and `.titlebar__actions` remains excluded from the
  drag.

## [1.5.5] - 2026-12-02

### Fixed — the built-in plugin's settings belong to the client, not to the plugin folder

- **`bridgetap` now reads and writes `…\.minecraft\config\bridgetap.properties`** — the file the agent
  actually loads. 1.5.4 gave it the right field table but still pointed the path at
  `plugin\bridgetap\config.properties`, which produced a file the page was happy with and the game
  never opened. Every other plugin keeps its own `plugin\<id>\config.properties`.
- Writes to the client file use the same serializer the settings page uses, so both pages leave the
  same file in the same shape.
- **No client installed?** Reading still answers with the 27 defaults (`reason: "missing"`), but writing
  is refused with `the client's bridgetap.properties was not found` instead of creating a
  `.minecraft\config` directory out of nothing — the same answer `write_mod` gives when it has no path.

## [1.5.4] - 2026-12-02

### Fixed — the built-in plugin lost its settings page

- **`com.bridger.compat.agent.Bootstrap` did not get Xelun's field table.** The Rust port kept the
  entry check (`bridgeTap`) and `hasConfig`, but resolved the field list straight from the descriptor —
  and the built-in jar declares no `settings`, because its ~27 controls ship inside the launcher
  (`assets/fields.json`). The page therefore said "this plugin declares no settings" while the controls
  were in the binary. `plugins::fields_of` now mirrors the original branch: entry class → built-in
  table, everything else → the plugin's own declaration.
- **Writes to a plugin now validate like the built-in page**: `state::coerce` (text capped, switches as
  booleans, selects limited to declared options, numbers clamped and stepped) instead of a plain
  stringification, and every declared default is laid down before the patch so the file is complete on
  first write. A rejected value returns `{ok:false, error}` and writes nothing.
- `readPluginSettings` also answers `id`, `bridgeTap` and `reason` (`no-fields` / `missing` / `ok`),
  the same shape the Electron build returned.

## [1.5.3] - 2026-12-02

### Fixed — the client list was always empty

- **The scan worked; the answer had nobody to reach.** The renderer never scans on its own — it paints
  whatever arrives as an `app:event` with kind `targets`, and the Electron main process was the one
  polling. The Rust port only ever computed the list on request and dropped it into a return value, so
  `state.targets` stayed empty and the window said "no client found" while Badlion was sitting right
  there. `main.rs` now runs a 2.5 s scan loop and pushes the event when the list changes.
- **`inject:list-targets` returned the wrong shape.** `runScan()` reads the return value as an array
  (`Array.isArray(targets)`) to pick its polling cadence; the port returned `{targets, ok}`, so the
  cadence logic never saw a target. The channel now answers with a bare array *and* pushes the event —
  two audiences, two shapes.

## [1.5.2] - 2026-12-02

### Fixed — plugin import, About links, the mod-config button, and uninstall

- **"导入插件" did nothing.** The button calls `importPlugin()` with no argument; Electron answered that
  with the Open dialog, the Rust port answered it with a failed import nobody displayed. `plugin:import`
  with an empty path now opens `GetOpenFileNameW` (filtered to `.jar`) and returns `{cancelled:true}`
  when dismissed.
- **A dropped `.jar` was rejected as "not a .jar".** WebView2 gives the page no absolute path for a
  dropped file — `File.path` was an Electron extension — so the drag path saw an empty string. Drops
  now go through the bytes: `FileReader` → base64 → `plugin:stage-bytes` parks the file in
  `%TEMP%\xelun-drop-<pid>` → the ordinary inspect → confirm → install sequence runs on the
  returned path, so both entry points behave the same.
- **The install confirmation never appeared.** `plugin:inspect` answered `{ok, jar}` while the dialog
  reads `info.name/version/clients/size/replaces/installedVersion`; the missing object threw inside the
  page's import function, which is why the button looked dead even when it had a path.
- **"模组配置" did nothing.** It passed the *file* (`…\config\bridgetap.properties`) to `ShellExecuteW
  open`, and an unassociated `.properties` has no handler. It now selects the file in Explorer
  (`explorer /select,`) and falls back to opening its folder.
- **About-page links opened inside the launcher.** A `target="_blank"` link became a WebView2 new-window
  request. Navigation is now restricted to the loopback origin; everything else goes to
  `ShellExecuteW open` — the system browser.
- **Uninstall left `%LOCALAPPDATA%\Xelun` behind.** Three causes stacked: the deferred `cmd` line
  lost its quotes to C-runtime escaping (`rmdir` got a bogus path and deleted nothing, silently); the
  helper inherited the extracted folder as its working directory, and Windows refuses to remove any
  process's current directory; and the helper copy had no `WebView2Loader.dll` beside it, so it put up
  an invisible "missing DLL" dialog and sat there. The helper is now a copy in
  `%TEMP%\xelun-cleanup-<pid>\` with the DLL and a TEMP working directory, it polls for the parent to
  exit, and it retries the whole tree for three minutes (clearing read-only attributes on the way).
- **Old version folders are swept on start** (`app\*` except the running version), matching the
  Electron launcher's behaviour.

## [1.5.1] - 2026-12-02

### Fixed — the white flash on start, and where the window lands

- **No white flash.** The window used to be visible from the moment it was created, while WebView2 still
  had nothing to draw — and its default background is pure white. Three layers now carry the theme's own
  background (`--bg`) instead: the native window, the WebView2 controller, and `data-theme` written at
  document start so the first stylesheet resolves in the right scheme. The window is created hidden and
  revealed once the page reports it finished loading.
- **Centred on start.** `center_on_work_area()` reads the primary monitor's work area through
  `GetMonitorInfoW` and places the window by physical pixels, so a taskbar on any edge, a secondary
  display or a 150% scale factor all land in the middle. Windows larger than the work area pin to its
  top-left corner instead of being pushed off-screen.
- Stage timings are now in `launcher.log` (`boot: window created at 135 ms`, `boot: page loaded at
  1126 ms`), because "startup feels slow" is not something anyone can act on.

## [1.5.0] - 2026-12-02

### Changed — the launcher is Rust now, and Electron is gone

`Xelun-Launcher/` (Electron 45) was replaced by `Xelun-Launcher-Rust/`. The renderer did not
change: the same HTML/CSS/JS and the same `i18n/` are embedded in the new binary, so the window, the
five tabs, the settings rows and the plugin cards are byte-for-byte the interface people already know.

- **No Electron runtime.** 115 MB portable exe → **7.3 MB** native binary; no `node_modules`, no
  Chromium, no asar, no `npm install`. WebView2 (already on Windows 10/11) draws the same page.
- **Packaging** comes in two shapes: a folder (plus zip) with `Xelun.exe`, `WebView2Loader.dll`
  and `vendor/launcher/`, and a **portable single exe** that unpacks itself to
  `%LOCALAPPDATA%\Xelun\app\<version>` on first run and reuses that copy afterwards — the same
  path the Electron portable shell used. Nothing is installed, nothing is written to the registry.
- **No console window.** Both binaries are built with `windows_subsystem = "windows"`; the PE
  subsystem field went from 3 (console) to 2 (GUI), so starting the launcher no longer opens a black
  frame behind the window.
- **GPU fallback removed.** `graphics-level.json`, the hardware/software/safe ladder and
  `disableHardwareAcceleration` are gone from both builds; WebView2 already isolates a crashed page
  process, and the ladder never fired on real machines.
- **Plugin import no longer reports progress.** A plugin is a few hundred KB — the bar finished before
  it painted. The result is now one small line under the toolbar (`插件已导入` / the error), and the
  success toast that used to cover the list is gone.
- Ported in Rust: window/chrome, device scan, injection, settings (launcher + mod), plugins with
  per-plugin config, theme, i18n (still overridable from `i18n/` next to the exe), tray, single
  instance, logon task, update check/mirror/download/apply, log export, uninstall, Rich Presence.
- Alternative implementations where Electron's API had no direct equivalent (window opacity, tray menu,
  single-instance hand-off, save dialog) are listed with their trade-offs in
  `Xelun-Launcher-Rust/docs/RUST-REWRITE.md` §4.

## [1.4.11-preview] - 2026-12-01

### Changed — Discord settings collapse to one switch; the application id is compiled in

The settings page had three rows for one feature. Now it has one.

- **Removed:** the `Discord 应用 ID` row, the `Rich Presence 资产图` row, and the one-line hint under the
  switch. The two config keys (`discordClientId`, `discordAssetKey`) and their defaults are gone with
  them, plus seven locale keys. `APP_SCHEMA` goes 2 → 3 and the migration deletes every remaining
  `discord*` key except the switch — written as a prefix scan rather than by name, so the retired
  names do not survive inside the code that removes them.
- **Added:** `DEFAULT_CLIENT_ID` in `rich-presence.js`. It is an identifier, not a credential —
  Discord's handshake carries it in plaintext over a local pipe, and Rich Presence has no discovery
  mechanism or anonymous mode, so there is nothing a runtime lookup could find. A sidecar file,
  environment variable or registry key would only convert "works after install" into "works while
  that file survives", failing silently when it does not.
- **Asset support removed entirely**, not just hidden: the card shows the application icon (uploaded
  once in the portal, `build/icon.png`), so a second copy of the same artwork as an RP asset was
  duplication with a failure mode — a wrong key renders as a question mark, which is exactly the
  screenshot that started this round.

Verified on the real client with the compiled-in id: handshake accepted (`ready: true`), one
`SET_ACTIVITY` delivered, card cleared on stop. Migration checked by seeding a 1.4.10-shaped
`settings.json` (schema 2, both keys present) and relaunching: schema 3, only `discordPresence` left.

Package: `dist/Xelun-Launcher-1.4.11-preview.exe`.

## [1.4.10-preview] - 2026-12-01

### Added — `discordAssetKey`, for when the application icon will not show

The card on a real account looked like this: title and state correct, image a question mark.

```
GET https://discord.com/api/v9/applications/<id>/rpc
→ {"name":"Xelun Launcher", "icon":null, ...}
```

`icon: null` is the whole story. With no `assets` field we deliberately send nothing and rely on
Discord drawing the application's own icon — which it cannot do when the application has none. The
upload in the portal either was not saved or has not reached the application record.

Two ways out, and the launcher now supports both:

- **App Icon** (General Information → App Icon → 1024×1024 → **Save Changes**). No setting needed;
  the card picks it up on its own, after Discord refreshes its copy.
- **Art Assets** (Rich Presence → Art Assets → upload → name the asset). That name goes into the new
  `discordAssetKey` setting and is sent as `assets.large_image`, with `large_text` set to the
  launcher title so hovering says whose card this is.

`discordAssetKey` is normalised the way the portal names assets (lowercase, `[a-z0-9_]`, 40 chars),
so pasting ` Icon ` works. Empty means "no assets field", not "empty assets object" — those render
very differently: one is the app icon, the other is a question mark.

Package: `dist/Xelun-Launcher-1.4.10-preview.exe`.

## [1.4.9-preview] - 2026-12-01

### Added — Discord Rich Presence

The launcher can now show what it is doing on the user's Discord profile: a fixed title line, the
current state, and an elapsed timer that Discord keeps counting by itself.

```
Xelun Launcher
空闲 · 等待客户端
已用 00:12
```

- **`src/main/rich-presence.js`** — the whole thing, and it talks to Discord's local IPC pipe
  directly rather than adding `discord-rpc`. This project ships with zero runtime dependencies on
  purpose (everything has to survive `electron-builder` and a machine with no Node), and the
  protocol is small: an 8-byte frame header plus JSON. 250 lines of `net.connect` beats a dependency
  that has to be packed.
- **Two settings**: `discordPresence` (default **on**) and `discordClientId`. Rich Presence has no
  anonymous mode — every card belongs to a Discord application — so a fresh install has the switch
  on with nothing to show until an Application ID is pasted in. The settings row says where to get
  one and what to name it.
- **The icon is the launcher icon.** No art assets: `assets` is simply not sent, so Discord falls
  back to the application's own icon (upload `build/icon.png` once in the portal). An optional
  `BT_DISCORD_ASSET=icon` switches to an uploaded Rich Presence asset if one exists.
- **Limits are enforced in code, not by hope** — 128 characters per field (control characters
  folded, truncation on code points so an emoji is never cut in half); a field shorter than 2
  characters is *omitted* rather than sent empty, because Discord rejects the entire payload;
  5 updates per 20 s with a 4 s floor between them, coalescing so only the newest state goes out.
- **Silent degradation**, verified against the real Discord client on this machine:

  | Situation | Behaviour |
  |---|---|
  | Discord not installed / not running | retried on a 3→60 s backoff (timers are `unref`'d, quitting stays instant) |
  | Discord running, not logged in | handshake times out after 8 s, retried later |
  | No application id | fully inert, zero connections |
  | Unknown application id | Discord answers `4000 Invalid Client ID` and closes; **no retry** until the settings change |
  | User switches it off / launcher quits | card cleared (`activity: null`) before the socket closes |

  The "no retry on rejection" rule came out of the live test: repeatedly handshaking with the same
  unknown id makes Discord stop answering altogether, which then looks like "the feature is broken"
  rather than "the id is wrong".

- **Status follows the same phase events the window does**, translated in the main process (the card
  lives outside the window, so the renderer's dictionary does not apply), and re-published when the
  UI language changes.

Package: `dist/Xelun-Launcher-1.4.9-preview.exe`. Tests: `tests/test-presence.cjs` (50 checks)
is wired into `npm test`; `check-i18n` and the four existing suites stay green. Docs:
`docs/DISCORD-PRESENCE.md` (setup, the rule-to-code table, degradation matrix, why hand-rolled IPC).

## [1.4.8-preview] - 2026-12-01

### Changed — the chat plugin is injected first, then a short cooldown

`bootstrap.ini` is written in plugin-folder order, which is whatever the filesystem hands back. That
made a plugin's visibility in `/plg` depend on enumeration order: the chat jar is one of the two that
carry `com.bridger.compat.PluginRegistry`, and a third-party jar listed before it called
`PluginRegistry.note` on a class nobody had defined yet.

The order is now a rule instead of an accident:

- `hoist_chat_entry()` — called at the end of `init_paths()`, right after the ini is parsed — moves
  the entry `com.bridger.compat.chat.CommandRouter` to index 0 **unconditionally**. Every other
  plugin keeps its relative order; nothing is dropped. If the chat plugin is absent, the order is
  left exactly as listed and the log says so.
- After that entry starts, `worker()` waits `BT_CHAT_COOLDOWN_MS` (200 ms) before starting the rest,
  so the class it defines is initialised before the next plugin's very first call into it.
  `attach_entry()` is already synchronous; the pause covers class initialisers the JVM runs lazily.

Two passes over the list stay as they were — every jar onto the search path, then every entry
started — so reachability does not depend on the reorder either.

### Verified

Three plugins, ini order `autoswitch → bridgetap → chat-commands` (the failing case):

```
chat entry hoisted to front (was #2 of 3)
agent[0] entry: com.bridger.compat.chat.CommandRouter   → registry: noted chat-commands
chat entry started; waiting 200 ms before the rest
agent[1] entry: com.autoswitch.agent.AgentMain          → registry: noted autoswitch
agent[2] entry: com.bridger.compat.agent.Bootstrap      → registry: noted bridgetap
```

and `/plg` in that JVM:

```
[BridgeTap] Loaded plugins: 3
1. Chat Commands v2.6.0
2. AutoSwitch v1.1.2
3. Xelun v2.6.0
```

## [1.4.7-preview] - 2026-11-30

### Fixed — a plugin listed first was missing from `/plg`

Three plugins enabled, `/plg` showed two. The missing one (AutoSwitch) worked perfectly — its
`/slotas` answered — and a second injection made it appear.

**Root cause.** The payload appended each jar to the bootstrap search path and started its entry in
the *same* loop iteration:

```c
AddToBootstrapClassLoaderSearch(g_jvmti, g_agents[i].jar);
attach_entry(...);            /* runs runNative()/agentmain() */
note_loaded(...);             /* calls com.bridger.compat.PluginRegistry.note */
```

`PluginRegistry` lives in the bundled jars (agent, chat-commands) and nowhere else. When a
third-party jar is listed first — `bootstrap.ini` had `autoswitch`, `bridgetap`, `chat-commands` in
that order — nothing had defined that class yet, so the lookup returned null and the plugin was
silently skipped:

```
agent[0] agentmain(String) invoked: com.autoswitch.agent.AgentMain
registry: PluginRegistry unreachable; /plg will not list this plugin
agent[1] Xelun contract accepted (1 of 8): com.bridger.compat.agent.Bootstrap
registry: noted bridgetap
```

By the time the bundled jars appended, `PluginRegistry` existed — but AutoSwitch's only chance had
passed. A second injection found the class already defined and registered fine, which is exactly the
"inject again and it shows up" behaviour.

**Fix.** Two passes: every jar onto the search path first, then every entry started. The registry
class is resolvable regardless of ini order, and `g_agents[i].onPath` keeps a jar that failed to
append from being started in the second pass.

### Verified

Same three plugins, same order (`id=autoswitch` first), one injection:

```
agent[0] agentmain(String) invoked: com.autoswitch.agent.AgentMain
registry: noted autoswitch
agent[1] ... registry: noted bridgetap
agent[2] ... registry: noted chat-commands
```

and `/plg` in that JVM answers all three:

```
[BridgeTap] Loaded plugins: 3
1. AutoSwitch v1.1.2
2. Xelun v2.6.0
3. Chat Commands v2.6.0
```

## [1.4.6-preview] - 2026-11-30

### Fixed — commands were intercepted but their replies never appeared

With Xelun disabled, `/plg` and `/slotas` were caught (nothing reached the server) and then
answered into `agent.log` instead of the chat box. Two separate defects in the reply path:

**Root cause.** `ChatOut` resolved the component class with
`Class.forName("net.minecraft.util.ChatComponentText", false, ChatHook.class.getClassLoader())`. This
class is defined by the **bootstrap** loader — its jar was appended to that search path — so that
loader is `null`, and a lookup with it can never see anything under `net.minecraft.`. Every reply fell
through to the log fallback:

```
[chat reply] [BridgeTap] Loaded plugins: §e1
[chat reply] §71. §fChat Commands §8v2.6.0
```

The player object, on the other hand, was loaded by the game's own loader. The fix asks that one, and
keeps the thread-context loader as a second attempt.

**Second defect, same file.** `addChat` selected "the first one-argument method that is either named
`addChatMessage` or has a name of two characters or fewer". `getDeclaredMethods()` order is
unspecified, so a short-named setter on the player could win and swallow the reply. It now looks for
`addChatMessage` across the hierarchy first, then for a one-argument method whose parameter type is
component-shaped. No more guessing by name length.

**Third, found in the log while diagnosing.** The hook judgement ("exactly one `(String)V` method")
was matching classes that are not the player at all — the live log had it patching
`Display.setTitle` and `GuiIngame.setRecordPlayingMessage` alongside the real chat method. Extra
judgement added: a method named `sendChatMessage` still wins outright, but the structural fallback now
only applies to a class whose own name contains `player`. `GuiIngame` is offered to the plugin by the
payload and correctly declined.

### Verified

- `probe/Probe` (no "player" in the name) → not injected; `probe/PlayerProbe` → injected, second pass
  a no-op.
- A fake `EntityPlayerSP` + `GuiIngame` loaded into a scratch JVM, then injected: only
  `EntityPlayerSP.sendChatMessage` was transformed, `GuiIngame` was left alone.
- Same JVM driven with `sendChatMessage("/plg")` before and after injection: before, the original
  method ran; after, the reply reached `addChatMessage` and the original method did **not** run.
- `Class.forName(..., null)` for the component class throws `ClassNotFoundException` — the
  reproduction of the original bug, pinned in `ReplyProbe`.

## [1.4.5-preview] - 2026-11-30

### Fixed — chat commands needed the overlay agent

Disabling Xelun and keeping Chat Commands gave you no commands at all. The plugin was a
passenger: the bytecode hook that intercepts the chat send was installed by the agent jar, and the
code that received the intercepted line lived in the agent too. Remove the agent and the plugin has
nothing to listen with.

**Fix.** The hook moved into the plugin. `CommandRouter` now exposes `runNative()` and
`transformBytes(String, byte[])`, so the payload arms the class-file hook for it directly;
`ChatHook` finds the chat method, injects the prologue, receives the line through its own
`Hook.FrameSink` and writes replies through its own reflection helper. Nothing about slash commands
needs the agent any more.

This required three supporting changes, each of which is also how the two plugins coexist:

- **`payload.c` keeps one hook contract per jar** (up to 8) instead of pinning the mechanism to the
  first jar that offered it. The transform is offered in `bootstrap.ini` order and the first non-null
  answer wins — "null means not mine" is the whole coordination protocol, so no class is rewritten
  twice.
- **`Hook` holds a list of sinks** instead of one. `onChat` stops at the first sink that consumes the
  message, frame and item hooks are broadcast, and a sink that throws is removed on its own instead
  of clearing every plugin's handler.
- **`FrameSink`'s methods are `default`**, so a plugin that only cares about chat does not have to
  stub out the frame and item hooks.

### Changed

- The agent no longer injects the chat site (`targets[6]` is absent) and no longer implements
  `onChat`. Two jars patching the same method would inject two prologues and cancel the message
  twice; the split is by method, so either jar can load first.
- `Bridge.onChat` and `Chat.dispatch` are gone. `Chat` is now only the `/bt` command plus the one
  call that registers it; the forwarding they did happens in the plugin.
- `chat.jar` carries `boot` and ASM (205 KB, up from 66 KB). It patches exactly one method, but it
  needs the reader/writer to do it.

### Note

- `/bt` still ships with the agent, not the plugin: it configures the overlay. With the agent
  disabled, `/plg` and every third-party command work; `/bt` does not, because there is no HUD for it
  to toggle.
- Disabling `chat-commands` still disables every slash command, `/bt` included — that part is
  unchanged, and it is now the only switch that matters.

## [1.4.4-preview] - 2026-11-30

### Fixed — every plugin's settings page showed Xelun's controls

Open any plugin and the page drew Xelun's twenty rows: HUD, colours, sampling offsets, the lot.
A third-party plugin that declared its own settings showed nothing of its own.

**Root cause.** There was exactly one field table (`MOD_FIELDS` in `settings.js`) and exactly one
file (`bridgetap.properties`), and the plugin page read the launcher's **start-up snapshot** of it.
The renderer asked "what are the mod settings?" — a question with only one answer — and painted it
for whichever plugin was open. The descriptor's `configSource: "client"` was read as "this plugin
has settings", which was true, and then resolved to *somebody else's* settings.

**Fix.** The table is now a property of the plugin, fetched per page:

| plugin | fields | file |
|---|---|---|
| `entry` is `com.bridger.compat.agent.Bootstrap` | Xelun's own table | the client's `config/bridgetap.properties` (unchanged) |
| any other plugin with a `settings` array | what it declares | `<plugin dir>/config.properties` |
| anything else | none — one sentence, not a borrowed panel | — |

`entry` is also what decides the first row. `id` was rejected on purpose: it is user-visible and a
fork may rename it, while the entry class is what actually runs.

### Added

- **`settings` in `plugin.json`** — `switch` / `number` / `text` / `select`, with `label` / `hint` /
  `options[].label` accepting either a string or a `{ "zh-CN": …, "en": … }` map. Bad entries are
  dropped whole (a `select` with no options, an unknown `type`, a duplicate key) rather than
  rendered as a control the user cannot fix.
- `PLUGIN-SPEC.md` **§13** — the declared format, where the file lives, how a plugin reads it back,
  and the six checks a new plugin should pass before shipping.
- `plugin:config-read` / `plugin:config-write` IPC, and `tests/test-plugin-config.cjs` in `npm test`
  (descriptor normalisation, per-plugin read/write, isolation between two plugins).

### Changed

- The built-in agent's descriptor now names `com.bridger.compat.agent.Bootstrap` as its `entry`. The
  native path never called `XelunAgent` — it needs an `Instrumentation` that does not exist on
  this route — so every injection logged "offers no runNative() and no agentmain(String)" and fell
  back anyway. The descriptor now says what actually starts.
- A third-party plugin's config file gets its own header (`# <id> — plugin settings`) instead of
  `#Xelun Configuration`.

### Note

- An existing third-party plugin that never declared `settings` now shows "this plugin declares no
  configuration" instead of Xelun's rows. That is the bug being fixed, not a regression: to get
  its own page it needs a `settings` array, see §13.2.

## [1.4.3-preview] - 2026-11-30

### Added

- **`/plg` — the plugins actually loaded in this client.** Ships with chat-commands (alias
  `/plugins`), prints a header with the count and one line per plugin with its name and version, and
  a friendly line when nothing is loaded. Arguments get a usage line instead of reaching the server.
- **`com.bridger.compat.PluginRegistry`** — the runtime table behind `/plg`. The payload fills it
  after each jar was appended to the bootstrap search path *and* its entry class started, so the list
  reflects the moment the command runs. A client injected with plugin A and later with plugin B lists
  both; nothing is read from `plugin.json` or from a start-up snapshot.
- `bootstrap.ini` now carries `id=` per plugin (written by `inject.exe`), so a row is keyed by
  descriptor id instead of a timestamped jar filename. Reinjection replaces its row rather than
  adding a second one.

### Changed

- `attach_entry()` returns `3` for "skipped because another Xelun agent is already attached".
  That jar went onto the search path but its entry never ran, so it must not be reported as loaded —
  `1` and `2` (Xelun contract / `agentmain(String)`) are the only outcomes that register a row.
- An unreachable `PluginRegistry` is logged and skipped, never fatal: an injection that worked must
  not be reported as failed because a diagnostic table could not be reached.
- `PLUGIN-SPEC.md` §12.8 documents `/plg`, what it means when a plugin is missing from the list, and
  the fact that plugin authors do nothing to appear in it.

## [1.4.2-preview] - 2026-11-30

### Added

- **`chat-commands` plugin — one listener for in-game slash commands.** Every message about to be sent
  from the chat box is matched against a registry; a hit is cancelled and handed to the plugin that
  registered the name, a miss goes out untouched. Registration is `register(owner, command)` /
  `unregister(owner)` with aliases; conflicts are **first-wins**, the loser gets `false`, a logged
  warning and an entry in `conflicts()`.
- `PLUGIN-SPEC.md` §12 — plugins must register commands with chat-commands and are forbidden from
  hooking `sendChatMessage` themselves. Covers the matching rules, the conflict policy, what breaking
  it looks like in `agent.log`, and the four test cases a command needs.

### Changed

- `Bridge.onChat` no longer parses anything: it hands the raw line to the router and returns its
  verdict. `Chat` is now the `/bt` command (`name()` = `bt`, alias `bridgetap`) and registers itself
  on first use. The parser, the reply texts and the colours are unchanged — the existing `/bt` tests
  still drive `Chat.handle` byte-for-byte.
- The bytecode hook stays in the agent: it is a host-level resource (only the agent jar is on the
  bootstrap path with a `transformBytes` the payload can call). What moved is *who decides* — the
  plugin, not the agent, and not each plugin separately.

### Note

- Disabling `chat-commands` disables every slash command, `/bt` included. That is the cost of giving
  the chat box a single switchable owner.

## [1.4.1-preview] - 2026-11-30

### Added

- **`PLUGIN-SPEC.md` §11 — Java 8 is now a hard requirement.** Compile target, runtime and jar contents
  are all Java 8: class files major 52, compiled with `--release 8` (not `-source/-target`, which leaves
  the API surface on the build JDK), no post-8 syntax or APIs. The section carries the forbidden
  syntax/API tables with Java 8 replacements, the self-check commands, and the symptom table —
  `UnsupportedClassVersionError` → `not loadable from bootstrap` → "delivered but the agent did not
  start" is one chain, not three problems.
- `native/pack.sh` gained a bytecode gate: every class in the agent/hud jars must be ≤ major 52
  (`com/bridger/**` exactly 52), otherwise the build fails with exit 67. The 2.5.x builds were major 61
  and would now be rejected.

### Fixed — every injection killed the client

`1.4.0-preview` crashed Badlion (and every other JVM) a second after the payload loaded: the launcher
reported "delivered but the agent did not start", then the game vanished. Deterministic, no Java
stack, no hs_err on the client.

**Root cause.** When `payload.c` was refactored to attach several plugins, the method ID for the
agent entry point moved into `attach_entry()` (which stores it in `g_runNative`), but `worker()` kept
its own local `jmethodID runNative` and called `CallStaticVoidMethod(env, agentClass, runNative)`
with that **uninitialised** value. HotSpot dereferenced it and died inside `jvm.dll`:

```
javaw.exe 17.0.13.0 · faulting module jvm.dll · 0xc0000005 · offset 0x3f1c5d
  (identical offset on every attempt)
```

The payload log stops right after `handed N loaded classes to java`; `agent.log` gets nothing, which
is why the launcher's 8-second confirmation failed with "delivered but the agent did not start" —
the same event that killed the process.

**Fix.** The call now uses `g_runNative`, with a null guard that logs and returns instead of calling
through a garbage pointer. `payload.c` also logs `calling runNative()` / `runNative() returned` so a
future crash inside the agent is one line away from being identified, and the payload compile no
longer ends in `>/dev/null` — that redirection is how warning C4700 (uninitialised local) reached a
release build.

Verified on a scratch JVM: the old binary kills it (`taskkill`-grade disappearance, same symptom as
BLC), the new one leaves it running with `runNative() returned` and `payload init complete`.

## [1.4.0-preview] - 2026-11-30

### Changed

- **The injector is a plugin injector now, and it runs for the whole session.** `dist/Xelun.exe`
  was renamed to `dist/inject.exe` and no longer embeds anything but `payload.dll`: the agent jar and
  the HUD jar are gone from the binary. An injector that carries its own agent can always inject
  something, which is exactly what "plugin disabled" had to prevent; now an empty plugin folder means
  an empty injection by construction.
- **A resident, elevated child owns every attach.** The launcher stays `asInvoker` — an elevated
  window cannot receive files dragged from Explorer (UIPI) — and requests administrator rights for
  `inject.exe` only, once, at start-up (`ShellExecuteEx runas`). The two talk over a named pipe
  created before the spawn (one JSON object per line), because a raised child inherits no handles.
  The child watches the launcher's pid and exits with it, including when the launcher is killed from
  Task Manager.
- **Launch injects every enabled plugin, not the first one.** The child reads
  `%LOCALAPPDATA%\Xelun\plugin` itself, copies each enabled jar into the deploy directory under a
  fresh timestamped name, and writes one `bootstrap.ini` with an `agent=` / `entry=` pair per plugin.
  The payload appends all of them to the bootstrap search path and starts each entry class — one
  remote thread per launch.
- Two entry contracts are accepted: Xelun's `runNative()` + `transformBytes(...)`, or a generic
  `agentmain(String)`. The declared `entry` is tried first, then `Bootstrap` from the same jar;
  `agentmain(String, Instrumentation)` is never called, because there is no `Instrumentation` on this
  path.

### Added

- `inject.exe --serve --pipe <name> [--parent <pid>]` — resident server (`status` / `plugins` /
  `targets` / `inject` / `quit`).
- `inject.exe --plugins` — the plugin inventory as JSON, for humans and for tests.
- `tests/test-serve.cjs` (in `npm test`) — drives the real pipe end to end: ready event, every
  command, a bad command, and a clean exit.
- New error text for the failure modes that matter now: service not running, UAC dismissed, service
  died, service never became ready, pipe blocked, per-injection failure detail.

### Removed

- The embedded agent/hud resources (`RCDATA 1/2`) and the code that extracted them. `inject.exe` is
  375 KB instead of 712 KB and contains no jar at all.
- `native-injector.inject()` — spawning per launch is gone; `supervisor.js` replaced it.

## [Unreleased]

### Added

- **`PLUGIN-SPEC.md` §10 — internationalisation is now a requirement.** Every string a user or player
  can read has to come from a language pack: launcher field labels, hints, option names, input
  placeholders and units, in-game HUD lines, `/bt` replies and the result line. The section fixes the
  key grammar (`<domain>.<object>[.<part>]`, closed domain list), the four field-table suffixes
  (`.label` / `.hint` / `.opt.<value>` / `.placeholder`), `unitKey`, the `en` baseline, the fallback
  chain (request → pack → default language → compiled table → key name) and the pre-submit checks.
- `tests/test-fields.cjs` (wired into `npm test`) — fails the build when the mod field table carries
  literal copy instead of keys, when a referenced key is missing from any pack, or when a switch /
  number row has no `defaultValue`.

### Changed

- **The bridgetap plugin's copy is fully externalised.** In-game: the arrow, colon and `(4t)` tick
  fragment of every entry line, plus the `Gain` / `No Gain` fallback words, moved out of
  `JumpEntry` / `HudModel` / `Config` into `lang/*.properties` (`hud.entry.prefix`, `hud.entry.sep`,
  `hud.entry.ticks`, `hud.gain`, `hud.noGain`). 37 → 42 keys; the assembled lines are byte-identical
  to before, which `BtSyncTest` now asserts for FLAT / TAP / PLATES.
- Launcher: `placeholder: 'Gain'` / `unit: 't'` became `placeholderKey` / `unitKey`; the settings page
  resolves them through the active dictionary. Six switches that relied on the table's implicit
  `true` default now carry `defaultValue: 'true'` explicitly.
- `Lang.copy()` keeps values as written instead of trimming them — the trailing space in
  `hud.entry.prefix` / `hud.entry.sep` is part of the fragment.

### Fixed

- The colour-section preview tooltip read `field.label`, which those rows never carry, and rendered
  `undefined：黑`. It now uses the slot name plus `colors.preview.title`.

## [1.3.2] - 2026-11-30

Drag-and-drop did not work on a real machine: the cursor showed the "no" sign and the launcher
received nothing. It was running as administrator.

### Root cause

Windows UIPI refuses to hand a drag-and-drop payload from a normal-integrity process (Explorer) to
an elevated window. The pointer turns into ⊘ at the window edge and the page receives **no** drag
events at all — not even `dragenter`, so nothing in the renderer could run, log, or explain itself.
The launcher had declared `requireAdministrator` since v1.4.3 to cover clients that run elevated.

### Fixed

- **`win.requestedExecutionLevel` → `asInvoker`** and **`portable.requestExecutionLevel` → `user`.**
  Both layers had to move: with only the inner manifest changed, the self-extracting shell would
  still start the app elevated.
- **The startup guard no longer relaunches itself elevated.** It used to do that whenever it found
  itself unelevated, which is the third door to the same broken drop target — and it made `npm start`
  pop UAC. Elevation is now an action the user takes from a dialog.
- **The autostart task runs `/RL LIMITED`** instead of HIGHEST. Same silent launch at logon, but the
  window keeps its drop target.
- **Injection refused with access-denied now offers "restart as administrator".** The notice carries
  `elevate: true`, the renderer shows a dialog with one button, and the button raises UAC once with
  the same arguments. `needsElevation()` requires both conditions — not elevated ourselves, and a
  native access-denied in the injector's output; the exit code alone cannot tell that apart from a
  crash.
- **`dragenter` / `dragover` / `drop` call `preventDefault` unconditionally.** A "no" cursor over the
  window is never correct, whatever is being dragged.
- `docs/ARCHITECTURE.md` §14 rewritten around the trade-off; it also records the four places
  elevation lived, so a future "just run it as admin" does not reintroduce all four.

### Verified

Manifest extracted from the built exe with `mt.exe`: `level="asInvoker"`. Dropped a jar with the
launcher started normally: page switched to Plugins, drop target appeared, release produced the
confirm dialog, install completed. Same build started elevated reproduces the original symptom.

## [1.3.1] - 2026-11-29

Three robustness fixes for drag-and-drop, all found by trying to automate it.

### Fixed

- **A drag that ends without an event used to wedge the feature.** Pressing Esc, the source
  application dying, or the window losing the drag left the controller `active` forever: every later
  drag only bumped the counter, so the launcher never switched to the Plugins tab again — it looked
  broken until restart. Silence now counts as an ending: 800 ms with no drag event resets the state.
- **`dragover` and `dragleave` re-checked `hasFiles`.** Chromium empties the `dataTransfer` as soon
  as an operation is cancelled, so the very event that ends a drag could fail the check and be
  ignored. Only `dragenter` decides whether the drag is ours now.
- Dropping the pointer outside the window and the resulting page restore were verified against a
  synthetic `dragleave`; the round-trip works from any page.

## [1.3.0] - 2026-11-29

Drag a plugin onto the window from any page and it installs. Plus the specification a plugin author
needs.

### Added

- **Drag-and-drop install.** A file dropped anywhere in the window switches to the Plugins tab before
  the button is released, so the drop target is on screen while the user is still deciding. Release
  inside the window and the jar is checked read-only, confirmed (name, version, clients, size, and
  whether it replaces an existing build), then copied with a live progress bar. Drag back out of the
  window and the launcher returns to the page the drag started from and forgets the drag.
- **`plugin:inspect` and `plugin:progress` channels.** Inspection is read-only, so a rejected file
  leaves no folder behind; failures carry a stable `code` that the UI translates, with the English
  message kept for the log. Progress is reported per megabyte during the copy as well as at stage
  boundaries.
- **`docs/PLUGIN-SPEC.md`** — architecture and layout, descriptor format with a field table and the
  validation code table, the six lifecycle operations and what each touches on disk, the three
  contracts a plugin actually has with the launcher, logging format, debugging recipes, release
  steps, and the full table of drag-and-drop edge cases.
- **`npm test`** — `tests/test-drag.cjs` (13 cases against the drag state machine) and
  `tests/test-import.cjs` (inspection codes, monotonic progress, replacement keeps user state).

### Changed

- **The drag state machine is its own module** (`ui/drag-drop.js`), with no DOM access: every
  capability is injected. That is what makes the edge cases testable — a real mouse only ever
  reaches the happy path.
- The plugin page's progress row is painted above the drop overlay, so a second drag during an
  install cannot hide the running progress.
- `hidden` on the drop overlay and the progress row needed explicit `[hidden] { display: none }`
  rules; `display: flex` wins over the UA rule otherwise (the same trap as the toolbar counter).

## [1.2.4] - 2026-11-29

The client marks on the plugin tiles are the real logos now.

### Changed

- **The hand-drawn stand-ins are gone.** The overview tile used to draw a simplified lion face and a
  crescent as inline SVG. They are replaced by the official bitmaps the device cards already use —
  `assets/badlion.png` and `assets/lunar.png`, 84×84 with a transparent background — so the two
  surfaces cannot show two different-looking marks for the same client.
- Same treatment as `.card__icon--image`: a 22×22 sunken tile, `object-fit: contain`, and Lunar's
  white line art inverted on a light theme (its bitmap is white-on-transparent and would otherwise
  vanish). Nothing is redrawn, recoloured on dark, or cropped.
- Lunar's bitmap carries more transparent margin than Badlion's, so it gets a smaller inner padding
  inside the same 22×22 box. Same tile, same aspect ratio — the crescent just no longer reads as
  smaller than the hexagon beside it. Rendered at 16px and 20px respectively.

## [1.2.3] - 2026-11-29

The plugin settings page went blank on existing installs. That is fixed, along with the things the
page was showing that nobody needs.

### Fixed

- **The settings page came up empty.** The launcher caches a plugin's descriptor as `plugin.json`
  next to the jar, and `list()` trusted that copy unconditionally. The copy on disk predated the
  `configSource` field, so the page read `configSource: none`, skipped the settings block, and
  rendered nothing but its header. The cache now carries a fingerprint of the jar it was read from
  (`size:mtime`), is re-read whenever the jar changes, and a copy without a fingerprint is treated
  as stale. `configSource` also defaults to `client` instead of `none`, so a descriptor that says
  nothing about it still gets a page.
- **Seeding compared version strings only.** The agent jar kept `2.6.0` across three builds whose
  descriptor changed, so `seedBuiltin` reported "unchanged" forever. `version.txt` now stores the
  version plus the source jar's fingerprint; a changed jar re-seeds — replacing the jar and the
  descriptor copy while leaving `state.json`, `data/` and `logs/` untouched.
- A page that somehow still has no settings slot now prints one line saying so, instead of coming up
  blank.

### Changed

- **No paths anywhere.** The plugin store's path is gone from the Plugins tab header, the plugin's
  own folder is gone from its settings page, and the client config file's path is gone from the
  settings block. The launcher-settings row that used to print it keeps its "relocate" button and
  nothing else.
- **No description on the settings page.** It stays in the descriptor for third-party tooling; it is
  not worth a paragraph above the controls.
- **No client badges on the settings page.** What a plugin supports is a property of the plugin, and
  the overview tile already says it.
- **Client marks are icons, not words.** The tile now reads `支持客户端: [🦁] [🌙]` — an outlined
  lion face and a crescent, 20×20, with the name on hover. Order is fixed `blc` then `lc` regardless
  of how the descriptor lists them.

## [1.2.2] - 2026-11-29

A plugin's settings got a page of their own, and the Plugins tab stopped showing things it did not
own.

### Changed

- **A plugin's settings are now a page, not a panel.** The tile carries a three-bar button next to
  the switch; it (or the tile itself) opens `#plugin-detail` — a full page with the plugin's badges,
  directory, description, the client config path and every mod field. The Plugins tab keeps its tab
  lit while you are inside, and the back button returns to the grid. The open page survives a
  reload (changing language reloads the page), and falls back to the grid when that plugin is gone.
- **The card lost its description line.** Three clamped lines of marketing on every tile made the
  grid read like a wall of text; name, version, clients and the two controls are the tile now. The
  description moved to the page, where there is room to read it.
- **The process counter and the rescan button are gone from every page but the device list.** They
  count running clients; the other four pages do not list any. (`display: flex` beat the `hidden`
  attribute, so this needed a rule, not just the attribute.)
- The three-bar button is 26×26, inline with the switch, with hover feedback — it is a link, so it
  has to look pressable.

### Unchanged

Settings storage, the write path, plugin loading, enable/disable semantics, and the launcher
settings page. Verified by editing `hudScale` on the new page: 1.5 → 1.8 landed in the client's
`config/bridgetap.properties`, the neighbouring keys were untouched, and the value survived leaving
and re-entering the page.

## [1.2.1] - 2026-11-29

A plugin's settings now live where the plugin actually runs, and there is exactly one place to edit
them.

### Changed

- **Plugin config moved into the game client directory.** A plugin's settings are the client's own
  `config/bridgetap.properties` — the file the agent reads at run time — instead of a
  `config.properties` kept beside the jar. One schema, one file, one writer: the plugin page edits
  the same file the game reads, so there is no second copy to drift.
- **The 模组设置 panel is gone from 设置.** Its rows moved into the Xelun plugin's detail panel,
  next to the plugin they configure. The launcher settings page now holds launcher settings only, in
  one full-width panel. Nothing about the rows themselves changed: same field table, same controls,
  same write path — including the HUD quick-adjust stick, which still opens from its action row.
- **The plugin descriptor stopped enumerating config.** It now says `"configSource": "client"`,
  because the schema for mod settings already lives in one place. Duplicating twenty items into the
  jar would have guaranteed that the two lists disagree eventually.

### Removed

- **The four plugin settings** `injectTimeoutSec`, `confirmTimeoutSec`, `followLogSec`, `verbose`.
  They were declared by the plugin and did nothing a user should be tuning: the attach handshake has
  fixed timings again (90 s / 8 s / 30 s, now named constants in the injection service), and a
  mistyped multi-minute timeout only turned a real failure into a long wait with no explanation.
- **`plugin:write-config`** and its preload binding — the plugin page writes through the mod-settings
  channel, so keeping a second entry point would have been exactly the duplicate the change set out
  to remove.
- **`config.properties` in plugin folders**, including the reader/writer and the declared-config
  coercion in the store. Startup deletes any leftover file and logs it, so a stale copy cannot be
  read by anything: `plugins: removed 1 obsolete config.properties file(s)`.

### Verified

- Settings page: one panel, no `#modSettingsBody`.
- Plugin detail: the config path line plus 19 mod rows and the colour section, rendered from the same
  `MOD_FIELDS` table the settings page used.
- Editing `hudScale` from the plugin page wrote `hudScale=1.8` into the client config and left
  `hudXPercent` / `hudYPercent` untouched — the writer still only touches the changed keys.
- The HUD quick-adjust row still opens its panel from the plugin detail.
- Startup on a folder carrying a legacy `config.properties` removed it and logged the count; the
  plugin folder now holds only the jar, `plugin.json`, `state.json`, `logs\`, `data\`.

## [1.2.0] - 2026-11-29

The agent is a plugin now, and plugins have a page of their own.

### Added

- **插件 tab** between 运行日志 and 设置. A grid of cards, one per installed plugin, showing name,
  version, supported clients and an enable switch; a card opens a detail panel with the plugin's
  description, every config item it declares, and its folder.
- **Self-describing plugin jars.** A plugin is one jar carrying `plugin.json` at its archive root —
  the `mcmod.info` / `fabric.mod.json` idea — so a single file is shareable and needs no companion
  metadata. The loader reads it straight out of the zip with a small central-directory walker
  (stored + deflate only), which is why dropping a bare jar into a folder also works.
- **Import** through a file dialog or by putting a jar in `%LOCALAPPDATA%\Xelun\plugin\<id>\`.
- **Per-plugin isolation.** Everything a plugin owns sits in its own folder: the jar, a cached
  `plugin.json`, `state.json`, `config.properties`, `logs\plugin.log`, and `data\`. Deleting the
  folder uninstalls it completely; copying the folder migrates it completely.
- **Declared config.** Each item carries a type (`switch`/`number`/`text`/`select`), its range or
  options and a default. Values are clamped and stepped by the store before they reach disk, so a
  hand-edited or hostile value cannot land outside the declared range.
- **A disabled plugin is never loaded.** With nothing enabled the injector is not even started, and
  the user gets `没有启用的插件` instead of a silent no-op.

### Changed

- **The agent ships as a plugin.** `pack.sh` now stages `bridgetap-agent-<version>.jar` next to the
  injector and the launcher seeds it into the plugin store on every start (version-aware: the jar is
  replaced, the user's state and config are not). The injector resolves the jar through
  `BT_AGENT_JAR`, written into the `bootstrap.ini` the payload already read — the embedded copy stays
  only as the fallback for a manual command-line run. That is what makes the built-in agent an
  ordinary plugin rather than a special case.
- The agent plugin's declared config drives real knobs: inject timeout, startup-confirm timeout and
  log-follow duration all come from it.

### Fixed

- **`pack.sh` pinned the SDK to a non-version directory.** It picked the last entry of
  `Windows Kits\10\Include` with `sort -V`, and that directory also holds non-version folders — once
  `wdf` appeared there, the toolchain pointed at a path with no `rc.exe` and the native build failed
  with "rc.exe not found in the Windows SDK". Now filtered to version-shaped names.

### Verified

- Store round-trip in isolation: zip descriptor read, import, list, config clamp (`99 → 10` on a
  0–10 field), toggle, `activeAgentJar()` returning null when disabled, malformed descriptor rejected
  at import, per-plugin log, folder removal.
- In the running app: five tabs in order `devices > log > plugins > settings > about`, the seeded
  Xelun card showing `v2.6.0` with Badlion/Lunar badges, its four config rows, a config write
  landing in `config.properties`, the switch persisting to `state.json`, and a second plugin appearing
  after an import. A bare jar dropped into a made-up folder was discovered with its descriptor read
  from inside the archive.
- No plugin enabled → `InjectService` refuses before touching the injector (`strategy called: 0`);
  with one enabled it passes `agentJar` and the plugin's own `injectTimeoutSec` through
  (`{"agentJar":"…","timeoutMs":45000}`).

## [1.1.1] - 2026-11-22

The HUD stick now tracks the pointer instead of stepping after it, and the write path was rebuilt so
that doing so costs less than the old 50 ms cadence did.

### Changed

- **The agent's fast poll: 50 ms → 8 ms** (`Config.POLL_FAST_MS`). At 50 ms the panel advanced in
  ~20 steps a second while the pointer itself moved at 60–125 Hz, so a drag looked like a staircase.
  8 ms is measured, not assumed: `Thread.sleep(8)` returns after 8.55 ms on JDK 21 (117 iterations/s).
  On a JVM whose timer resolution is still 15.6 ms the same call degrades to ~16 ms — still a frame,
  which is the rate the HUD is drawn at.
- **The launcher's drag write cadence: 50 ms → 8 ms** (`HUD_STICK_INTERVAL`), matched to the read
  side. A newer position then reaches disk before the agent's next tick, instead of up to 50 ms late.

### Fixed

- **The drag write path cost 7 ms of the main thread per write** — 87% of an 8 ms budget, so simply
  lowering the interval would have stuttered the whole window. Measured and cut, step by step, to
  0.7–1.9 ms:

  | Change | Before | After |
  |---|---|---|
  | Resolve the config path on every write | 1.96 ms | 0.001 ms |
  | Scan `agent.log` + rewrite the path cache on every write | ~1.4 ms | ~0 ms |
  | `mkdirSync` on a directory that already exists, every write | 0.62 ms | 0 |
  | Build the reply by re-reading the file just written | 0.26 ms | 0 |
  | Replace the file: temp file + `rename` | 3.2 ms | 0.67 ms (in place) |

  The last one is the structural change: `temp + rename` is crash-safe and stays in use for every
  settings-page edit, but creating a file per frame is what the antivirus filter makes expensive.
  Drag writes — recognised by the lease line, which only exists during a gesture — now overwrite the
  file in place when the new content has **exactly the same byte length**, so nothing is truncated
  and no tail is left behind. When the length differs (a number gaining a digit) or the file is
  missing, it falls back to the atomic path.
- **A held-still pointer no longer rewrites the file 125 times a second.** A drag sample that matches
  what is already on disk is dropped unless the lease is older than 400 ms — the lease still has to
  stay alive, or the first movement after a pause would wait for the agent's next idle tick (500 ms).
- **`syncHudInputs` only touches the DOM when the number actually changed.**

### Verified

- Drag over CDP against the running app with the real settings module: 120 pointer moves produced
  120 writes, i.e. the write cadence followed the input at ~84 Hz with no coalescing loss, and the
  file stayed well-formed (`key=value` on every line).
- 8 ms spacing leaves the agent's change fingerprint intact: `mtime*31+length` produced 100 distinct
  values for 100 in-place writes, so no update is missed between ticks.
- Measured cost of one drag write: **1.9 ms** on average over a 984-write drag (in place 80% of the
  time, atomic otherwise) → **24% of the main thread at 8 ms**, against 87% before.
  Payload is 0.019 MB/s.
- Agent suite still green (`tests/run.sh`, all checks passed), and the rebuilt jar's bytecode shows
  `Thread.sleep(fast ? 8L : 500L)`.

## [1.1.0] - 2026-11-22

First release outside the `-preview` line. It collects everything that came out of the launch-failure
investigation (1.0.20 → 1.0.25) and is the version users should install.

### Fixed

- **The launcher could fail to start at all, silently.** Four independent causes were found and
  closed: `ELECTRON_RUN_AS_NODE` in the environment turned the Electron binary into a bare Node
  interpreter (no window, no log, exit code 0); `ready-to-show` was the only path that showed the
  window, so a renderer that died before its first paint left the process invisible forever;
  elevation was probed with `net session`, which reports "access denied" identically to "the Server
  service is stopped"; and a single-instance lock could be held by a leftover process with no window.
- **A native graphics-stack crash no longer stays unresolved.** The field signature was a log that
  stopped right after `createWindow returned` — window object built, `loadFile` called, then the
  process vanished with no exception and not even the 10-second show-anyway fallback. The launcher
  now retries at a lower graphics level: `hardware` → `software` → `safe`, each level recorded on
  disk *before* it is attempted and confirmed only once a frame is painted. A launch that dies first
  leaves the level unconfirmed, so the next one starts a step lower; a confirmed level resets the
  ladder, so a one-off crash costs exactly one degraded launch.
- **Launch failures say what happened instead of "退出码 null".** A missing injector file, a file
  quarantined to 0 bytes, a blocked spawn and a signal kill all used to collapse into one message
  that named none of them. Each is now detected before the spawn and reported separately, with the
  path, the likely cause and a next step. The failure is also written to `launcher.log` with every
  candidate path and its state.
- **Crash dumps are finally collected.** `crashReporter` was never started, so "no dump" in earlier
  reports proved nothing. It is armed now (`uploadToServer: false`, local only), and
  `child-process-gone` is logged — the only channel through which a dead GPU/utility process is
  visible.

### Added

- **启动器开机自启** — starts with Windows, stays in the tray, window hidden at boot. Registered as a
  scheduled task with `/RL HIGHEST` rather than a Run key, because the app requires administrator and
  a Run entry would raise UAC on every boot.
- **Tray icon and menu** while that setting is on: closing the window puts it away instead of
  quitting, and a second double-click brings it back.
- **Step-by-step startup tracing** in `%APPDATA%\Xelun\launcher.log`, written *before* each step
  runs, so a native crash leaves the guilty step as the last line.
- **Diagnosis kit**: `tools/diag/bridgetap-diag.bat` (read-only environment report) and
  `tools/verify-injector-failures.js` (exercises the launch failure paths without a GUI).

### Changed

- **自动启动等待时长 default: 5 s → 20 s**, with a one-time migration for existing configs that still
  carry the old value.
- **结束后输出到聊天栏 default: on → off**; **起跳采样偏移 / 压力板采样偏移: −40 → 0.** The field table
  fell back to `true` for switches and to `min` for numbers, which disagreed with the agent's own
  defaults (`false` / `0` / `0`) and was written into the client's properties file.

## [1.0.25-preview] - 2026-11-22

Settings adjustments: one new toggle, three corrected defaults.

### Added

- **启动器开机自启 (`launchOnStartup`, default off)** — sits between 日志保留行数 and 自动检查更新.
  When on, the launcher starts with Windows, stays in the background, and lives in the tray: the
  window is not shown at boot, closing it hides it instead of quitting, and the tray menu is the way
  back (or out). When off, nothing changes — no tray icon, close still quits.
- **Registered as a scheduled task, not a Run key.** The manifest declares
  `requireAdministrator`, so anything started through the normal shell path raises UAC — on every
  boot. A task created with `/RL HIGHEST` starts it elevated *silently*. `ONLOGON` rather than
  `ONSTART` because a tray icon needs a user session. The registered target is
  `PORTABLE_EXECUTABLE_FILE` (the file the user actually double-clicked), not `process.execPath`,
  which points into the versioned `%LOCALAPPDATA%` cache the shell prunes on upgrade.
- **The task is verified on every launch** and re-created if it vanished — antivirus and system
  "cleanup" tools delete scheduled tasks without telling anyone, which would otherwise leave a
  toggle reading "on" while nothing starts.
- **A failed registration rolls the setting back** and says so: the switch springs back, a toast
  names the reason, and `launcher.log` records the raw error. A stored "on" that Windows does not
  honour is worse than an honest "off".
- **Tray icon** (`src/main/tray.js`), created only while the setting is on. Double-clicking the
  launcher again while it is in the tray brings the window back (previously it only called
  `focus()`, which does nothing visible on a hidden window).

### Changed

- **自动启动等待时长 default: 5 s → 20 s.**
- **结束后输出到聊天栏 (`chatOutput`) default: on → off.** The field had no `defaultValue`, so the
  table's fallback (`true`) applied. That disagreed with the agent's own `chatOutput = false`, and
  the launcher writes its defaults straight into the client's properties file — so a fresh config
  was silently getting the opposite of what the agent documents.
- **起跳采样偏移 / 压力板采样偏移 (`tickOffset` / `plateTickOffset`) default: −40 → 0.** Same cause:
  a number field with no `defaultValue` falls back to `min`, which here is −40. The agent's own
  defaults are `0` for both.

### Fixed

- **Existing installs get the new countdown default too.** A default change alone cannot reach them:
  `writeAppSettings` writes the whole object, so anyone who ever saved a launcher setting has the old
  `5` frozen in `settings.json` — and the packaged build proved it, still displaying 5. A one-time
  schema migration (`APP_SCHEMA = 2`) rewrites `autoInjectDelaySec` **only when it still equals the
  previous default**, so a value the user chose deliberately is left alone. Verified: `5 → 20`,
  `7` stays `7`, and `logLines` / `autoUpdateCheck` are untouched.

### Verified on the packaged build

Read back from the running 1.0.25 exe over DevTools, not from source:

```
界面语言 / 外观主题 / 日志保留行数 800 / 启动器开机自启 toggle=false (hint=null)
/ 自动检查更新 toggle=true / 使用镜像源检查更新 toggle=false / 扫到进程后自动启动 toggle=false
/ 自动启动等待时长 20 / 模组配置文件 / 打开目录 / 版本 / 卸载

chatOutput toggle=false · tickOffset 0 · plateTickOffset 0
hudScale 1 · enabled true · turnTicks 12 · mod rows 20
```

`hint=null` on the new row is the requirement "no small explanatory text" expressed as data.

Background-start path, also on the real exe: with the setting on, `ready-to-show` logged
`staying hidden (autostart)` and the process ran with 0 visible windows; a second double-click
brought the window back; closing it hid it again instead of quitting. With the setting off, closing
quits exactly as before (process count 0).

Tray icon: `build/icon.png` is now packed into the asar and read through `fs` (a
`nativeImage.createFromPath` on an asar path is not guaranteed to work). Verified inside Electron
against the real archive: 1024×1024 source, resizes to 16×16, `isEmpty=false`.

### Not verified here

`schtasks` is blocked by this machine's sandbox program blacklist, so task creation could not be
exercised end-to-end. The failure path was observed instead and behaves correctly: the launcher
logged `autostart: task missing and could not be re-created: ... EPERM` and carried on. To check the
real thing after installing:

```
schtasks /Query /TN "Xelun Launcher" /V /FO LIST
```

It should list one `ONLOGON` task with `Run with highest privileges: Yes` and an action ending in
`--autostart`.

### Unchanged

Every other setting, its default, and the row order. Verified by reading the rendered controls:
`hudScale=1`, `hudXPercent=1.6`, `hudYPercent=2.8`, `enabled=true`, `turnTicks=12`, and the mod rows
still count 20.

## [1.0.23-preview] - 2026-11-22

When the injector file was deleted or quarantined, clicking launch showed
"启动失败（退出码 null）". The `null` was not a missing detail — it was the wrong question: three
unrelated failures all collapsed into one message that named none of them.

### Fixed

- **A missing injector file no longer surfaces as `退出码 null`.** `failureHint()` ended with
  `err.injectFailed(result.code)`, correct only when `code` is a real exit code. It is `null` when
  the file is gone, when the spawn was blocked, and when the process was killed by a signal — three
  different problems, one useless sentence. Each now has its own message, and the generic
  "exit code {0}" wording is used only when a finite number actually exists.
- **The real exit code was being thrown away.** Node reports a failed spawn as an `error` event
  *before* `close`, and `close` still carries `code: -4058` (ENOENT). The adapter resolved on
  `error` with `code: null`, discarding a value it had already been handed.
- **Pre-flight now runs before `spawn`.** A missing file must never reach the spawn call: the error
  it produces (`spawn ... ENOENT`) is indistinguishable from a permission problem and carries no
  exit code. `diagnose()` checks every candidate path and returns a classified reason.
- **A quarantined-in-place file (0 bytes) is detected.** `statSync().isFile()` is still `true` for a
  zero-byte file — exactly what antivirus leaves behind when it quarantines without moving anything.
  `available()` inherited that weakness, so the launcher reported "ready", showed nothing at
  startup, and failed only after the user clicked launch. `available()` now delegates to
  `diagnose()`, which treats an empty file as unusable.
- **A directory or reparse point at the path** is reported separately instead of as a generic failure.

### Added

- **Failure diagnostics in `launcher.log`.** `InjectService` now accepts an optional `log` sink
  (wired to `writeStartupLog` in `main.js`) and records the pid, error kind, exit code, signal,
  syscall code, raw message, and **every candidate path with its state**. The user-facing sentence
  has to stay short, so it necessarily drops what diagnosis needs — for a deleted file, "which
  directory was empty" is the entire answer, and it now survives in the log.
- **Seven new message keys**, in both packs: `err.injectorEmpty`, `err.injectorNotFile`,
  `err.injectorBlocked`, `err.injectKilled`, `err.injectUnknown`, plus rewritten
  `err.injectorMissing` and `toast.noInjector`. All of them name a likely cause and a next step
  instead of restating the symptom.
- **`tools/verify-injector-failures.js`** exercises nine scenarios without Electron by intercepting
  `require('electron')`, so the real modules run as packaged: missing, 0-byte, directory-at-path,
  a valid file, numeric exit code, killed-by-signal, unknown, timeout, and the log contents.

### Unchanged

- The success path. `diagnose()` returns the same path `injectorPath()` did for a healthy install
  (verified: 709,632 bytes, `available() === true`), and a full startup still reaches
  `ready-to-show` with graphics level `hardware` confirmed.

## [1.0.22-preview] - 2026-11-22

The field log from 1.0.21 stopped at `createWindow returned` — the window object was built and
`loadFile` was called, then the process vanished: no `ready-to-show`, no `did-finish-load`, no
`renderer gone`, no exception, and not even the 10-second show-anyway fallback. That signature
rules out a frozen process and a JavaScript error, and points at the native graphics stack. This
build retries at a lower graphics level automatically, and finally captures the crash itself.

### Fixed

- **The 1.0.21 GPU marker could never fire in the case it was written for.** It was written just
  before `new BrowserWindow` and deleted immediately after, but the crash happens *after* the window
  object is constructed and *before* the first frame — so the marker was already gone. It has been
  replaced by a persisted level that stays unconfirmed for the whole launch and is only confirmed on
  first paint. The 36 ms gap between `constructing` and `constructed` in the field log is why the
  old marker looked like it worked.
- **Graphics escalation ladder.** Three levels, each less demanding on the driver than the last:
  `hardware` → `software` (`disableHardwareAcceleration()`) → `safe` (additionally
  `disable-gpu-compositing`, `disable-gpu-rasterization`, SwiftShader for WebGL). The attempted
  level is written to `%APPDATA%\Xelun\graphics-level.json` **before** anything can crash, so a
  launch that dies before painting is visible to the next one, which starts a step lower. The level
  is confirmed and the counter reset as soon as a window reaches first paint, so a one-off crash
  costs exactly one degraded launch.
- **A fresh install no longer risks an infinite retry loop.** The state file distinguishes three
  cases — no record, recorded-and-confirmed, recorded-and-unconfirmed — and only the last escalates.
  Treating "no file" as "confirmed" would have written `confirmed: true` before the first launch had
  proved anything, and a crash on that launch would then repeat at the same level forever.

### Added

- **`crashReporter` is now armed**, with `uploadToServer: false` so nothing leaves the machine.
  Earlier diagnosis cited "no crash dump" as evidence the process had not reached the render stage;
  that inference was invalid, because Crashpad writes nothing unless `crashReporter.start()` has been
  called and this project never called it. Dumps now land in `%APPDATA%\Xelun\Crashpad\`, and
  `launcher.log` reports how many exist and the newest timestamp — `getLastCrashReport()` is not used
  because it stays `null` when uploading is disabled.
- **`child-process-gone` is logged.** A dead GPU or utility process takes the renderer with it and is
  reported on this channel rather than through any renderer event. Without the listener the only
  symptom is a window that never paints, which is indistinguishable from the bug being chased.
- **`did-finish-load` also confirms the graphics level.** It arrived 300 ms *before*
  `ready-to-show` on the development machine, so whichever comes first wins.

### Changed

- **`gpu:` log lines became `graphics:`** and now carry the level, the reason for choosing it, and
  what the previous launch left behind. Diagnosis section 10 accepts both spellings so an older log
  still parses without a false missing step, and it reports the persisted level plus any legacy
  `gpu-crash.marker` left by a 1.0.21- run.

### Verified

- Full startup on a clean profile: `graphics: level=hardware` → 16 trace lines → `did-finish-load` →
  `ready-to-show`, window shown.
- Escalation: forcing `{"level":"hardware","confirmed":false}` produced
  `level=software reason=previous launch died before first paint`, and that level then confirmed
  itself. Repeating with `software` produced `safe`. All three levels and the bottom-of-ladder
  no-op case were exercised; no loop and no out-of-range index.

## [1.0.21-preview] - 2026-11-22

The previous build fixed the launch and then died inside startup. This one finds out where, and
retries without hardware acceleration when the crash was there.

### Added

- **Step-by-step startup tracing.** Every step after `app.whenReady()` is now logged *before* it
  runs rather than after: `i18n.setLocale`, `applyTheme`, `new InjectService`, `registerIpc`,
  `updater.clearUpdateCache`, `createWindow`, and inside it the OS-version check, the
  `new BrowserWindow` call, and its return. A native crash does not unwind the stack, so
  `uncaughtException` never fires and the last line written is the only evidence of how far
  startup got — logging before each call makes that line name the guilty step. Field log from the
  previous build stopped at `whenReady` with three lines total, which named no suspect.
- **GPU crash marker and automatic retry.** `%APPDATA%\Xelun\gpu-crash.marker` is written
  immediately before `new BrowserWindow` and removed once it returns. If the process dies in that
  call, the marker survives and the next launch starts with `app.disableHardwareAcceleration()`,
  so a driver-induced crash self-heals instead of repeating forever. The marker is cleared on the
  next successful start, so one bad launch does not permanently cripple rendering.
- **`BT_DISABLE_GPU=1` and `--disable-gpu`** are honoured as explicit opt-outs, running before
  `app.whenReady()` — the GPU process is created during Chromium startup, so later is too late.
- **Diagnosis section 10** parses `launcher.log`, diffs it against the expected startup sequence,
  and names the first missing step together with what it means. A missing file is treated as major
  evidence (the app entry point never ran) rather than as absent data.

### Changed

- **`accentColor` and `roundedCorners` are only passed on Windows 11** (`build >= 22000`).
  Both describe Windows 11 composition. They are not the confirmed cause of the reported crash —
  Electron's own docs do not restrict them to Windows 11, and this build still cannot reproduce the
  field failure — but asking a Windows 10 compositor for Windows 11 behaviours gains nothing, and
  the guard costs one `os.release()` call.

### Fixed

- **`os` is now imported in `main.js`.** The new OS-version check needed it and the file only
  imported `path`, `fs` and `electron`.

A field report of "I double-click the launcher and absolutely nothing happens" traced to a failure
mode no amount of application logging could have caught, plus three older ways to fail silently.
All four are addressed, and this build leaves a trace on disk for every one of them.

### Fixed

- **`ELECTRON_RUN_AS_NODE` no longer stops the launcher from starting.** When that variable is
  present in the environment, the Electron binary refuses to boot as an application and runs as a
  bare Node interpreter instead: no window, no error, no log, exit code **0**. Reproduced on a known
  good build — the same exe started 1 process and no window with the variable set, and 5 processes
  with a visible window once it was cleared. The portable shell now deletes the variable (and
  `ELECTRON_NO_ATTACH_CONSOLE`) immediately before starting the app. The shell always runs before
  Electron, so this holds no matter what the parent process had set.
- **A window now appears even when the renderer never paints.** `ready-to-show` was the only call to
  `show()`, and it depends on the renderer finishing its first paint — a renderer that dies on a
  GPU driver, a virtual display adapter, or a script error during load left the window hidden
  forever, with nothing logged. A 10-second fallback now shows the window regardless and records
  why.
- **A crashed renderer is no longer invisible.** `render-process-gone`, `did-fail-load` and
  `did-finish-load` are wired to the startup log, and a dead renderer at least surfaces whatever
  frame exists instead of leaving nothing on screen.

### Added

- **`%APPDATA%\Xelun\launcher.log`.** Packaged builds have no console, so every startup
  warning used to go nowhere: a field report arrived with zero evidence and the only way to tell an
  application bug from an environment problem was to guess. The log now records the elevation
  verdict and any relaunch, the single-instance lock result, `whenReady`, window creation,
  `ready-to-show`, load failures, and any uncaught exception with its stack. Capped at 200 lines.

### Changed

- **The elevation probe is recorded even when it succeeds.** The `net session` probe is kept for
  now (it is correct when the Server service is running), but both its verdict and any relaunch
  attempt are written to the log, so this class of misjudgement can never again be silent.

A bare jump could start the timer before the first block was placed, and a failed run could restart
on the next jump. Both traced to one wrong question in the agent's fallback path.

### Fixed

- **No run starts before a block has actually been placed.** The agent used to open a run from a
  take-off whenever its block hook had not fired yet — but that is true from world join until the
  first right-click, so plain jumping lit up the HUD with a timer and entries, the fall into the
  void closed it as a failure, and the next jump opened another. The fallback now asks whether the
  client has a hookable `onPlayerRightClick` at all, which is a fact read from the injection table,
  and it stays off on every client where that hook exists.
- **A failed run is not restarted by the next jump.** The status test in `onJump` is now explicitly
  documented as the guard it is; `failRun` clears `isBridging`, but the two flags are written from
  different threads and only the status test holds the line.
- **A run cannot inherit the previous run's placement evidence.** `firstPlacementSeen` is cleared by
  `startRun()`, by `reset()` and by `onWorldChange()`, so a new world or a `/bt reset` starts with
  the gate closed again. It is set by a real placement and by nothing else.
- **A take-off no longer counts as placement evidence.** The fallback used to record one on the way
  in, which credited the label gates with a block that was never placed — enough for a bare jump to
  earn a `1.0 Flat`. Take-offs now go through their own `onTakeOff()` entry point and record nothing.

### Changed

- **`onBlockPlaced()` no longer means two different things.** "A block went down but the client
  cannot say which column" and "this is really a take-off" were both routed through the no-argument
  overload, so gating one gated the other and clients whose controller does not expose the block
  position would have stopped starting runs entirely. They are now separate entry points, and both
  funnel into one `onPlacement` so the gates cannot drift apart.

### Notes

- Offline acceptance is 219 assertions, all passing, including a replay of the reported sequence:
  join, jump, fall into the void, jump again, three times over, with the status staying `IDLE` and
  zero entries, then the first placement opening the run.
- The packaged injector's `agent.jar` grew from 344024 to 344075 bytes, which is the check that the
  new code is actually inside `Xelun.exe`; the jar was verified byte-for-byte at offset 178432
  of the exe. Deliverable: `Xelun-Launcher-1.0.19-preview.exe`, 115,427,366 B,
  md5 `1bf81d7ec2960a71261f3c391f8fc925`.

## [1.0.18] - 2026-11-21

Minimizing the window mid-drag could leave it stuck at 15% after restoring. Fixed.

### Fixed

- **Minimizing mid-drag no longer leaves the window dimmed.** A minimized window does not always
  deliver `blur` to the page, so the renderer's restore could simply never run — and the window came
  back at 15% with no way out. The main process now watches `minimize` / `hide` / `blur` itself and
  puts the opacity back, because it is the side that owns the value to restore.
- **Dimming no longer goes dead after such an interruption.** The renderer's "I am dimmed" flag is
  edge-triggered, so a restore it never heard about left the flag stuck at `true` and every later
  drag silently sent nothing. Main now notifies the panel when it restores on its own, and the panel
  drops the flag to match.

### Notes

- Verified against the packaged build with no stubs, reading the Win32 layered-window alpha from
  outside the app (`GetLayeredWindowAttributes`) rather than trusting `getOpacity()`: 20 assertions
  on the normal paths, 21 on the minimize scenario (five rounds at different restore delays, plus
  "the next drag still dims"), 6 on losing activation and closing the window mid-drag.

## [1.0.17] - 2026-11-21

While you drag the HUD stick the launcher's window drops to 15% so you can watch the HUD through it,
and snaps back the instant you let go. Nothing else touches the window's opacity.

### Added

- **The window dims while the stick is being moved.** The launcher sits on top of the game, so it
  used to hide the very HUD that was following the stick. It now goes to 15% for exactly as long as
  the value is changing, and returns to the opacity it had before the drag.
- **Only an actual change triggers it.** Opening the panel, pressing and holding without moving, and
  releasing without moving all leave the window alone; arrow keys behave the same way, including a
  step that is clamped away at 0% / 100%.

### Notes

- The opacity to restore is remembered in the main process, not in the UI: repeated "start" messages
  cannot ratchet the window down towards 15%, repeated "stop" messages are no-ops, and a gesture that
  never ends normally (focus loss, lost pointer capture, the panel being closed mid-drag) still
  restores — every exit path funnels through one abort handler, with an extra idempotent stop when
  the panel closes.
- No window is touched when the panel is merely open, and no opacity traffic is sent during ordinary
  settings interaction.

## [1.0.16] - 2026-11-21

The HUD section of the settings page says less. Three lines of grey helper text went away, and the
stick panel keeps only the one hint that tells you something you cannot see (Shift).

### Changed

- **The stick row, HUD X and HUD Y no longer carry a hint line.** The panel's label and its button
  already say what the row does, and the two percentage boxes sit directly beneath it — three stacked
  grey sentences were louder than the values they were explaining. The 0 / 100 / 50 meaning is still
  documented in the field table and in the architecture notes.
- **The stick panel lost its subtitle.** It restated what the moving preview block on the right
  already shows. Title, preview and readouts remain.
- **The remaining hint now names only the modifier**: "按住 Shift 可精细调节" / "Hold Shift for fine
  adjustment". Direction and the fact that the position survives closing are things the panel
  demonstrates on its own.

### Notes

- Both language packs were updated together; the three removed keys are gone from `zh-CN.json` and
  `en.json` alike.

## [1.0.15] - 2026-11-21

The HUD now follows the stick instead of stepping after it: while the stick moves, the agent re-reads
the config twenty times a second, and it drops back to its idle cadence the moment the drag ends.

### Changed

- **Fast polling while the HUD stick is held.** The launcher writes `hudStickUntil=<epoch ms>` into
  the config for as long as the gesture lasts; the agent polls every 50 ms while that lease is alive
  and every 500 ms otherwise. The file is the only channel — no socket, no second file — and the
  lease expires on its own, so a launcher killed mid-drag cannot pin the agent at 20 Hz.
- **A drag is written every 50 ms instead of 90 ms**, so each fast poll finds a fresh value. Together
  that is roughly twenty position updates a second on screen instead of two.
- **Reload logging is throttled to one line a second**, and the translation dictionary is reloaded
  only when the language actually changed — at twenty reloads a second both were pure overhead.

### Notes

- The lease is runtime state, not a setting: any ordinary write drops it, the UI never shows it, and
  anything that is not a positive integer is treated as idle.
- The bundled agent was rebuilt; restart the client for the in-game half to pick it up.

## [1.0.14] - 2026-11-21

The HUD no longer jumps when the anchor crosses the midpoint — in the launcher's preview and in game.

### Fixed

- **Crossing 50% no longer throws the panel across the screen.** The anchor used to pin the near edge
  at or below 50 and the far edge above it, so a 240 px panel shifted its own width the instant the
  number passed the midpoint. Both axes did it, and both the preview and the real HUD did it. The
  percentage now measures the **free travel**: 0 is flush against the left/top, 100 flush against the
  right/bottom, 50 dead centre, and one step of the number is one step of the panel. The whole range
  stays reachable, the panel still never leaves the canvas, and the same value means the same
  relative spot at any resolution.
- **Preview and game agree again.** The launcher's preview block and `GlHud.resolveAnchor` use the
  same formula, so what the stick shows is where the panel lands. The bundled agent was rebuilt;
  restart the client for the in-game half to pick it up.
- **The hint under the two boxes says what the number means**: `0 = flush left/top, 100 = flush
  right/bottom, 50 = centred`.

## [1.0.13] - 2026-11-21

The HUD anchor can now be dragged into place instead of typed in, without giving up the boxes that
still hold the exact numbers.

### Added

- **HUD quick adjust.** A new row sits between "HUD scale" and "HUD X", with a button that opens a
  virtual stick. It edits `hudXPercent` / `hudYPercent` together: dragging right moves the anchor
  across the screen, dragging down moves it towards the bottom. Writes are coalesced to ~90 ms and
  the value held at release is always flushed, so the game keeps up without the launcher rewriting
  every client config on every pixel. Hold Shift for a quarter of the travel, or use the arrow keys
  for 1% steps (0.1% with Shift).
- **The panel previews the anchor, not just the numbers.** A 16:9 stand-in puts the block in the
  same place, with the same formula the agent uses, so what you line up is what the HUD does.
- **The result survives closing.** Every step lands in the same config file the two number boxes
  edit, and those boxes are refreshed live while dragging — the manual path is untouched, and
  leaving the panel can never roll anything back.

### Fixed

- **A fresh config no longer comes up with a half-size HUD.** `hudScale` was the one range field
  without a default, so the launcher's first write filled in the slider minimum (0.5) while the
  agent's own default is 1.0. The written default is now 1.

## [1.0.12] - 2026-11-20

Mirror list replaced, and the download path got three hard checks so a transfer that never
crossed the network can no longer pass as complete.

### Changed

- **Mirror routes are now gh-proxy.org, github.chenc.dev and ghp.keleyaa.com.** The previous
  three (gh-proxy.com, ghproxy.imciel.com, ghproxy.net) are gone, with no fallback kept behind.
  gh-proxy.org answers the Release asset and api.github.com directly; chenc.dev folds `https://`
  into `https:/` with a 301 before serving; keleyaa proxies the asset through a 302 and answers
  403 on api.github.com because its egress IP is shared with other users.

### Fixed

- **Downloads no longer consult Chromium's HTTP cache.** Every mirror replies
  `Cache-Control: public, max-age=60` while the direct route says `no-cache`, so a cached body
  could finish "downloading" at disk speed — a 115 MB bar filling in seconds while nothing
  crossed the network. Requests now carry `cache: false` plus `Cache-Control: no-cache`.
- **A short body fails as `truncated`.** The transfer used to resolve whenever the stream ended,
  even with fewer bytes than Content-Length, which left the bar at 100% before the checksum
  complained. Received bytes are now compared against Content-Length at the download step.
- **Every attempt starts from a clean file.** The destination is deleted before the request and
  again after a failure, so a leftover from an earlier attempt cannot pass as this result.

### Added

- **`apply.log` now records the transfer**: route, bytes received vs Content-Length, elapsed
  time, MB/s and the checksum outcome. A three-second update now shows up as an implausible
  MB/s figure instead of going unnoticed.

## [1.0.11] - 2026-11-20

Log export finally ships the client logs, the update source moves to
`GuangDongPerson/bridgetap-launcher`, and the portable build no longer reuses an old extraction
directory.

### Fixed

- **Client logs were never exported.** Badlion writes its game log to
  `<gameDir>\logs\blclient\minecraft\latest.log` (the launcher passes `-DlogLocation`), not to
  `<gameDir>\logs\latest.log`; Lunar writes to
  `%USERPROFILE%\.lunarclient\profiles\<profile>\logs\latest.log`, not to `.lunarclient\logs\game\`.
  Both were looked up in paths the clients never use, so every bundle came out without them.
- **Lunar profiles are discovered at export time** and the most recently written one wins, so 1.8
  and 1.21 installs both resolve without hardcoding a version.
- **Log freshness is recorded.** `README.txt` and `system-info.txt` now list the modification time
  of every file, which separates the live log from a previous session leftover.

### Changed

- **Update source moved.** `homepage`, `repository`, the about-page link and the updater `REPO`
  constant now point at `https://github.com/GuangDongPerson/bridgetap-launcher`. The API URL and the
  asset-URL check both derive from `REPO`, so update check, download and trust validation follow in
  one place.
- Version bump: the portable shell extracts to `%LOCALAPPDATA%\Xelun\app\<version>`, so a
  same-version rebuild used to keep running the copy extracted earlier. A new version number
  guarantees the rebuilt app is the one that starts.

## [1.0.10] - 2026-11-19

Renames the product from an injector to a launcher, trims the guide row, and adds a maximise
button.

### Changed

- **Naming.** The eyebrow reads `XELUN · EXTERNAL LAUNCHER` and `SETTINGS · LAUNCHER & MOD`,
  the settings panel is `Launcher settings`, and the about card credits the `Launcher author`.
  The two settings rows now say auto-launch / launch delay.
- **Devices page.** Headline is `Pick a client`. The guide boxes are compact one-liners
  (`Launch Badlion or Lunar Client`, `Click the launch button below`); the second line of the
  first box is gone and the pair is about a third shorter.
- **Primary button.** `Launch` by default, `Launched` once attached (was Inject / Injected).
- **Title bar.** The status pill and the log-folder button are gone; a maximise button now sits
  between minimise and close.
- The window corner goes flat while maximised, otherwise the desktop shows through the arcs.

### Fixed

- The title-bar buttons keep their right edge after the status pill was removed: the actions row
  carries the `margin-left: auto` itself instead of inheriting it from the pill wrapper.

## [1.0.9] - 2026-11-19

Stops Windows from tinting this window's border with the system accent colour.

### Fixed

- **Pale blue outline.** With "Show accent colour on title bars and window borders" enabled,
  Windows 11 paints the 1px window border in the accent colour, which reads as a pale blue ring
  around a dark window. The window is now created with `accentColor: false`, the documented
  per-window switch: the system setting and every other window are untouched.

## [1.0.8] - 2026-11-19

Removes the ring the window grew in 1.0.6. The corners are a single arc again.

### Fixed

- **No border around the content.** 1.0.6 drew the corner as two concentric arcs - a ring of 8px
  padding in the frame colour with the surface inset inside it, `26 = 18 + 8`. The geometry was
  right, but eight pixels of frame reads as a border around the window, which is not what the
  reference app does. `.shell` now carries one 12px radius and the surface runs to the edge.
- The pseudo-element that painted the inner surface is gone; `--shell-gradient` is back on the
  shell itself.

### Changed

- `--shell-pad` / `--r-shell-inner` / `--r-shell` are replaced by `--r-window` (12px).

## [1.0.7] - 2026-11-19

The window background and the frame colour are now read from the stylesheet instead of being
duplicated in the main process.

### Changed

- `--shell-frame-light` / `--shell-frame-dark` in `tokens.css` are the only definition of these
  colours. `main.js` parses them at startup and hands the value to `BrowserWindow`, so the frame
  and the window cannot drift apart.
- The parse is lazy and falls back to the previous hard-coded pair if a variable is renamed; it
  logs `[theme] frame colours: ...` on startup, so a mismatch is visible in the log instead of in
  the corners.

## [1.0.6] - 2026-11-18

The main window now draws its own frame, with the two corner arcs sharing a centre.

### Changed

- **Concentric window corners.** The frame is one ring of padding in the frame colour and the
  surface sits inside it, so the outer radius is the inner one plus that padding (26 = 18 + 8).
  Giving both edges the same radius is what pinches a nested corner: the arcs then have
  different centres and the gap between them narrows towards the diagonal.
- The decoration layer is clipped to the surface radius, so the glows no longer run past the
  corner, and both arcs carry a hairline so the outer one does not vanish into the window colour.

## [1.0.5] - 2026-11-18

Fixes the HUD background stacking to solid black on clients where the primary draw site never
enters, and adds a log reader that explains why a site did not fire.

On the reported Badlion session the primary site (`renderGameOverlay`, site 0) installed cleanly
and was never entered; the tooltip site (site 8) points at the same class and never entered
either, so the overlay fell back to `updateDisplay` (site 3). That path painted the panel twice -
once into the window, once into the offscreen frame - and the second copy is not cleared until the
next blit. Each frame therefore stacked another 62%-alpha black background until the panel read as
a solid mask.

### Fixed

- **Double paint on the update path.** The screenshot copy is now limited to the swap site, where
  the two passes really target different buffers. `updateDisplay` paints once.

### Added

- `scripts/diagnose-sites.py`: reads an `agent.log` or an exported log bundle, splits it into
  sessions, and states per site whether the hook was installed, whether the method was ever
  entered, which site won the draw lock and why the others were skipped. Exit code 1 when the
  requested site never fired.

## [1.0.4] - 2026-11-17

Restores the failure report for an ordinary void fall, which 1.0.3 lost, and stops closing a run
while the player is still walking to the plate.

The upstream `Teleport` branch had never been ported: `JumpSignals.isUpwardTeleport` existed but
nothing called it. That was invisible while the fall check fired on the first frame below the
line, because the run was already over before a rescue could arrive. With the 50-tick grace window
a server that pulls a falling player back to the island now rescues them *before* any verdict, and
the landing clears every counter - so nothing was ever reported.

### Fixed

- **Void fall reported again.** A one-tick rise of more than 1.5 blocks closes the run: `Void` when
  the previous sample was already below the fall line, `Teleport` otherwise.
- **Walking to the plate is not a stall.** The stall counter only advances on ticks with no
  horizontal movement, so the last stretch of the finish island no longer trips it.
- The failure line now carries `drop=` and `prevY=`, so a rescue shows the height it fell from
  instead of the height it was pulled back to.

## [1.0.3] - 2026-11-17

Fixes a false "void fall" on a jump down to a lower finish island. The fall check compared the
current height against the last grounded height and fired as soon as the drop passed 2.5 blocks,
which a jump down to the finish island does on the way down - several ticks before the feet land.
The run was closed in the air, so the plate press that followed had nothing left to close and the
HUD reported a failure for a successful run.

### Fixed

- **Void detection.** A drop is only a suspicion now. The run is closed after 50 consecutive
  airborne ticks, not on the first frame below the line; touching down clears the counter, so a
  jump down to a lower island - or onto a lower stretch of bridge - continues normally.
- **Premature stall detection.** The five-tick check became 60 grounded ticks and is reported as
  `Stalled`. Five ticks was shorter than the walk from the landing spot to the plate, so a
  successful jump down was closed as a failure before the plate could be pressed.
- **Failed-run time.** The grace window is spent falling, so a failed run now reports up to its
  last jump instead of carrying the extra two and a half seconds.

### Changed

- `agent.log` failure reasons: `Void` stays, `Missed Jump` becomes `Stalled`.

## [1.0.2] - 2026-11-17

Fixes the updater, which could never finish a download: the 15-second timer was armed when the
request started and never cleared once the response headers arrived, so it acted as a hard
deadline for the whole transfer. At the observed 2.8 MB/s the 115 MB package needed ~39 seconds,
and every attempt aborted at about 42 MB with a bare "timeout".

### Fixed

- **Download timeout.** The connection timeout and a transfer stall timeout are now separate:
  15 seconds to receive headers, then 30 seconds without a single byte before giving up.
- **Silent waiting.** The update dialog now shows a live readout while downloading — progress bar,
  percentage, downloaded/total size and current speed, refreshed about 8 times per second.
- **Unhelpful error text.** A timeout or a stalled transfer now says so in the user's language
  instead of printing the raw string "timeout".

### Changed

- Progress events are throttled to ~8 per second instead of one IPC message per network chunk,
  which also removes a measurable slowdown of the transfer itself.

## [1.0.1] - 2026-11-17

Maintenance release with no functional change. The version was bumped so the built-in updater
could be verified end to end against a published release: detection, download, SHA256 check and
replacement of the running executable.

### Changed

- Build-output paths in the documentation, package metadata and packaging comments follow the
  current version number.

## [1.0.0] - 2026-11-17

First stable release. The injector is a portable Windows executable that performs an
in-memory injection into a running Minecraft 1.8.9 client, so no Forge or Fabric install,
no modified client jar and no extra launch arguments are required.

### Added

- **Injection chain** — `CreateRemoteThread` + `LoadLibraryW` delivers `payload.dll` into
  the client process; the payload acquires JVMTI and appends `agent.jar` to the bootstrap
  class loader search. This also works on clients started with
  `-XX:+DisableAttachMechanism`, where the standard attach API is unavailable.
- **Client support** — Lunar Client, Badlion Client and vanilla 1.8.9. The target is
  identified by window title plus launch arguments rather than by installation path,
  because some clients install their libraries inside another client's directory.
- **Bridge HUD** — run time, jump entries, coordinate decimals and detection axis; six
  display modes; yields to the tab list while the player list key is held; ten independent
  colour slots; position and scale adjustable from the settings page.
- **In-game commands** — `/bt toggle`, `/bt reset`, `/bt axis auto|X|Z`, `/bt chat`.
- **Updater** — probes three mirror routes for latency and throughput, lets the user pick a
  route or go direct, verifies SHA256 before replacing the executable, and rolls back if the
  replacement fails. A release without a published checksum is refused on purpose.
- **Log export** — a single archive containing the agent log, the native injection log, the
  mod log, the client log, `bootstrap.ini` and a system summary.
- **Uninstall** — removes the program's own settings and cache while leaving the in-game
  configuration untouched.
- **Bundled MiSans** — variable font shipped as 56 subset shards, so the interface looks the
  same on machines that do not have the font installed.

### Changed

- The portable build extracts once per version into
  `%LOCALAPPDATA%\Xelun\app\<version>`; launching the same version again skips the
  extraction step entirely.
- Injection is only reported as successful after the agent has really started (the agent log
  or `payload init complete` must appear) instead of trusting the DLL load return value.
- Source comments and documentation are bilingual, English first.

### Fixed

- **Void detection used the wrong baseline** — the run start height was used instead of the
  last grounded height, so a bridge built downwards was flagged as a void fall after three
  blocks. In one field session this produced 98 false failures out of 98 runs.
- **A failed run could restart while still falling** — the cooldown alone allowed a new run
  to start 5 ticks after a failure even in mid-air, so the HUD never stopped counting. A
  ground contact within the last 12 ticks is now required.
- **Java 8 and Java 11 clients refused the agent** — the jar was built with `--release 17`
  (major 61 bytecode) and failed with `Bootstrap not loadable from bootstrap`; it now targets
  Java 8 (major 52).
- **The log bundle missed its most useful file** — `inject-native.log`, the only record of
  the `jvm.dll → JVMTI → jar → class` chain, is now collected.
- **The portable executable exited silently on double-click** — the elevation probe relied on
  `net` being on `PATH`; it now uses the absolute `%SystemRoot%\System32\net.exe` and treats a
  failed probe as already elevated.
- **The version shown in Settings was a hardcoded fallback** — it now comes from
  `app.getVersion()`.
- **The injection notice promised features that did not exist** — it mentioned pressing F2 and
  a `/bt status` command; both were removed in favour of pointing at `/bt`.

### Known limitations

- One injection per client process: agent classes can only be defined once per JVM. Restart
  the client completely (make sure `javaw.exe` is gone) to apply changes.
- Minecraft 1.8.9 only; the class names and render chain of 1.12+ are not adapted.
- Windows 10/11 x64 only.
- `1.5.x-preview` builds do not receive this version automatically, because `1.0.0` compares
  lower than `1.5.26`; those users have to download the release manually.


# 更新日志

本文件记录本项目的所有重要变更。
格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，
版本号遵循[语义化版本](https://semver.org/lang/zh-CN/)。

## [1.0.18] - 2026-11-21

拖动途中最小化窗口，还原后可能一直卡在 15%。已修。

### 修复

- **拖动中最小化不会再留下变淡的窗口。** 最小化的窗口不一定把 `blur` 送到页面，渲染层那次还原就
  可能根本没跑——窗口还原后停在 15% 且无路可回。现在主进程自己盯着 `minimize` / `hide` / `blur`，
  由它负责还原，因为"要还原成多少"本来就归它管。
- **这种中断之后变淡也不会再失效。** 渲染层那个"我正在变淡"的标记是边沿触发的：一次它没听到的
  还原会把这个标记留在 `true`，之后每次拖动都悄悄什么也不发。现在主进程自己还原时会通知面板，
  面板收到就把标记对齐。

### 说明

- 验证是对着打包产物、零桩跑的，而且从应用外部读 Win32 分层窗口的 alpha
  （`GetLayeredWindowAttributes`），不信 `getOpacity()` 的自报：常规路径 20 条断言，最小化场景 21 条
  （五轮、还原延迟各不相同，外加"下一次拖动仍能变淡"），失去激活与拖动中关闭窗口 6 条。

## [1.0.17] - 2026-11-21

拖摇杆时启动器窗口压到 15%，能透过它看见 HUD 在动；一松手立刻还原。除此之外任何情况都不碰窗口透明度。

### 新增

- **拖动摇杆期间窗口变淡。** 启动器压在游戏上，本来正好挡住那个跟着摇杆走的 HUD。现在只在数值
  变化期间降到 15%，松手回到拖动前的透明度。
- **只有"真的变了"才触发。** 打开面板、按住摇杆不动、按下就松，都不碰窗口；方向键同样如此，
  包括在 0% / 100% 处被夹掉、一步没走的那一下。

### 说明

- 要还原的透明度记在主进程，不记在界面里：重复的"开始"不会把窗口一路往 15% 上拉，重复的"结束"
  什么也不做；手势没有正常结束（失焦、指针捕获丢失、拖到一半关掉面板）也照样还原——所有出口都
  汇总到一个中止处理，面板关闭时再补一次幂等的结束。
- 只是打开面板、或者平时在设置页操作，完全不碰窗口透明度。

## [1.0.16] - 2026-11-21

设置页的 HUD 那一段少说了几句。三行灰色说明文字删掉了，摇杆面板只留下唯一一条"看不出来"的提示（Shift）。

### 变更

- **摇杆行、HUD 横向、HUD 纵向都不再挂说明小字。** 行的标题和右边的按钮已经说清了这一行干什么，两个百分比
  输入框就紧跟在下——三行叠着的灰字比它们要解释的数值还吵。0 / 100 / 50 的含义仍然记在字段表和架构文档里。
- **摇杆面板去掉了副标题。** 它说的就是右边那块跟着动的预览已经在展示的事。标题、预览、两个读数都保留。
- **剩下那条提示只讲修饰键**：「按住 Shift 可精细调节」/「Hold Shift for fine adjustment」。
  方向和"关掉后位置还在"，面板自己演示得比文字清楚。

### 说明

- 两套语言包同步改动，删掉的三条键在 `zh-CN.json` 和 `en.json` 里都不再存在。

## [1.0.15] - 2026-11-21

HUD 现在是跟着摇杆走，不再是"蹦着"跟。摇杆一动，agent 一秒重读配置 20 次；一松手立刻回到原来的节奏。

### 变更

- **按住摇杆时快轮询。** 手势持续期间，启动器把 `hudStickUntil=<epoch 毫秒>` 写进配置文件；agent 在租约
  有效期内每 50ms 读一次，其余时间仍是 500ms。文件本身就是唯一的通道——不需要 socket、不需要第二个文件；
  租约也会自己过期，所以启动器在拖动中崩掉不会把 agent 钉在 20Hz。
- **拖动时每 50ms 写一次**（原来是 90ms），这样每次快读都能拿到新值。两者合起来，屏幕上大约是每秒
  20 次位置更新，而不是 2 次。
- **重载日志限到一秒一条**，翻译字典也只在语言真的变了时才重读——一秒 20 次重载时，这两件事纯属浪费。

### 说明

- 租约是运行时状态，不是设置：任何普通写入都会把它删掉，界面不显示，非正整数一律当空闲。
- 随包的 agent 已重新构建，游戏内那半边需要重启客户端才会换上新逻辑。

## [1.0.14] - 2026-11-21

HUD 越过中心线时不再跳了——启动器预览和游戏里都不跳。

### 修复

- **横向 / 纵向跨过 50% 时，面板不再整块甩到另一边。** 原来的锚点在 ≤50 时钉近端、>50 时钉远端，
  于是 240 px 的面板在数字跨过中点的一瞬间会横移自身一个宽度，两个轴都这样，预览和真实 HUD 都这样。
  现在百分比量的是**可移动余量**：0 贴住左/上边，100 贴住右/下边，50 正中，数字走一步面板就走一步。
  整个区间仍然都到得了，面板也仍然不会出画布，同一个数字在任何分辨率下都是同一个相对位置。
- **预览和游戏重新对齐。** 启动器的预览块和 `GlHud.resolveAnchor` 用同一套公式，摇杆上看到的就是落地位置。
  随包的 agent 已重新构建，游戏内那半边需要重启客户端才会换上新逻辑。
- **两个数字框下面的说明改成讲清楚含义**：`0 = 贴左/贴上，100 = 贴右/贴下，50 居中`。

## [1.0.13] - 2026-11-21

HUD 位置现在可以直接拖到位，不用再一格一格敲数字，而那两个数字框照旧管用。

### 新增

- **HUD 快捷调整。** 设置页在「HUD 缩放」和「HUD 横向位置」之间多了一行，点按钮打开虚拟摇杆。
  摇杆同时改 `hudXPercent` / `hudYPercent`：向右拖把 HUD 移向右边，向下拖移向底部。
  写入按约 90ms 合流，松手时手上的值必定补写一次，所以游戏里跟得上，启动器也不会每挪一个像素
  就把每个客户端的配置重写一遍。按住 Shift 行程缩到四分之一；方向键每下 1%（带 Shift 是 0.1%）。
- **面板预览的是锚点，不只是数字。** 一块 16:9 的示意图按与 agent 相同的公式摆放，
  对齐的是什么，游戏里就是什么。
- **关掉面板结果不会丢。** 每一步都落进那两个数字框改的同一份配置文件，拖动期间数字框也会实时刷新——
  手动调节那套完全没动，退出面板也不可能把值回滚。

### 修复

- **新建配置不会再把 HUD 弄成一半大小。** `hudScale` 是唯一没有默认值的滑块字段，于是启动器第一次
  写入时填的是滑块下限 0.5，而 agent 自己的默认是 1.0。现在写入的默认值就是 1。

## [1.0.12] - 2026-11-20

换掉镜像线路，并给下载链路补了三道硬校验：没真正经过网络的"下载"不能再被当成完成。

### 变更

- **镜像换成 gh-proxy.org、github.chenc.dev、ghp.keleyaa.com。** 原来的三条
  （gh-proxy.com、ghproxy.imciel.com、ghproxy.net）全部移除，没有保留兜底。
  gh-proxy.org 对 Release 资产和 api.github.com 都是直出；chenc.dev 会先把 `https://`
  折叠成 `https:/` 回 301 再服务；keleyaa 的资产走 302，查更新则因出口 IP 与他人共用而回 403。

### 修复

- **下载不再走 Chromium 的 HTTP 缓存。** 三条镜像都回 `Cache-Control: public, max-age=60`，
  而直连是 `no-cache`，一旦命中缓存，115 MB 就是按磁盘速度"下完"的——进度条几秒跑满，
  网络上什么都没发生。现在请求带 `cache: false` 与 `Cache-Control: no-cache`。
- **收到的字节少于 Content-Length 直接报 `truncated`。** 原来的实现只要流结束就算成功，
  哪怕字节不够，于是进度条先走满、再由校验报错。现在在下载这一步就比对长度。
- **每次下载都从干净文件开始。** 请求前删除目标文件，失败后再删一次，
  上一次的残留不会被当成这次的结果。

### 新增

- **`apply.log` 记录传输过程**：线路、收到字节 / Content-Length、耗时、MB/s、校验结果。
  三秒下完这种异常会以不合理的 MB/s 留在日志里，而不再无声无息。

## [1.0.11] - 2026-11-20

日志导出终于能带上客户端日志了；更新源换到 `GuangDongPerson/bridgetap-launcher`；便携版也不再复用旧的解包目录。

### 修复

- **客户端日志一直没被导出。** Badlion 的游戏日志写在
  `<gameDir>\logs\blclient\minecraft\latest.log`（启动器会传 `-DlogLocation`），不是
  `<gameDir>\logs\latest.log`；Lunar 写在
  `%USERPROFILE%\.lunarclient\profiles\<profile>\logs\latest.log`，不是 `.lunarclient\logs\game\`。
  两处都查错了位置，所以每次导出的包里都没有它们。
- **Lunar 的 profile 改成导出时现扫**，取最近写入的那一份，1.8 和 1.21 两种安装都不用写死版本。
- **日志带上时间戳。** `README.txt` 与 `system-info.txt` 为每个文件记录修改时间，好区分"这次跑的"
  和"上次留下的"。

### 变更

- **更新源换了。** `homepage`、`repository`、关于页链接和更新器的 `REPO` 常量统一指向
  `https://github.com/GuangDongPerson/bridgetap-launcher`。API 地址与资产 URL 校验都由 `REPO`
  推导，检查、下载、信任校验三处一起生效。
- 版本号上调：便携版会解包到 `%LOCALAPPDATA%\Xelun\app\<版本>`，同版本重打包会继续跑早先
  解出来的那份。换版本号才能保证启动的是新构建。

## [1.0.10] - 2026-11-19

产品定位从「注入器」改成「启动器」，引导格改成单行，并补上最大化按钮。

### 变更

- **命名。** 眉标改为 `XELUN · EXTERNAL LAUNCHER` 与 `SETTINGS · LAUNCHER & MOD`，
  设置面板标题为「启动器设置」，关于页署名「启动器作者」；两个设置项改成「自动启动」与
  「自动启动等待时长」。
- **设备页。** 主标题改为「选择客户端」。两个引导格压成单行（「启动 Badlion 或 Lunar Client」
  「点击下方启动按钮」），第一个格子的第二行删掉，整体矮了约三分之一。
- **主按钮。** 默认「启动」，注入成功后显示「已启动」（原为「开始注入」/「注入完成」）。
- **标题栏。** 去掉状态胶囊和打开日志目录按钮，最小化与关闭之间新增最大化按钮。
- 最大化时窗口圆角归零，否则四角会露出桌面。

### 修复

- 删掉状态胶囊后标题栏按钮仍靠右：原本由胶囊容器撑开的 `margin-left: auto` 移到了按钮组
  自己身上。

## [1.0.9] - 2026-11-19

不再让 Windows 把系统强调色染到这个窗口的边框上。

### 修复

- **淡蓝色轮廓。** 系统开启「在标题栏和窗口边框上显示强调色」时，Win11 会把那 1px 窗口边框
  染成强调色，深色窗口上就是一圈淡蓝。现在创建窗口时带 `accentColor: false` —— 官方给的
  按窗口开关，系统设置不动，其他窗口也不受影响。

## [1.0.8] - 2026-11-19

去掉 1.0.6 给窗口加上的那圈框，四角回到单条弧。

### 修复

- **内容外面不再有一圈边框。** 1.0.6 把角画成两条同心弧 —— 8px 的内边距填边框色、表面缩在
  里侧，`26 = 18 + 8`。几何是对的，但 8 像素的框看起来就是窗口多了一圈边框，跟参考的样子
  不是一回事。现在 `.shell` 上只有一条 12px 的圆角，表面直接铺到边。
- 画内层表面的伪元素删掉了，`--shell-gradient` 回到 shell 本身。

### 变更

- `--shell-pad` / `--r-shell-inner` / `--r-shell` 由 `--r-window`（12px）取代。

## [1.0.7] - 2026-11-19

窗口底色与边框色改成从样式表读取，主进程里不再留第二份。

### 变更

- 这两个颜色只在 `tokens.css` 的 `--shell-frame-light` / `--shell-frame-dark` 定义一次，
  `main.js` 启动时解析后交给 `BrowserWindow`，边框和窗口不会再漂移。
- 解析是惰性的；变量被改名时回退到原来那对硬编码值，并在启动时打一行
  `[theme] frame colours: ...` —— 不一致先在日志里看见，而不是先在角上看见。

## [1.0.6] - 2026-11-18

主窗口改成自己画一圈框，两条圆角弧共用一个圆心。

### 变更

- **窗口四角同心。** 框是一圈内边距填边框色，表面缩在里侧，所以外圆角 = 内圆角 + 内边距
  （26 = 18 + 8）。两条边用同一个半径才是嵌套圆角发尖的原因：圆心不重合，缝隙会沿对角线
  越收越窄。
- 装饰层按表面半径裁切，辉光不再从角上跑出去；两条弧各描一圈细线，外层弧不会溶进窗口底色。

## [1.0.5] - 2026-11-18

修复「主绘制站点进不去时，HUD 背景叠成纯黑」的问题，并加了一个读日志判断站点为何不触发的工具。

出问题的 Badlion 会话里，主站点（`renderGameOverlay`，site 0）钩子装得好好的，方法却一次都没进；
tooltip 站点（site 8）指向同一个类，同样一次没进。于是退到 `updateDisplay`（site 3），而那条路径
把面板画了两遍 —— 一遍到窗口，一遍到离屏帧，后者直到下一次 blit 才清。每帧再叠一层 62% 的黑底，
很快就成了纯黑遮罩。

### 修复

- **update 路径的重复绘制。** 截图拷贝只保留给 swap 站点，那里两遍确实画到不同缓冲；
  `updateDisplay` 只画一遍。

### 新增

- `scripts/diagnose-sites.py`：读取 `agent.log` 或导出的日志包，按会话切分，逐站点给出
  「钩子是否安装、方法是否被调用、谁抢到了绘制权、其余站点为何被跳过」。目标站点从未触发时
  退出码为 1。

## [1.0.4] - 2026-11-17

恢复 1.0.3 弄丢的普通掉虚空提示，并修掉「还在走向压力板就被判卡住」。

上游的 `Teleport` 分支一直没移植：`JumpSignals.isUpwardTeleport` 存在，但没有任何地方调用。
旧版本看不出来，因为跌破判定线的那一帧就收尾了，救援根本来不及发生。改成 50 tick 宽限之后，
服务器会在任何判定作出之前把人从虚空里拉回岛上，落地又把所有计数清零 —— 于是什么都不报。

### 修复

- **掉虚空重新有提示。** 一 tick 上升超过 1.5 格即收尾：上一帧已经低于判定线记 `Void`，
  否则记 `Teleport`。
- **走向压力板不算卡住。** 停滞计数只在没有水平位移的 tick 上累加，终点岛最后一段不会再误触。
- 失败日志补 `drop=` 与 `prevY=`，被救回时能看出是从多高掉下来的。

## [1.0.3] - 2026-11-17

修复「跳到更低的终点岛」被误判成掉虚空。原来的判定拿当前高度对比最近一次落地高度，跌破 2.5 格就
立刻收尾 —— 而跳向更低的终点岛在下坠途中必然穿过那条线，比落地早好几 tick。于是这一局在空中就被
判死，后面踩到压力板时已经没有局可收，成功的跑法被报成失败。

### 修复

- **虚空判定。** 跌破那条线现在只是「可疑」，要连续 50 tick 不落地才收尾；落地会清零计数，
  所以跳向更低的岛、或落到更低的一段桥面都能正常继续。
- **过早的停滞判定。** 原来的 5 tick 改为落地 60 tick，日志名改为 `Stalled`。5 tick 比
  「落点到压力板」的步行时间还短，成功跳下去反而在踩板前被判死。
- **失败成绩。** 宽限期是在下坠，失败时只报到最后一跳，不再凭空多出两秒半。

### 变更

- `agent.log` 的失败原因：`Void` 不变，`Missed Jump` 改为 `Stalled`。

## [1.0.2] - 2026-11-17

修复更新器「永远下不完」的问题：15 秒的定时器在请求发出时就开始计时，响应头回来之后也没有清除，
于是它变成了整个传输的硬性上限。实测 2.8 MB/s 下 115 MB 的包需要约 39 秒，每次都在 42 MB 左右
以一句光秃秃的 "timeout" 中止。

### 修复

- **下载超时。** 连接超时与传输空闲超时拆成两个：收到响应头最多等 15 秒，此后连续 30 秒收不到
  一个字节才判定失败。
- **静默等待。** 下载时更新弹窗显示实时读数：进度条、百分比、已下载/总大小、当前速度，
  约每秒刷新 8 次。
- **错误提示不可读。** 超时或传输中断现在用界面语言说明原因，而不是直接打印 "timeout"。

### 变更

- 进度事件从「每个网络分片一次 IPC」改为约每秒 8 次，顺带消除了对传输速度本身的拖累。

## [1.0.1] - 2026-11-17

维护版本，无功能性变更。递增版本号是为了对着已发布的 Release 端到端验证内置更新器：
版本检测、下载、SHA256 校验，以及替换正在运行的可执行文件。

### 变更

- 文档、包元数据与打包注释里的产物路径跟着版本号更新。

## [1.0.0] - 2026-11-17

第一个正式版。注入器是一个便携式 Windows 可执行文件，向运行中的 Minecraft 1.8.9 客户端
做内存注入 —— 不需要装 Forge / Fabric，不需要替换客户端 jar，也不需要加启动参数。

### 新增

- **注入链路** —— `CreateRemoteThread` + `LoadLibraryW` 把 `payload.dll` 投递进客户端进程，
  payload 获取 JVMTI 后把 `agent.jar` 追加到 bootstrap 类加载器的搜索路径。对以
  `-XX:+DisableAttachMechanism` 启动的客户端同样有效（标准 attach 接口在那种情况下不可用）。
- **客户端支持** —— Lunar Client、Badlion Client、原版 1.8.9。目标进程靠窗口标题加启动参数
  判定，不靠安装路径 —— 有些客户端会把整套库装进另一个客户端的目录里。
- **桥速 HUD** —— 当前用时、跳跃条目、坐标小数位与判定轴；六种显示模式；按住玩家列表键时
  自动让位；十个独立颜色槽；位置与缩放在设置页可调。
- **游戏内命令** —— `/bt toggle`、`/bt reset`、`/bt axis auto|X|Z`、`/bt chat`。
- **更新器** —— 实测三条镜像线路的延迟与吞吐，由用户选择线路或直连；替换前校验 SHA256；
  覆盖失败自动回滚。没有公布校验值的版本会被直接拒绝，这是刻意的。
- **日志导出** —— 一个压缩包内含 agent 日志、原生注入日志、模组日志、客户端日志、
  `bootstrap.ini` 与系统信息摘要。
- **卸载** —— 只清理本程序自己的设置与缓存，游戏内的配置原样保留。
- **内置 MiSans** —— 以 56 个分片形式随包分发可变字体，未安装该字体的机器上界面观感一致。

### 变更

- 便携版按版本解压到 `%LOCALAPPDATA%\Xelun\app\<version>`，同版本二次启动完全跳过解压。
- 注入结果不再以 DLL 是否加载成功为准，必须等到 agent 真正跑起来（agent 日志或
  `payload init complete` 出现）才报成功。
- 源码注释与文档改为英中双语，英文在前。

### 修复

- **虚空判定基准用错了** —— 原来拿起跑高度当基准，而不是「最近一次落地的高度」，导致往下搭的
  桥在第三块之后被判成掉虚空。某次实机测试里 98 局全部是这种误判。
- **失败之后还能在下落途中重开一局** —— 单靠冷却，失败 5 tick 后即使人还在空中也会开新局，
  HUD 于是一直在计数。现在要求最近 12 tick 内落过地才允许开新局。
- **Java 8 / 11 客户端加载不了 agent** —— jar 当时用 `--release 17` 构建（major 61 字节码），
  报 `Bootstrap not loadable from bootstrap`；现改为 Java 8（major 52）。
- **日志包漏掉了最有用的一份** —— `inject-native.log` 是唯一记录
  `jvm.dll → JVMTI → jar → class` 每一步的文件，现已收进导出包。
- **便携版双击后静默退出** —— 提权探测依赖 `PATH` 里能找到 `net`；改用绝对路径
  `%SystemRoot%\System32\net.exe`，并且探测本身失败时按「已提权」处理。
- **设置页显示的版本号是硬编码兜底值** —— 改为读 `app.getVersion()`。
- **注入成功提示承诺了不存在的功能** —— 原文提到按 F2 和 `/bt status`，两者都已删除，
  改为引导用户输入 `/bt` 查看命令。

### 已知限制

- 同一客户端进程只能注入一次：agent 的类在一个 JVM 里只能定义一次。改完设置要完全退出客户端
  （确认 `javaw.exe` 已结束）再重开。
- 仅支持 Minecraft 1.8.9；1.12+ 的类名与渲染链没有适配。
- 仅支持 Windows 10 / 11 x64。
- `1.5.x-preview` 版本不会自动收到这一版 —— `1.0.0` 在版本比较上小于 `1.5.26`，那些用户需要
  手动下载。
