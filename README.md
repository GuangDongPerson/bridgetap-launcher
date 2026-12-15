<div align="center">
 <br>
  <a href="https://github.com/GuangDongPerson/bridgetap-launcher/releases/latest"><img src="https://github.com/user-attachments/assets/6c409d55-592f-41af-878b-1c43195f45d7" alt="App Icon" width="180"></a>
  <br>

# Xelun - launcher

English · [简体中文](READMEzhcn.md) · [繁體中文](READMEzhtw.md)
</div>

An Application for custom plugins loading to **Minecraft 1.8.9** (*Badlion Optifine & Lunar Optifine*)

Application screenshots :

<img width="1182" height="762" alt="784042c93e2ff2123bd23be8b54d0034" src="https://github.com/user-attachments/assets/9defb444-bc22-47bd-a11a-80cc23d4262b" />
<img width="1182" height="762" alt="ebbe893f897ab0ec0598829cdb4dd076" src="https://github.com/user-attachments/assets/ec528b78-46f3-42d8-a3a7-07441e5f9d9d" />

[Download the latest version](https://github.com/GuangDongPerson/bridgetap-launcher/releases/latest) · [All releases](https://github.com/GuangDongPerson/bridgetap-launcher/releases) · [Changelog](CHANGELOG.md) · [Report bugs](https://github.com/GuangDongPerson/bridgetap-launcher/issues)

# For Bridgetap Plugin

- Since Bridgetap Launcher v2.0.0 (Now renamed to Xelun Launcher.), the Bridgetap will exist within the software as a plugin.                                                                                                                                                                                           
- The Bridgetap plugin will be released in a separate repo, where all future update notes will be posted.
- **Bridgetap Plugin** developed baseed on [sgggnnn/bridgetap](https://github.com/sgggnnn/bridgetap) 1.9.0, has all the HUD and Bridge Tracking features of this version

# For Plugin designing

- If you wish to develop a plugin that can be loaded by the launcher, please follow this [Specification(Click to navigate)](https://github.com/GuangDongPerson/btl-plugins_store/blob/main/PLUGIN-SPEC.md)
- If you wish to use ai to develop plugins that can be loaded by the launcher , you can refer to this. [How to design plugins with ai(Click to navigate)](https://github.com/GuangDongPerson/btl-plugins_store/blob/main/How%20to%20design%20plugins%20with%20ai%20agent%20(%E5%A6%82%E4%BD%95%E4%BD%BF%E7%94%A8ai%E5%B7%A5%E5%85%B7%E8%BF%9B%E8%A1%8C%E6%8F%92%E4%BB%B6%E5%BC%80%E5%8F%91).md)
- These specifications may be updated at any time; please refer to the latest version.

## Repository layout

| Path | What it is |
| --- | --- |
| `Xelun-Launcher-Rust/` | Launcher, native Rust (WebView2): device list, settings, updater, log export, tray |
| `Xelun-Launcher-Rust/vendor/launcher/` | Compiled built-in plugin jars, BridgeTap HUD library and injector |
| `licenses/` | Full license texts for the bundled third-party components |
| `CHANGELOG.md` | Release notes, newest first |
| `pack-source.py` | Builds a clean source archive used for releases |

The launcher build is self-contained: the compiled plugins and injector under `vendor/launcher/`
are its own checked-in inputs, so `cargo build --release` plus `scripts/make-portable.py` produce a
complete portable package. The three built-in plugin source repositories are separate and are not
included in this launcher source package. On first launch the jars under `vendor/launcher/` are copied into
`%LOCALAPPDATA%\Xelun\plugin\`, where the injector reads them; from then on they are ordinary
plugins and can be disabled, configured or replaced. The launcher used to be Electron; it is now a
native Rust executable (see `Xelun-Launcher-Rust/docs/RUST-REWRITE.md`) and has no Node or
Chromium dependency at all.

## Requirements

- Windows 10 / 11, x64
- Rust (stable) and a linker: MSVC if you have Visual Studio, otherwise llvm-mingw with the
  `x86_64-pc-windows-gnu` target (`.cargo/config.toml` pins the latter)
- Python 3 for portable/source packaging

## Build

### Launcher and portable package

```bash
cd Xelun-Launcher-Rust
cargo build --release                    # -> target/release/xelun-launcher.exe
python scripts/make-portable.py          # -> dist/Xelun-Launcher-<version>.exe (+ .sha256)
```

Packaging produces one portable executable, not an installer: the exe embeds the launcher payload
and reads `vendor/launcher/` as its plugin/injector inputs. There is no Node, no Electron and no
`npm install` anywhere in the build.

`vendor/launcher/` is checked in, so a build needs nothing but this repository. Those files are
binaries by design — they are the shipped plugin runtime, not launcher build output. Plugin source
code is maintained in separate repositories.

## Installation

1. Open [release 2.1.0](https://github.com/GuangDongPerson/bridgetap-launcher/releases/latest).
2. Launch *Badlion/Lunar Client* with **Java 8** or later.
3. Wait for the launcher to detect the game process.
4. Click the "launch" button or Wait for the launcher to launch automatically (if "Auto-launch" is enabled in settings)
5. Do /plg (need the chat-command plugin loaded) in game process to make sure the plugins loading takes effect.
6. Enjoy. **:D**

## Features (The 3rd-party plugin BridgeTap & replay & island overlay)
- **Bridge HUD**: jump coordinates, deltas, ticks, turns, finish coordinates, and a Gain / No Gain indicator.
- **Customizable display**: position, scale, background, shadow, individual element colors, chat output, and a `LAST_TURN` mode showing only the latest jump and turn coordinates.
- **Opening detection**: 3-tick 1.0 Flat，4-tick 1.05 Flat, 5-tick 1.1 Flat , 6-tick 1.15 Flat , 5b Late & 6b Late ,hold speed&tap speed
- **Bridge measurements**: the gap between platform edges and their height difference, when the recording contains the required data.
- **Replays** (built-in plugin `bridgetap-replays`): every bridge run is recorded automatically (`/btr rec` for a manual recording) as a `.btreplay` file, compatible with the BridgeTap mod and its [web player](https://bridgetap.vercel.app/replay). Play one back in game with a ghost player, a free / first-person / third-person camera, seeking and speed control (`/btr`, or the arrow keys, Right Shift and End while it plays).
- **Custom islands**: place any `.btisland` (the seven BridgeTap default islands are included) under your feet with `/island place`, rotate or clear it, and save the blocks around you as a new island with `/island save <name>`. Islands and replay blocks are client-side only.
- **Replays and Islands tabs** in the launcher: list, search, rename, keep, import and delete files, open the web player, and play a replay or place an island in the running game with one click.

## Fonts: why they are not distributed with the repository

The UI uses MiSans (Xiaomi). Article 3 of the "MiSans Font Intellectual Property License Agreement" forbids "further distributing the font software or any copies thereof", and committing the 56 woff2 files into a public repository is exactly that act.

So:

- The repository has **only** `src/renderer/styles/fonts.css` (56 `@font-face` rules + unicode-range) and `src/renderer/assets/fonts/MiSans-license.txt`; the font files themselves are not there. 
- Shipping them inside the exe is **embedded use**, which the agreement explicitly allows (FAQ: "may be used as an embedded font"), provided that MiSans is credited in the software — the line at the bottom of the "About" page does that.

## Areas for Improvement ##

- Incorporate features from the latest upstream version
- Add several new functionalities

## Credits

Maintained at [GuangDongPerson/bridgetap-launcher](https://github.com/GuangDongPerson/bridgetap-launcher). Thanks to the project [sgggnnn/bridgetap](https://github.com/sgggnnn/bridgetap).

## License

The application itself: GPL-3.0, see [LICENSE](LICENSE).

Third-party components shipped with the artifacts (WebView2, ASM, MiSans) and their license texts are listed in `THIRD-PARTY.md` at the repository root; the full texts live in `licenses/`.

UI font MiSans: Copyright (c) Beijing Xiaomi Mobile Software Co., Ltd., distributed under the "MiSans Font Intellectual Property License Agreement", shipped with the artifacts in embedded form only, with no modification to the glyphs. The full agreement and the boundaries of use are in `src/renderer/assets/fonts/MiSans-license.txt`.

## Discussion Groups
[Discord](https://discord.com/invite/7gYxewvgjD) · [QQ](https://qm.qq.com/q/PkzlxqrUce)

## Contact me
[Discord](discord.com/users/990161338649178122) · [QQ](https://h5.qun.qq.com/h5/jump-page/index.html?sid=1&isQim=false&url=http%3A%2F%2Fqm.qq.com%2Fcgi-bin%2Fqm%2Fqr%3Fk%3Dhhkwub1zyX0nyfLUH2_6fSlZ42tttT0t%23%26jump_from%3D%26auth%3D%26app_name%3D%26authSig%3D%26source_id%3D2_40001)

## Author wants to say
I was blown away when I first came across this mod in the community. Previously, for those of us bridgers in Minecraft, checking our coordinates(mm) meant constantly re-watching replays and manually adjusting our positioning. The original mod only supported Fabric at the time (though Forge support was added later). I wondered if, by leveraging recent advancements in AI—using a "vibe coding" approach—I could create a modified version compatible with Badlion and Lunar Client. I began my research on the evening of November 9, 2026. Once I realized it was actually feasible, I couldn't stop. As a first-year university student, I would dive straight into the project the moment I returned to my dorm after class—tackling everything from rendering the bridging data and hooking into game mechanics to building a polished UI for an external  launcher, alongside countless bug fixes and optimizations. It took about a week in total (finishing on November 17, 2026). 

The plugin has reached a functional state, though there are still some minor issues that need improvement. Please feel free to share your valuable feedback—but before that, I’m going to take a week off; I’ve been grinding so hard on this project over the past week that I’ve barely had any proper sleep...
