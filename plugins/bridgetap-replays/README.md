# BridgeTap Replays & Islands

The replay recorder and custom islands of the BridgeTap mod, ported as a Xelun plugin for Lunar and
Badlion 1.8.9. It needs the built-in `bridgetap` plugin (its run tracker) and works best with
`chat-commands` (for `/btr` and `/island`).

## In game

| Command | What it does |
| --- | --- |
| `/btr list` | Lists the saved replays, newest first |
| `/btr play [#\|name] [here]` | Plays a replay (the newest by default). `here` plays it in front of you |
| `/btr stop`, `/btr pause`, `/btr speed [x]`, `/btr seek <s>`, `/btr cam` | Playback controls |
| `/btr rec` | Starts or stops a manual recording |
| `/btr auto` | Turns automatic recording on or off |
| `/btr save`, `/btr rename`, `/btr delete` | Keep, rename or delete a replay |
| `/btr folder` | Opens the replays folder |
| `/island list` | Lists your islands, then the bundled defaults |
| `/island place [#\|name] [0-3]` | Places an island under your feet, rotated by quarter turns |
| `/island rotate`, `/island clear` | Rotates or removes the placed island |
| `/island save <name> [radius]` | Saves the blocks around you as a new island |

While a replay plays: ←/→ seek, ↓ pause, ↑ speed, Right Shift camera (free / first person / third
person), End stop. The free camera flies with the movement keys; the player does not move meanwhile.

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

`dev/run189.py` starts an isolated vanilla 1.8.9 client, with its own `LOCALAPPDATA`, and attaches the
agent, HUD, chat and replays jars the way the launcher's payload does. Vanilla uses the same
obfuscated names as Badlion. Run it with `--help` for its options. Lunar's MCP names are handled by
the same code but can only be tested in Lunar itself.
