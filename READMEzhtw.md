<div align="center">
 <br>
  <a href="https://github.com/GuangDongPerson/bridgetap-launcher/releases/latest"><img src="https://github.com/user-attachments/assets/6c409d55-592f-41af-878b-1c43195f45d7" alt="App Icon" width="180"></a>
  <br>

# Xelun 啟動器

[English](README.md) · [简体中文](READMEzhcn.md) · 繁體中文
</div>

一款為 **Minecraft 1.8.9**（*Badlion Optifine* 和 *Lunar Optifine*）設計的插件載入應用程式。

軟體實例截圖：

<img width="1182" height="762" alt="55cb80f8-be0c-4c5f-ab4c-5dcf8e4a4bba" src="https://github.com/user-attachments/assets/b2b26763-d54f-407d-b2f6-660dcce06f13" />
<img width="1182" height="762" alt="3911b37a-1126-4ed1-b9b6-23d14f74e7a8" src="https://github.com/user-attachments/assets/41f22bcf-53e6-414e-bd8f-bffd13c45b43" />

[下載最新版本](https://github.com/GuangDongPerson/bridgetap-launcher/releases/latest) · [所有版本](https://github.com/GuangDongPerson/bridgetap-launcher/releases) · [更新日誌](CHANGE.md) · [報告問題](https://github.com/GuangDongPerson/bridgetap-launcher/issues)

# 關於 Bridgetap 插件

- 從 Bridgetap Launcher v2.0.0 （已更名為 Xelun 啟動器） 版本開始，Bridgetap 將以插件形式整合在軟體中。                                        
- Bridgetap 插件將發佈在獨立的倉庫中，後續所有的更新說明也將在此發布。                       
- **Bridgetap 插件** 基於 [sgggnnn/bridgetap](https://github.com/sgggnnn/bridgetap) 1.9.0開發，具有該版本的所有HUD和搭路判定特性                         

# 關於插件開發

- 如果您希望開發一款可由啟動器載入的插件，請遵循此 [規格（點擊跳轉）](https://github.com/GuangDongPerson/btl-plugins_store/blob/main/PLUGIN-SPEC.md)
- 如果你想藉助ai工具開發一款可由啟動器載入的插件，可以參考這篇文章 [如何使用ai工具進行插件開發(點擊跳轉)](https://github.com/GuangDongPerson/btl-plugins_store/blob/main/How%20to%20design%20plugins%20with%20ai%20agent%20(%E5%A6%82%E4%BD%95%E4%BD%BF%E7%94%A8ai%E5%B7%A5%E5%85%B7%E8%BF%9B%E8%A1%8C%E6%8F%92%E4%BB%B6%E5%BC%80%E5%8F%91).md)
- 本規格可能隨時更新，請以最新版本為準。      
              
## 倉庫結構

| 路徑 | 是什麼 |
| --- | --- |
| `Xelun-Launcher-Rust/` | 原生 Rust 啟動器（WebView2）：客戶端清單、設定、更新、日誌匯出、托盤 |
| `Xelun-Launcher-Rust/vendor/launcher/` | 已編譯的內建外掛 jar、BridgeTap HUD 執行庫與注入器 |
| `licenses/` | 隨包分發的第三方元件授權全文 |
| `CHANGELOG.md` | 更新日誌，新的在上 |
| `pack-source.py` | 產生發佈用原始碼包的腳本 |

啟動器建置是自包含的：`vendor/launcher/` 內的已編譯外掛與注入器就是它自己的輸入，所以
`cargo build --release` 加 `scripts/make-portable.py` 就能產出完整的可攜包。三個內建外掛的原始碼位於其它儲存庫，不在啟動器原始碼包中。首次啟動會把 `vendor/launcher/`
下的 jar 複製進 `%LOCALAPPDATA%\Xelun\plugin\`，注入器從那裡讀取；之後它們就是普通外掛，
可以停用、設定或替換。

## 環境需求

- Windows 10 / 11，x64
- Rust（stable）與一個連結器：有 Visual Studio 就用 MSVC，否則用 llvm-mingw 配
  `x86_64-pc-windows-gnu`（`.cargo/config.toml` 裡已固定）
- Python 3（用於可攜版與原始碼打包）

## 建置

### 啟動器與可攜包

```bash
cd Xelun-Launcher-Rust
cargo build --release                    # -> target/release/xelun-launcher.exe
python scripts/make-portable.py          # -> dist/Xelun-Launcher-<版本>.exe（含 .sha256）
```

打包結果是單一可攜式執行檔，而不是安裝程式。建置裡沒有 Node、Electron 或 `npm install`。

`vendor/launcher/` 是隨倉庫提交的，所以建置只需要這一個倉庫。那些檔案本來就是二進位——它們是
隨包分發的外掛執行檔，不是啟動器建置產物；外掛原始碼在獨立儲存庫維護。

## 安裝

1.開啟 [版本2.0.5](https://github.com/GuangDongPerson/bridgetap-launcher/releases/latest)。                                                                  
2. 使用 **Java 8** 或更高版本啟動 *Badlion/Lunar Client*。                                          
3.等待啟動器偵測到遊戲進程。                                                                                                                                                                  
4. 點選「開始啟動」按鈕或等待啟動器自動啟動（需要在設定中啟用「自動啟動」）                                                                                                                           
5.在遊戲聊天框內執行 /plg(需要chat-c​​ommand插件被成功載入) 來確認啟動生效。                                                                                                                                  
6.開始搭橋吧！**:D**

## 特點（第三方插件 BridgeTap）

* **搭路資訊 HUD**：跳躍座標、增量、刻度、轉彎、終點座標和 gain/no gain 指示器。
* **可自訂顯示**：位置、比例、背景、陰影、單一元素顏色、聊天輸出以及僅顯示最近一次跳躍的coordi和last turn
* **搭路檢測**：3-tick 1.0 Flat，4-tick 1.05 Flat, 5-tick 1.1 Flat , 6-tick 1.15 Flat , 5b Late \& 6b Late ,hold speed\&tap speed
* **島嶼測量**：當記錄包含所需數據時，平台邊緣之間的間隙及其高度差。
- **重播功能**（內建插件 `bridgetap-replays`）：每次橋接過程都會自動錄製（亦可使用 `/btr rec` 手動錄製）為 `.btreplay` 檔案。此檔案相容於 BridgeTap Mod 及其[網頁版播放器](https://bridgetap.vercel.app/replay)。您可在遊戲內透過「幽靈玩家」（ghost player）回放過程，支援自由視角、第一人稱及第三人稱視角，並可進行進度跳轉與速度控制（播放時可使用 `/btr` 指令，或透過方向鍵、右 Shift 鍵與 End 鍵操作）。
- **自訂島嶼**：使用 `/island place` 指令，即可在腳下放置任何 `.btisland` 檔案（內含 7 個 BridgeTap 預設島嶼）；您也可以旋轉或清除島嶼，或使用 `/island save <name>` 將周圍的方塊儲存為新的島嶼。島嶼與重播中的方塊僅存在於客戶端（Client-side）。
- **啟動器（Launcher）內的「重播」與「島嶼」分頁**：可在此管理檔案（列表、搜尋、重新命名、保留、匯入及刪除），開啟網頁版播放器，或在遊戲執行中一鍵播放重播檔／放置島嶼。

## 字體：為什麼它們不隨倉庫分發

啟動器UI字體使用MiSans（小米）。
而《MiSans字體知識產權許可協議》第三條禁止“進一步分發該字體軟體或其任何副本”，而將56個woff2文件提交到公開倉庫正是這種行為。

所以：

* 倉庫**只宣告**`src/renderer/styles/fonts.css`（56個`@font-face`規則+ unicode-range）和`src/renderer/assets/fonts/MiSans-license.txt`；字型檔案本身不存在。
* 將它們打包進 exe 中是**嵌入式使用**，協議明確允許（常見問題解答：「可以用作嵌入式字體」），前提是軟體中註明了 MiSans ，在軟體「關於」頁的底部有標註。

## 接下來需要改進的

* 跟隨上游最新版的一些特性
* 以及一些新功能

## 貢獻

維護位址 [GuangDongPerson/bridgetap-launcher](https://github.com/GuangDongPerson/bridgetap-launcher)。感謝專案 [sgggnnn/bridgetap](https://github.com/sgggnnn/bridgetap)。

## 許可

應用程式本身：GPL-3.0，請參閱 [LICENSE](LICENSE)。

應用附帶的第三方元件（Webview2、ASM、MiSans）及其授權文字列在儲存庫根目錄的 [THIRD-PARTY.md](THIRD-PARTY.md)；全文位於「licenses/」中。

UI字體MiSans：版權所有（c）北京小米行動軟體有限公司，根據「MiSans字體知識產權授權協議」分發，僅以嵌入形式隨工件一起提供，未對字形進行任何修改。完整協議和使用邊界位於“src/renderer/assets/fonts/MiSans-license.txt”中。

## 交流群

[Discord](https://discord.gg/Dm7YjP9hGU) · [QQ](https://qm.qq.com/q/PkzlxqrUce)

## 作者想說

在社群第一次看到這個模組的時候很驚艷，從前我們這些搭路玩家每次要看coordi(mm)都要看回放，一個一個調位置。但是原模組最開始僅支援fabric(後來加入了對forge客戶端的支援)。我就在想能不能藉助現在的ai發展，vibe coding 二改一個支援Badlion和Lunar Client的版本出來。從2026年11月09日晚上開始了研究，發現可行之後我就一發不可收拾：(本人為大一學生)一下課回到宿舍就開始乾項目，從最開始的搭路數據繪製，遊戲方法hook 一直到精美的外置啟動器ui，以及各種bug修復和優化。前前後後總共花了約一個星期(截止至2026年11月17日)，原本想美美開肝原神7.2新地圖的，都沒怎麼玩。

現在插件目前達到了可用的水平，但還是有些小問題需要改進，各位可以留下寶貴的意見，不過在這之前我得先休息一星期了，上週狂肝這個項目導致我都沒怎麼好好睡覺。 。 。
