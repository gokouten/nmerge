# nmerge

[English](../../README.md) · [简体中文](README.zh-CN.md) · **繁體中文** · [日本語](README.ja.md) · [한국어](README.ko.md) · [Deutsch](README.de.md) · [Français](README.fr.md) · [Español](README.es.md)

參考 WinMerge 的檔案和資料夾比較工具，支援 Windows、macOS 和 Linux。
介面用 [NSH](https://github.com/longbridge/nsh) 寫，比較引擎是獨立的 Rust 函式庫。

> 每次推送都在 GitHub 的 Windows 和 macOS 機器上編譯、測試並啟動。程式還很新，沒有經過長時間的日常使用，重要的檔案請留好備份。

## 能做什麼

- **文字**：兩欄或三欄，逐行和行內差異，編輯、複製差異、復原、尋找與取代、書籤、移動過的行、語法顏色、修補檔和網頁報告。
- **三路合併**：自動合併、開啟帶衝突的檔案，獨立的結果窗格裡逐處選用哪一邊。
- **資料夾**：兩個或三個資料夾，7 種比較方法、篩選器、30 個欄位，複製、移動、刪除、重新命名，找出改過名稱的檔案，壓縮檔（zip、tar、7z）當資料夾開啟。
- **表格**：CSV 和 TSV 依欄顯示，可以忽略某幾欄。
- **影像**：標出不同的區域，疊加、擦拭、縮放、旋轉、動畫、SVG，還能比較圖裡認出的文字。
- **二進位**：十六進位和字元，可以編輯、套用範本、編碼和解碼。
- **網頁**：幾個網頁並排同步操作，按文字、截圖、原始碼或用到的檔案比較。
- **外掛程式**：解包、預比較、對齊和編輯腳本，也能用自己的命令列。

## 安裝

macOS 或 Linux，用 [Homebrew](https://brew.sh)：

```sh
brew tap gokouten/nmerge https://github.com/gokouten/nmerge
brew install --cask gokouten/nmerge/nmerge
```

Windows，用 [Chocolatey](https://chocolatey.org)，在系統管理員終端機裡：

```powershell
choco source add -n=nmerge -s="https://raw.githubusercontent.com/gokouten/nmerge/main/choco/feed/index.json"
choco install nmerge
```

Ubuntu 24.04、Debian 13 或更新的系統，用 .deb 套件：

```sh
curl -LO https://github.com/gokouten/nmerge/releases/latest/download/nmerge-Linux-amd64.deb
sudo apt install ./nmerge-Linux-amd64.deb
```

這樣裝好後，終端機裡也有 `nmerge` 指令。也可以從 [Releases](https://github.com/gokouten/nmerge/releases) 下載：

- **Windows**：解壓後執行 `nmerge.exe`，不用另外安裝別的東西。
- **macOS**：解壓後把 `nmerge.app` 拖進「應用程式」，Apple 晶片和 Intel 都能用。程式沒有用開發者憑證簽章，第一次會被系統攔下：先按兩下一次，再到「系統設定 > 隱私權與安全性」往下翻，點「強制打開」。
- **Linux**：需要 GTK 4；網頁比較還要 WebKitGTK 6.0。

### 從原始碼編譯

需要 Rust。Linux 還需要 GTK 4 開發套件（Ubuntu：`libgtk-4-dev clang`）。

```sh
cargo run --release -- left.txt right.txt
cargo run --release -- left.txt middle.txt right.txt
cargo run --release -- left-folder right-folder
cargo test --workspace
```

## 介面語言

預設跟隨系統語言，也可以在「選項 > 一般」裡換。
（從 0.16 版起；更早的版本只有簡體中文。）

## macOS 上的快捷鍵

和 Windows 上一樣用 Ctrl；復原、剪下、複製、貼上、全選也能用 ⌘。
在「選項 > 快捷鍵」裡可以用 ⌘ 替換 Ctrl，看到哪些鍵和系統衝突，逐一修改，並存到 iCloud 雲碟給別的 Mac 用。

## 命令列

寫法和 WinMerge 一樣，用 `-` 或 `/` 開頭。常用的：

| 參數 | 作用 |
| --- | --- |
| `-r`, `-f "*.c;*.h"`, `-m Quick` | 比較子資料夾；篩選器；比較方法（Full、Quick、Binary、Date、SizeDate、Size、Existence） |
| `-t Text` | 按 Text、Table、Binary、Image 或 Webpage 比較 |
| `-wl`, `-wm`, `-wr` | 這一側唯讀 |
| `-dl`, `-dm`, `-dr` | 代替路徑顯示的說明 |
| `-l`, `-c`, `-fl`, `-fm`, `-fr` | 開啟後游標在哪一行、哪一欄、哪個窗格 |
| `-ignorews:2`, `-ignorecase`, `-ignoreeol`, … | 忽略什麼，會留作以後的設定 |
| `-e`, `-x`, `-xq` | 按一次 Esc 就退出；相同就退出（先說一聲、不說） |
| `-s`, `-sw`, `-s-` | 交給已經開著的視窗（要它也是這樣啟動的）；還等它關掉；總是另開一個 |
| `-al`, `-am`, `-ar` | 三個檔案比較完就自動合併到左、中、右 |
| `-or`, `-o` | 寫報告；合併結果存到哪裡 |
| `-noninteractive -enableexitcode` | 不開視窗，返回值 0 相同、1 不同、2 出錯 |
| `-unpacker`, `-prediffer` | 用哪個外掛程式 |
| `-noprefs`, `-cfg name=value`, `-inifile file` | 不用儲存的設定；臨時改一項；設定存在這個檔案裡 |

## 還缺的

- 多頁的圖不能存回原來的格式；不支援 EMF 和 WMF。
- 二進位比較不能直接開啟磁碟。
- 不能用 WinMerge 的 `.sct`、`.dll` 外掛程式。
- 選單裡灰色的項目是還沒做的 WinMerge 功能。

全部功能、篩選器的寫法、原始碼結構和憑推測決定的地方，見[詳細說明](../details.zh-CN.md)（簡體中文）。

## 授權

沒有複製 WinMerge（GPL）的程式碼、圖示或譯文，圖示和文字都是自己做的。
目前沒有附帶授權條款，也就是保留全部權利；以後可能會加。
