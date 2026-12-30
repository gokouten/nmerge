# nmerge

[English](../../README.md) · [简体中文](README.zh-CN.md) · [繁體中文](README.zh-TW.md) · **日本語** · [한국어](README.ko.md) · [Deutsch](README.de.md) · [Français](README.fr.md) · [Español](README.es.md)

WinMerge を手本にした、Windows・macOS・Linux 用のファイル／フォルダー比較ツールです。
画面は [NSH](https://github.com/longbridge/nsh) で作られ、比較エンジンは独立した Rust ライブラリです。

> プッシュのたびに GitHub 上の Windows と macOS でビルド、テスト、起動を確認しています。まだ新しく長期の利用実績がないため、大切なファイルは必ずバックアップしてください。

## できること

- **テキスト**：2 または 3 ペイン、行単位・行内の差分、編集、差分のコピー、元に戻す、検索と置換、ブックマーク、移動した行、構文の色分け、パッチと HTML レポート。
- **3 方向マージ**：自動マージ、競合ファイル、競合ごとに採用する側を選べる結果ペイン。
- **フォルダー**：2 つまたは 3 つのフォルダー、7 種類の比較方法、フィルター、30 列、コピー・移動・削除・名前の変更、名前が変わったファイルの検出、圧縮ファイル（zip、tar、7z）をフォルダーとして表示。
- **表**：CSV と TSV を列で表示し、無視する列を選べます。
- **画像**：違う部分の強調、重ね合わせ、ワイプ、拡大縮小、回転、アニメーション、SVG、画像から認識した文字の比較。
- **バイナリ**：16 進と文字の表示、編集、テンプレート、エンコードとデコード。
- **Web ページ**：ページを並べて同期操作し、文字、スクリーンショット、ソース、使用ファイルで比較。
- **プラグイン**：展開、比較前処理、位置合わせ、編集スクリプト。自分のコマンドも使えます。

## インストール

macOS・Linux：[Homebrew](https://brew.sh) を使う場合

```sh
brew tap gokouten/nmerge https://github.com/gokouten/nmerge
brew install --cask gokouten/nmerge/nmerge
```

Windows：[Chocolatey](https://chocolatey.org) を使う場合（管理者のターミナルで実行）

```powershell
choco source add -n=nmerge -s="https://raw.githubusercontent.com/gokouten/nmerge/main/choco/feed/index.json"
choco install nmerge
```

Ubuntu 24.04、Debian 13 以降：.deb パッケージを使う場合

```sh
curl -LO https://github.com/gokouten/nmerge/releases/latest/download/nmerge-Linux-amd64.deb
sudo apt install ./nmerge-Linux-amd64.deb
```

この方法ではターミナルで `nmerge` コマンドも使えます。[Releases](https://github.com/gokouten/nmerge/releases) からダウンロードすることもできます。

- **Windows**：展開して `nmerge.exe` を実行します。ほかに必要なものはありません。
- **macOS**：展開して `nmerge.app` を「アプリケーション」にドラッグします。Apple シリコンと Intel に対応。開発者証明書で署名していないため初回はブロックされます。一度ダブルクリックしてから「システム設定 > プライバシーとセキュリティ」を下へスクロールし、「このまま開く」を選んでください。
- **Linux**：GTK 4 が必要です。Web ページの比較には WebKitGTK 6.0 も必要です。

### ソースからビルド

Rust が必要です。Linux では GTK 4 の開発パッケージも必要です（Ubuntu：`libgtk-4-dev clang`）。

```sh
cargo run --release -- left.txt right.txt
cargo run --release -- left.txt middle.txt right.txt
cargo run --release -- left-folder right-folder
cargo test --workspace
```

## 表示言語

システムの言語に従います。「オプション > 全般」で変更できます。
（0.16 以降。それより前は中国語のみです。）

## macOS のショートカット

Windows と同じく Ctrl を使います。元に戻す、切り取り、コピー、貼り付け、すべて選択は ⌘ でも使えます。
「オプション > ショートカット」で Ctrl を ⌘ に置き換え、システムと重なるキーを確認し、個別に変更して、iCloud Drive でほかの Mac と共有できます。

## コマンドライン

書き方は WinMerge と同じで、`-` または `/` で始めます。よく使うもの：

| オプション | 意味 |
| --- | --- |
| `-r`, `-f "*.c;*.h"`, `-m Quick` | サブフォルダーも比較、フィルター、比較方法（Full、Quick、Binary、Date、SizeDate、Size、Existence） |
| `-t Text` | Text、Table、Binary、Image、Webpage のどれで比較するか |
| `-wl`, `-wm`, `-wr` | この側を読み取り専用にする |
| `-dl`, `-dm`, `-dr` | パスの代わりに表示する説明 |
| `-l`, `-c`, `-fl`, `-fm`, `-fr` | 開いたときのカーソルの行、列、ペイン |
| `-ignorews:2`, `-ignorecase`, `-ignoreeol`, … | 無視するもの（設定として残ります） |
| `-e`, `-x`, `-xq` | Esc 1 回で終了、同じなら終了（メッセージあり、なし） |
| `-s`, `-sw`, `-s-` | 開いているウィンドウを使う（同じ方法で起動したもの）、閉じるまで待つ、常に新しく開く |
| `-al`, `-am`, `-ar` | 3 ファイルの比較後、左・中央・右へ自動マージ |
| `-or`, `-o` | レポートを書く、マージ結果の保存先 |
| `-noninteractive -enableexitcode` | ウィンドウを開かず、終了コード 0 は同じ、1 は違う、2 はエラー |
| `-unpacker`, `-prediffer` | 使うプラグイン |
| `-noprefs`, `-cfg name=value`, `-inifile file` | 保存した設定を使わない、一時的に変更、このファイルに設定を保存 |

## まだできないこと

- 複数ページの画像を元の形式で保存できません。EMF と WMF には未対応です。
- バイナリ比較でディスクを直接開けません。
- WinMerge のプラグイン（`.sct`、`.dll`）は使えません。
- 灰色のメニュー項目は、まだ実装していない WinMerge の機能です。

全機能、フィルターの書き方、ソースの構成は[詳しい説明](../details.zh-CN.md)（中国語）にあります。

## ライセンス

WinMerge（GPL）のコード、アイコン、翻訳は使っていません。アイコンと文章はすべて独自のものです。
ライセンスファイルはまだなく、すべての権利を留保しています。後で追加する可能性があります。
