//! 文件夹对比的画面：各侧路径、进度、条目列表和状态栏。

use nmerge_core::{Item, Side, Status};
use nsh_base::{
    button, data_table,
    data_table::{
        DataTableAlign, DataTableApi, DataTableCell, DataTableClasses, DataTableColumn, DataTableColumnMove, DataTableColumnPress, DataTableContextMenu, DataTableEvent,
        DataTablePress, DataTableRows, DataTableSelection, DataTableSort, DataTableSortDirection,
    },
    input,
};
use nsh_core::{access::file_url_path, element::{Renderer, desktop::popup_menu}, prelude::*};

use super::{Folder, FolderCommand, Running, columns, menu};
use crate::{
    app::Doc,
    command::Command,
    path_menu::path_menu,
    status::{cell, divider, press, row},
    store::side_name,
    ui::{
        icons::{Icon, Mark},
        theme,
        tool_button::ToolSize,
    },
};
use nmerge_core::lang::{fill, tr};

pub fn folder_view(folder: Folder) -> impl IntoElement {
    let shared = folder.app.shared;
    view()
        .flex_1()
        .min_h(px(0.0))
        .on_file_drop(move |e: &FileDropEvent| {
            folder.app.dropped(e.uris.iter().filter_map(|u| file_url_path(u)).collect());
        })
        .child(view().flex_row().children(folder.sides().iter().map(|&s| root_path(folder, s).into_element())))
        .child(when(move || folder.running.with(|r| r.is_some()), move || progress(folder)))
        .child(when(move || shared.folder.with(|s| s.filter_bar), move || super::filter::bar(folder)))
        .child(list(folder))
        .child(when(move || shared.view.with(|v| v.status_bar), move || status(folder)))
}

/// 一侧的根文件夹路径。
fn root_path(folder: Folder, side: Side) -> impl IntoElement {
    button()
        .accessibility_label(move || Some(SharedString::from(fill!("{0}文件夹：{1}", [side_name(side), folder.shown_title(side)]))))
        .on_press(move || folder.pick_root(side))
        .flex_1()
        .min_w(px(0.0))
        .h(px(22.0))
        .px_1()
        .justify_center()
        .bg(theme::INACTIVE_HEADER)
        .border_1()
        .border_color(theme::LINE)
        .on_context_menu(move |_: &ContextMenuEvent| {
            path_menu(folder.app, side, |doc| matches!(doc, Doc::Folder(f) if *f == folder));
        })
        .child(cell(move || SharedString::from(folder.shown_title(side))))
}

/// 比较时的进度条：位置照 WinMerge 的进度面板，停止、暂停和继续在右边。
fn progress(folder: Folder) -> impl IntoElement {
    let running = move || folder.running.get().unwrap_or_default();
    let words = move |f: fn(&Running) -> String| cell(move || SharedString::from(f(&running())));
    let done = move || {
        let r = running();
        if r.total == 0 { 0.0 } else { r.done as f32 / r.total as f32 }
    };
    let tool = |title: &'static str, on_press: Box<dyn Fn()>| {
        button()
            .w(px(84.0))
            .h(px(22.0))
            .items_center()
            .justify_center()
            .bg(theme::BUTTON)
            .border_1()
            .border_color(theme::BOX)
            .hover(|s| s.bg(theme::CHROME_HOVER))
            .on_press(on_press)
            .child(cell(move || SharedString::from(tr(title))))
    };
    view()
        .px_2()
        .py_1()
        .gap(px(4.0))
        .bg(theme::CHROME)
        .border_b_1()
        .border_color(theme::LINE)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(16.0))
                .child(words(|r| fill!("条目总计：{0}", [r.total])))
                .child(words(|r| fill!("已比较条目：{0}", [r.done])))
                .child(words(|r| fill!("{0} 条目/秒", [r.per_second])))
                .child(words(|r| super::shown_path(&r.current)).flex_1())
                .child(dynamic(move || {
                    let paused = folder.running.with(|r| r.as_ref().is_some_and(|r| r.paused));
                    let title = if paused { "继续" } else { "暂停" };
                    tool(title, Box::new(move || folder.pause(!paused)))
                }))
                .child(tool("停止", Box::new(move || folder.stop()))),
        )
        .child(
            view()
                .flex_row()
                .h(px(10.0))
                .bg(theme::EDITOR)
                .border_1()
                .border_color(theme::BOX)
                .child(view().flex_1().flex_grow(done).bg(rgb(0x06b025)))
                .child(view().flex_1().flex_grow(move || 1.0 - done())),
        )
}

