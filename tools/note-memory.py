import io
import os

path = r'C:\Users\ASUS\WorkBuddy\2026-11-09-21-39-01\.workbuddy\memory\2026-12-12.md'
body = """
### 2.4.0-test.1：PR #1（replays-islands）适配，独立分支 `branches/replays-2.4.0-test.1/`

**分支策略**：`Xelun-Launcher-Rust/` 在 git 里是**未跟踪**的，`git checkout -b` 无法隔离它
（提交后切回 main 会把 132 个文件从磁盘删掉）。改用**物理副本**隔离：整树复制到
`branches/replays-2.4.0-test.1/`，主线零字节改动。副本目录用 `.git/info/exclude` 里的 `/branches/`
排除（不动任何被跟踪文件）。回滚点：`snapshots/Xelun-Launcher-Rust-2.3.3-pre-replays-20261212-1635.zip`。

**新增模块**：`src/media.rs`（593 行，从 PR 移植）、`ui/media-view.js`（296 行）、两个 tab
（回放/岛屿）、`components.css` 末尾 `.media__*` 小节（Plan A：只声明新类，不碰已有选择器）。

**四处必要偏离 PR**：
1. `winutil::pick_file` 加 `label` 参数——它原来写死“插件文件”，回放对话框会显示成插件过滤器。
2. `media__select` 同时带 `.select` 类，否则拿不到 base-select 玻璃下拉与 190ms 展开（PR 原版是系统灰框）。
3. **搜索条件按页分开**（`state.mediaQuery`）：PR 共用一个 `state.media.filter`，在回放页搜过的字
   会把岛屿列表也过滤掉，而岛屿页根本没有搜索框。
4. `presence_text` 的 auto 解析改读 `i18n_index()["default"]`，并在 `settings:write-app` 写
   `appLanguage` 后立刻 `refresh_presence()`（`App.presence_key` 记住当前键）——原来只在 phase
   事件时重画，换语言后卡片停在旧语言。

**插件 1.0.6 → 1.0.7**：删掉 `english()`（原来每 tick 强制 `Config.language="en"` + `chatOutput=false`
并 `Config.save()`，等于持续覆盖用户在启动器里选的设置）。改成 `adoptLanguage()` 启动读一次 +
`followLanguage()` 每 20 tick 比对；`auto` 不碰（交给 agent 的 `maybeFollowLanguage`）。
无 MSVC：`build.py --native-dll` 复用从 1.0.6 jar 里解出来的 `render-hooks.dll`（md5 `48c70cd2…`），
`javac` 用 `.tools/jdk-21.0.13+9`（`--release 8`）。

**注入硬失败**：`builtin::install` 删旧 jar 不再 `let _ =`，失败即 Err；`inject()` 开头先 `seed()`
并把 `failed` 转成 `plugin-update-failed`（带 `plugins: [id…]`）。前端在 phase failed 且 detail
为该码时弹 `inject.pluginBlocked` toast。补了 `share_mode(1)` 的锁定测试。

**验证手段**：CDP `Emulation.setDeviceMetricsOverride` 量 7 个 tab（940px 下中文 479px、英文 576px，
工具栏无溢出、无换行）；`bridge.media.importBytes` 端到端（假 zip 被拒）；语言切换后 `window.__alive`
仍在（=未重载）且媒体页文案变英文；首次启动播种出 `bridgetap-replays-1.0.7.jar`。

**坑**：`<select>` 的 `::picker(select)` 用 CDP `Input.dispatchMouseEvent` **打不开**（可信点击也不行），
`sel.matches(':open')` 恒为 false，白测。`display:none`/`opacity:0` 是收起态的正确值，别当成没生效。
"""

with io.open(path, 'a', encoding='utf-8', newline='\n') as fh:
    fh.write(body)

print('appended', len(body.encode('utf-8')), 'bytes')
print('now', os.path.getsize(path), 'bytes')
