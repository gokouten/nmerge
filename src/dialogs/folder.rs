//! 文件夹对比的对话框：确认复制或移动、选择列、过滤器、统计。

use nmerge_core::{PROPERTIES, Side, Status};
use nsh_base::{button, checkbox};
use nsh_core::prelude::*;

use crate::{
    app::Shared,
    folder::{Folder, FolderSettings, columns},
    store::side_name,
    ui::{
        form::{X, Y, check, close, field, group, icon, label, open_dialog, push, words},
        icons::{Icon, Mark},
        theme,
    },
};
use nmerge_core::lang::{fill, tr};

/// 要复制或移动什么。来源和去处都是名字加路径。
#[derive(Clone)]
pub struct Transfer {
    pub moving: bool,
    pub count: usize,
    pub from: (String, String),
    pub to: (String, String),
}

/// 问要不要做；用户选“是”时调用 `go`，参数是以后不用再问。
pub fn confirm_transfer(what: Transfer, go: impl Fn(bool) + Clone + 'static) {
    let title = if what.moving { tr("确认移动") } else { tr("确认复制") };
    open_dialog("transfer", title, (285.0, 115.0), move || {
        let quiet = signal(false);
        let go = go.clone();
        let yes = move || {
            close();
            go(quiet.get_untracked());
        };
        let act = if what.moving { tr("移动") } else { tr("复制") };
        let path = |place, name: &'static str, value: &str| field(place, name, signal(value.to_owned()), false, || {}).into_element();
        view().flex_1().children([
            icon((7.0, 7.0, 20.0, 20.0), Icon::Entry { folder: true, mark: Mark::Different }).into_element(),
            label((45.0, 7.0, 233.0, 10.0), fill!("{act}这 {0} 个条目？", act, [what.count])).into_element(),
            label((46.0, 19.0, 231.0, 10.0), fill!("从{0}", [what.from.0])).into_element(),
            path((45.0, 29.0, 233.0, 14.0), tr("来源"), &what.from.1),
            label((46.0, 48.0, 230.0, 10.0), fill!("到{0}", [what.to.0])).into_element(),
            path((46.0, 58.0, 232.0, 14.0), tr("去处"), &what.to.1),
            check((46.0, 81.0, 232.0, 10.0), "以后直接执行，不用问我", move || quiet.get(), move |v| quiet.set(v)).into_element(),
            push((174.0, 95.0, 50.0, 14.0), "是", true, yes).into_element(),
            push((228.0, 95.0, 50.0, 14.0), "否", false, close).into_element(),
        ])
    });
}

