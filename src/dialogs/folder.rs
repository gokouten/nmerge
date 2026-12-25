//! 文件夹对比的对话框：确认复制或移动、选择列、过滤器、统计。

use nmerge_core::{Filter, Side, Status};
use nsh_base::{button, checkbox};
use nsh_core::{element::desktop::popup_menu, prelude::*};

use crate::{
    app::Shared,
    folder::{Folder, FolderSettings, columns, filter},
    store::side_name,
    ui::{
        form::{X, Y, check, close, field, group, icon, label, open_dialog, push, words},
        icons::{Icon, Mark},
        theme,
    },
};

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
    let title = if what.moving { "确认移动" } else { "确认复制" };
    open_dialog("transfer", title, (285.0, 115.0), move || {
        let quiet = signal(false);
        let go = go.clone();
        let yes = move || {
            close();
            go(quiet.get_untracked());
        };
        let act = if what.moving { "移动" } else { "复制" };
        let path = |place, name: &'static str, value: &str| field(place, name, signal(value.to_owned()), false, || {}).into_element();
        view().flex_1().children([
            icon((7.0, 7.0, 20.0, 20.0), Icon::Entry { folder: true, mark: Mark::Different }).into_element(),
            label((45.0, 7.0, 233.0, 10.0), format!("{act}这 {} 个条目？", what.count)).into_element(),
            label((46.0, 19.0, 231.0, 10.0), format!("从{}", what.from.0)).into_element(),
            path((45.0, 29.0, 233.0, 14.0), "来源", &what.from.1),
            label((46.0, 48.0, 230.0, 10.0), format!("到{}", what.to.0)).into_element(),
            path((46.0, 58.0, 232.0, 14.0), "去处", &what.to.1),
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
            shared.folder.update(|s| s.columns[usize::from(three)] = columns);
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
                .bg(move || rgb(if chosen.get() == index.get() { theme::CHROME_PRESSED } else { theme::EDITOR }))
                .child(
                    checkbox()
                        .accessibility_label(column.title)
                        .checked(on)
                        .on_change(move |v: &bool| {
                            chosen.set(index.get_untracked());
                            toggle(*v);
                        })
                        .indicator_style(|s| {
                            s.size(px(13.0)).items_center().justify_center().bg(rgb(theme::EDITOR)).border_1().border_color(rgb(theme::BOX))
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
                        .child(words(column.title)),
                )
        };
        let about = move || {
            let key = order.with(|o| o[chosen.get()].0);
            SharedString::from(columns::find(key).map_or("", |c| c.about))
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
                    .bg(rgb(theme::EDITOR))
                    .border_1()
                    .border_color(rgb(theme::BOX))
                    .child(each(order, |c| c.0, line)),
            )
            .child(push((175.0, 8.0, 148.0, 14.0), "上移", false, move || shift(true)))
            .child(push((175.0, 26.0, 148.0, 14.0), "下移", false, move || shift(false)))
            .child(
                view().absolute().left(px(175.0 * X)).top(px(80.0 * Y)).w(px(145.0 * X)).h(px(50.0 * Y)).child(words(about)),
            )
            .child(push((7.0, 143.0, 74.0, 14.0), "默认", false, move || order.set(columns::default_order(three))))
            .child(push((221.0, 143.0, 50.0, 14.0), "确定", true, apply))
            .child(push((275.0, 143.0, 50.0, 14.0), "取消", false, close))
    });
}

/// 自带的过滤器。
const PRESETS: [(&str, &str); 6] = [
    ("所有文件", "*.*"),
    ("不看版本控制的文件夹", "*.*;!.git\\;!.svn\\;!.hg\\;!CVS\\"),
    ("不看编译结果", "*.*;!*.o;!*.obj;!*.exe;!*.dll;!*.class;!*.pyc;!target\\;!node_modules\\;!bin\\;!obj\\;!.git\\"),
    ("C/C++ 源代码", "*.c;*.cc;*.cpp;*.cxx;*.h;*.hh;*.hpp;*.hxx;*.rc;*.idl"),
    ("网页", "*.html;*.htm;*.css;*.js;*.ts;*.json;*.php"),
    ("文本和文档", "*.txt;*.md;*.rst;*.csv;*.ini;*.log"),
];

pub fn filters(shared: Shared) {
    open_dialog("filters", "过滤器", (530.0, 176.0), move || {
        let mask = signal(shared.folder.with_untracked(|s| s.filter.clone()));
        let wrong = signal(SharedString::from("通配符或过滤表达式"));
        let apply = move || {
            let text = mask.get_untracked().trim().to_owned();
            if let Err(e) = Filter::parse(&text) {
                return wrong.set(format!("有错：{e}").into());
            }
            shared.folder.update(|s| s.filter = if text.is_empty() { "*.*".to_owned() } else { text });
            close();
        };
        let presets = PRESETS.map(move |(name, value)| {
            button()
                .flex_row()
                .items_center()
                .h(px(20.0))
                .px(px(6.0))
                .bg(move || rgb(if mask.with(|m| m == value) { theme::CHROME_PRESSED } else { theme::EDITOR }))
                .on_press(move || mask.set(value.to_owned()))
                .child(words(name).w(px(180.0)))
                .child(words(value).number_of_lines(1).flex_1())
        });
        view()
            .flex_1()
            .child(label((6.0, 6.0, 500.0, 10.0), move || wrong.get()))
            .child(field((6.0, 16.0, 498.0, 13.0), "掩码", mask, true, apply))
            .child(push((505.0, 16.0, 17.0, 13.0), "=", false, move || drop(popup_menu(filter::add_menu(mask)))))
            .child(label((6.0, 34.0, 500.0, 10.0), "预设的过滤器（用分号隔开；! 开头是排除；\\ 结尾只管文件夹）"))
            .child(
                view()
                    .absolute()
                    .left(px(6.0 * X))
                    .top(px(44.0 * Y))
                    .w(px(516.0 * X))
                    .h(px(108.0 * Y))
                    .bg(rgb(theme::EDITOR))
                    .border_1()
                    .border_color(rgb(theme::BOX))
                    .children(presets),
            )
            .child(push((418.0, 156.0, 50.0, 14.0), "确定", true, apply))
            .child(push((473.0, 156.0, 50.0, 14.0), "取消", false, close))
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
            alone.push((Status::Only(side), mark, format!("{}：", side_name(side))));
        }
        if three {
            let missing = |&side: &Side| (Status::Missing(side), Mark::Missing(side), format!("{}没有：", side_name(side)));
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
                label((72.0, 7.0, 38.0, 10.0), "文件夹：").into_element(),
                label((131.0, 7.0, 39.0, 10.0), "文件：").into_element(),
                group((7.0, 15.0, 186.0, 40.0), "不同").into_element(),
                label((10.0, 40.0, 56.0, 10.0), "二进制：").into_element(),
                group((7.0, 55.0, 186.0, 40.0 + extra), "仅在单侧").into_element(),
                group((7.0, 95.0 + extra, 186.0, 40.0), "完全相同").into_element(),
                label((10.0, 119.0 + extra, 56.0, 10.0), "二进制：").into_element(),
                label((13.0, 148.0 + extra, 56.0, 10.0), "总计：").into_element(),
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
    settings.recycle = plain.recycle;
    settings.confirm_copy = plain.confirm_copy;
    settings.confirm_move = plain.confirm_move;
}
