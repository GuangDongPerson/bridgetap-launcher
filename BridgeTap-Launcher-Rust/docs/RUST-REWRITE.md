# Rust 重写：现状、对照与差异

> 结论先说：**核心链路已经在 Rust 里跑通了，但不是全部功能都搬完了。** 下面每一行都按实际情况标注，
> 没搬的写"未移植"，不写成"已支持"。Electron 版本仍是当前可发布的版本，Rust 版本在功能补齐前不替换它。
>
> 这份文档就是需求里的第 1、4、5 条：功能清单、无法完全复现的行为差异、逐项对照表。

代码位置：`BridgeTap-Launcher-Rust/`。渲染层不重写——直接复用 `BridgeTap-Launcher/src/renderer` 的
HTML/CSS/JS 与 `i18n/`，所以外观与操作流程**在结构上**与原版一致，而不是靠模仿。

---

## 1. 技术选型

| 层 | Electron 版 | Rust 版 | 为什么 |
|---|---|---|---|
| 窗口 | Electron `BrowserWindow`（frameless） | `tao` 0.31 | 同样是无边框 + 自定义标题栏，且能拿到 HWND 做后续处理 |
| 页面 | Electron 内置 Chromium | `wry` 0.50 → 系统 WebView2 | 同一套 Chromium 内核，CSS/动效/字体表现一致 |
| 页面加载 | `file://` + asar | 回环 HTTP + 随机 token | `file://` 是不透明源，随包 CSP `script-src 'self'` 会拦掉自己的脚本；自定义协议在各 wry 版本间 API 不同，裸 socket 没这个问题 |
| 进程间 | `ipcRenderer/ipcMain` | `window.ipc.postMessage` + `evaluate_script` | WebView2 的唯一通道；`src/bridge.js` 把 `window.bridge.*` 原样重建 |
| 状态 | Node 的 `fs` + JSON | `std::fs` + `serde_json` | 文件格式与路径一个字节都没改 |
| 打包 | electron-builder | `cargo build`（单 exe + 同目录 vendor） | 无 Node、无 Electron、无 asar |

工具链：本机没有 MSVC，用的是 `x86_64-pc-windows-gnu` + llvm-mingw + `rust-lld`，
配置写在 `.cargo/config.toml`。`WebView2Loader.dll` 必须与 exe 同目录（wry 的 gnu 构建是动态加载它），
已在构建产物里放好。

---

## 2. 功能清单（以代码实际存在的功能为准）

原版主进程 9,224 行、渲染层 8,981 行。功能按用户可见的入口归类：

| # | 功能 | 原版实现 | Rust 现状 |
|---|---|---|---|
| 1 | 无边框窗口 + 自定义标题栏（拖拽、双击最大化、最小化/最大化/关闭） | `main.js` + CSS `app-region` | **已移植**：`drag_window()` + `window:control`；`app-region` 由 mousedown 垫片替代 |
| 2 | 四个页签（客户端选择 / 运行日志 / 插件 / 设置 / 关于） | 渲染层 | **原样复用** |
| 3 | 客户端扫描（列出 javaw/java 进程与窗口标题） | `process-scan.js` 三级梯子（WMI → tasklist → injector） | **已移植**：`CreateToolhelp32Snapshot` + `EnumWindows`，一次调用，不依赖 WMI |
| 4 | 注入（拉起注入器、读输出、阶段推进） | `inject/index.js` + 常驻 `--serve` 管道 | **已移植**：每次注入 `inject.exe --pid`，stdout 转 `output` 事件，阶段推 `phase` 事件 |
| 5 | 运行日志视图（跟随 agent.log） | `log-tail.js` | **已移植**：`log:read` 读 agent.log 尾部，`{time, stream, line}` |
| 6 | 启动器自身设置（10 项，JSON） | `settings.js` `APP_DEFAULTS` | **已移植**：同键名、同默认值、同钳制范围、同文件 |
| 7 | 模组设置（27 行字段表 + properties 读写） | `settings.js` `FIELDS_FOR_UI` | **已移植**：字段表从原版导出为 `assets/fields.json`（逐字节一致），读写走同一份 properties 规则 |
| 8 | 配置文件路径学习（从 agent.log 认路径） | `learnFromLog` | **已移植**：读日志尾部 + 候选路径回退 |
| 9 | 插件列表 / 启用停用 / 删除 / 打开目录 | `plugins.js` | **已移植**：含"缓存描述符按 size:mtime 指纹失效"这条规则 |
| 10 | 插件导入（jar 拖入） | `plugins.js` `import()` + 进度事件 | **部分**：jar/目录可导入并写描述符缓存；进度事件未发，压缩包批量导入未做 |
| 11 | 插件自有设置（`plugin:config-read/write`） | `settings.js` 插件段 | **已移植**：写到插件目录 `config.properties` |
| 12 | 主题（自动/浅色/深色，跟随系统） | `nativeTheme` | **已移植**：读注册表 `AppsUseLightTheme` |
| 13 | 界面语言（中/英，含"自动"） | `i18n.js` | **已移植**：返回 `{code,dict,defaultLocale,…}`，与原版同形状 |
| 14 | 拖摇杆时窗口变淡 | `window.setOpacity` | **未移植**：WebView2 走 DirectComposition，分层窗口 alpha 无效；`window:opacity` 目前只回 `{ok:true}` |
| 15 | 托盘图标 + 菜单（显示/退出） | `tray.js` | **未移植**：需要 `Shell_NotifyIcon` + 消息窗口，尚未实现；因此关闭窗口=退出，行为与"无托盘"时一致 |
| 16 | 开机自启（计划任务） | `autostart.js` | **未移植** |
| 17 | 自动更新（GitHub API、镜像测速、下载、SHA-256、替换重启） | `updater.js` 1,134 行 | **未移植**：`update:*` 明确回 `{ok:false,error:"not ported yet: …"}` |
| 18 | 日志导出（zip） | `log-export.js` | **未移植** |
| 19 | 卸载（清数据 + 可选保留配置） | `uninstall.js` | **未移植** |
| 20 | 以管理员身份重启 | `main.js` | **已移植**：`ShellExecuteW runas` |
| 21 | 单实例锁（第二次双击唤回窗口） | `requestSingleInstanceLock` | **未移植** |
| 22 | Discord 状态显示（Rich Presence） | `rich-presence.js` 795 行 | **未移植**（IPC 协议可照搬，约 250 行） |
| 23 | 崩溃诊断日志（launcher.log、GPU 降级） | `main.js` 大量埋点 | **未移植**：目前是 `eprintln!`，没有落盘 |

已移植的项都做过实测（见 §5），未移植的项不是"以后再说"的占位，而是明确列在这里。

---

## 3. 数据兼容

| 数据 | 路径 | 状态 |
|---|---|---|
| 启动器设置 | `%APPDATA%\BridgeTap\settings.json` | 同文件、同键名；`schema` 仍为 3，2→3 迁移键清理逻辑一并移植 |
| 主题 | `%APPDATA%\BridgeTap\theme.json` | 同文件同结构 |
| 模组配置 | `%APPDATA%\.minecraft\config\bridgetap.properties`（或从 agent.log 学到的那份） | 同文件；键顺序、文件头、数值格式保持一致 |
| 插件 | `%LOCALAPPDATA%\BridgeTap\plugin\<id>\` | 同目录结构；`plugin.json` 缓存 + `source` 指纹同规则 |
| 插件配置 | `<插件目录>\config.properties` | 同文件 |
| 日志 | `%LOCALAPPDATA%\BridgeTap\agent.log` | 只读 |

升级与回退：两边读同一批文件，所以 Electron ↔ Rust 来回切换不需要迁移、不会丢设置。唯一例外是
Rust 版尚未支持的功能项（托盘、自启、更新）——切回 Electron 版它们照旧工作，因为文件没被动过。

---

## 4. 无法完全复现的 Electron 特性

| 特性 | Electron 行为 | Rust 版行为 | 替代方案 |
|---|---|---|---|
| `-webkit-app-region: drag` | Chromium 原生支持 | WebView2 完全忽略 | `bridge.js` 在标题栏 mousedown 时调 `drag_window()`；双击发 `window:control maximize`。手感差异：拖动起始有约一帧延迟 |
| 窗口变淡（`setOpacity`） | 整窗 alpha | WebView2 用 DirectComposition，`SetLayeredWindowAttributes` 对内容无效 | 未实现。可行替代是给 `<html>` 加 CSS `opacity`（只影响页面，任务栏图标与窗口边缘不变） |
| `webUtils.getPathForFile` | 拖入文件能拿到绝对路径 | WebView2 出于安全不暴露路径 | 需改用 OS 级拖放（`WM_DROPFILES` / tao `DragDrop`）再转给页面；当前 `pathForDroppedFile` 读 `window.__bt_droppedPath`，该变量尚未由宿主填充 |
| 原生对话框（`dialog.showMessageBox`） | 系统对话框 | 无 | 页面本来就用自绘 `modal`，只有卸载/更新确认用原生框；这两个功能未移植 |
| `shell.openPath` | 打开文件/目录 | `ShellExecuteW open` | 已替代 |
| 单实例 + 第二实例唤回 | `requestSingleInstanceLock` | 无 | 可用命名互斥体 + `FindWindowW` 后 `ShowWindow` |
| 崩溃报告 / GPU 降级 | `crashReporter`、`disableHardwareAcceleration` | 无 | WebView2 自带崩溃隔离，页面崩了窗口还在；需要时用 `--disable-gpu` 启动参数 |

---

## 5. 已验证的部分（实测记录）

环境：Windows 10.0.26300，WebView2 158，本机无 MSVC。

```
cargo build                     → Finished（debug，89 MB）
WebView2Loader.dll              → 与 exe 同目录
启动                             → 窗口标题 "BridgeTap · 外置启动器"，进程存活
```

用 WebView2 的 DevTools 端口（`BT_DEBUG_PORT` 环境变量开启）读 DOM，等价于原版用 CDP 做的验收：

```
document.title                  → "BridgeTap · 外置启动器"
window.bridge                   → 33 个成员（与 preload 一一对应）
bridge.info()                   → {version:"1.5.0", injectorPath:…, theme:{mode:"auto",resolved:"dark"}}
bridge.readSettings({})         → {injector.version:"1.5.0", mod.fields:27,
                                   mod.path:"C:\Users\…\.minecraft\config\bridgetap.properties"}
