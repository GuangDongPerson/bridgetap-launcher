# BridgeTap Replays & Islands

The replay recorder and custom islands of the BridgeTap mod, ported as a Xelun plugin for Lunar and
Badlion 1.8.9. It needs the built-in `bridgetap` plugin (its run tracker) and works best with
`chat-commands` (for `/btr` and `/island`).

## In game

| Command | What it does |
| --- | --- |
| `/btr list` | Lists the saved replays, newest first |
| `/btr play [#\|name] [here]` | Plays a replay (the newest by default). `here` plays it in front of you |
| `/btr stop`, `/btr pause`, `/btr speed [x]`, `/btr seek <s>`, `/btr cam [free\|pov]` | Playback controls from chat |
| `/btr rec` | Starts or stops a manual recording |
| `/btr auto` | Turns automatic recording on or off |
| `/btr save`, `/btr rename`, `/btr delete` | Keep, rename or delete a replay |
| `/btr folder` | Opens the replays folder |
| `/island list` | Lists your islands, then the bundled defaults |
| `/island place [#\|name] [0-3]` | Places an island under your feet, rotated by quarter turns |
| `/island rotate`, `/island clear` | Rotates or removes the placed island |
| `/island save <name> [radius]` | Saves the blocks around you as a new island |

While a replay plays it is controlled like in the BridgeTap mod and its web player: the hotbar holds
the replay tools and a click uses the selected one (scroll or 1-5, 9 to pick).

| Slot | Tool | Click |
| --- | --- | --- |
| 1 | Stick | Backward: 1 s while playing, 1 tick while paused |
| 2 | Slime ball / arrow | Play or pause; once finished, replay from the beginning |
| 3 | Stick | Forward: 1 s while playing, 1 tick while paused |
| 4 | Clock | Playback speed 0.25× → 0.5× → 1× → 2× → 4× |
| 5 | Book | Go to the next jump |
| 9 | Barrier | Exit replay |

The free camera flies with the movement keys (jump up, sneak down, sprint faster). Left-click the
recorded player to look through their eyes; sneak to return to the free camera. The screen shows the
replay time and the ghost's coordinates (top right), the recorded keys (left) and a timeline with a
mark for every jump above the hotbar.

During a replay your own hotbar is swapped for the tools on your screen only, and attack, use, drop,
inventory and pick-block are unbound so no click reaches the server; both are put back on exit.

Replay blocks and islands are **client-side**: the server never sees them. Leaving the world or
stopping the replay puts the original blocks back.

## Files

