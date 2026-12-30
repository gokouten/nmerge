//! 二进制比较的查找和转到。

use nsh_core::prelude::*;

use super::{Binaries, parse_offset};
use crate::ui::form::{close, field, label, open_dialog, push};
use nmerge_core::lang::tr;

pub fn find(b: Binaries) {
    open_dialog("find", "查找", (344.0, 62.0), move || {
        let go = move |forward: bool| {
            if b.find(forward) {
                close();
            }
        };
        view().flex_1().children([
            label((7.0, 9.0, 70.0, 10.0), tr("查找内容：")).into_element(),
            field((80.0, 7.0, 170.0, 13.0), "查找内容", b.query, true, move || go(true)).into_element(),
            label((7.0, 26.0, 245.0, 10.0), tr("十六进制数，如 0D 0A；文字写在引号里，如 \"abc\"")).into_element(),
            label((7.0, 44.0, 245.0, 10.0), b.files.message).into_element(),
            push((257.0, 7.0, 80.0, 14.0), "查找下一个", true, move || go(true)).into_element(),
            push((257.0, 24.0, 80.0, 14.0), "查找上一个", false, move || go(false)).into_element(),
            push((257.0, 41.0, 80.0, 14.0), "取消", false, close).into_element(),
        ])
    });
}

pub fn replace(b: Binaries) {
    open_dialog("replace", "替换", (278.0, 118.0), move || {
        view().flex_1().children([
            label((7.0, 7.0, 264.0, 9.0), tr("查找内容（十六进制数，或引号里的文字）：")).into_element(),
            field((7.0, 17.0, 264.0, 14.0), "查找内容", b.query, true, move || {
                let _ = b.find(true);
            }).into_element(),
            push((7.0, 35.0, 70.0, 14.0), "查找下一个", true, move || {
                let _ = b.find(true);
            }).into_element(),
            push((82.0, 35.0, 70.0, 14.0), "查找上一个", false, move || {
                let _ = b.find(false);
            }).into_element(),
            label((7.0, 53.0, 264.0, 9.0), tr("替换为（空着就是删掉）：")).into_element(),
            field((7.0, 63.0, 264.0, 14.0), "替换为", b.replacement, false, move || b.replace_one()).into_element(),
            push((7.0, 82.0, 70.0, 14.0), "后面的全部换", false, move || b.replace_all(true)).into_element(),
            push((82.0, 82.0, 70.0, 14.0), "前面的全部换", false, move || b.replace_all(false)).into_element(),
            push((216.0, 82.0, 55.0, 14.0), "替换", false, move || b.replace_one()).into_element(),
            label((7.0, 101.0, 200.0, 10.0), b.files.message).into_element(),
            push((216.0, 98.0, 55.0, 14.0), "取消", false, close).into_element(),
        ])
    });
}

pub fn go_to(b: Binaries) {
    open_dialog("goto", "转到", (218.0, 48.0), move || {
        let value = signal(format!("0x{:X}", b.caret.get_untracked()));
        let go = move || {
            if let Some(at) = parse_offset(&value.get_untracked()) {
                b.move_to(at, false);
                close();
            }
        };
        view().flex_1().children([
            label((7.0, 9.0, 60.0, 10.0), tr("第几个字节：")).into_element(),
            field((70.0, 7.0, 80.0, 14.0), "转到", value, true, go).into_element(),
            label((7.0, 28.0, 145.0, 10.0), tr("从 0 数起，十六进制写成 0x1F")).into_element(),
            push((161.0, 7.0, 50.0, 14.0), "转到", true, go).into_element(),
            push((161.0, 25.0, 50.0, 14.0), "取消", false, close).into_element(),
        ])
    });
}