pub fn mark(item: &Item) -> Mark {
    match item.status {
        Status::Identical => Mark::Same,
        Status::Different => Mark::Different,
        Status::Only(Side::Left) => Mark::Left,
        Status::Only(Side::Middle) => Mark::Middle,
        Status::Only(Side::Right) => Mark::Right,
        Status::Missing(side) => Mark::Missing(side),
        Status::Skipped | Status::Aborted => Mark::Skipped,
        Status::Pending => Mark::Pending,
        Status::Failed(_) => Mark::Failed,
    }
}

fn list(folder: Folder) -> impl IntoElement {
    let shared = folder.app.shared;
    // 现在显示的列，按次序。
    let shown = computed(move || {
        shared.folder.with(|s| s.shown_columns(folder.three).iter().map(|c| c.key).collect::<Vec<_>>())
    });
    let name = Renderer::new(move |cell: &DataTableCell| name_cell(folder, cell.row as usize));
    let table_columns = move || -> Vec<DataTableColumn> {
        // 拖动列宽时表格自己记着，不用每一步都换一遍列。
        let widths = shared.folder.with_untracked(|s| s.widths.clone());
        shown.with(|shown| {
            shown
                .iter()
                .filter_map(|key| columns::find(key))
                .map(|c| {
                    let mut column = DataTableColumn::default();
                    column.key = c.key.into();
                    column.title = Some(c.title().into());
                    column.width = Some(px(widths.get(c.key).copied().unwrap_or(c.width)));
                    column.align = if c.right { DataTableAlign::End } else { DataTableAlign::Start };
                    column.sortable = true;
                    if c.kind == columns::Kind::Name {
                        column.render_cell = Some(name.clone());
                        column.fit_padding = Some(px(56.0));
                    }
                    column
                })
                .collect()
        })
    };
    let data = move || {
        let (result, rows, roots) = (folder.result.get(), folder.rows.get(), folder.root_names());
        shown.with(|shown| {
            let columns = shown.iter().filter_map(|key| columns::find(key));
            columns.fold(DataTableRows::new(rows.len()), |data, c| {
                // 结果和行分别更新，中间可能差一拍。
                let items = rows.iter().filter_map(|&i| result.items.get(i));
                data.texts(c.key, items.map(|item| columns::cell(c.kind, item, &roots)))
            })
        })
    };
    let row_classes = move || -> Vec<SharedString> {
        let (result, rows) = (folder.result.get(), folder.rows.get());
        folder.selected.with(|selected| {
            let class = |i: &usize| match result.items.get(*i).map(|i| &i.status) {
                _ if selected.contains(i) => "bg-[#cce8ff] dark:bg-[#2c4a66]",
                Some(Status::Different) => "bg-[#fff6cc] dark:bg-[#45401f]",
                Some(Status::Only(_) | Status::Missing(_)) => "bg-[#ececec] dark:bg-[#333333]",
                Some(Status::Failed(_)) => "bg-[#ffdede] dark:bg-[#5a2c2c]",
                Some(Status::Skipped | Status::Aborted) => "opacity-60",
                _ => "",
            };
            rows.iter().map(|i| class(i).into()).collect()
        })
    };
    let sort = move || {
        shared.folder.with(|s| s.sort).map(|(key, ascending)| {
            let mut sort = DataTableSort::default();
            sort.key = key.into();
            sort.direction = if ascending { DataTableSortDirection::Ascending } else { DataTableSortDirection::Descending };
            sort
        })
    };
    data_table()
        .component_ref(&folder.table)
        .accessibility_label(crate::lang::spoken("比较结果"))
        .columns(table_columns)
        .data(data)
        .row_classes(row_classes)
        .sort(sort)
        .row_height(move || px((shared.view.with(|v| v.font_size()) * 1.6).round().max(18.0)))
        .header_height(px(22.0))
        .font_size(move || px(shared.view.with(|v| v.font_size()) - 1.0))
        .column_selectable(false)
        .select_on_modifier_press(false)
        .loop_selection(false)
        .classes(classes())
        .on_selection_change(move |s: &Option<DataTableSelection>| {
            if let Some(item) = s.and_then(|s| s.row).and_then(|r| folder.item_at(r as usize)) {
                folder.select(item);
            }
        })
        .on_row_press(move |p: &DataTablePress| {
            let Some(item) = folder.item_at(p.row as usize) else { return };
            let add = if cfg!(target_os = "macos") { p.platform } else { p.control };
            if p.shift {
                folder.select_to(item);
            } else if add {
                folder.toggle(item);
            } else {
                folder.select(item);
                if p.clicks == 2 {
                    folder.open_item(item);
                }
            }
        })
        .on_context_menu(move |m: &DataTableContextMenu| {
            let Some(item) = m.row.and_then(|r| folder.item_at(r as usize)) else {
                let _ = popup_menu(menu::header_context(folder));
                return;
            };
            if !folder.selected.with_untracked(|s| s.contains(&item)) {
                folder.select(item);
                folder.follow();
            }
            spawn(async move {
                let _ = popup_menu(menu::context(folder)).await;
                if let Some(api) = folder.table.api::<DataTableApi>() {
                    api.clear_menu_target();
                }
            });
        })
        // 点标题或标题里的箭头都是排序：先升序，再点反过来。
        .on_column_press(move |p: &DataTableColumnPress| {
            let key = shown.with_untracked(|s| s.get(p.column as usize).copied());
            sort_by(folder, key);
        })
        .on_sort_change(move |sort: &Option<DataTableSort>| {
            // 第三次点时表格给的是“不排序”，这时仍按原来那一列。
            let key = sort.as_ref().and_then(|s| columns::find(&s.key)).map(|c| c.key);
            sort_by(folder, key.or(shared.folder.with_untracked(|s| s.sort).map(|s| s.0)));
        })
        .on_column_resize(move |e: &DataTableEvent| {
            let DataTableEvent::ColumnResize(key, width) = e else { return };
            if let Some(c) = columns::find(key) {
                shared.folder.update(|s| {
                    s.widths.insert(c.key, width.0.round());
                });
            }
        })
        .on_column_move(move |moved: &DataTableColumnMove| {
            shared.folder.update(|s| {
                let mut order: Vec<_> = moved.order.iter().filter_map(|k| columns::find(k)).map(|c| (c.key, true)).collect();
                order.extend(s.columns(folder.three).iter().filter(|(_, on)| !on));
                s.columns[usize::from(folder.three)] = order;
            });
        })
        .flex_1()
        .min_h(px(0.0))
        .bg(theme::EDITOR)
}

