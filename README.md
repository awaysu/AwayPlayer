# AwayMPEG Player

1997 年 Windows 95 風格的 MPEG／VCD 播放器，以 Rust + Win32 GDI 自繪介面，播放核心為 libmpv（FFmpeg，支援硬體解碼）。

## 建置與執行

1. 下載 libmpv：到 [shinchiro/mpv-winbuild-cmake Releases](https://github.com/shinchiro/mpv-winbuild-cmake/releases) 下載 `mpv-dev-x86_64-*.7z`，解壓後把 `libmpv-2.dll` 放到 `lib\libmpv-2.dll`（檔案超過 100 MB，所以沒有放進這個 repo）。
2. 建置：

```
cargo build --release
target\release\AwayVideoPlayer.exe [影片檔或資料夾]
```

`lib\libmpv-2.dll` 會在建置時自動複製到 `target\<profile>\`。發佈時請把 `AwayVideoPlayer.exe` 與 `libmpv-2.dll` 放在同一個資料夾。

## 外觀

選單「選項 → 外觀」或「偏好設定 → 一般」可切換，立即生效並記在設定檔（`skin=classic` / `skin=blue`）：

- **淺藍**（預設）：與 AwayMeetingTranslator 相同的配色；圖示在 `assets/icons/`，替換方式見該資料夾的 README
- **經典 Windows 95**

## 播放聲音檔

支援 MP3、AAC／M4A、WMA、MPA／MP2、FLAC、WAV、OGG、Opus、APE、AC3、DTS 等。影片區會顯示封面、歌名、歌手、專輯與跳動的頻譜：

- 封面取自檔案內嵌的圖片（由 Windows 讀取）；沒有的話找同資料夾的 `cover`／`folder`／`front`／`album`（`.jpg`、`.png`），再沒有就顯示音符。
- 歌名取自檔案標籤，沒有標籤就用檔名。

## 快速鍵

| 動作 | 倒轉 | 快轉 |
|---|---|---|
| 5 秒 | ← | → |
| 30 秒 | Ctrl+← 或 1 | Ctrl+→ 或 7 |
| 1 分鐘 | Alt+← 或 2 | Alt+→ 或 8 |
| 10 分鐘 | Ctrl+Alt+← 或 3 | Ctrl+Alt+→ 或 9 |

數字鍵上排與右側數字鍵盤皆可。編輯模式開啟時，1~6 改為把影片記錄到分類 1~6，↑／↓ 切換上一個／下一個影片。

| 鍵 | 功能 |
|---|---|
| Space | 播放／暫停 |
| S | 停止 |
| PgUp / PgDn | 上一個／下一個 |
| ↑ / ↓、滑鼠滾輪 | 音量 |
| M | 靜音 |
| Alt+Enter、Enter、F、F11、雙擊畫面 | 全螢幕（Esc 離開） |
| Alt+1 / Alt+2 / Alt+3 | 影片 50% / 100% / 200% |
| Ctrl+O / Ctrl+Shift+O / Ctrl+U | 開啟檔案／資料夾／網址 |
| Ctrl+W | 關閉檔案 |
| L（或 Ctrl+L） | 開關播放清單（單擊項目或在清單內按 ↑↓ 即播放，可拖曳上下邊緣調整高度；全螢幕時固定在右側，影片自動縮小不被遮住） |
| 全螢幕時滑鼠移到畫面最右邊 | 顯示播放清單，滑鼠離開後自動隱藏；按清單標題列的釘子按鈕可固定不隱藏 |
| 全螢幕時單擊畫面 | 播放／暫停切換 |
| 全螢幕時滑鼠移到畫面最下面 | 顯示半透明進度列、播放／暫停按鈕與「離開全螢幕」按鈕，滑鼠離開後隱藏 |
| 顯示播放清單時 ↑ / ↓ | 播放上一個／下一個影片（其他情況為音量） |
| Ctrl+I | 媒體資訊 |
| Ctrl+E / Ctrl+P | 影像設定／偏好設定 |
| Ctrl+T | 永遠在最上層 |
| Ctrl+1 / Ctrl+2 | 顯示／隱藏控制面板、狀態列 |
| Ctrl+- / Ctrl+= | 音訊延遲 −/+100 ms |
| Z / X | 字幕延遲 −/+100 ms |
| F1 | 關於 |

## 程式結構

| 檔案 | 內容 |
|---|---|
| `src/app.rs` | 主視窗、版面配置、選單內容、快速鍵、mpv 事件與播放指令 |
| `src/panel.rs` | 控制面板：LCD 顯示器、進度列、按鈕、音量、Tooltip |
| `src/audio.rs` | 播放聲音檔時的畫面：封面、歌名、頻譜 |
| `src/menu.rs` | 自繪 Win95 選單（選單列、子選單、鍵盤操作） |
| `src/dialog.rs` | 自繪對話框元件（按鈕、核取方塊、選項按鈕、分頁、滑桿、清單） |
| `src/dialogs.rs` | 開啟檔案／網址、偏好設定、影像設定、媒體資訊、關於 |
| `src/playlist.rs` | 播放清單視窗 |
| `src/gfx.rs`、`src/icons.rs` | 立體邊框、像素圖示、七段數字與點陣字 |
| `src/skin.rs`、`assets/icons/` | 「淺藍」外觀：配色、圓角繪圖（GDI+）、SVG 圖示 |
| `assets/app.ico` | 程式圖示（由 `assets/app.png` 產生），編譯時嵌入執行檔 |
| `src/mpv.rs` | libmpv 動態載入綁定 |
| `src/settings.rs` | 設定檔 `%APPDATA%\AwayMPEG\AwayMPEG.ini` |

## 編輯模式

把同一資料夾的檔案分類到 1~6：按 1~6（或視窗下方按鈕）記錄目前的檔案，按「執行」才真正搬到對應名稱的子資料夾。

- 在 1~6 的清單（或「全部」）對檔案按滑鼠右鍵選「取消」，該檔案就回到「原始路徑」清單。
- 「編輯名稱」可修改 1~6 的名稱；後面的「開啟」取消打勾後，該分類不再接受新的記錄（已有的記錄保留，「執行」時仍會搬移）。
- 每個資料夾最後編輯的檔案會記下來。沒有開啟任何檔案時按「編輯模式」，會接著上次的檔案繼續；用上方下拉選單切換資料夾也一樣。

## 檢查更新

「說明 → 檢查更新」或「關於」視窗中的「檢查更新」按鈕，會向[軟體下載網站](https://www.awaysu.cc/software/awayplayer)查詢最新版本，與目前版本（`Cargo.toml` 的 `version`）比較；有新版本時可直接開啟下載頁面。程式啟動時也會在背景自動檢查（可在「偏好設定 → 一般」關閉），只有發現新版本時才會提示，全螢幕播放中不會打擾。

發佈新版本時：先執行 `sh installer/bump.sh` 把版本第三位加 1（1.0.99 的下一版是 1.1.0），再建立名稱為 `v<版本>`（例如 `v1.0.1`）的 GitHub Release（不附檔案，說明連到[網站下載頁](https://www.awaysu.cc/software/awayplayer)）。`sh installer/build.sh` 產生的安裝檔與免安裝 zip 只上傳到網站（內含 `AwayVideoPlayer.exe`、`libmpv-2.dll`、`LICENSE`、`LICENSE-GPL-3.0.txt` 與 `THIRD-PARTY.md`；需要 Inno Setup 6）。

## 作者與版權

作者：Awaysu（<https://github.com/awaysu>）

Copyright © 2026 Awaysu

本程式的原始碼以 [MIT](LICENSE) 授權。附帶的 `libmpv-2.dll` 內含 GPL 元件，以 [GNU GPL](LICENSE-GPL-3.0.txt) 授權；和它一起散布時，整份套件要遵守 GPL。

使用到的第三方元件與原始碼位置見 [THIRD-PARTY.md](THIRD-PARTY.md)。發佈執行檔時，請把 `LICENSE`、`LICENSE-GPL-3.0.txt` 與 `THIRD-PARTY.md` 一起放進壓縮檔。
