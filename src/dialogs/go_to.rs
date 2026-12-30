use nmerge_core::Side;
use nsh_core::prelude::*;

use crate::{
    store::Store,
    ui::form::{choice, close, field, group, label, open_dialog, push},
};
use nmerge_core::lang::tr;

/// 转到某一行或某处差异。
pub fn go_to(store: Store) {
    open_dialog("goto", "转到", (218.0, 80.0), move || {
        let side = signal(store.active.get_untracked());
        let (line, _) = store.pane(side.get_untracked()).caret.get_untracked();
        let value = signal((line + 1).to_string());
        let to_diff = signal(false);
        let last = move || {
            if to_diff.get() {
                store.significant()
            } else {
                store.compared.with(|c| c.comparison.line_counts[side.get().index()] as usize)
            }
        };
        let go = move || {
            // 超出范围时到最近的一头。
            let Ok(n) = value.get_untracked().trim().parse::<usize>() else { return };
            let n = n.clamp(1, untracked(last).max(1)) - 1;
            if to_diff.get_untracked() {
                store.go_to_ordinal(n);
            } else {
                store.go_to_line(side.get_untracked(), n as u32);
            }
            close();
        };
        view().flex_1().children([
            label((7.0, 9.0, 68.0, 10.0), tr("转到：")).into_element(),
            label((77.0, 9.0, 65.0, 10.0), move || SharedString::from(format!("1 - {}", last()))).into_element(),
            field((146.0, 7.0, 64.0, 14.0), "转到", value, true, go).into_element(),
            group((7.0, 27.0, 65.0, 45.0), "文件").into_element(),
            choice((13.0, 38.0, 56.0, 10.0), "左侧", move || side.get() == Side::Left, move || side.set(Side::Left)).into_element(),
            when(move || store.three, move || {
                choice((13.0, 48.0, 56.0, 10.0), "中间", move || side.get() == Side::Middle, move || side.set(Side::Middle))
            })
            .into_element(),
            choice((13.0, 58.0, 56.0, 10.0), "右侧", move || side.get() == Side::Right, move || side.set(Side::Right)).into_element(),
            group((77.0, 27.0, 78.0, 45.0), "跳到什么").into_element(),
            choice((84.0, 38.0, 68.0, 10.0), "行", move || !to_diff.get(), move || to_diff.set(false)).into_element(),
            choice((84.0, 48.0, 68.0, 10.0), "差异", move || to_diff.get(), move || to_diff.set(true)).into_element(),
            push((161.0, 41.0, 50.0, 14.0), "转到", true, go).into_element(),
            push((161.0, 58.0, 50.0, 14.0), "取消", false, close).into_element(),
        ])
    });
}
