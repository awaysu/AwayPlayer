# 「淺藍」外觀的圖示

跟 AwayMeetingTranslator 的 `ui/icon` 一樣：每個檔案只提供形狀，顏色由程式套用（一般、停用、按下各不同），
編譯時嵌進執行檔。要換圖示就用同名檔案覆蓋，再重新編譯。

- 正方形 SVG，`viewBox="0 0 24 24"`，四周留約 2 單位空白；單色、背景透明。
- 形狀要用 `<path d="…">` 的**填滿**輪廓；線條（stroke）請先轉成外框，`<circle>`、`<rect>`、`transform`、漸層不會被讀取。
- 預設這一套是 Google Material Icons（Apache License 2.0）。
- 「經典」外觀不用這些檔案，它的像素圖示在 `src/icons.rs`。
