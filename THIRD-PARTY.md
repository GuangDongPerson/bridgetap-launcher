# Third-Party Components and Licenses / 第三方组件与许可

This program (BridgeTap) is released under GPL-3.0; the full text is in `LICENSE`.

Since 2.0.0 the launcher is a native Rust binary — tao for the window, wry for the WebView2 surface,
the `windows` crate for everything Win32. Electron, Node.js and Chromium are gone, and so is
electron-builder. What follows is what the current build actually links and ships, not what earlier
builds used to.

本程序（BridgeTap）以 GPL-3.0 发布，全文见 `LICENSE`。

自 2.0.0 起启动器是原生 Rust 二进制——窗口用 tao，WebView2 表面用 wry，Win32 那部分用 `windows`
crate。Electron、Node.js、Chromium 都已移除，electron-builder 也一样。下面是当前构建**真正**链接与
分发的东西，不是早期构建用过的。

## Distributed with the Artifacts / 随产物分发

| Component / 组件 | Version / 版本 | License / 许可 | Purpose / 用途 |
|---|---|---|---|
| ASM | 9.7.1 | BSD-3-Clause | Shaded into `bridgetap-agent.jar` and `bridgetap-chat.jar`; rewrites game class bytecode at runtime / 以 shade 方式打进两个插件 jar，运行期改写游戏类字节码 |
| ASM Tree | 9.7.1 | BSD-3-Clause | Same jars, tree API / 同一个 jar 内的 tree API |
| MiSans | 5.0.0 (VF) | "MiSans Font Intellectual Property License Agreement" / 《MiSans 字体知识产权许可协议》 | UI font, embedded only / 界面字体，仅以嵌入形式使用 |
| WebView2Loader.dll | webview2-com-sys 0.36.0 | Microsoft WebView2 SDK terms / 微软 WebView2 SDK 条款 | Loader placed beside the exe inside the portable package; the runtime itself is a Windows component / 便携包内放在 exe 旁边；运行时本体属于 Windows 组件 |

`inject.exe` and the three jars under `vendor/launcher/` are this project's own code (GPL-3.0), not
third-party components; they are listed here only because ASM is shaded into two of them.

`inject.exe` 与 `vendor/launcher/` 下的三个 jar 都是本项目自己的代码（GPL-3.0），不是第三方组件；
把它们列在这里，只是因为其中两个 shade 了 ASM。

## Linked into the Launcher (Rust) / 链接进启动器的 Rust crate

| Crate | Version / 版本 | License / 许可 | Purpose / 用途 |
|---|---|---|---|
| tao | 0.31.1 | Apache-2.0 | Window creation, event loop, tray / 建窗、事件循环、托盘 |
| wry | 0.50.5 | Apache-2.0 OR MIT | WebView2 surface and IPC / WebView2 表面与 IPC |
| webview2-com | 0.36.0 | MIT | WebView2 COM bindings used by wry / wry 用的 WebView2 COM 绑定 |
| windows / windows-core | 0.60.0 / 0.60.1 | MIT OR Apache-2.0 | Win32: DWM, registry, process list, COM, file system / Win32 各接口 |
| serde | 1.0.229 | MIT OR Apache-2.0 | Config and settings structs / 配置与设置结构 |
| serde_json | 1.0.154 | MIT OR Apache-2.0 | Settings file, IPC payloads, plugin descriptors / 设置文件、IPC 载荷、插件描述符 |
| ureq | 2.12.1 | MIT OR Apache-2.0 | HTTPS update check and download / 更新检查与下载 |
| native-tls | 0.2.18 | MIT OR Apache-2.0 | TLS for ureq / ureq 的 TLS 层 |
| schannel | 0.1.30 | MIT | Windows TLS backend (system SChannel) / Windows 上的 TLS 后端（系统 SChannel） |
| rust-embed | 8.14.0 | MIT | Compiles the renderer into the exe / 把渲染层编进 exe |
| zip | 2.6.1 | MIT | Reads plugin jars, writes the exported log archive / 读插件 jar、写导出的日志包 |
| png | 0.17.16 | MIT OR Apache-2.0 | Decodes the bundled icon to RGBA for the window/tray icon / 把内置图标解成 RGBA 供窗口与托盘用 |
| sha2 | 0.11.3 | MIT OR Apache-2.0 | SHA-256 for update checksums / 更新校验和 |
| hex | 0.4.3 | MIT OR Apache-2.0 | Hex encoding of digests / 摘要的十六进制编码 |

## Build-time Only / 仅构建期

| Component / 组件 | License / 许可 | Purpose / 用途 |
|---|---|---|
| Gradle | Apache-2.0 | Builds the plugin jars under `vendor/launcher/` / 构建 `vendor/launcher/` 下的插件 jar |
| JDK 21 | GPL-2.0 with Classpath Exception | Compiles the plugins; not redistributed / 编译插件；不随包分发 |
| llvm-mingw or MSVC | Apache-2.0 with LLVM exceptions / MSVC EULA | Links the `x86_64-pc-windows-gnu` target / 链接该目标 |
| LWJGL | BSD-3-Clause | Compile-time interfaces for the plugins, provided at runtime by the game client / 插件的编译期接口，运行期由游戏客户端提供 |

