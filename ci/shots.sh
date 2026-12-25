#!/bin/bash
# 用几组参数启动程序，各截一张图。程序自己退出就算失败。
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
shot binary $s/左/数据.bin $s/右/数据.bin
shot web -t webpage $s/左/页.html $s/右/页.html
# 像用户那样双击打开。直接运行里面的程序时，系统不看 Info.plist。
if [ -d nmerge.app ]; then
    open -n nmerge.app
    sleep 8
    screencapture -x shots/opened.png || echo "截图失败"
    if pgrep -x nmerge; then
        echo "== nmerge.app：打开了"
        pkill -x nmerge
    else
        echo "== nmerge.app：打不开"
        failed=1
    fi
fi
exit $failed