Under `%LOCALAPPDATA%\Xelun\plugin\bridgetap-replays\`:

- `data\replays\*.btreplay`: the BridgeTap mod's replay format (zip with `metadata.properties` and a
  `recording.btr` stream). The mod and https://bridgetap.vercel.app/replay can open them.
- `data\islands\*.btisland`, `data\islands\defaults\*.btisland`: islands in the mod's format.
- `data\requests\`: one-line requests from the launcher's Replays and Islands tabs, which the plugin
  reads once a second and ignores after a minute.
- `data\heartbeat`: rewritten every few seconds while the game runs, so the launcher can tell whether
  a game is listening.
- `logs\plugin.log`

## Build and test

```
python plugins/bridgetap-replays/build.py
```

It compiles with `javac --release 8` against the agent jar in `Xelun-Launcher-Rust/vendor/launcher`
and writes `bridgetap-replays-<version>.jar` there.
The build also compiles the bundled x64 JNI/JVMTI helper using MSVC Build Tools and the Windows SDK.
Alternatively, pass `--native-dll <path/to/render-hooks.dll>` to package a prebuilt helper.
Native intermediate files stay under `--build-dir`, alongside the Java classes.

`dev/run189.py` starts an isolated vanilla 1.8.9 client, with its own `LOCALAPPDATA`, and attaches the
agent, HUD, chat and replays jars the way the launcher's payload does. Vanilla uses the same
obfuscated names as Badlion. Run it with `--help` for its options. Lunar's MCP names are handled by
the same code but can only be tested in Lunar itself.

Custom islands are drawn in the world pass using a virtual block-access view. Neighbour states connect
panes and cull the internal faces between glass blocks. Opaque geometry is cached; translucent blocks
are sorted back to front and drawn without depth writes. The native island's block models are omitted
when chunk meshes rebuild. Its world states, slabs, stairs and collisions remain untouched. Clearing
an overlay rebuilds the native mesh normally. Finish plates remain visible.

Release 1.0.2 adds an English HUD, POV without the held item, coordinate labels above the replay player,
and an in-game library: press **B** or type **/btr menu**. Replays and islands can be selected and loaded
from the two tabs, with refresh and paging. The launcher defaults to English and provides **Share online**
on each replay card. That button publishes to the web player's existing API (4 MiB limit), opens the
public link and copies it to the clipboard when available. Listing files never publishes them.

Close Minecraft and restart the launcher to update a plugin already loaded into the JVM. The launcher
refuses injection if the old jar is locked during an upgrade, rather than leaving two versions to scan.

On clients missing the normal HUD callback, replay controls, inputs, timeline and panels use the late
EntityRenderer callback. The recorder supplies placement evidence when the controller callback is
missing. A jump alone cannot start the timer; a nonpositive tracker time falls back to ticks since
the first recorded placement, excluding the pre-roll.

Keep intermediate files on a spacious drive:

```powershell
$env:TEMP = 'E:\xelun-build-tmp'
$env:TMP = $env:TEMP
python plugins/bridgetap-replays/build.py --build-dir E:/xelun-build-tmp/replays
$env:CARGO_TARGET_DIR = 'E:\xelun-build-tmp\target'
```

`dev/Regression.java` checks the world transformer against the actual vanilla 1.8.9 class, its
idempotency, placement-only tracker start, duration without pre-roll, and basic island geometry.
Compile it with the built plugin, agent and chat jars on the classpath, then run
`com.bridger.replays.Regression <path/to/1.8.9.jar>`.

For integration testing, launch `dev/run189.py --work <isolated-folder> --natives <natives-folder>
--server localhost:<test-port> --missing-hooks` (plus `--libs` if needed). This skips transformations
of vanilla's `GuiIngame` and `PlayerControllerMP`, leaving the EntityRenderer hooks available.
Use a private test server.
Add `--native-targets` to reproduce the production injector's fixed eight-class target list.
This verifies that the plugin installs its block-renderer hook independently, rather than relying
on the development harness to retransform additional classes.

`dev/LiveChecks.java` is an attach agent for this isolated client. Compile it against the built
plugin, agent and chat jars, package it with `Agent-Class: com.bridger.replays.LiveChecks`, then run
`java dev/Attach.java <pid> <checks.jar> <absolute-checks.jar>`. It temporarily edits one client block, hotbar slot and the use-key state, verifies recorder-to-tracker placement and a saved nonzero replay, renders
the default island, checks GL cache restoration and HUD fallback, and exercises pause/speed/back/exit
tools. Its result is written to the isolated plugin's `logs/live-checks.log`. It resets the test
tracker and stops playback; never attach it to a real game session. Vanilla simulation does not
replace a final check on Badlion and Lunar.

Release 1.0.3 saves automatic bridge attempts silently: no saved-replay chat line or top-screen toast.
Tracker chat summaries are disabled too. Manual recording confirmations and save errors remain visible.
The launcher's **Play on website** action uploads the selected replay and opens its dedicated web-player
link directly; **Share online** additionally copies that link. Both report upload failures and prevent
duplicate clicks while uploading. The website publishing limit remains 4 MiB.

Release 1.0.4 uses **B** instead of F8 to open the in-game library. **B** or Escape closes it.

Release 1.0.5 fixes island loading with the production injector: its target list omitted the already
loaded BlockRendererDispatcher. A bundled helper installs that hook through a separate JVMTI
environment, preserving the injector's callbacks. The helper is extracted under the plugin's native
directory with a content-derived filename. Missing world-render and island-masking hooks now report
separate errors. The overlay still leaves server blocks and client collisions untouched.

Release 1.0.6 removes the client-only replay ghost while viewing its POV instead of relying on
invisibility, which can still show a translucent skin to teammates. Returning to free camera recreates
the ghost at the current replay position with its skin, held item and sneak state. Seeking in POV
keeps the ghost absent.