bridge.listPlugins()            → ["autoswitch:1.1.3","bridgetap:2.6.0","chat-commands:2.6.0"]
```

截图核对：标题栏、页签、引导卡片、启动按钮、设置页 27 行控件与中文文案**与原版一致**。

未验证的部分就是 §2 里标"未移植"的那些。

---

## 5.4 四个功能性 bug（1.5.2）

| 现象 | 根本原因 | 修法 |
|---|---|---|
| 「导入插件」点了没反应 | 按钮走的是 `importPlugin()` 无参路径——Electron 用**打开文件对话框**回应它；移植版的 `plugin:import` 拿到空路径直接调 `plugins::import("")`，返回一个没人显示的失败对象 | `plugin:import` 空路径时调 `GetOpenFileNameW`（`winutil::pick_file`），取消回 `{cancelled:true}` |
| 拖入 `.jar` 却说「只能安装 .jar」 | WebView2 里拖放的 `File` **没有绝对路径**（`File.path` 是 Electron 的扩展），`pathForDroppedFile` 一直返回空串 → 状态机判定 `no-path` → 复用「不是 jar」那句提示 | 拖放改为按**字节**导入：页面 `FileReader` 读 base64 → `plugin:stage-bytes` 落到 `%TEMP%\bridgetap-drop-<pid>\` → 回一个路径，之后走与按钮**完全相同**的 检查 → 确认 → 安装 |
| 装到一半也没有确认框 | `plugin:inspect` 只回 `{ok, jar}`，渲染层读 `info.name` 抛异常，promise 被拒、什么都没发生 | `plugins::inspect` 补齐 `info{name,version,clients,size,replaces,installedVersion}` |
| 「模组配置」按钮没反应 | 传进去的是**文件**路径（`…\config\bridgetap.properties`），对没有关联程序的 `.properties` 调 `ShellExecuteW open` 什么都不做 | `winutil::reveal`：文件存在就 `explorer /select,` 选中它，否则打开父目录 |
| 关于页链接在应用内打开 | `target="_blank"` 在 WebView2 里就是一次新窗口请求；没有拦截就等同于把启动器当成浏览器 | `with_new_window_req_handler` + `with_navigation_handler`：只放行 `http://127.0.0.1:<port>/`，其余 `ShellExecuteW open` 交给系统浏览器 |
| 卸载后 `%LOCALAPPDATA%\BridgeTap` 还在 | 见下 | 独立的清理助手 + 启动时清扫旧版本目录 |

### 卸载为什么删不干净

三个独立原因叠在一起，每一个单独都足以让它失败：

1. **`cmd` 的引号。** 旧实现把 `cmd /c "ping … & rmdir /s /q "C:\…""` 当一个参数传。Rust 按 C 运行时规则转义，
   内层引号到 `cmd` 手里变成 `\"`，`rmdir` 收到一个带反斜杠的假路径——**静默什么都不删**。同步删除的
   `app\1.5.0` 之所以消失，是因为它走的是 `remove_dir_all`，不经过 `cmd`。
2. **工作目录。** 便携外壳用 `current_dir(解包目录)` 启动应用。任何"继承这个 cwd 的助手"都会让那个目录
   永远删不掉——Windows 不允许删除任何进程的当前目录。症状极具欺骗性：里面的文件全被删掉，目录留着，
   而且不报错。
3. **`WebView2Loader.dll`。** 助手是本程序的一份副本，而这个二进制在**加载时**就链接那个 DLL。副本旁边
   没有它，进程不会报错，而是弹出系统的"缺少 DLL"对话框——没人看得见的模态框，进程就那么一直挂着。

现在的做法：`spawn_cleanup` 把 exe **和 `WebView2Loader.dll`** 复制到 `%TEMP%\bt-cleanup-<pid>\`，用
`DETACHED_PROCESS` 起它，并**把工作目录设在 TEMP**；助手以零超时轮询等父进程消失（上限 30 s），然后带
重试（250 ms × 720 = 3 分钟）删整棵树，失败时先清只读属性再试。留下的助手目录在下次启动时由
`purge_stale_helpers()` 清掉。

### 版本更替时清扫旧目录

`maintenance::sweep_old_versions()` 在启动线程里扫 `%LOCALAPPDATA%\BridgeTap\app\*`，删掉所有名字不等于
当前版本、也不以 `.` 开头的目录（`.staging-*` 属于正在解包的那一份）。与 Electron 版行为一致，理由也一样：
一份旧副本就是一个行为过时的启动器，仍然可以双击。

实测（真机，每次都是完整冷启动）：

```
导入插件按钮 → 打开对话框「选择 BridgeTap 插件」；取消 → {cancelled: true}
拖入 jar（字节） → 确认框「Chat Commands v2.6.0 / Badlion, Lunar / 202 KB」 → 装好，note「插件已导入」
模组配置 → 资源管理器窗口标题 "config"，且选中 bridgetap.properties
关于页外链 → location 不变（导航被挡），交给系统浏览器
旧版本清扫 → cleanup: removed old version 1.4.0
卸载 → 4 秒后 local\BridgeTap 与 appdata\BridgeTap 双双消失，failed: []
       助手日志：… -> removed (attempts 0, last error: none)
```

## 5.5 扫不到客户端（1.5.3）

**扫描本身是好的。** 直接问内核也是这个答案：

```
bridge.listTargets() → [{"client":"Badlion","pid":11304,"injectable":true,
                        "title":"Badlion Minecraft Client v4.4.4-… (1.8.9)"}]
```

问题在"答案没有人送过去"：渲染层**从不自己扫描**，它只渲染以 `app:event`、`kind` 为 `targets` 到达的
东西——Electron 里是主进程定时扫再推。移植版只在有人**问**的时候算一次、把结果当返回值丢掉，从来没推过，
于是 `state.targets` 永远是空数组，界面永远显示"未检测到客户端"。

第二处：`runScan()` 里的

```js
const targets = await bridge.listTargets({ silent: true });
if (Array.isArray(targets)) found = targets.length > 0;
```

它把返回值当**数组**读（Electron 的 service 就返回数组），而移植版返回 `{targets, ok}` ——
`Array.isArray` 恒为假，`found` 永远退回 `state.targets.length > 0`，也就是永远 false，轮询节奏卡在快档。

修法两条，互不重叠：

| 位置 | 改动 |
|---|---|
| `main.rs` | 起一个扫描线程：每 2.5 s 扫一次，列表变了就推 `app:event` `{kind:"targets", payload:{targets}}` |
| `inject:list-targets` | 从 `ipc.rs` 挪到 `main.rs`：推一次事件，**并且把裸数组当返回值**——两个受众要两种形状 |

实测（Badlion 实例在跑，2560×1440）：

```
cards: 1              count: 1 个进程
card: Badlion | PID 11304 · 1.8.9 | ✓ | 窗口 Badlion Minecraft Client v4.4.4-…
listTargets() → [ … ]（数组，Array.isArray 为真）
重新扫描按钮 → 立即刷新，卡片不闪
旧版本清扫 → 1.5.2 目录被删，1.5.3 解出来
注入器冒烟   → inject.exe --pid 4 返回 "OpenProcess failed (5): access denied"
              （假 pid 而已；Badlion 进程是非提权的，不需要管理员重启）
