//! 查找与替换。

use nsh_core::prelude::*;

use crate::{
    store::Store,
    ui::form::{check, choice, close, field, group, label, open_dialog, push},
};
use nmerge_core::lang::tr;

pub fn find(store: Store) {
    store.prefill_query();
    let f = store.find;
    open_dialog("find", "查找", (344.0, 96.0), move || {
        // 找到后按设置关闭，找不到时留着并提示。
        let go = move |forward: bool| {
            if store.find_next(forward) && !f.keep_open.get_untracked() {
                close();
            }
        };
        view().flex_1().children([
            label((7.0, 9.0, 70.0, 10.0), tr("查找内容：")).into_element(),
            field((80.0, 7.0, 170.0, 13.0), "查找内容", f.query, true, move || go(true)).into_element(),
            check((7.0, 24.0, 160.0, 10.0), "全字匹配", move || f.whole_word.get(), move |v| f.whole_word.set(v)).into_element(),
            check((7.0, 36.0, 160.0, 10.0), "区分大小写", move || f.match_case.get(), move |v| f.match_case.set(v)).into_element(),
            check((7.0, 48.0, 160.0, 10.0), "正则表达式", move || f.regex.get(), move |v| f.regex.set(v)).into_element(),
            check((7.0, 60.0, 200.0, 10.0), "到末尾就停下", move || f.stop_at_end.get(), move |v| f.stop_at_end.set(v)).into_element(),
            check((7.0, 72.0, 200.0, 10.0), "找到后不关闭这个窗口", move || f.keep_open.get(), move |v| f.keep_open.set(v)).into_element(),
            label((7.0, 84.0, 240.0, 10.0), move || store.find_status()).into_element(),
            push((257.0, 7.0, 80.0, 14.0), "查找下一个", true, move || go(true)).into_element(),
            push((257.0, 24.0, 80.0, 14.0), "查找上一个", false, move || go(false)).into_element(),
            push((257.0, 41.0, 80.0, 14.0), "标记所有", false, move || store.bookmark_matches()).into_element(),
            push((257.0, 58.0, 80.0, 14.0), "取消", false, close).into_element(),
        ])
    });
}

pub fn replace(store: Store) {
    store.prefill_query();
    let f = store.find;
    f.in_selection.set(false);
    open_dialog("replace", "替换", (359.0, 108.0), move || {
        cleanup(move || f.in_selection.set(false));
        let next = move || {
            store.find_next(true);
        };
        let previous = move || {
            store.find_next(false);
        };
        view().flex_1().children([
            label((7.0, 9.0, 70.0, 10.0), tr("查找内容：")).into_element(),
            field((80.0, 7.0, 180.0, 13.0), "查找内容", f.query, true, next).into_element(),
            label((7.0, 24.0, 70.0, 10.0), tr("替换为：")).into_element(),
            field((80.0, 22.0, 180.0, 13.0), "替换为", f.replacement, false, next).into_element(),
            check((7.0, 42.0, 160.0, 10.0), "全字匹配", move || f.whole_word.get(), move |v| f.whole_word.set(v)).into_element(),
            check((7.0, 54.0, 160.0, 10.0), "区分大小写", move || f.match_case.get(), move |v| f.match_case.set(v)).into_element(),
            check((7.0, 66.0, 160.0, 10.0), "正则表达式", move || f.regex.get(), move |v| f.regex.set(v)).into_element(),
            check((7.0, 78.0, 200.0, 10.0), "到末尾就停下", move || f.stop_at_end.get(), move |v| f.stop_at_end.set(v)).into_element(),
            group((169.0, 38.0, 90.0, 38.0), "替换范围").into_element(),
            choice((174.0, 49.0, 80.0, 10.0), "选中内容", move || f.in_selection.get(), move || f.in_selection.set(true)).into_element(),
            choice((174.0, 61.0, 80.0, 10.0), "整个文件", move || !f.in_selection.get(), move || f.in_selection.set(false)).into_element(),
            label((7.0, 93.0, 240.0, 10.0), move || store.find_status()).into_element(),
            push((267.0, 7.0, 85.0, 14.0), "查找下一个", true, next).into_element(),
            push((267.0, 24.0, 85.0, 14.0), "查找上一个", false, previous).into_element(),
            push((267.0, 41.0, 85.0, 14.0), "替换", false, move || store.replace_one()).into_element(),
            push((267.0, 58.0, 85.0, 14.0), "全部替换", false, move || store.replace_all()).into_element(),
            push((267.0, 75.0, 85.0, 14.0), "取消", false, close).into_element(),
        ])
    });
}
