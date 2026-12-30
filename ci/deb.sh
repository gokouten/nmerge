#!/bin/bash
# 把编好的 Linux 程序打成 .deb：bash ci/deb.sh 程序 版本号 输出文件
# 在 Ubuntu 上运行，要有 dpkg-dev 和 imagemagick，还要有编译时用的 GTK 4 开发包（用来查出依赖哪些包）。
set -euo pipefail
program=$(realpath "$1") version=$2 out=$(realpath -m "$3")
here=$(cd "$(dirname "$0")/.." && pwd)
id=io.github.gokouten.nmerge

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
root=$work/root
install -Dm755 "$program" "$root/usr/bin/nmerge"
strip "$root/usr/bin/nmerge"

for size in 48 128 256 512; do
    icon=$root/usr/share/icons/hicolor/${size}x$size/apps/$id.png
    mkdir -p "$(dirname "$icon")"
    convert "$here/assets/icon.png" -resize ${size}x$size "$icon"
done
# 文件名要和窗口的 app_id 一样，任务栏才找得到图标。
mkdir -p "$root/usr/share/applications" "$root/usr/share/doc/nmerge" "$root/DEBIAN"
cat > "$root/usr/share/applications/$id.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=nmerge
Comment=Compare and merge files and folders
Comment[zh_CN]=比较和合并文件、文件夹
Exec=nmerge %F
Icon=$id
Terminal=false
Categories=Development;
Keywords=diff;merge;compare;
EOF
cat > "$root/usr/share/doc/nmerge/copyright" <<EOF
nmerge, https://github.com/gokouten/nmerge
Copyright the nmerge authors. All rights reserved.
EOF

# dpkg-shlibdeps 要在有 debian/control 的文件夹里运行。
mkdir "$work/debian"
echo 'Source: nmerge' > "$work/debian/control"
depends=$(cd "$work" && dpkg-shlibdeps -O "$root/usr/bin/nmerge" | sed -n 's/^shlibs:Depends=//p')
[[ $depends == *libgtk-4-1* ]]

cat > "$root/DEBIAN/control" <<EOF
Package: nmerge
Version: $version
Architecture: amd64
Maintainer: gokouten <gokouten@users.noreply.github.com>
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Depends: $depends
Recommends: libwebkitgtk-6.0-4
Section: devel
Priority: optional
Homepage: https://github.com/gokouten/nmerge
Description: Compare and merge files and folders
 Compares and merges two or three files or folders side by side: text,
 tables, images, binary files and web pages. The command line follows WinMerge.
EOF
find "$root" -type d -exec chmod 755 {} +
dpkg-deb --root-owner-group --build "$root" "$out"