/// 选择显示哪些列，以及先后。比较两个和三个文件夹时各有一套。
pub fn columns(shared: Shared, three: bool) {
    open_dialog("columns", "选择显示的列", (331.0, 163.0), move || {
        let order = signal(shared.folder.with_untracked(|s| s.columns(three).clone()));
        let chosen = signal(0_usize);
        let shift = move |up: bool| {
            let at = chosen.get_untracked();
            let Some(to) = at.checked_add_signed(if up { -1 } else { 1 }).filter(|t| *t < order.with_untracked(|o| o.len())) else {
                return;
            };
            batch(|| {
                order.update(|o| o.swap(at, to));
                chosen.set(to);
            });
        };
        let apply = move || {
            let mut columns = order.get_untracked();
            // 一列都不显示时，列表就没法用了。
            if columns.iter().all(|(_, on)| !on) {
                columns[0].1 = true;
            }
            shared.folder.update(|s| {
                // 附加属性是两个和三个文件夹共用的。
                let extra = columns::properties(&columns);
                columns::with_properties(&mut s.columns[usize::from(!three)], !three, &extra);
                s.columns[usize::from(three)] = columns;
            });
            close();
        };
        let line = move |item: ReadSignal<(&'static str, bool)>, index: ReadSignal<usize>| {
            let column = columns::find(item.get_untracked().0).expect("设置里只有认得的列");
            let on = move || item.get().1;
            let toggle = move |on: bool| order.update(|o| o[index.get_untracked()].1 = on);
            view()
                .flex_row()
                .items_center()
                .h(px(20.0))
                .px(px(4.0))
                .bg(move || if chosen.get() == index.get() { theme::CHROME_PRESSED } else { theme::EDITOR })
                .child(
                    checkbox()
                        .accessibility_label(column.title())
                        .checked(on)
                        .on_change(move |v: &bool| {
                            chosen.set(index.get_untracked());
                            toggle(*v);
                        })
                        .indicator_style(|s| {
                            s.size(px(13.0)).items_center().justify_center().bg(theme::EDITOR).border_1().border_color(theme::BOX)
                        })
                        .indicator(when(on, || words("✓").text_size(px(10.0)))),
                )
                .child(
                    button()
                        .flex_1()
                        .h(px(20.0))
                        .pl(px(6.0))
                        .justify_center()
                        .on_press(move || chosen.set(index.get_untracked()))
                        .child(words(column.title())),
                )
        };
        let about = move || {
            let key = order.with(|o| o[chosen.get()].0);
            SharedString::from(columns::find(key).map_or_else(String::new, |c| c.about()))
        };
        view()
            .flex_1()
            .child(
                scroll()
                    .absolute()
                    .left(px(7.0 * X))
                    .top(px(7.0 * Y))
                    .w(px(158.0 * X))
                    .h(px(124.0 * Y))
                    .bg(theme::EDITOR)
                    .border_1()
                    .border_color(theme::BOX)
                    .child(each(order, |c| c.0, line)),
            )
            .child(push((175.0, 8.0, 148.0, 14.0), "上移", false, move || shift(true)))
            .child(push((175.0, 26.0, 148.0, 14.0), "下移", false, move || shift(false)))
            .child(
                view().absolute().left(px(175.0 * X)).top(px(80.0 * Y)).w(px(145.0 * X)).h(px(50.0 * Y)).child(words(about)),
            )
            .child(push((7.0, 143.0, 74.0, 14.0), "默认", false, move || {
                batch(|| {
                    chosen.set(0);
                    order.set(columns::default_order(three));
                });
            }))
            .child(push((85.0, 143.0, 120.0, 14.0), "附加属性", false, move || {
                properties(columns::properties(&order.get_untracked()), move |all| {
                    batch(|| {
                        chosen.set(0);
                        order.update(|o| columns::with_properties(o, three, &all));
                    });
                });
            }))
            .child(push((221.0, 143.0, 50.0, 14.0), "确定", true, apply))
            .child(push((275.0, 143.0, 50.0, 14.0), "取消", false, close))
    });
}

