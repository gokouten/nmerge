#!/bin/bash
# 用装好的 nmerge 命令比较两次：相同要返回 0，不同要返回 1。
set -uo pipefail
if [[ $(uname) == Darwin ]]; then
    # 没有开发者签名，第一次运行会被系统拦下；用户是在系统设置里点“仍要打开”。
    xattr -dr com.apple.quarantine /Applications/nmerge.app
fi
cd "$(dirname "$0")/samples" || exit 1
nmerge "$@" -noninteractive -enableexitcode 左/same.txt 右/same.txt
same=$?
nmerge "$@" -noninteractive -enableexitcode 左/a.rs 右/a.rs
different=$?
echo "相同：${same}，不同：${different}"
[[ $same == 0 && $different == 1 ]]