```

## 5.6 内置插件的配置项（1.5.4）

BridgeTap 插件的 jar 里 **没有 `settings` 数组**——它的二十多个控件随启动器一起发，存在
`assets/fields.json`。原版靠一个分支把两者接起来：

```js
function fieldsOfPlugin(plugin) {
  if (plugin.bridgeTap) return FIELDS_FOR_UI;                     // entry === com.bridger.compat.agent.Bootstrap
  return Array.isArray(plugin.settings) ? plugin.settings : [];
}
```

移植到 Rust 时 `plugin.bridgeTap` 与 `hasConfig` 都还在（入口判定的那一半没错），但**取字段表的那一半漏了**：
`read_config` 直接用 `descriptor["settings"]`，于是内置插件的页面得到空数组，显示"这个插件没有声明配置项"。

补上的是同一条判定，落在 `plugins::fields_of`：

```rust
fn fields_of(descriptor: &Value) -> Vec<Value> {
    if descriptor["bridgeTap"].as_bool() == Some(true) {
        return crate::state::fields();          // assets/fields.json 的 27 项
    }
    descriptor["settings"].as_array().cloned().unwrap_or_default()
}
```

写入一侧同时补齐了两条原版规则：

| 规则 | 之前 | 现在 |
|---|---|---|
| 值校验 | 直接字符串化 | `state::coerce`（文本限长、开关布尔化、下拉必须是声明选项、数值夹紧并按步长取整），失败回 `{ok:false, error}` |
| 默认值铺底 | 只写改动的那几个键 | 先把整张表的默认值铺满，文件第一次写出来就是完整的 |

`read_config` 的返回也补了 `id` / `bridgeTap` / `reason`（`no-fields` / `missing` / `ok`），与原版同形。

实测（1.5.4，便携包）：

```
plugins:  [{id:"bridgetap",      hasConfig:true,  bridgeTap:true},
           {id:"chat-commands",  hasConfig:false, bridgeTap:false}]
bridgetap 页面：19 行 .srow（27 项 − 8 个 color.* 由渲染层合并成一个取色器）
  显示 HUD(开关) / 显示模式(下拉) / 跟踪轴(分段) / HUD 缩放(滑条 0.5–2.0)
  / HUD 快捷调整(动作行) / HUD 横向·纵向位置(%)
chat-commands 页面：仍是「这个插件没有声明配置项」，写入被拒
写入：{enabled:false} → ok，文件生成，读回 false
     {displayMode:"NOPE"} → {ok:false, error:"mod.displayMode.label: ALL / COORDS / …"}
     {hudScale:"abc"}     → {ok:false, error:"mod.hudScale.label: number required"}
```

## 5.7 插件的配置文件落在哪（1.5.5）

1.5.4 恢复了内置插件的字段表，但文件位置还是照搬了"所有插件一视同仁"的写法：两份都写进
`plugin\<id>\config.properties`。对 BridgeTap 来说那是错的——它的配置**就是**客户端的
`bridgetap.properties`，agent 加载时读的是那个文件；写到插件目录里，得到的是一个页面满意、游戏从不看的文件。

现在的分叉在 `plugins::config_path`：

| 插件 | 文件 |
|---|---|
| 内置 agent（`entry == com.bridger.compat.agent.Bootstrap`） | 客户端的 `bridgetap.properties`（`state.mod_file()` 学到的那条；没学到就退到 `%APPDATA%\.minecraft\config\bridgetap.properties`） |
| 其它一切插件 | `%LOCALAPPDATA%\BridgeTap\plugin\<id>\config.properties` |

写客户端文件时用的是**同一个序列化函数**（`state::serialize_properties`），所以设置页与插件页写出来的
同一个文件形状一致：同样的两行头、同样的键集合。

一个边界：客户端根本没装时（`mod_file()` 为空、候选路径也都不存在），读仍返回 27 项默认值（页面照常显示），
**写被拒绝**——`{ok:false, error:"the client's bridgetap.properties was not found"}`。放行的话，`create_dir_all`
会凭空在 `%APPDATA%` 下造出一个 `.minecraft\config`，那是往并不存在的游戏安装里写东西。`state::write_mod`
在没有路径时也是同样的态度。

实测（1.5.5 便携包）：

```
有客户端：readPluginSettings("bridgetap")
  path   C:\…\.minecraft\config\bridgetap.properties
  值     displayMode=TICKS  hudScale=1.10  color.0=d      ← 全部来自真文件
