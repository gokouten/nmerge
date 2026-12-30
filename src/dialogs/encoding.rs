use nmerge_core::{ENCODINGS, Side};
use nsh_core::prelude::*;

use crate::{
    app::ChosenEncoding,
    folder::Folder,
    store::Store,
    ui::form::{check, close, group, label, list, open_dialog, push},
};
use nmerge_core::lang::{fill, tr};

/// 按指定编码重新打开，或换一种编码保存。
pub fn encoding(store: Store) {
    let active = store.active.get_untracked();
    let now = store.pane(active).document.with_untracked(|d| (d.file.encoding().to_owned(), d.file.has_bom()));
    let titles = [Side::Left, Side::Right, Side::Middle].map(|s| untracked(|| store.pane(s).title()).into());
    ask(store.sides(), titles, move |s| s == active, now, move |sides, chosen| {
        for &side in sides {
            store.set_encoding(side, &chosen.load, &chosen.save, chosen.bom);
        }
    });
}

/// 选中的文件都按指定编码比较，之后打开也用它。
pub fn folder_encoding(folder: Folder) {
    let paths = folder.selected_texts();
    if paths.iter().all(Vec::is_empty) {
        return;
    }
    let titles = paths.each_ref().map(|p| SharedString::from(fill!("选中了 {0} 个文件", [p.len()])));
    let known = folder.app.encodings.with(|all| paths.iter().flatten().find_map(|p| all.get(p).cloned()));
    let now = known.map_or(("UTF-8".to_owned(), false), |c| (c.load, c.bom));
    let used = paths.each_ref().map(|p| !p.is_empty());
    ask(folder.sides(), titles, move |s| used[s.index()], now, move |sides, chosen| {
        folder.app.encodings.with(|all| {
            for path in sides.iter().flat_map(|s| &paths[s.index()]) {
                all.insert(path.clone(), chosen.clone());
            }
        });
        folder.update_selected();
    });
}

/// `titles` 说明各侧是什么文件，按 [`Side::index`] 排；`first` 是一开始勾选的几侧。
fn ask(
    sides: &'static [Side],
    titles: [SharedString; 3],
    first: impl Fn(Side) -> bool + 'static,
    (current, has_bom): (String, bool),
    done: impl Fn(&[Side], ChosenEncoding) + 'static,
) {
    let done = std::rc::Rc::new(done);
    open_dialog("encoding", "代码页", (278.0, 183.0), move || {
        let affects = [Side::Left, Side::Right, Side::Middle].map(|s| signal(first(s)));
        let load = signal(current.clone());
        let save = signal(current.clone());
        let bom = signal(has_bom);
        let same = signal(true);
        let names = || ENCODINGS.iter().map(|(name, title)| (name.to_string(), tr(title).to_string())).collect::<Vec<_>>();
        let done = done.clone();
        let apply = move || {
            let chosen: Vec<Side> = sides.iter().copied().filter(|s| affects[s.index()].get_untracked()).collect();
            let target = if same.get_untracked() { load } else { save };
            done(&chosen, ChosenEncoding { load: load.get_untracked(), save: target.get_untracked(), bom: bom.get_untracked() });
            close();
        };
        let [left_title, right_title, middle_title] = titles.clone();
        let [left, right, middle] = affects;
        view().flex_1().children([
            group((5.0, 5.0, 266.0, 49.0), "影响范围").into_element(),
            check((12.0, 18.0, 54.0, 10.0), "左侧", move || left.get(), move |v| left.set(v)).into_element(),
            label((70.0, 18.0, 193.0, 10.0), left_title).into_element(),
            when(move || sides.len() > 2, move || {
                [
                    check((12.0, 29.0, 54.0, 10.0), "中间", move || middle.get(), move |v| middle.set(v)).into_element(),
                    label((70.0, 29.0, 193.0, 10.0), middle_title.clone()).into_element(),
                ]
            })
            .into_element(),
            check((12.0, 40.0, 54.0, 10.0), "右侧", move || right.get(), move |v| right.set(v)).into_element(),
            label((70.0, 40.0, 193.0, 10.0), right_title).into_element(),
            group((5.0, 57.0, 265.0, 85.0), "使用哪种编码").into_element(),
            label((12.0, 69.0, 240.0, 10.0), tr("打开文件：")).into_element(),
            list((12.0, 81.0, 252.0, 14.0), "打开文件的代码页", names(), move || load.get(), move |v| load.set(v.to_owned())).into_element(),
            label((12.0, 98.0, 240.0, 10.0), tr("保存文件：")).into_element(),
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
