# 第三方元件

| 元件 | 用途 | 授權 | 原始碼 |
|---|---|---|---|
| mpv（`libmpv-2.dll`） | 播放核心 | GPL v2 或更新版本（部分為 LGPL v2.1+） | <https://github.com/mpv-player/mpv> |
| FFmpeg（包含在 `libmpv-2.dll` 內） | 解碼、頻譜 | GPL／LGPL | <https://ffmpeg.org/download.html> |
| mpv-winbuild-cmake | `libmpv-2.dll` 的建置方式，列出其中所有函式庫與版本 | 見該專案 | <https://github.com/shinchiro/mpv-winbuild-cmake> |
| windows-sys | Windows API 宣告 | MIT 或 Apache 2.0 | <https://github.com/microsoft/windows-rs> |
| Material Icons（`assets/icons/`） | 「淺藍」外觀的圖示 | Apache 2.0 | <https://github.com/google/material-design-icons> |

| serde、toml、winnow、winresource 等 | 只在編譯時使用 | MIT 或 Apache 2.0 | <https://crates.io> |

AwayMPEG Player 自己的程式碼以 MIT 授權，全文見 `LICENSE`。

`libmpv-2.dll` 未經修改，內含 x264、x265 等 GPL 元件，所以這個檔案以 GNU GPL 授權（全文見 `LICENSE-GPL-3.0.txt`），不適用 MIT。
把程式和它一起散布時，整份套件要遵守 GPL：附上授權全文，並讓取得的人能拿到對應的原始碼。
