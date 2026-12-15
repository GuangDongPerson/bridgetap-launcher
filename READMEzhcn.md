<div align="center">
 <br>
  <a href="https://github.com/GuangDongPerson/bridgetap-launcher/releases/latest"><img src="https://github.com/user-attachments/assets/6c409d55-592f-41af-878b-1c43195f45d7" alt="App Icon" width="180"></a>
  <br>

# Xelun 启动器

[English](README.md) · 简体中文 · [繁體中文](READMEzhtw.md)
</div>

一款为 **Minecraft 1.8.9**（*Badlion Optifine* 及 *Lunar Optifine*）设计的插件加载应用程序。

软件实例截图：

<img width="1182" height="762" alt="55cb80f8-be0c-4c5f-ab4c-5dcf8e4a4bba" src="https://github.com/user-attachments/assets/b2b26763-d54f-407d-b2f6-660dcce06f13" />
<img width="1182" height="762" alt="3911b37a-1126-4ed1-b9b6-23d14f74e7a8" src="https://github.com/user-attachments/assets/41f22bcf-53e6-414e-bd8f-bffd13c45b43" />

[下载最新版本](https://github.com/GuangDongPerson/bridgetap-launcher/releases/latest) · [所有版本](https://github.com/GuangDongPerson/bridgetap-launcher/releases) · [更新日志](CHANGELOG.md) · [报告问题](https://github.com/GuangDongPerson/bridgetap-launcher/issues)

# 关于 Bridgetap 插件

- 从 Bridgetap 启动器 v2.0.0 （现已更名为Xelun启动器） 版本开始，Bridgetap 将以插件形式集成在软件中。                                                                                                                                         
- Bridgetap 插件将发布在独立的仓库中，后续所有的更新说明也将在此发布。                                                  
- **Bridgetap 插件** 基于 [sgggnnn/bridgetap](https://github.com/sgggnnn/bridgetap) 1.9.0 版本开发，具有该版本的所有信息显示和搭路判定特性

# 关于插件开发

- 如果您希望开发一款可由启动器加载的插件，请遵循此 [规范（点击跳转）](https://github.com/GuangDongPerson/btl-plugins_store/blob/main/PLUGIN-SPEC.md)
- 如果你想借助ai工具开发一款可由启动器加载的插件，可以参考这篇文章 [如何使用ai工具进行插件开发(点击跳转)](https://github.com/GuangDongPerson/btl-plugins_store/blob/main/How%20to%20design%20plugins%20with%20ai%20agent%20(%E5%A6%82%E4%BD%95%E4%BD%BF%E7%94%A8ai%E5%B7%A5%E5%85%B7%E8%BF%9B%E8%A1%8C%E6%8F%92%E4%BB%B6%E5%BC%80%E5%8F%91).md)
- 本规范可能会随时更新，请以最新版本为准。

## 仓库结构

| 路径 | 是什么 |
| --- | --- |
| `Xelun-Launcher-Rust/` | 原生 Rust 启动器（WebView2）：客户端列表、设置、更新、日志导出、托盘 |
| `Xelun-Launcher-Rust/vendor/launcher/` | 已编译的内置插件 jar、BridgeTap HUD 运行库与注入器 |
| `licenses/` | 随包分发的第三方组件许可证全文 |
| `CHANGELOG.md` | 更新日志，新的在上 |
| `pack-source.py` | 生成发布用源码包的脚本 |

启动器构建是自包含的：`vendor/launcher/` 内的已编译插件与注入器是它自己的输入，所以
`cargo build --release` 加 `scripts/make-portable.py` 就能出完整的便携包。三个内置插件的源码位于其它仓库，不在启动器源码包中。首次启动会把 `vendor/launcher/`
下的 jar 复制进 `%LOCALAPPDATA%\Xelun\plugin\`，注入器从那里读它们；之后它们就是普通插件，
可以禁用、配置或替换。

## 环境要求

- Windows 10 / 11，x64
- Rust（stable）与一个链接器：有 Visual Studio 就用 MSVC，否则用 llvm-mingw 配
  `x86_64-pc-windows-gnu`（`.cargo/config.toml` 里已固定）
- Python 3（用于便携版与源码打包）

## 构建

### 启动器与便携包

```bash
cd Xelun-Launcher-Rust
cargo build --release                    # -> target/release/xelun-launcher.exe
python scripts/make-portable.py          # -> dist/Xelun-Launcher-<版本>.exe（含 .sha256）
```

打包结果是单个便携式可执行文件，而不是安装程序。构建里没有 Node、Electron 或 `npm install`。

`vendor/launcher/` 是随仓库提交的，所以构建只需要这一个仓库。那些文件本来就是二进制——它们是
随包分发的插件运行文件，不是启动器构建产物；插件源码在独立仓库维护。

## 安装

1.打开[版本2.1.0](https://github.com/GuangDongPerson/bridgetap-launcher/releases/latest)。                          
2. 使用 **Java 8** 或更高版本启动 *Badlion/Lunar Client*。                             
3.等待启动器检测到游戏进程。                            
4. 单击“开始启动”按钮或等待启动器自动启动（需要在设置中启用“自动启动”）                                 
5.在游戏聊天框内执行 /plg(需要chat-command插件被成功加载) 显示已加载插件列表以确认插件加载生效。                      
6.开始搭路吧！**:D**

## 特点(第三方插件BrigdeTap相关)

* **搭路信息 HUD**：跳跃坐标、增量、刻度、转弯、终点坐标和 gain/no gain 指示器。
* **可自定义显示**：位置、比例、背景、阴影、单个元素颜色、聊天输出以及仅显示最近一次跳跃的coordi和last turn
* **搭路检测**：3-tick 1.0 Flat，4-tick 1.05 Flat, 5-tick 1.1 Flat , 6-tick 1.15 Flat , 5b Late \& 6b Late ,hold speed\&tap speed
* **岛屿测量**：当记录包含所需数据时，平台边缘之间的间隙及其高度差。
- **回放功能**（内置插件 `bridgetap-replays`）：每次桥接尝试都会自动记录（也可使用 `/btr rec` 手动录制）并保存为 `.btreplay` 文件。该文件兼容 BridgeTap 模组及其[网页播放器](https://bridgetap.vercel.app/replay)。在游戏内回放时，支持“幽灵玩家”（ghost player）显示，提供自由视角、第一人称及第三人称视角，并支持进度跳转与播放速度控制（可通过 `/btr` 指令，或在回放期间使用方向键、右 Shift 键及 End 键进行操作）。
- **自定义岛屿**：使用 `/island place` 可在脚下放置任意 `.btisland` 文件（内置包含 7 个 BridgeTap 默认岛屿）；支持旋转或清除岛屿；使用 `/island save <name>` 可将周围的方块保存为新岛屿。岛屿及回放中的方块仅在客户端可见。
- **启动器内的“回放”与“岛屿”标签页**：支持对文件进行列表查看、搜索、重命名、保留、导入及删除；可一键打开网页播放器，或在运行中的游戏中直接播放回放、放置岛屿。

## 字体：为什么它们不随仓库分发

启动器UI字体使用MiSans（小米）。
而《MiSans字体知识产权许可协议》第三条禁止“进一步分发该字体软件或其任何副本”，而将56个woff2文件提交到公开仓库正是这种行为。

所以：

* 仓库**仅声明**`src/renderer/styles/fonts.css`（56个`@font-face`规则+ unicode-range）和`src/renderer/assets/fonts/MiSans-license.txt`；字体文件本身并不存在。
* 将它们打包进 exe 中是**嵌入式使用**，协议明确允许（常见问题解答：“可以用作嵌入式字体”），前提是软件中注明了 MiSans ，在软件“关于”页的底部有标注。

## 接下来需要改进的

* 跟随上游最新版的一些特性
* 以及一些新功能

## 贡献

维护地址 [GuangDongPerson/bridgetap-launcher](https://github.com/GuangDongPerson/bridgetap-launcher)。感谢项目 [sgggnnn/bridgetap](https://github.com/sgggnnn/bridgetap)。

## 许可

应用程序本身：GPL-3.0，请参阅 [LICENSE](LICENSE)。

应用附带的第三方组件（Webview2、ASM、MiSans）及其许可证文本列在存储库根目录的 [THIRD-PARTY.md](THIRD-PARTY.md) 中；全文位于“licenses/”中。

UI字体MiSans：版权所有（c）北京小米移动软件有限公司，根据“MiSans字体知识产权许可协议”分发，仅以嵌入形式随工件一起提供，未对字形进行任何修改。完整协议和使用边界位于“src/renderer/assets/fonts/MiSans-license.txt”中。

## 交流群

[Discord](https://discord.gg/Dm7YjP9hGU) · [QQ](https://qm.qq.com/q/PkzlxqrUce)

## 作者想说

在社区第一次看到这个模组的时候很惊艳，从前我们这些搭路玩家每次要看coordi(mm)都要看回放，一个一个调位置。但是原模组最开始仅支持fabric(后来加入了对forge客户端的支持)。我就在想能不能借助现在的ai发展，vibe coding 二改一个支持Badlion和Lunar Client的版本出来。从2026年11月09日晚上开始了研究，发现可行之后我就一发不可收拾：(本人为大一学生)一下课回到宿舍就开始干项目，从最开始的搭路数据绘制，游戏方法hook 一直到精美的外置启动器ui，以及各种bug修复和优化。前前后后总共用了约一个星期(截止至2026年11月17日)，原本想美美开肝原神7.2新地图的，都没怎么玩。

现在插件目前达到了可用的水平，但还是有些小问题需要改进，各位可以留下宝贵的意见，不过在这之前我得先休息一星期了，上周狂肝这个项目导致我都没怎么好好睡觉。。。
