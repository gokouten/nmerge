use nmerge_core::{ENCODINGS, Side};
use nsh_core::prelude::*;

use crate::{
    store::Store,
    ui::form::{check, close, group, label, list, open_dialog, push},
};

/// 按指定编码重新打开，或换一种编码保存。
pub fn encoding(store: Store) {
    open_dialog("encoding", "代码页", (278.0, 183.0), move || {
        let active = store.active.get_untracked();
        let current = store.pane(active).document.with_untracked(|d| d.file.encoding().to_owned());
        let affects = [Side::Left, Side::Right, Side::Middle].map(|s| signal(active == s));
        let load = signal(current.clone());
        let save = signal(current.clone());
        let bom = signal(store.pane(active).document.with_untracked(|d| d.file.has_bom()));
        let same = signal(true);
        let names = || ENCODINGS.iter().map(|(name, title)| (name.to_string(), title.to_string())).collect::<Vec<_>>();
        let apply = move || {
            for &side in store.sides() {
                if affects[side.index()].get_untracked() {
                    let target = if same.get_untracked() { load } else { save };
                    store.set_encoding(side, &load.get_untracked(), &target.get_untracked(), bom.get_untracked());
                }
            }
            close();
        };
        let path = move |side: Side| move || SharedString::from(store.pane(side).title());
        let [left, right, middle] = affects;
        view().flex_1().children([
            group((5.0, 5.0, 266.0, 49.0), "影响范围").into_element(),
            check((12.0, 18.0, 54.0, 10.0), "左侧", move || left.get(), move |v| left.set(v)).into_element(),
            label((70.0, 18.0, 193.0, 10.0), path(Side::Left)).into_element(),
            when(move || store.three, move || {
                [
                    check((12.0, 29.0, 54.0, 10.0), "中间", move || middle.get(), move |v| middle.set(v)).into_element(),
                    label((70.0, 29.0, 193.0, 10.0), path(Side::Middle)).into_element(),
                ]
            })
            .into_element(),
            check((12.0, 40.0, 54.0, 10.0), "右侧", move || right.get(), move |v| right.set(v)).into_element(),
            label((70.0, 40.0, 193.0, 10.0), path(Side::Right)).into_element(),
            group((5.0, 57.0, 265.0, 85.0), "使用哪种编码").into_element(),
            label((12.0, 69.0, 240.0, 10.0), "打开文件：").into_element(),
            list((12.0, 81.0, 252.0, 14.0), "打开文件的代码页", names(), move || load.get(), move |v| load.set(v.to_owned())).into_element(),
            label((12.0, 98.0, 240.0, 10.0), "保存文件：").into_element(),
            list(
                (12.0, 110.0, 252.0, 14.0),
                "保存文件的代码页",
                names(),
                move || if same.get() { load.get() } else { save.get() },
                move |v| {
                    same.set(false);
                    save.set(v.to_owned());
                },
            )
            .into_element(),
            check((12.0, 128.0, 165.0, 10.0), "BOM", move || bom.get(), move |v| bom.set(v)).into_element(),
            check((12.0, 145.0, 250.0, 10.0), "打开和保存用同一种编码", move || same.get(), move |v| same.set(v)).into_element(),
            push((165.0, 161.0, 50.0, 14.0), "确定", true, apply).into_element(),
            push((221.0, 161.0, 50.0, 14.0), "取消", false, close).into_element(),
        ])
    });
}
