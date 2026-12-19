# CLAUDE.md

AwayMPEG Player（執行檔 `AwayVideoPlayer.exe`）：Rust + 純 Win32 自繪介面，播放核心是動態載入的 libmpv。
使用說明、快速鍵、檔案分工見 `README.md`，這裡只記讀程式碼看不出來的事。

## 建置與測試

- `cargo build --release`、`cargo test`。
- `lib/libmpv-2.dll` 超過 100 MB，不進 repo；沒有它程式仍會開，但顯示載入錯誤。
- `build.rs` 用 `winresource` 把 `assets/app.ico`（資源 1）與版本資訊嵌進 exe。
- 設定檔在 `%APPDATA%\AwayMPEG\AwayMPEG.ini`。測試時把環境變數 `APPDATA` 指到暫存資料夾，才不會動到使用者的設定。
- 自動操作介面時：選單只在視窗是 active 時才會開著；滑鼠游標停在選單上會改掉鍵盤選取，用快速鍵字母比方向鍵可靠。

## 兩套外觀（`src/skin.rs`）

- `Skin::Blue`（淺藍）是預設，配色與 AwayMeetingTranslator 的 `ui/style.css` 相同；`Skin::Classic` 是 Windows 95。設定鍵 `skin=blue|classic`，缺少或不認得的值都當淺藍。
- **經典外觀必須維持與 1.0.0 逐像素相同**（新增的選項除外）。做法：各 `paint` 開頭 `if skin::blue() { paint_blue(...); return; }`，尺寸差異用 `skin::pick(經典, 淺藍)`，不要改經典那條路徑。改完介面要比對截圖，比對時兩邊視窗的 active 狀態要一致（標題列顏色不同）。
- 即時切換走 `App::set_skin`；設定視窗按「套用」時不會關閉，要另外呼叫 `Dialog::reskin`。
- 淺藍的圖示是 `assets/icons/*.svg`，編譯時嵌入；自寫的解析器只讀 `<path d>` 的填滿形狀。新增圖示要同時加到 `skin::ico` 的清單，測試會檢查每個檔案。經典的像素圖示在 `src/icons.rs`。
- 程式圖示由 `assets/app.png` 裁掉四周空白後產生多種尺寸的 `app.ico`（含 18、27、36、42 等高 DPI 會用到的大小）。經典外觀的標題列與「關於」刻意保留像素圖。

## 聲音檔畫面（`src/audio.rs`）

- 依副檔名（`util::AUDIO_EXTS`）判斷是否為聲音檔，載入前就決定版面。
- 封面與文字畫在自己的子視窗；頻譜由 mpv 畫：`loadfile` 帶單檔選項 `lavfi-complex`（`showfreqs`），影片視窗縮成底部一條疊在上面。單檔選項在換檔後會自動還原，播影片不受影響。
- 頻譜是透明背景，所以 mpv 要設 `background=color`（預設是棋盤格），`background-color` 要跟 `audio::base()` 同色；播影片時設回黑色。
- 頻譜對 mpv 來說是一段影片，所以 `on_prop` 在聲音檔時忽略寬高、FPS、影像編碼，截圖、放大、超解析度才不會誤判。
- mpv 啟動時會先送一次 `idle`，這時檔案可能已經在載入；不要在那裡無條件關掉聲音檔畫面。
- 封面在背景執行緒用 Windows 縮圖（`IShellItemImageFactory`，手寫 vtable）讀取，以 `WM_COVER` 送回；`seq` 用來丟掉換檔後才到的舊封面。
- `fix_encoding` 把假裝成 Latin-1 的系統字碼頁（Big5）標籤轉回來；只有過半是高位元組才轉，避免弄壞 Motörhead 這類名稱。

## 授權與發佈

- 使用者的共通規則：PC 程式與執行檔名稱以 `Away` 開頭，手機 App（Android／iPhone）以 `aw` 開頭；「關於」要有作者 Awaysu、授權與第三方宣告、檢查更新按鈕；能用 MIT 就用 MIT。
- 版本從 1.0.0 起，**每次有更改就把第三位加 1**，到 100 時第二位進 1（1.0.99 → 1.1.0）：`sh installer/bump.sh`。
- 自己的程式碼是 MIT（`LICENSE`）。附帶的 libmpv 含 x264、x265，是 GPL（`LICENSE-GPL-3.0.txt`），不能宣告成 MIT。第三方元件列在 `THIRD-PARTY.md`，新增元件要補上並檢查授權。
- 發佈檔要含 `AwayVideoPlayer.exe`、`libmpv-2.dll`、`LICENSE`、`LICENSE-GPL-3.0.txt`、`THIRD-PARTY.md`。
- 打包：`sh installer/build.sh` → `target/dist/` 的安裝檔與免安裝 zip，用憑證存放區的 `CN=Awaysu` 簽章。
- 網站頁面 `https://www.awaysu.cc/software/awayplayer`（代號 `awayplayer`），上傳方式見 `awaysu/software-web` 的 `readme_for_program.txt`；密碼絕不印出、不進版控。
- 安裝檔與 zip 只上傳到網站，不附在 GitHub Release；Release 仍要建立，說明連到網站下載頁。
- 版本號在 `Cargo.toml`，Release 的 tag 為 `v<版本>`。檢查更新從 1.1.1 起查網站的 `api.php?action=check_update`；1.1.0 以前查 GitHub Release，所以 Release 還是要建立。
- 推送、發 Release 前先問使用者。

## 變更記錄

### 1.1.1（2026-12-20）

- 檢查更新改查網站，下載按鈕開啟網站頁面。
- 自己的程式碼改為 MIT 授權；「關於」加上第三方宣告。

### 1.1.0（2026-12-19）

- 新增淺藍外觀並設為預設，可在「選項 → 外觀」或偏好設定切換。
- 換新的程式圖示，並首次嵌入 exe。
- 聲音檔顯示封面、歌名、歌手、專輯與頻譜；支援 `.mpa`；檔案關聯增加 8 種聲音格式。
- 授權改為 GPL v3，加入 `LICENSE`、`THIRD-PARTY.md`。
- 編輯模式：1~6 清單右鍵「取消」記錄；每個資料夾記住最後編輯的檔案（`edit_last*`），沒開檔案時按編輯模式會接續；「編輯名稱」可逐一關閉分類（`edit_on*`）。
- 量過「啟動到第一個影片畫面」的時間，與 1.0.0 沒有差別。

待確認：

- 頻譜只用合成音測過，真實音樂的跳動幅度要不要調，等使用者回覆（`audio::graph` 的 `ascale`、`averaging`）。
- Big5 標籤只有單元測試，沒有用真的舊 MP3 試過。
- 淺藍外觀的按鈕提示框沒有截圖確認過。
- GitHub 上 1.0.0 的下載檔沒有附授權文件（1.1.0 起有附）。