写入     {hudScale:1.35} → ok，文件里 hudScale=1.35，其余键保留
UI       HUD 缩放 1.35 / 显示模式「坐标」（文件里 displayMode=COORDS 时）
别的插件 readPluginSettings("chat-commands") → plugin\chat-commands\config.properties
无客户端 读 27 项默认值 + reason:"missing"；写 → 被拒；`.minecraft` 目录没有被创建
```

## 5.8 窗口层面的三件事（1.5.6）

三个毛病都不在页面里，全在窗口这一层。三处改动落在三个文件：

| 症状 | 文件 | 改动 |
|---|---|---|
| 四周一圈 1 px 描边 | `src/main.rs` | `drop_window_frame()`：`DwmSetWindowAttribute(DWMWA_BORDER_COLOR, 0xFFFFFFFE)` |
| 右键弹出 Chromium 自带菜单 | `src/main.rs` | `WebViewBuilder::with_default_context_menus(false)` |
| 非焦点状态单击标题栏就最大化 | `assets/renderer/styles/layout.css`、`src/bridge.js`、`src/main.rs` | 删掉 `-webkit-app-region: drag`；拖动改由页面驱动（`window:drag-start/-move/-end`） |

### 描边是 DWM 画的

`with_decorations(false)` 只去掉非客户区，去不掉 Windows 11 合成的那一圈。它是 DWM 画的，窗口样式里没有开关。
`DWMWA_BORDER_COLOR` 传 `DWMWA_COLOR_NONE`（`0xFFFFFFFE`）就是"这部分不要画"。更老的 Windows 用
`E_INVALIDARG` 拒绝，那些版本本来也不画。

同一桌面、同一次采样（窗口边缘 ±3 px 的 RGB）：

```
1.5.5  左 0:(52,52,52)  上 0:(53,53,53)   ← #343434 的实线
1.5.6  左 0:(35,37,43)  上 0:(17,17,17)   ← 桌面自己，窗口内部从 +2 px 才开始
```

### 右键菜单是 WebView2 的

页面没有 `contextmenu` 处理器，菜单是 WebView2 默认画的那套（返回 / 刷新 / 另存为 / 打印 / 更多工具）。
`with_default_context_menus(false)` 关掉它。对照：1.5.5 右键出菜单，1.5.6 右键什么都不出，进程顶层窗口数 2 → 2。

### 单击最大化：真正的原因不在窗口过程

第一版判断是错的，写在这里是因为它值得记：当时以为是 `DefWindowProc` 把 `HTCAPTION` 上的双击当最大化，
于是用 `with_msg_hook` 吞掉 `WM_NCLBUTTONDBLCLK`——**没用**，单击照旧最大化。把消息打出来（`BT_MSGLOG=1`）
才看见真相：

```
msg=0x00A1 w=0x2 l=0x1450500      ← WM_NCLBUTTONDOWN, HTCAPTION, 只此一条
```

只有一条 `WM_NCLBUTTONDOWN`，没有 `WM_NCLBUTTONDBLCLK`。也就是说最大化发生在 `DefWindowProc` 处理
**按下**的那一步：它把"激活窗口的那一次点击"和紧接着这次标题栏点击配成了一对双击。

这条消息是谁发的？不是我们。是 **wry**：它无条件打开了 WebView2 的非客户区支持
（`ICoreWebView2Settings9::SetIsNonClientRegionSupportEnabled(true)`，见 `wry-0.50.5/src/webview2/mod.rs:571`），
于是 CSS 里的 `-webkit-app-region: drag` 不再是装饰，WebView2 会替页面向宿主窗口发**真的**标题栏点击。

换成 `WM_SYSCOMMAND` + `SC_MOVE` 也不行——移动循环一开，user32 自己就把那条 `WM_NCLBUTTONDOWN` 发了出去，
日志里一模一样。系统没有开关能关掉这个配对。

所以拖动不再借标题栏语义：

```js
// bridge.js —— 页面跟着指针走，把位移报给宿主；CSS 像素乘 devicePixelRatio 换成物理像素
window.ipc.postMessage(JSON.stringify({ id: 0, channel: 'window:drag-start', args: from }));
window.ipc.postMessage(JSON.stringify({ id: 0, channel: 'window:drag-move',  args: screenPoint(event) }));
```

```rust
// main.rs —— 只按位移移动窗口，不碰 DefWindowProc 的标题栏路径
"window:drag-start" => begin_window_drag(&window, x, y),
"window:drag-move"  => apply_window_drag(&window, x, y),
"window:drag-end"   => end_window_drag(),
```

`begin_window_drag` 里还有一条：拖动最大化的窗口先还原，抓取点按它在窗口宽度上的比例落位——否则窗口一直最大着，
还原后的位置却在跟着指针悄悄跑。

实测（窗口在第二个窗口后面、失去焦点）：

```
1.5.5  单击标题栏 → zoomed=True          ← 复现
1.5.6  单击标题栏 → zoomed=False          ← 只拿焦点
1.5.6  双击标题栏 → zoomed=True
1.5.6  拖动       → 689,315 → 609,355（指针 -80,+40，窗口 -80,+40）
1.5.6  最大化后拖动 → 还原成 1182×762 并跟着指针走
```

别的鼠标绑定没动：三个窗口按钮还走 `window:control`，标签页与卡片的点击照旧，`.titlebar__actions` 仍然排除在拖动之外。

## 5.9 HUD 摇杆的三件事（1.5.7）

### 存不下来：租约键被当成未知键

页面把位置和租约放在**一次**写入里（`writeModSettings({hudXPercent, hudYPercent, hudStickUntil})`），
好让 agent 只读一次文件就同时拿到新数值和"快轮询到什么时候"。Rust 版拿每个键去字段表里查，
`hudStickUntil` 不在表里，于是回了一句 `unknown key: hudStickUntil` —— **整批放弃**，位置一个字节都没写进去，
页面把这句话原样弹成红色提示。

`state::write_mod` 现在分三类：

```rust
if let Some(field) = field_by_key(key) { map.insert(key, coerce(&field, raw)?); }
else if LEASE_KEYS.contains(&key)    { map.insert(key, coerce_lease(raw)); }
else                                  { ignored.push(key); }
```

- 租约：夹在 `now … now + 60s`（与 agent 侧同一个上限），不设默认值、不进字段表，所以普通保存不会把它造出来。
- 未知键：跳过并放进返回值的 `ignored`，不再中断整批。Electron 版当年就是"未知键忽略"，理由一样——
  一个界面 bug 不该让用户的整批改动作废。

### 变淡 vs 玻璃：为什么 `LWA_ALPHA` 不行

Electron 的 `setOpacity` 底下是 `WS_EX_LAYERED` + `SetLayeredWindowAttributes`。这个移植第一版把它换成了
页面的 CSS 透明度——页面是对着**窗口自己的底色**变淡的，玩家看到的是一块发暗的启动器，而不是它背后的游戏。

直接补回分层 alpha 也没用，这是量出来的：

```
WS_EX_LAYERED 已置位（exstyle=0xC0110 含 0x80000）
SetLayeredWindowAttributes(alpha=1) 返回成功
截图中心像素：与不透明时一模一样
```

原因还是 DirectComposition：WebView2 的内容不经过窗口的重定向表面，窗口的 alpha 碰不到它。

真正管用的是三件事一起：

| 层 | 做法 |
|---|---|
| 控制器 | `WebViewBuilder::with_transparent(true)` —— 页面没画的像素才带 alpha |
| 窗口表面 | 摘掉类刷子 `GCLP_HBRBACKGROUND` + `SetWindowCompositionAttribute(WCA_ACCENT_POLICY, ACCENT_ENABLE_TRANSPARENTGRADIENT, tint)` |
| 页面 | `html.is-glass`：`.shell` 底色去掉、`.stage`/`.titlebar`/`.connect` 透明度归零，遮罩去模糊只留一层淡纱 |

染色 `0x73000000`（45% 黑）**只作用于页面背后那层表面**——实测页面不透明时，45% 染色下中心像素仍是
`(9,9,9)`，所以面板的对比度不受影响，变的只有它周围那一圈。

还原用 `0xFF000000` 而不是把策略撤掉：`ACCENT_DISABLED` 撤不干净，窗口会卡在半透明（踩过）。

实测：

```
按住   glass=true   reads 43.4% → 38.0%
松手   glass=false  面板外像素回到 (4,4,4)，窗口重新不透明
玻璃态 面板不透明，面板外能看见背后的资源管理器（图标、文件名可辨）
冷启动 61 次采样最大亮度 13（with_transparent 没有把白闪放回来）
```

### 数字框只留一位小数

`numberControl` 原来一律 `Math.round`，于是摇杆刚写进去的 `0.6` 在框里显示成 `0`。现在按字段自己的
`step` 取整，并按 step 的小数位格式化：

```
12.36 → 12.4      61.04 → 61.0      0.04 → 0.0      3.14159 → 3.1
```

整数步长的行照旧显示整数，`hudScale` 是滑杆，不走这条路径。

## 5.10 拖拽时 HUD 跳回默认 / 重启游戏后不同步（1.5.8）

### 截断写入 → agent 把空文件当"旧版配置"，并把默认值写回磁盘

`write_mod` 原来用 `fs::write`：先 `O_TRUNC` 再填内容。agent 在拖拽期间每 8ms 轮询这个文件，
`stamp = lastModified*31 + length` 一变就 `load()`。两者撞上时，agent 读到的是**空文件**：

```
hudXPercent      → 默认 1.6      （左上角，就是用户看到的那一跳）
hudYPercent      → 默认 2.8
backgroundEnabled→ 默认 true     （背景板）
configRevision   → 缺 → legacy = true → 调 save() 把这一堆默认值写回磁盘
```

最后一行是关键：缺 `configRevision` 会触发迁移，而迁移**把内存里的默认值存回文件**。所以背景板
是"真的被打开了"，而设置页显示的是点击之前读到的旧值——两边不一致正是这个症状。

改法：写同目录的 `<name>.properties.injector.tmp` 再 `fs::rename` 覆盖（Electron 版同名同做法），
NTFS 上原子。agent 只可能读到完整文件，也就不存在"空文件 → 迁移"这条路。

```rust
fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    let temp = path.with_extension("properties.injector.tmp");
    fs::write(&temp, text)?;
    fs::rename(&temp, path)
}
```

插件页写的是同一个客户端文件（内置插件），所以 `plugins::write_config` 也换成这条路。

### 路径只学一次 → 学到上一局客户端的文件

`mod_file()` 原来只在启动时学一次。启动器比客户端早一两秒起来，它能看到的最新一行属于**上一局**：

```
原版一局： [BridgeTap] config file: …\.minecraft\config\bridgetap.properties
Lunar 一局：[BridgeTap] config file: …\Lunar Client\config\bridgetap.properties
```

于是启动器把改动静悄写进 `.minecraft` 那个没人读的文件，游戏里当然一点变化都没有。

现在每次 `mod_file()` 都重新核对，用日志的 `len + mtime` 做缓存键（一次 stat；日志真变了才读 96KB）：

```rust
if !line.contains("[BridgeTap]") || !line.contains("config") { continue; }
```

只认 agent 自己写的行——`[autoswitch] … config=…\autoswitch\config.properties` 是老过滤器会
老老实实返回的 `.properties` 路径，那是写错文件的第二种方式。

日志里一行都没有时，取**存在的最新**候选，而不是固定列表的第一个；凭空造一个不存在的路径，正是
一台只跑 Lunar 的机器上长出 `.minecraft\config\bridgetap.properties` 的原因。

实测：

```
启动时日志尾行 = .minecraft  → path = …\.minecraft\config\bridgetap.properties
追加 Lunar 行后重读          → path = …\Lunar Client\config\bridgetap.properties（不重启）
拖拽一次                     → 48.7 / 31.8 + 租约，目录里只剩 bridgetap.properties
```

## 5.11 面板也做成玻璃（1.5.9）

窗口透起来之后，面板还是一张实心卡片压在游戏上——一块浮着的黑盒子。现在整块面板跟着一起透：

| 面 | 不透明度 | 为什么是这个数 |
|---|---|---|
| 卡片 `.hudstick__card` | 62% | 游戏能透上来约两成，但白色数字的对比度始终压得住 |
| 摇杆碗 `.hudstick__base` | 60% | 与卡片同一密度，边缘不会突然变实 |
| 预览 `.hudstick__screen` | 58% | 里面只有示意线条，可以再透一点 |
| 数值行 `.hudstick__read` | 60% | 数字本身不动，只让底色透 |
| 旋钮 `.hudstick__knob` | 不变 | 指针正握着它，必须是实心的墨色 |

颜色从主题变量里混出来，不是写死黑色：

```css
html.is-glass .hudstick__card {
  background: color-mix(in srgb, var(--surface) 62%, transparent);
  border-color: color-mix(in srgb, var(--ink) 12%, transparent);
}
```

深色主题 → `srgb(0.078 0.078 0.078 / 0.62)`，白字；浅色主题 → `srgb(1 1 1 / 0.62)`，`rgb(10,10,10)` 字。
写死 `rgba(20,20,20,.62)` 的话浅色主题会变成深色玻璃 + 深色字，看不清。

卡片上不加 `backdrop-filter`：这个状态下卡片背后本来就空（外壳、舞台、内容列都让开了），模糊没有东西可
采样，只会在指针移动时白花一趟合成。

改动只在 `html.is-glass` 这一层样式里；不透明状态、窗口玻璃、拖动、写入、1.5.8 的路径与原子写全部未动。

## 5.12 运行日志页只显示两行（1.5.10）

日志页是个**流**：渲染层把收到的 `{kind:"output", payload:{stream, line}}` 直接追加。而这个流唯一的
生产者是 `inject.exe` 的 stdout，它只有两行：

```
agent: C:\…\inject\bridgetap-agent-<ts>-0.jar
OK payload loaded at 0x48900000
```

agent 与各插件写的东西都在 `%LOCALAPPDATA%\BridgeTap\agent.log` 里，**没有任何人跟随那个文件**。
Electron 版有 `log-tail.js` 干这件事，Rust 移植时漏了，于是面板看起来像"注入了但什么都没说"。

现在 `src/logtail.rs` 起一个跟随线程：

| 情况 | 处理 |
|---|---|
| 文件还不存在 | 偏移清零，等它出现 |
| 长度 < 偏移（被清空 / 被替换） | 偏移清零，从头读 |
| 有新字节 | 从偏移读增量，按 `\n` 切行，半行留在缓冲里等换行 |
| 编码 | `from_utf8_lossy`——JVM 有几句按控制台代码页写，不能让一个字节毁掉整个视图 |
| 打开失败（agent 正占着） | 下一拍重试，**不**重置偏移 |

历史由 `log:read` 补：切到日志页时读一次文件尾部，所以打开就有上下文，整页重载之后也不会空。

**一次发一撮，不是一行一条**：第一版每行发一条 `Emit`，实测三行追加到页面成了 2-3-1——一次突发的
尾巴会超过它的头。改成每拍一条消息带整批（`kind:"output-batch"`），顺序就稳了，顺带把 N 次脚本求值
压成 1 次。

实测：

```
打开日志页      800 行（尾部）
追加 Y1/Y2/Y3   到达 Y1 → Y2 → Y3
40 行突发       全到，编号严格连续
```

## 5.13 两个插件随安装包一起发（1.5.11）

注入是独立进程（`inject.exe`），它只读 `%LOCALAPPDATA%\BridgeTap\plugin\<id>\`，看不见启动器内部——
也不该看见，因为"这个插件被禁用"的定义就是*那个目录里的 `state.json` 这么说*。所以"内置"只能落成
**首次启动时把 jar 复制进插件目录**，与用户自己拖进去完全一样；之后它们就是普通插件。

`src/builtin.rs` 在单实例锁之后、页面与会话读插件目录之前跑一次：

| 账本状态 | 已装版本 | 动作 |
|---|---|---|
| 无 | 无 | 复制（`first-run`） |
| 无 | 有 | 复制（`migrate`，2.6.0 的机器走这条） |
| 有，等于内置版本 | 任意 | 不动 |
| 有，记录版本 = 已装版本 | 不同 | 替换（`upgrade`） |
| 有，记录版本 ≠ 已装版本 | 不同 | 不动（用户换了自己的构建） |
| 有 | 无（被删） | 不动（不复活） |

账本是 `plugin\.builtin.json`，一个 id 一条，写内置版本、`source` 指纹与时间。三条硬约束：

1. **先删目录里所有 jar 再复制。** 注入器取 `*.jar` 的第一个命中，旧 2.6.0 与新 1.0.0 并排等于抛硬币。
2. **`state.json` 已存在就一个字都不动**，包括 `enabled:false`——版本更新不能悄悄把插件打开。
3. **不读缓存描述符取版本。** 缓存只由列表页刷新，从外部换掉的 jar 仍会报旧号，而判断全靠这个号，
   所以直接开 jar 读它自己的 `plugin.json`。

版本号从 2.6.0 起算改为 **1.0.0**：这是第一次用的人在卡片上看到的号，不该接着 agent 的 2.x 线。
`BridgeTap-Compat/build.gradle` 仍是唯一来源；顺手修了 `processResources`——`expand` 的占位符不随值
变化，Gradle 看不见这个输入，于是只改版本号重打出来的 jar 里描述符还是旧版本，且没有任何提示。加上
`inputs.property "version", project.version` 之后，版本才是真的唯一来源。

实测：

```
便携包（干净 %LOCALAPPDATA%）   解压 1.5.11 → 播种两个 1.0.0 → 插件页两张卡片均 v1.0.0
inject.exe --plugins            count=2，entry 正确
2.6.0 + 两个插件都禁用          迁移到 1.0.0，state.json 原样（仍 disabled）
用户换回自己的 2.6.0、删掉 chat  bridgetap 不覆盖，chat-commands 不复活
```

## 5.14 导入反馈改成 toast（1.5.12）

插件工具栏左边加了一行常驻小字「支持拖拽导入」，原来那行**导入结果**（`.plugins__note`）整条删掉，
安装成功 / 只接受 .jar / 正在安装 / 各类失败全部改走右下角 toast。既是统一的反馈通道，也顺手修掉一个
位置问题：那行字由 `showImportNote` 写、`loadPlugins` 自己的重绘在同一帧抹掉。

真正的问题在"没有任何反馈"这一句上，根因很具体：

```js
// 三处调用，零处定义
showImportNote(importErrorText(checked), 'error');
```

`importErrorText` 从来没有被定义过。拖入一个读不出描述符的 jar 时，inspect 失败 → 调用未定义函数 →
async 处理器里抛 `ReferenceError` → 静默消失。于是"不符合规范"这个最常见的情况恰好是唯一没有提示的
那种。

现在它是真实的函数，把宿主返回的串翻译成用户能行动的一句话：

| 宿主返回 | 画面 |
|---|---|
| `no plugin.json in the jar` / zip 打不开 / 描述符解析失败 | 「导入的插件不符合插件开发规范！」 |
| `only .jar plugins can be imported` | 「只能安装 .jar 插件文件」 |
| `too large` | 「插件文件超过 64 MB」 |
| 其它（复制失败、拒绝访问…） | 「安装失败：<原文>」 |

实测（隔离环境，CDP 派发 `DragEvent`）：

```
工具栏       "支持拖拽导入" 在左（x=73），两个按钮在右（x=969），同一行
拖入空 zip   「! 导入的插件不符合插件开发规范！」
拖入 txt     「! 只能安装 .jar 插件文件」
拖入合法 jar 确认框 → 「✓ 插件已导入」
```

## 5.15 关于页禁止拖拽 + 拖入时窗口置顶（1.5.13）

**关于页**不是画布：两张头像、五个链接，Chromium 会在它们上面发起原生拖拽，从卡片里带起一张缩略图
幽灵，元素看上去"被拿起来了"。三层一起关：

| 层 | 做法 |
|---|---|
| 属性 | `<img draggable="false">` |
| 样式 | `.about-avatar, .about-link { -webkit-user-drag: none; user-select: none; }` |
| 行为 | `viewAbout` 上 `dragstart` → `preventDefault()` |

**拖入时置顶**：窗口通常被"文件正从里面拖出来"的那个窗口挡住一半，投放框、切过去的页面、确认卡片
全压在别人后面。`dragenter`（松手之前）就抬起来，`drop` / `dragleave` / 判死 / 60 秒兜底放下。

```rust
SetWindowPos(hwnd, Some(if on { HWND_TOPMOST } else { HWND_NOTOPMOST }),
             0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
```

- **只有 `HWND_TOPMOST` 管用**：激活不起作用（窗口没要焦点），`SetForegroundWindow` 恰恰在"用户鼠标
  按在别的进程里"时被前台锁拒绝——而那正是唯一需要它的时刻。
- **`SWP_NOACTIVATE` 是必须的**：有些来源程序一旦自己失去激活就取消这次拖拽。
- 生命周期归 `drag-drop.js`（`setTopmost` 作为注入依赖），抬升与放下在同一个状态机里，不会出现
  "页面切走了但窗口还钉在上面"。

实测（`GetWindowLongPtr(GWL_EXSTYLE)`）：

```
关于页      img draggable=false，-webkit-user-drag=none，dragstart 全被阻止
dragenter  0x40110 → 0x40118（含 WS_EX_TOPMOST）
drop       0x40118 → 0x40110
dragleave  同样恢复
```

## 5.16 拖入只抬一次，不再持续置顶（1.5.14）

5.15 那一版在拖拽全程保持 `HWND_TOPMOST`。窗口确实看得见了，代价是**整个拖拽期间都压在文件来源窗口
上面**，而且一旦拖拽没有报告结束，就得靠 60 秒看门狗才把它放下来。

现在改成一次抬升：

```rust
// 背靠背两次，没有延迟，也没有需要撤销的状态
SetWindowPos(hwnd, Some(HWND_TOPMOST),    0,0,0,0, SWP_NOMOVE|SWP_NOSIZE|SWP_NOACTIVATE);
SetWindowPos(hwnd, Some(HWND_NOTOPMOST),  0,0,0,0, SWP_NOMOVE|SWP_NOSIZE|SWP_NOACTIVATE);
```

第二次调用不是纠正，是重点。进入 topmost 组是一个后台进程唯一能重排自己窗口的办法
（`SetForegroundWindow` 在用户按着鼠标拖拽时会被前台锁拒绝，而那正是唯一需要它的时刻）；紧接着退出
该组，窗口就落在**普通窗口的最前面**——拖拽期间看得见，其他置顶窗口照样能盖住它，点一下别处它照常
退到后面。

随之删掉的东西：`window:topmost` 的开关通道、controller 的 `setTopmost` 依赖与 `onTop` 状态、
60 秒看门狗定时器。现在 `window:raise` 无参数、无返回值语义、无生命周期。

实测（先用 Chrome 盖住启动器，再用 CDP 派发 dragenter）：

```
抬升前   launcher=covered-by: … - Google Chrome
拖入     launcher=frontmost
        exstyle=0x40110，WS_EX_TOPMOST 未置位
便携包   1.5.14 同一条链路复现
```

## 5.17 首次使用引导（1.5.15）

四屏：欢迎 → 语言 → 能做什么 → 准备就绪。`assets/renderer/scripts/ui/onboarding.js` 自持状态与 DOM，
`app.js` 只负责"要不要跑"和"跑完了"。

**转场**只有一套语汇：旧的淡出 + 短距离滑动 + 轻微缩小，新的从另一侧带着同样的淡入进来；返回就是同一对
把方向反过来。缓动是 iOS push 那条长尾巴 `cubic-bezier(.32,.72,0,1)`，380/520ms。中间帧实测：

```
旧  opacity .47  translateX -17px  scale .986
新  opacity .53  translateX +17px  scale .992
```

**语言在引导内切换、不重载页面**。重载会把用户丢回第一步，那看起来是 bug。代价是引导之外的文案要自己刷：
`applyStatic()` + `paintHeader()` + `renderAbout()`，另外 Back/Skip 两个按钮的文案**不能**走 `data-i18n`
——`applyStatic` 只刷一次，之后在引导里再换语言它们就留在原处了（第一版就栽在这里）。

**谁见过了**由 `settings.json` 的 `onboardingDone` 决定：

| 文件状态 | 含义 | 行为 |
|---|---|---|
| 不存在 | 真正的新装 | 显示引导 |
| 存在、有该字段 true | 走完了 | 不显示 |
| 存在、有该字段 false | 中途退出过 | 仍显示 |
| 存在、无该字段 | 引导出现前就在用的老用户 | **视为已完成**，不打扰 |

最后一行是关键：给老用户弹首次引导不是欢迎，是倒退。判定写在 `state::read_app_settings` 里，只在
`!declared && file.exists()` 时把内存值置 true（不写盘，用户改设置时才会带出去）。

**启动时机**：语言一就绪就用一次便宜的 `readSettings({})` 探测，把遮罩先盖上去，再跑设备扫描——否则用户
先看到半成品界面闪一下。boot 末尾用本来就取回的设置再试一次兜底，`onboardingStarted` 保证第二次是空操作。

实测：全新环境首屏正确；语言页三卡同行（157px 等宽）；切英文后标题/按钮/页头全部跟随；前进返回双向正常且
旧节点 700ms 后移除；完成后 `onboardingDone=true` 并重启不出现；老用户不打扰；`onboardingDone=false` 会
再次引导；跳过同样写盘。

`prefers-reduced-motion` 下所有时长压到 1ms。

## 5.18 引导覆盖全窗口 + 设置步骤（1.5.16）

**覆盖**：`.onboard` 从 `inset: 46px 0 0 0` 改成 `inset: 0`，并把 `.titlebar__brand` 在
`body.is-onboarding` 下收成 `opacity: 0`。右上角四个窗口控制按钮留着——无边框窗口把关闭按钮藏起来
就关不掉了。拖动不受影响：标题栏还在，只是左半边没有内容。

**logo 不再反色**：原来 `background: var(--accent)`，浅色主题下是黑块白线。现在与标题栏的 `.brand-mark`
同一套：白底 `#fff` + 墨色线条 + `rgba(10,10,10,.12)` 细描边 + 柔和投影；深色主题只换描边与阴影。

**第二步变成设置页**（`settingsStep`）：内嵌分组列表，五行——外观主题、界面语言、开机自启、自动注入、
等待时长。控件是自绘的分段控件 / iOS 开关 / 步进器（`− value +`，5–120 秒，5 秒一步）。

- 选择即刻生效并落盘：主题走 `theme.set` + `bridge.setTheme`，其余走 `saveAppSetting`。
- 引导**不收集答案最后一起提交**：中途退出的引导也必须把启动器留在用户最后看到的样子。
- 自动注入关闭时，等待时长那行 `is-disabled`（整体变暗、按钮 disabled）。
- 状态存在模块里的 `state`，不从 DOM 读——那一屏每点一次都要重建。

**跳过要二次确认**：角落的「跳过」与 `Esc` 都走 `requestSkip()` → `deps.confirmSkip()`（复用页面的
`openModal`）。取消就停在原地，不改变任何状态。

**踩到的两个坑**：

1. `startOnboarding` 的 refs 键名（root/stage/dots…）与 `app.js` 的 `refs`（onboard/onboardStage…）
   不一致 → `Cannot read properties of undefined (reading 'addEventListener')`。现在显式映射。
2. Back/Skip 两个外壳按钮的文案**不能**只靠 `data-i18n`：`applyStatic` 只刷一次，引导内再换语言它们
   就留在原处。现在 `paintChrome()` 每次用 `t()` 重设。

实测：浅色下 logo 白底墨线；#onboard 1182×762 全覆盖、brand opacity 0；设置页五行、开关联动正确；
自动注入 20s→25s 并落盘；切英文后标题/标签/hint/分段/按钮全跟随；跳过取消停在原步骤、确认后写盘；
完成后重启不再出现。

## 5.19 跳过让开标题栏 + 设置页减字 + 引导期禁拖（1.5.17）

**跳过按钮**：`inset: 0` 之后它仍在 `top: 8px`，正好落在主题按钮与 `✕` 那一条里，被挡住、有时点不到。
现在 `top: 56px; right: 26px`，在标题栏下方，读起来属于引导而不是窗口外壳。命中测试（`elementsFromPoint`）
在按钮中心首位返回 `BUTTON.onboard__skip`。

**设置页减到五行纯标题**：删掉三处第二行小字（界面语言的「当前：zh-CN」、开机自启、等待时长），
`settingRow(label, hint, …)` 的 hint 传 `null`。语言与等待时长的标签也跟着改（自动注入 → 扫到进程后自动启动；
等待时长 → 自动启动等待时长）——旧的写法是「标题 + 副标题」两句才读得通，副标题没了，标题就得自己说全。
四个不再被引用的 i18n 键（三条 hint 与 `onboard.lang.current`）从中英两份一起删掉。

**引导期间禁用拖拽导入**：`dragDropEnabled` 模块开关，四个 window 监听（dragenter / dragover / dragleave /
drop）在关闭时只 `preventDefault` 然后返回——窗口不会导航到 `file://`，但不显示投放框、不弹确认、不安装。
`setDragDropEnabled(false)` 在 `startOnboarding` 之前调用（遮罩画出来之前就关），`onDone` 里**无条件**先打开
再写盘：完成与跳过都恢复，写设置失败也不会让拖拽死到下次重启。已在途的那次拖拽会被 `dragCtl.end(false)` 作废。

**顺带补回的一条规则**：`body.is-onboarding .stage, .connect { visibility: hidden }` 上一版只剩 `.titlebar__brand`，
这次补回——遮罩不透明，视觉上没差别，但没人看得见的那一页完全不必重绘。

实测：跳过 y=56…86、窗口按钮 y=8…38；五行为纯标题且中英均单行；引导中拖入无任何反应；跳过/完成后拖入恢复并
弹出「导入的插件不符合插件开发规范！」；便携包 1.5.17 同链路复现。

## 5.20 插件商店与系统 TLS（1.5.18）

**入口**：插件工具栏第一个按钮「插件商店」→ 二级页 `#viewStore`（`switchView('store')`，插件标签保持高亮）。
页面只有一条工具栏（返回 / 刷新）和一块主体 `#storeBody`，标题交给页头（`PLUGINS · STORE`）。

**宿主 `src/store.rs`**：

- `catalog()` 抓 `plugins.json` 并**按别名归一化**：`name|title|display`、`description|desc|intro|summary`、
  `url|download|downloadUrl|download_url|href|link|jar`、`version|ver`、`author|by`；根节点可以是裸数组，
  也可以是 `plugins|items|list|data|store|entries` 包着的数组。没名字的行跳过（编一个名字比不显示更糟），
  没链接的行保留但按钮停住。返回 `{ok, source, via, items:[{id,name,description,version,author,clients,url}], count}`。
- `install(url)` 下载到 `%TEMP%\bridgetap-store-<pid>\<name>.jar` 后调 `plugins::import`，完成后删目录；
  崩溃遗留由 `maintenance::purge_stale_helpers` 在启动时清（`is_download_dir`）。明文 http 只允许回环。
- **两种失败两种形状**：`kind:"invalid"`（应答了但不是 JSON，附 `sample` 前 80 字）与 `kind:"network"`
  （所有线路都没应答，附最后一条的 URL 与错误）。页面据此说不同的话。
- **三线路并行竞速**（`race()`）：直连 + `gh-proxy.org` + `ghp.keleyaa.com`。串行不行——被重置时错误不是
  立刻返回，而是挂到 10 秒连接超时才结束，三条串起来就是半分钟"正在获取"。

**TLS 换成 Schannel**：`ureq` 从 rustls 改为 `native-tls`（`Cargo.toml`），并且**必须**在 `AgentBuilder` 里
显式 `.tls_connector(...)`——ureq 不会默认启用它（`src/net.rs` 一处收口，更新器同样走这里）。原因：同一
raw 地址 `curl` 200ms 可拿，rustls 握手被重置（`os error 10054`），换 Schannel 后正常。副作用是便携包小了
约 500KB（不再内置根证书）。

**渲染层**：`ui/store-view.js` 只做四态（loading / list / empty / error）；`app.js` 里 `storeState` 管 token
（慢请求不能覆盖新请求）、`installingId`、`installed`(Set)。安装成功后重载插件网格，返回即可看到新插件。
刷新后 `#store` 会重新打开商店（走 `openStore()`，与点按钮同一条路径）。

实测：4 条目录项（含别名与无链接两条）；两条真 jar 安装成功并出现「已安装」；无描述符 jar 走
「导入的插件不符合插件开发规范！」；`test` 目录显示占位符块；断网显示 URL + 错误；空目录显示空态；英文
全跟随；便携包同链路；`cargo test --bin bridgetap-launcher` 4 项通过。

## 5.21 更新链路实测与四处修复（1.5.19）

拿 1.0.9 的构建（独立 `CARGO_TARGET_DIR`，不碰 `dist/`）去更新到线上 1.1.0，跑通检查 / 下载 / 安装。

**1. `update:apply` 从来没接通。** 渲染层每次下载完都会调它，宿主回的是
`not ported yet: update:apply`，页面显示"更新失败"。五个通道移植了四个，漏的就是这一步——只有真的
下载一次才会发现，因为检查和下载看起来都完美。

**2. 交接与单实例锁抢跑。** 新构建在旧进程还活着时启动，`CreateMutexW` 拿到 `ERROR_ALREADY_EXISTS`
→ 聚焦旧窗口并退出；随后旧进程也退出，更新后什么都不剩。现在 `update:apply` 先
`release_single_instance()`（关掉自己持有的 mutex 句柄），再拉起新构建；拉起失败就
`reacquire_single_instance()` 把锁拿回来，避免一次被拒绝的 UAC 让运行中的启动器失去保护。
句柄以 `AtomicUsize` 存原始值（`SINGLE_INSTANCE`），启动时 `mem::forget` 包装值，保证只有一个人负责。

**3. 下载下来的构建找不到 `WebView2Loader.dll`。** 更新目录里只有一个 exe，而启动器从自己旁边加载
这个 DLL，于是新构建在任何窗口出现之前就死在一个硬错误弹窗上（"由于找不到 WebView2Loader.dll"）。
`updater::apply` 在拉起之前，把当前 exe 旁边的 `WebView2Loader.dll` 复制到下载文件旁边（目标已存在则
跳过）。

**4. 740 需要提权。** 线上 1.1.0 是 `requireAdministrator` 的 Electron 构建，直接 `CreateProcess`
回 `ERROR_ELEVATION_REQUIRED`。改为：普通 spawn 失败且错误码为 740 时走 `winutil::run_elevated()`
（`ShellExecuteW` + `runas`），弹出 UAC；用户拒绝则返回错误并重新拿锁。判定抽成
`requires_elevation(&io::Error)` 以便单测。

**语义**：这是**交接**，不是替换文件——下载下来的是新启动器本身，拉起它就是更新。所以已发布的 1.1.0
装上之后跑的是那个 Electron 构建；将来 Rust 版发裸 exe 时，第 3 条把缺的 DLL 补上就够了。

实测（1.0.9 实例，隔离 APPDATA/LOCALAPPDATA，CDP）：检查 971 ms 得 1.1.0（镜像同）；三线路全可用
（229 / 124 / 49 KB/s）；下载 115,463,249 B / 67 s / sha256 与官方 `.sha256` 一致；用 asInvoker 构建
当更新包做交接：旧进程 500 ms 后退出、新进程建窗口、DLL 自动补齐。`cargo test` 5 项通过。

**未验证**：真正装 1.1.0 需要点一次 UAC（本账号管理员但令牌过滤，弹的是同意框）。测试时刻意没触发，
以免无人应答时把安全桌面弹窗留在屏幕上。

## 5.22 便携优先的更新通道（1.0.9 测试构建）

以后只发便携包，于是更新链路按便携包来设计。Cargo 版本暂时降到 **1.0.9**（低于线上 1.1.0），
方便手动测更新；这不是回退。

**资产挑选 `pick_asset`**：先找便携版，再退回裸启动器。名字匹配刻意宽松——名字里含 "portable"、
结尾 `.exe` 就算（`BridgeTap-Portable-1.5.19.exe`、`BridgeTap_1.5.19_portable.exe`、
`BridgeTap-1.5.19-Portable.exe` 都认）；旁边的 `.exe.sha256` 因结尾不符不会被当成构建。
裸启动器（`*launcher*.exe`）留给 1.x 那些旧 tag。

**便携自替换（按内容判定）**：便携壳把自身路径通过 `BT_PORTABLE_PATH` 传给子进程（`portable.rs`），
`updater::apply` 在拉起前把下载的包复制回那个路径。理由：正在运行的是 `app\<版本>\BridgeTap.exe`，
便携包本身早已被壳释放并退出、没有锁，所以可以覆盖——不覆盖的话桌面那个 exe 永远停在旧版，每次启动都
再提示同一个更新。

**为什么不再看名字**：便携包以后仍叫 `BridgeTap-Launcher-x.y.z.exe`，与它取代的裸启动器同名，按名字
判断要么漏掉每个真便携包，要么把裸 exe 说成便携包。`is_portable_file` 读文件最后 32 字节，找
`BTPORT\x01\x00` 尾注。资产挑选里 `is_portable_name` 只作为"多个资产时优先便携"的偏好保留，
发布沿用 Launcher 名时走的是退回分支。

实测（当前 1.0.9 构建，两个方向都跑）：

```
用户文件     C:\…\User\BridgeTap-Launcher-1.0.9.exe   6,965,997 B  md5 88c5ebeabe8d1bc09281c85a5c4b29aa
in update    BridgeTap-Launcher-1.5.19.exe（真便携包） 6,956,992 B  md5 7db4abf963fcf3d4151fef8a6e3bb677
apply 之后   用户文件 6,956,992 B / 7db4abf9…；没有 .old；文件名仍是 1.0.9
             app\1.5.19 解包，进程路径 …\app\1.5.19\BridgeTap.exe，窗口「BridgeTap · 外置启动器」
```

反例（下载到的是裸启动器，不是便携包）：

```
in update    BridgeTap-Launcher-1.5.18.exe（裸 exe）   6,908,416 B  md5 d1401b3c…
apply 之后   用户文件 md5 仍是 7db4abf9…（没被覆盖）
             裸 exe 从 update 目录被拉起（WebView2Loader.dll 自动补到旁边），窗口正常
             app 目录不变（裸 exe 不解包）
```

文件名保持不变是刻意的：用户桌面上的快捷方式指着这个名字，改名等于把快捷方式弄丢。代价是文件名里的
版本号会停在旧值，而实际运行的是新版本。

## 5.23 自动检查更新真正生效（1.0.9）

`autoUpdateCheck` 之前只是被存下来、被画成开关，**没有任何地方读它**：`runUpdateCheck` 唯一的调用者
是它旁边那颗按钮，于是"自动检查更新"的实际含义是"有一个开关"。

现在：boot 末尾 `maybeAutoUpdateCheck()` → 1.8 秒后（`checkBusy` 占用、走 `autoCheckForUpdate`）查一次。
查到就 `showUpdate()` 打开与按钮相同的弹窗；失败什么都不说——一次连不上 GitHub 的后台检查不是新闻，
为它弹 toast 是在报告网络而不是报告应用。直连失败静默换镜像，不弹"要不要用镜像"的选择框。

两条边界：首次启动时引导占着窗口，检查推迟到 `onDone` 里再排一次（晚到，而不是不到）；设置里把开关
**打开**会在写盘之后立刻查一次，否则只能等下次启动。刻意不记"上次检查时间"——每次启动一个请求不算什么，
时间戳只是多一个会出错的状态。

实测：开关开 → 启动 1.8 秒后弹「发现新版本 1.1.0」且无 toast；开关关 → 启动不弹；在设置里点开开关 →
保存值 `autoUpdateCheck=true`，4 秒内弹窗出现。

## 5.24 从 Electron 1.1.0 迁到 Rust 便携版（能不能走过去）

问题：线上 1.1.0 是 Electron 的 NSIS 便携包，用户还在那个版本上；将来发 Rust 便携版，他们能不能被更新过去。

**1.1.0 自己的更新器**（`v1.1.0` tag 的 `src/main/updater.js`）：

- 资产筛选 `/BridgeTap-(?:Injector|Launcher)-.*\.exe$/i` —— 只认这两种前缀。
- `isTrustedAsset`：地址必须以 `https://github.com/GuangDongPerson/bridgetap-launcher/releases/download/` 开头。
- `compareVersions(version, app.getVersion())`，三段数字比较，> 0 才算新版本。
- `apply()` 换的是 `process.env.PORTABLE_EXECUTABLE_FILE`（electron-builder 便携壳设的、用户双击的那个文件），
  流程是：先把 target 改名为 `.old`、把校验过的 exe 复制到 target、`Start-Process target`；进程内改名失败
  （便携壳占着自己的 exe）就交给一个 `cmd /c powershell -EncodedCommand` 的助手，等退出后重试最多 60 秒。
- **校验和是硬要求**：没有 `.sha256` 资产、正文里也没有 sha 时，下载直接 `noChecksum` 失败。

**结论：能，前提是发布方式对。** 换的是文件、不是"Electron 专用格式"，新 exe 是 Rust 便携包照样跑。

实测（1.1.0 无法在本机直接启动：`requireAdministrator`，会弹 UAC；所以按它的 `buildSwapScript` 逐句复刻，
用真实文件跑）：

```
target  115,463,249 B 的 Electron 1.1.0（md5 fb6da568…）
new     6,956,992 B 的 Rust 1.5.19 便携包（md5 7db4abf9…）
结果    target 变为 6,956,992 B / md5 7db4abf9…；.old = 115,463,249 B
        app\1.5.19 解包完成，新进程窗口「BridgeTap · 外置启动器」
日志    helper start → rename ok → copy ok → starting new build（15:06:04–05）
```

**发布命名这一次是会致命的**：用 1.1.0 的真实正则跑一遍——`BridgeTap-Launcher-1.5.19.exe` 通过，
`BridgeTap-Portable-1.5.19.exe` **被拒**；`BridgeTap-Launcher-1.5.19.exe.sha256` 因为结尾不是 `.exe` 被排除。
所以 `scripts/make-portable.py` 现在直接输出 `BridgeTap-Launcher-<版本>.exe`，并在旁边写同名 `.sha256`
（`<hex> *<文件名>`）。发布就是上传这两个文件。

**没有验证到的**：真机上 1.1.0 点"更新"的完整链路（需要过一次 UAC；本账号令牌过滤，会停在同意框），
以及真正的 GitHub Release 发布。两侧判定都已按各自源码跑过：版本比较 `1.5.19 > 1.1.0 = true`、
资产名通过、可信地址通过、`.sha256` 解析通过。

**副作用**：迁移后用户目录里会留一个 `BridgeTap-Launcher-1.1.0.exe.old`（115 MB）；1.1.0 之后退出，
旧文件没人清理。

## 5.25 开机自启：从计划任务改为当前用户 Run 项（1.0.9）

**症状**：`launchOnStartup` 开着，开机什么都不启动；计划任务列表里也没有同名任务。

**根因**：原来用 `schtasks /Create /SC ONLOGON /RL HIGHEST`。`/RL HIGHEST` 需要管理员权限才能注册，
而启动器是 `asInvoker`，每次尝试都被拒绝（"拒绝访问"）。设置已经先存成 `true` 了，启动路径又用
`let _ =` 把错误吞掉，于是可观察状态正好是那份报告：开关显示开、任务不存在、开机没反应。

**修复**：

- 写 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`，值名 `BridgeTap Launcher`，命令
  `"<exe>" --autostart`。不需要提权、跑在用户会话里（托盘图标才能存在）。
- **每次启动都重新登记**（不只是拨开关时）：便携版会被挪位置，指向旧路径的登录项就是个不起作用的开关。
  失败写 `launcher.log`（`autostart: registered/failed`），不再吞。
- **便携版登记用户双击的那个文件**，用 `BT_PORTABLE_PATH` 优先——`current_exe()` 在便携包里是解包副本
  `app\<版本>\BridgeTap.exe`，登记它会把登录项钉死在一个版本上，更新后仍然启动旧构建。
- 注册失败时**回滚开关**：设置改回 `false` 并回传 `startupError`，界面当场翻回关 + 提示，而不是为一个没
  登记上的功能显示"开"。
- 顺手删掉同名旧计划任务（尽力而为：它本身可能就是需要提权的那个）。

**实测**（隔离 profile，真实 HKCU）：

```
启动 launchOnStartup=true   Run 值 = "…\BridgeTap-Launcher-1.0.9.exe" --autostart
按登录命令启动              进程在、MainWindowTitle 空、tray ready、app\1.0.9 解包
IPC 关 → 值删除；IPC 开 → 值回来（startupError 无）
清理                         HKCU Run 无 BridgeTap 项；计划任务无同名任务
```

## 5.26 日志页只显示本次会话（1.0.9）

`agent.log` 只追加、从不清理，于是第 40 次启动打开日志页，第一屏是第 1–39 次的档案——面板是流式的，
历史却成了主角。

启动时轮转（`logtail::reset`）：`agent.log` → `agent.log.1`（留一代给支持用），更老的一代删掉。三条退路，
永不硬失败：上一局游戏占着文件（不共享删除）→ 就地截断；连截断都被拒 → 返回当前长度，跟随线程从末尾开始，
页面只显示这次运行写的内容。`spawn(local, proxy, start)` 从该偏移开始，且 `seeded = start > 0`——不然
"预读尾部"会把刚藏起来的历史原样交给页面。

实测：30 行旧日志 → `agent.log.1`（681 B）；打开页面 `readLog` 返回 0 行；追加 3 行后 `readLog` 正好 3 行；
实时批 `["LIVE-1…","LIVE-2…"]` 到达页面。

## 5.27 聊天钩子在 BLC 上失效（1.0.9）

细节见 `BridgeTap-Compat/README-PORT.md` 5.1：钩子从 agent 搬到插件时丢掉了 BLC 感知（agent 反射走
`Minecraft.thePlayer`，插件只按名字/类名匹配），而 Odin 把 `EntityPlayerSP` 压成 `bew`、`sendChatMessage`
压成 `e`。修法：`Hook.offerChatSite` 让 agent 发布解析结果，插件 `ChatSite.pick` 四条规则兜底。

启动器侧只需重打 jar 并覆盖 `vendor/launcher/`（`native/pack.sh` 只覆盖 Electron 工程的 vendor），
再 `python scripts/make-portable.py`。

## 6. 怎么跑起来

```bash
cd BridgeTap-Launcher-Rust
export PATH="<llvm-mingw>/bin:$HOME/.cargo/bin:$PATH"
cargo build                     # 或 cargo build --release
cp <cargo-registry>/webview2-com-sys-*/x64/WebView2Loader.dll target/debug/
./target/debug/bridgetap-launcher.exe
```

打包布局（与 Electron 版对齐）：

```
BridgeTap.exe                 ← 本 crate
WebView2Loader.dll
vendor/launcher/inject.exe
vendor/launcher/*.jar
```

`BT_DEBUG_PORT=9333` 可打开 DevTools 端口用于验收。

---

## 7. 剩余工作（按依赖顺序）

1. **托盘**（`Shell_NotifyIconW` + 隐藏消息窗口）—— 决定"关闭窗口"的语义，越早越好
2. **单实例锁** —— 命名互斥体 + 唤回窗口
3. **自定义标题栏的拖放路径**（`WM_DROPFILES` → 页面）
4. **自动更新** —— GitHub API + 镜像 + SHA-256 + 替换重启（原版 1,134 行，是最大的一块）
5. **开机自启** —— `schtasks`
6. **日志导出 / 卸载** —— 纯文件操作，机械
7. **Rich Presence** —— 现成的 Rust 端口可直接搬（命名管道 + 8 字节帧头）
8. **窗口变淡** —— 改为页面 CSS opacity，并去掉 Electron 时代的"主进程兜底还原"假设

在这些完成之前，**发布路径仍然是 Electron 版**；Rust 版是同一份数据上的并行实现，可以随时对照跑。
