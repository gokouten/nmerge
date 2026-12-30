# nmerge

**English** · [简体中文](docs/readme/README.zh-CN.md) · [繁體中文](docs/readme/README.zh-TW.md) · [日本語](docs/readme/README.ja.md) · [한국어](docs/readme/README.ko.md) · [Deutsch](docs/readme/README.de.md) · [Français](docs/readme/README.fr.md) · [Español](docs/readme/README.es.md)

A file and folder comparison tool for Windows, macOS and Linux, modelled on WinMerge.
The interface is built with [NSH](https://github.com/longbridge/nsh); the comparison engine is a separate Rust library.

> Every push is built, tested and started on Windows and macOS machines at GitHub.
> The program is young and has not had long everyday use yet, so keep backups of important files.

## What it does

- **Text**: two or three panes, line and in-line differences, editing, copying differences, undo, find and replace, bookmarks, moved lines, syntax colours, patches and HTML reports.
- **Three-way merge**: automatic merging, conflict files, and a separate result pane where you pick a side for every conflict.
- **Folders**: two or three folders, 7 comparison methods, filters, 30 columns, copying, moving, deleting and renaming, renamed files, and archives (zip, tar, 7z) opened as folders.
- **Tables**: CSV and TSV files shown in columns, with columns you can ignore.
- **Images**: highlighted areas, overlay, wipe, zoom, rotation, animations, SVG, and the text recognised in pictures.
- **Binary**: hexadecimal and character view, editing, templates, encoding and decoding.
- **Web pages**: pages side by side in sync, by text, screenshot, source or the files they use.
- **Plugins**: unpackers, prediffers, aligners and editor scripts, including your own command lines.

## Install

With [Homebrew](https://brew.sh) on macOS or Linux:

```sh
brew tap gokouten/nmerge https://github.com/gokouten/nmerge
brew install --cask gokouten/nmerge/nmerge
```

With [Chocolatey](https://chocolatey.org) on Windows, in an administrator terminal:

```powershell
choco source add -n=nmerge -s="https://raw.githubusercontent.com/gokouten/nmerge/main/choco/feed/index.json"
choco install nmerge
```

On Ubuntu 24.04, Debian 13 or newer, with the .deb package:

```sh
curl -LO https://github.com/gokouten/nmerge/releases/latest/download/nmerge-Linux-amd64.deb
sudo apt install ./nmerge-Linux-amd64.deb
```

This also adds an `nmerge` command to the terminal. Or download a package from [Releases](https://github.com/gokouten/nmerge/releases):

- **Windows**: unzip and run `nmerge.exe`. Nothing else has to be installed.
- **macOS**: unzip and drag `nmerge.app` to Applications. It runs on Apple silicon and Intel.
  The app is not signed with a developer certificate, so macOS blocks it the first time: double-click it once,
  then open System Settings > Privacy & Security, scroll down and choose “Open Anyway”.
- **Linux**: needs GTK 4. Web page comparison also needs WebKitGTK 6.0.

### Build from source

You need Rust. Linux also needs the GTK 4 development files (on Ubuntu: `libgtk-4-dev clang`).

```sh
cargo run --release -- left.txt right.txt
cargo run --release -- left.txt middle.txt right.txt
cargo run --release -- left-folder right-folder
cargo test --workspace
```

## Language

The interface follows the system language. You can choose another one under Options > General.
(From version 0.16; earlier versions are in Chinese only.)

## Shortcuts on macOS

Shortcuts use Ctrl, as on Windows; undo, cut, copy, paste and select all also work with ⌘.
Under Options > Shortcuts you can replace Ctrl with ⌘, see which keys clash with the system, change single shortcuts,
and keep them in iCloud Drive for your other Macs.

## Command line

Options are written as in WinMerge and start with `-` or `/`. The most useful ones:

| Option | Meaning |
| --- | --- |
| `-r`, `-f "*.c;*.h"`, `-m Quick` | Include subfolders; filter; method (Full, Quick, Binary, Date, SizeDate, Size, Existence) |
| `-t Text` | Compare as Text, Table, Binary, Image or Webpage |
| `-wl`, `-wm`, `-wr` | Open this side read-only |
| `-dl text`, `-dm`, `-dr` | Show this description instead of the path |
| `-l line`, `-c column`, `-fl`, `-fm`, `-fr` | Where the cursor starts |
| `-ignorews:2`, `-ignorecase`, `-ignoreeol`, … | What to ignore; kept as a setting |
| `-e`, `-x`, `-xq` | Quit with one Esc; quit when the files are identical, with or without a message |
| `-s`, `-sw`, `-s-` | Use the running window (it must have been started this way too); also wait until it closes; always open a new one |
| `-al`, `-am`, `-ar` | After comparing three files, merge automatically into the left, middle or right one |
| `-or report`, `-o result` | Write a report; where to save the merged result |
| `-noninteractive -enableexitcode` | No windows; exit code 0 for identical, 1 for different, 2 for an error |
| `-unpacker p`, `-prediffer p` | Plugins to use |
| `-noprefs`, `-cfg name=value`, `-inifile file` | Ignore saved settings; change one setting; keep settings in this file |

## Known gaps

- Pictures with several pages cannot be saved back in their own format. EMF and WMF are not supported.
- Disks cannot be opened directly in the binary comparison.
- WinMerge's own plugins (`.sct`, `.dll`) do not work here.
- Greyed-out menu items are WinMerge features that are not there yet.

The [detailed notes](docs/details.zh-CN.md) (in Chinese) list every feature, the filter syntax, the source layout and the choices that were guesses.

## Licence

No code, icons or translations were copied from WinMerge (GPL). The icons and all texts are our own.
There is no licence file yet, which means all rights are reserved. One may be added later.
