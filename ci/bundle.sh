#!/bin/bash
# 编译苹果芯片和 Intel 两种，合成一个 nmerge.app，再压成 zip。没有开发者证书，只做本机签名。
set -euo pipefail
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app=nmerge.app
for target in aarch64-apple-darwin x86_64-apple-darwin; do
    rustup target add $target
    cargo build --release --target $target
done
rm -rf $app nmerge-macOS.zip
mkdir -p $app/Contents/MacOS $app/Contents/Resources
lipo -create -output $app/Contents/MacOS/nmerge target/{aarch64,x86_64}-apple-darwin/release/nsh-app-nmerge
strip -x $app/Contents/MacOS/nmerge

icons=$(mktemp -d)/icon.iconset
mkdir -p "$icons"
for size in 16 32 128 256 512; do
    sips -z $size $size assets/icon.png --out "$icons/icon_${size}x$size.png" > /dev/null
    sips -z $((size * 2)) $((size * 2)) assets/icon.png --out "$icons/icon_${size}x$size@2x.png" > /dev/null
done
iconutil -c icns "$icons" -o $app/Contents/Resources/icon.icns

# 最低系统版本照程序自己写明的，两种取高的。新的写法里 `version` 是链接器的版本，不能要。
system=$(vtool -show-build $app/Contents/MacOS/nmerge |
    awk '$1 == "cmd" { old = $2 == "LC_VERSION_MIN_MACOSX" } $1 == "minos" || (old && $1 == "version") { print $2 }' | sort -V | tail -1)
echo "最低 macOS 版本：$system"
[[ $system =~ ^1[01]\. ]]
cat > $app/Contents/Info.plist <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>nmerge</string>
    <key>CFBundleIdentifier</key><string>io.github.gokouten.nmerge</string>
    <key>CFBundleExecutable</key><string>nmerge</string>
    <key>CFBundleIconFile</key><string>icon</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>CFBundleDevelopmentRegion</key><string>en</string>
    <key>CFBundleLocalizations</key>
    <array><string>en</string><string>zh-Hans</string><string>zh-Hant</string><string>ja</string><string>ko</string><string>de</string><string>fr</string><string>es</string></array>
    <key>LSMinimumSystemVersion</key><string>$system</string>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF
plutil -lint $app/Contents/Info.plist
codesign --force --sign - $app
codesign --verify --strict --verbose $app
lipo -info $app/Contents/MacOS/nmerge
ditto -c -k --keepParent $app nmerge-macOS.zip
