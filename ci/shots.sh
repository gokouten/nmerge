#!/bin/bash
# 用几组参数启动程序，各截一张图。跑它的机器是英文系统，所以界面是英文。程序自己退出就算失败。
exe=${1:-target/release/nsh-app-nmerge}
s=ci/samples
mkdir -p shots
failed=0
shot() {
    name=$1
    shift
    RUST_BACKTRACE=1 "$exe" "$@" 2> "shots/$name.log" &
    app=$!
    # 新机器上第一次用网页组件要准备好一阵。
    if [ "$name" = web ]; then sleep 30; else sleep 8; fi
    screencapture -x "shots/$name.png" || echo "截图失败"
    if kill -0 $app 2> /dev/null; then
        echo "== $name：还在运行"
        kill $app
    else
        wait $app
        echo "== $name：自己退出了，退出码 $?"
        failed=1
    fi
    tail -40 "shots/$name.log"
}
shot empty
shot two $s/左/a.rs $s/右/a.rs
shot three $s/左/a.rs $s/base.rs $s/右/a.rs
shot folder $s/左 $s/右
shot image $s/左/图.png $s/右/图.png
shot svg -t image $s/左/图.svg $s/右/图.svg
shot chinese -cfg language=zh-CN $s/左/a.rs $s/右/a.rs
shot german -cfg language=de $s/左/a.rs $s/右/a.rs
shot binary -cfg language=system $s/左/数据.bin $s/右/数据.bin
shot web -t webpage $s/左/页.html $s/右/页.html
# 像用户那样双击打开。直接运行里面的程序时，系统不看 Info.plist。
if [ -d nmerge.app ]; then
    open -n nmerge.app
    sleep 8
    screencapture -x shots/opened.png || echo "截图失败"
    # 关掉窗口，再像点 Dock 图标那样打开。
    ask() { osascript -e "tell application \"System Events\" to tell process \"nmerge\" to $1"; }
    windows() { ask "get {name, size} of windows" | tr -d ', '; }
    echo "== 窗口：$(windows)"
    ask 'click (first button of window 1 whose subrole is "AXCloseButton")' || failed=1
    sleep 3
    screencapture -x shots/closed.png
    [ "$(windows)" = "" ] || { echo "== 窗口没有关掉"; windows; failed=1; }
    open nmerge.app
    sleep 5
    screencapture -x shots/reopened.png
    [ "$(windows)" != "" ] || { echo "== 窗口没有重新打开"; failed=1; }
    menus=$(ask 'get name of menu bar items of menu bar 1')
    echo "== 菜单栏：$menus"
    [ "$(echo "$menus" | tr ',' '\n' | grep -c Window)" = 1 ] || { echo "== Window 菜单应该只有一个"; failed=1; }
    # 顶部菜单栏里的“最近的文件或文件夹”，上面几次比较都该在里面。
    osascript -e 'tell application "System Events" to tell process "nmerge"' -e 'click menu bar item "File" of menu bar 1' -e 'delay 1' \
        -e 'click menu item "Recent files or folders" of menu 1 of menu bar item "File" of menu bar 1' -e 'delay 1' -e 'end tell' &
    sleep 5
    screencapture -x shots/recent.png
    osascript -e 'tell application "System Events" to key code 53' -e 'delay 1' -e 'tell application "System Events" to key code 53'
    wait $!
    sleep 1
    # 打开对话框往下长一截，列出最近的比较。
    osascript -e 'tell application "System Events" to keystroke "o" using control down'
    sleep 2
    ask 'click checkbox 5 of window "Select files or folders"'
    sleep 2
    screencapture -x shots/open-recent.png
    osascript -e 'tell application "System Events" to key code 53'
    sleep 1
    # 选项里的“快捷键”一页：换成 ⌘，只看有冲突的，给第一项录一个新的。坐标从对话框的内容算起。
    press() { osascript -e "tell application \"System Events\" to $1"; sleep 2; }
    press 'keystroke "," using control down'
    read -r x y <<< "$(ask 'get position of window "Options"' | tr -d ,)"
    echo "== 选项在 $x $y"
    point() { press "click at {$((x + $1)), $((y + 28 + $2))}"; }
    point 41 322
    point 201 18
    point 201 60
    point 300 86
    screencapture -x shots/keys.png
    point 260 356
    press 'keystroke "f" using {option down, command down}'
    screencapture -x shots/recorded.png
    if pgrep -x nmerge; then
        echo "== nmerge.app：打开了"
        pkill -x nmerge
    else
        echo "== nmerge.app：打不开"
        failed=1
    fi
fi
exit $failed