/// 选哪些附加属性做成列：左边是全部，按组排；右边是选中的。
fn properties(now: Vec<&'static str>, on_ok: impl Fn(Vec<&'static str>) + Clone + 'static) {
    open_dialog("properties", "附加属性", (331.0, 163.0), move || {
        let picked = signal(now.clone());
        let left = signal(None::<&'static str>);
        let right = signal(None::<&'static str>);
        let open = signal(Vec::<&'static str>::new());
        let on_ok = on_ok.clone();
        let mut groups: Vec<&'static str> = PROPERTIES.iter().map(|p| p.group).collect();
        groups.dedup();
        // 选中一组时，整组都添进来。
        let add = move || {
            let Some(key) = left.get_untracked() else { return };
            picked.update(|all| {
                for p in PROPERTIES.iter().filter(|p| p.key == key || p.group == key) {
                    if !all.contains(&p.key) {
                        all.push(p.key);
                    }
                }
            });
        };
        let remove = move || {
            picked.update(|all| all.retain(|key| Some(*key) != right.get_untracked()));
        };
        let line = move |at: Signal<Option<&'static str>>, key: &'static str, title: &'static str, indent: f32, act: Box<dyn Fn()>| {
            button()
                .accessibility_label(title)
                .h(px(20.0))
                .pl(px(indent))
                .justify_center()
                .bg(move || if at.get() == Some(key) { theme::CHROME_PRESSED } else { theme::EDITOR })
                .on_press(move || {
                    // 再点一次已经选中的，就展开或添加。
                    if at.get_untracked() == Some(key) { act() } else { at.set(Some(key)) }
                })
        };
        let tree = move || {
            let mut rows = Vec::new();
            for &group in &groups {
                let shown = open.with(|o| o.contains(&group));
                let turn = move || open.update(|o| if shown { o.retain(|g| *g != group) } else { o.push(group) });
                let mark = button()
                    .accessibility_label(format!("{}{group}", if shown { tr("收起") } else { tr("展开") }))
                    .w(px(18.0))
                    .h(px(20.0))
                    .items_center()
                    .justify_center()
                    .on_press(turn)
                    .child(words(if shown { "−" } else { "+" }));
                let title = line(left, group, group, 4.0, Box::new(turn)).flex_1().child(words(group));
                rows.push(view().flex_row().child(mark).child(title).into_element());
                for p in PROPERTIES.iter().filter(|p| shown && p.group == group) {
                    rows.push(line(left, p.key, tr(p.title), 36.0, Box::new(add)).child(words(tr(p.title))).into_element());
                }
            }
            view().children(rows)
        };
        let chosen = move || {
            let rows = picked.get().into_iter().filter_map(|key| PROPERTIES.iter().find(|p| p.key == key));
            view().children(rows.map(|p| line(right, p.key, tr(p.title), 6.0, Box::new(remove)).child(words(tr(p.title)))))
        };
        let pane = |(x, y, w, h): (f32, f32, f32, f32)| {
            scroll()
                .absolute()
                .left(px(x * X))
                .top(px(y * Y))
                .w(px(w * X))
                .h(px(h * Y))
                .bg(theme::EDITOR)
                .border_1()
                .border_color(theme::BOX)
        };
        view()
            .flex_1()
            .child(pane((6.0, 6.0, 170.0, 130.0)).child(dynamic(tree)))
            .child(push((181.0, 40.0, 20.0, 14.0), ">", false, add))
            .child(push((181.0, 60.0, 20.0, 14.0), "<", false, remove))
            .child(push((181.0, 80.0, 20.0, 14.0), "<<", false, move || picked.set(Vec::new())))
            .child(pane((205.0, 6.0, 120.0, 130.0)).child(dynamic(chosen)))
            .child(push((221.0, 143.0, 50.0, 14.0), "确定", true, move || {
                on_ok(picked.get_untracked());
                close();
            }))
            .child(push((275.0, 143.0, 50.0, 14.0), "取消", false, close))
    });
}

/// 比较结果统计：各种结果的文件夹、文件和二进制文件各有几个。
pub fn statistics(folder: Folder) {
    let result = folder.result.get_untracked();
    let count = move |status: &Status, folders: bool, binary: Option<bool>| {
        let same = |i: &&nmerge_core::Item| {
            i.status == *status && i.is_folder == folders && binary.is_none_or(|b| i.details.binary == b)
        };
        SharedString::from(result.items.iter().filter(same).count().to_string())
    };
    let totals = {
        let result = folder.result.get_untracked();
        let folders = result.items.iter().filter(|i| i.is_folder).count();
        [folders, result.items.len() - folders].map(|n| SharedString::from(n.to_string()))
    };
    let three = folder.three;
    // 三个文件夹时“仅在单侧”一组多四行，下面的都往下挪。
    let (height, extra) = if three { (224.0, 50.0) } else { (174.0, 0.0) };
    open_dialog("statistics", "比较结果统计", (257.0, height), move || {
        let line = |y: f32, folders: bool, mark: Mark, n: SharedString| {
            let x = if folders { 72.0 } else { 131.0 };
            [
                icon((x, y, 11.0, 10.0), Icon::Entry { folder: folders, mark }).into_element(),
                label((x + 15.0, y + 1.0, 38.0, 10.0), n).into_element(),
            ]
        };
        let mut alone: Vec<(Status, Mark, String)> = Vec::new();
        for &side in folder.sides() {
            let mark = match side {
                Side::Left => Mark::Left,
                Side::Middle => Mark::Middle,
                Side::Right => Mark::Right,
            };
            alone.push((Status::Only(side), mark, fill!("{0}：", [side_name(side)])));
        }
        if three {
            let missing = |&side: &Side| (Status::Missing(side), Mark::Missing(side), fill!("{0}没有：", [side_name(side)]));
            alone.extend(folder.sides().iter().map(missing));
        }
        let mut rows: Vec<AnyElement> = Vec::new();
        for (i, (status, mark, name)) in alone.into_iter().enumerate() {
            let y = 64.0 + 13.0 * i as f32;
            rows.push(label((11.0, y + 2.0, 56.0, 10.0), name).into_element());
            rows.extend(line(y, true, mark, count(&status, true, None)));
            rows.extend(line(y, false, mark, count(&status, false, None)));
        }
        let [folders, files] = totals.clone();
        let same = 104.0 + extra;
        view()
            .flex_1()
            .children([
                label((72.0, 7.0, 38.0, 10.0), tr("文件夹：")).into_element(),
                label((131.0, 7.0, 39.0, 10.0), tr("文件：")).into_element(),
                group((7.0, 15.0, 186.0, 40.0), "不同").into_element(),
                label((10.0, 40.0, 56.0, 10.0), tr("二进制：")).into_element(),
                group((7.0, 55.0, 186.0, 40.0 + extra), "仅在单侧").into_element(),
                group((7.0, 95.0 + extra, 186.0, 40.0), "完全相同").into_element(),
                label((10.0, 119.0 + extra, 56.0, 10.0), tr("二进制：")).into_element(),
                label((13.0, 148.0 + extra, 56.0, 10.0), tr("总计：")).into_element(),
                label((87.0, 147.0 + extra, 38.0, 10.0), folders).into_element(),
                label((146.0, 147.0 + extra, 38.0, 10.0), files).into_element(),
                push((200.0, 146.0 + extra, 50.0, 14.0), "关闭", true, close).into_element(),
            ])
            .children(line(24.0, true, Mark::Different, count(&Status::Different, true, None)))
            .children(line(24.0, false, Mark::Different, count(&Status::Different, false, Some(false))))
            .children(line(37.0, false, Mark::Different, count(&Status::Different, false, Some(true))))
            .children(rows)
            .children(line(same, true, Mark::Same, count(&Status::Identical, true, None)))
            .children(line(same, false, Mark::Same, count(&Status::Identical, false, Some(false))))
            .children(line(same + 13.0, false, Mark::Same, count(&Status::Identical, false, Some(true))))
    });
}

/// 选项里的“比较 > 文件夹”页用的默认值：只还原这一页管的几项。
pub fn reset_compare_page(settings: &mut FolderSettings) {
    let plain = FolderSettings::default();
    settings.method = plain.method;
    settings.ignore_small_time_difference = plain.ignore_small_time_difference;
    settings.include_subfolders = plain.include_subfolders;
    settings.expand = plain.expand;
    settings.walk_unique_folders = plain.walk_unique_folders;
    settings.quick_limit = plain.quick_limit;
    settings.binary_limit = plain.binary_limit;
    (settings.renamed, settings.moved) = (plain.renamed, plain.moved);
    settings.rename_keys = plain.rename_keys;
    settings.merge_renames = plain.merge_renames;
    settings.also = plain.also;
    (settings.stop_at_first, settings.skip_links, settings.threads) = (plain.stop_at_first, plain.skip_links, plain.threads);
}
