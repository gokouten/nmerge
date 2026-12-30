# nmerge

[English](../../README.md) · **简体中文** · [繁體中文](README.zh-TW.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [Deutsch](README.de.md) · [Français](README.fr.md) · [Español](README.es.md)

对标 WinMerge 的文件和文件夹对比工具，支持 Windows、macOS 和 Linux。
界面用 [NSH](https://github.com/longbridge/nsh) 写，对比引擎是单独的 Rust 库。

> 每次推送都在 GitHub 的 Windows 和 macOS 机器上编译、测试并启动。程序还很新，没有经过长时间的日常使用，重要的文件请留好备份。

## 能做什么

- **文本**：两栏或三栏，行级和行内差异，编辑、复制差异、撤销、查找替换、书签、移动过的行、语法颜色、补丁和网页报告。
- **三路合并**：自动合并、打开带冲突的文件，单独的结果窗格里逐处选用哪一边。
- **文件夹**：两个或三个文件夹，7 种比较方法、过滤器、30 个列，复制、移动、删除、改名，找出改了名的文件，压缩包（zip、tar、7z）当文件夹打开。
- **表格**：CSV 和 TSV 按列显示，可以不看某几列。
- **图像**：标出不同的区域，叠加、擦除、缩放、旋转、动画、SVG，还能比较图里认出的文字。
- **二进制**：十六进制和字符，可以编辑、套用模板、编码和解码。
- **网页**：几个网页并排同步操作，按文字、截图、源码或用到的文件比较。
- **插件**：解包、预比较、对齐和编辑脚本，也能用自己的命令行。

## 安装

macOS 或 Linux，用 [Homebrew](https://brew.sh)：

```sh
brew tap gokouten/nmerge https://github.com/gokouten/nmerge
brew install --cask gokouten/nmerge/nmerge
```

Windows，用 [Chocolatey](https://chocolatey.org)，在管理员终端里：

```powershell
choco source add -n=nmerge -s="https://raw.githubusercontent.com/gokouten/nmerge/main/choco/feed/index.json"
choco install nmerge
```

Ubuntu 24.04、Debian 13 或更新的系统，用 .deb 包：

```sh
curl -LO https://github.com/gokouten/nmerge/releases/latest/download/nmerge-Linux-amd64.deb
sudo apt install ./nmerge-Linux-amd64.deb
```

这样装好后，终端里也有 `nmerge` 命令。也可以从 [Releases](https://github.com/gokouten/nmerge/releases) 下载：

- **Windows**：解压后运行 `nmerge.exe`，不用另外安装别的东西。
- **macOS**：解压后把 `nmerge.app` 拖进“应用程序”，苹果芯片和 Intel 都能用。程序没有用开发者证书签名，第一次会被系统拦下：先双击一次，再到“系统设置 > 隐私与安全性”往下翻，点“仍要打开”。
- **Linux**：需要 GTK 4；网页对比还要 WebKitGTK 6.0。

### 从源码编译

需要 Rust。Linux 还需要 GTK 4 开发包（Ubuntu：`libgtk-4-dev clang`）。

```sh
cargo run --release -- left.txt right.txt
cargo run --release -- left.txt middle.txt right.txt
cargo run --release -- left-folder right-folder
cargo test --workspace
```

## 界面语言

默认跟随系统语言，也可以在“选项 > 常规”里换。
（从 0.16 版起；更早的版本只有中文。）

## macOS 上的快捷键

和 Windows 上一样用 Ctrl；撤销、剪切、复制、粘贴、全选也能用 ⌘。
在“选项 > 快捷键”里可以用 ⌘ 替换 Ctrl，看到哪些键和系统冲突，逐个修改，并存到 iCloud 云盘给别的 Mac 用。

## 命令行

写法和 WinMerge 一样，用 `-` 或 `/` 开头。常用的：

| 参数 | 作用 |
| --- | --- |
| `-r`, `-f "*.c;*.h"`, `-m Quick` | 比较子文件夹；过滤器；比较方法（Full、Quick、Binary、Date、SizeDate、Size、Existence） |
| `-t Text` | 按 Text、Table、Binary、Image 或 Webpage 比较 |
| `-wl`, `-wm`, `-wr` | 这一侧只读 |
| `-dl`, `-dm`, `-dr` | 代替路径显示的说明 |
| `-l`, `-c`, `-fl`, `-fm`, `-fr` | 打开后光标在哪一行、哪一列、哪一栏 |
| `-ignorews:2`, `-ignorecase`, `-ignoreeol`, … | 忽略什么，会留作以后的设置 |
| `-e`, `-x`, `-xq` | 按一次 Esc 就退出；相同就退出（先说一声、不说） |
| `-s`, `-sw`, `-s-` | 交给已经开着的窗口（要它也是这样启动的）；还等它关掉；总是另开一个 |
| `-al`, `-am`, `-ar` | 三个文件比较完就自动合并到左、中、右 |
| `-or`, `-o` | 写报告；合并结果存到哪里 |
| `-noninteractive -enableexitcode` | 不开窗口，返回值 0 相同、1 不同、2 出错 |
| `-unpacker`, `-prediffer` | 用哪个插件 |
| `-noprefs`, `-cfg name=value`, `-inifile file` | 不用保存的设置；临时改一项；设置存在这个文件里 |

## 还缺的

- 多页的图不能存回原来的格式；不支持 EMF 和 WMF。
- 二进制对比不能直接打开磁盘。
- 不能用 WinMerge 的 `.sct`、`.dll` 插件。
- 菜单里灰色的项目是还没做的 WinMerge 功能。

全部功能、过滤器的写法、源码结构和凭推测定的地方，见[详细说明](../details.zh-CN.md)。

## 许可

没有复制 WinMerge（GPL）的代码、图标或译文，图标和文字都是自己做的。
目前没有附带许可证，也就是保留全部权利；以后可能会加。