## Not Distributed / 不随包分发

- **WebView2 Runtime** — installed and serviced by Windows (or by the Edge/WebView2 runtime
  installer), resolved at runtime. Only the small loader DLL travels with the portable package.
- **OpenSSL** — present in `Cargo.lock` because `native-tls` depends on it for non-Windows targets.
  The Windows build uses `schannel` instead: no OpenSSL code is linked, and the binary contains no
  OpenSSL strings.
- **JDK / Gradle / LWJGL** — build-time only, or supplied by the game at runtime.

- **WebView2 运行时** —— 由 Windows（或 Edge/WebView2 运行时安装器）安装与维护，运行期解析。随便携包
  走的只有那个很小的 loader DLL。
- **OpenSSL** —— 在 `Cargo.lock` 里是因为 `native-tls` 在非 Windows 目标上依赖它。Windows 构建走
  `schannel`：没有链接任何 OpenSSL 代码，二进制里也没有 OpenSSL 字样。
- **JDK / Gradle / LWJGL** —— 仅构建期，或由游戏在运行期提供。

## Fonts / 字体

The UI uses MiSans (Xiaomi). Article 3 of the "MiSans Font Intellectual Property License Agreement"
forbids further distributing the font software, so the 56 woff2 shards are not in this repository and
`pack-source.py` keeps them out of the source archive. A build without them falls back to the system
font through `--font-sans`; a release build has them embedded, which the agreement explicitly allows
as embedded use, provided MiSans is credited — the line at the bottom of the About page does that.

The special terms are spelled out in
`BridgeTap-Launcher-Rust/assets/renderer/assets/fonts/MiSans-license.txt`: the glyphs have not been
modified in any way, and the font files are never distributed separately.

界面字体使用 MiSans（小米）。《MiSans 字体知识产权许可协议》第三条禁止再分发该字体软件，所以 56 个
woff2 分片不在本仓库里，`pack-source.py` 也把它们挡在源码包之外。没有分片的构建会通过 `--font-sans`
回退到系统字体；发布构建则内嵌它们——协议明确允许这种嵌入使用，前提是注明 MiSans，这由「关于」页底部
那行做到。

特殊约定写在 `BridgeTap-Launcher-Rust/assets/renderer/assets/fonts/MiSans-license.txt`：字形未做任何
修改，字体文件从不单独分发。

## License Texts / 许可文本

Every component that ends up inside a distributed artifact keeps a copy of its license in this
repository, so the notice travels with the code and can be read offline:

凡是随产物一起分发的组件，本仓库里都留了一份许可正文 —— 声明跟着代码走，离线也能查：

| Component / 组件 | Copy in this repo / 仓库内的副本 | Upstream / 上游 |
|---|---|---|
| ASM | `licenses/ASM.txt`, and inside `bridgetap-agent.jar` as `META-INF/ASM-LICENSE.txt` / 以及 `bridgetap-agent.jar` 内的 `META-INF/ASM-LICENSE.txt` | <https://asm.ow2.io/license.html> |
| Apache-2.0 crates | `licenses/Apache-2.0.txt` | <https://www.apache.org/licenses/LICENSE-2.0> |
| MIT crates | `licenses/MIT.txt` | <https://opensource.org/license/mit> |
| MiSans | `BridgeTap-Launcher-Rust/assets/renderer/assets/fonts/MiSans-license.txt` | <https://hyperos.mi.com/font> |
| WebView2 | Not copied — the loader is redistributed under the WebView2 SDK terms, which travel with the SDK / 未复制：loader 依据 WebView2 SDK 条款再分发，条款随 SDK 提供 | <https://learn.microsoft.com/microsoft-edge/webview2/> |
| LWJGL | Not required — compile-time only, never redistributed / 不需要：仅编译期使用，不随包分发 | <https://github.com/LWJGL/lwjgl/blob/master/LICENSE.md> |

`bridgetap-agent.jar` carries the ASM notice because ASM is shaded into it; BSD-3-Clause requires the
notice to accompany binary redistribution. **`bridgetap-chat.jar` shades the same ASM classes and does
not carry that notice yet** — until the plugin build adds it, the notice lives in
`licenses/ASM.txt` and in the agent jar only.

ASM 是以 shade 方式打进 `bridgetap-agent.jar` 的，所以声明也一并放进去——BSD-3-Clause 要求二进制再分发
时必须附带声明。**`bridgetap-chat.jar` shade 了同一批 ASM 类，但还没带这份声明**——在插件构建补上之前，
声明只存在于 `licenses/ASM.txt` 与 agent jar 里。