fn sort_by(folder: Folder, key: Option<&'static str>) {
    let Some(key) = key else { return };
    folder.app.shared.folder.update(|s| {
        s.sort = Some((key, !matches!(s.sort, Some((now, true)) if now == key)));
    });
    folder.follow();
}

fn classes() -> DataTableClasses {
    let mut classes = DataTableClasses::default();
    classes.header = Some("bg-[#f7f7f7] dark:bg-[#2b2b2b] border-b border-[#d0d0d0] dark:border-[#454545]".into());
    classes.header_cell = Some("px-1 text-xs text-black dark:text-[#e4e4e4] border-r border-[#d8d8d8] dark:border-[#454545]".into());
    classes.cell = Some("px-1 text-black dark:text-[#e4e4e4]".into());
    // 选中的行由 `row_classes` 画，可以有好几行；表格自己的选中只标出键盘在哪一行。
    classes.row_selected = Some("border-y border-[#6aa9d8] dark:border-[#3a96dd]".into());
    // 只有排序的那一列看得见箭头。
    classes.sort_indicator = Some("w-4 h-4 text-[#404040] dark:text-[#c0c0c0]".into());
    classes.sort_ascending = Some("opacity-0 selected:opacity-100".into());
    classes.sort_descending = Some("opacity-0 selected:opacity-100".into());
    classes
}

/// 第一列：缩进、展开按钮、图标和名字。改名时名字换成输入框。
fn name_cell(folder: Folder, row: usize) -> impl IntoElement {
    let settings = folder.app.shared.folder;
    let item = computed(move || {
        let index = folder.rows.with(|r| r.get(row).copied())?;
        let result = folder.result.get();
        let item = result.items.get(index)?;
        let tree = settings.with(|s| s.tree);
        // 里面有东西才能展开。
        let opens = tree && item.is_folder && result.items.get(index + 1).is_some_and(|next| next.parent == Some(index));
        let icon = Icon::Entry { folder: item.is_folder, mark: mark(item) };
        Some((index, item.name().to_owned(), if tree { item.depth } else { 0 }, opens, icon))
    });
    dynamic(move || {
        let Some((index, name, depth, opens, icon)) = item.get() else { return view().into_element() };
        let open = folder.is_expanded(index);
        let expander: AnyElement = if opens {
            button()
                .accessibility_label(if open { tr("收起") } else { tr("展开") })
                .size(px(11.0))
                .mx(px(3.0))
                .items_center()
                .justify_center()
                .bg(theme::EDITOR)
                .border_1()
                .border_color(theme::BOX)
                .on_press(move || {
                    folder.select(index);
                    folder.fold(index, !open);
                })
                .child(view().absolute().left(px(2.0)).top(px(4.0)).w(px(5.0)).h(px(1.0)).bg(theme::TEXT))
                .children((!open).then(|| view().absolute().left(px(4.0)).top(px(2.0)).w(px(1.0)).h(px(5.0)).bg(theme::TEXT)))
                .into_element()
        } else {
            view().w(px(17.0)).into_element()
        };
        let label: AnyElement = if folder.renaming.get() == Some(index) {
            rename_field(folder, name).into_element()
        } else {
            let size = move || px(folder.app.shared.view.with(|v| v.font_size()) - 1.0);
            text(name).text_size(size).text_color(theme::TEXT).number_of_lines(1).flex_1().into_element()
        };
        view()
            .flex_1()
            .flex_row()
            .items_center()
            .pl(px(depth as f32 * 16.0))
            .child(expander)
            .child(svg(icon.source()).size(ToolSize::Small.icon()).mr(px(4.0)))
            .child(label)
            .into_element()
    })
}

fn rename_field(folder: Folder, name: String) -> impl IntoElement {
    let value = signal(name);
    on_key_with("escape", KeyOptions { over_focused: true.into(), ..KeyOptions::default() }, move |_| {
        folder.renaming.set(None);
        folder.focus();
    });
    input()
        .label(move || tr("新的名字"))
        .value(move || value.get())
        .on_change(move |v: &str| value.set(v.to_owned()))
        .on_submit(move |_: &str| folder.finish_rename(&value.get_untracked()))
        .on_blur(move || folder.finish_rename(&value.get_untracked()))
        .auto_focus(true)
        .select_text_on_focus(true)
        .flex_1()
        .px(px(2.0))
        .bg(theme::EDITOR)
        .border_1()
        .border_color(theme::SELECTION)
        .text_size(theme::UI_TEXT)
        .text_color(theme::TEXT)
}

/// 状态栏：消息、过滤器、比较方法、差异位置和各侧只读。
fn status(folder: Folder) -> impl IntoElement {
    let shared = folder.app.shared;
    let message = move || {
        // 与 WinMerge 相同：选了几个时显示个数，否则显示上一次操作的消息。
        let n = folder.counts.get().selected;
        if n > 1 { SharedString::from(fill!("已选 {n} 个条目", n)) } else if folder.message.with(|m| m.is_empty()) { tr("就绪").into() } else { folder.message.get() }
    };
    let place = move || {
        let total = folder.rows.with(|r| r.len());
        let at = folder.lead.get().and_then(|i| folder.rows.with(|r| r.iter().position(|&x| x == i)));
        SharedString::from(match at {
            Some(row) => fill!("第 {0} 项，共 {total} 项", total, [row + 1]),
            None => fill!("共 {total} 项", total),
        })
    };
    let locked = move |side: Side| {
        let text = move || if folder.read_only[side.index()].get() { fill!("{0}只读", [side_name(side)]) } else { String::new() };
        let label = match side {
            Side::Left => "左侧只读",
            Side::Right => "右侧只读",
            Side::Middle => "中间只读",
        };
        press(label, cell(move || SharedString::from(text())).w(px(56.0)), move || Command::ReadOnly(side).run(folder.app))
    };
    row()
        .child(cell(message).flex_1())
        .child(divider())
        .child(press("过滤器", cell(move || SharedString::from(shared.folder.with(|s| s.filter.clone()))), move || {
            Command::Folder(FolderCommand::Filters).run(folder.app);
        }))
        .child(divider())
        .child(cell(move || shared.folder.with(|s| s.method_name())))
        .child(divider())
        .child(cell(place))
        .children(folder.sides().iter().flat_map(|&s| [divider().into_element(), locked(s).into_element()]))
}
