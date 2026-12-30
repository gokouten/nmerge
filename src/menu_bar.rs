//! 自己画的菜单栏，用在 Windows 和 Linux 上。

use nsh_base::{menu, menu_item, menu_separator, submenu, toolbar};
use nsh_core::{
    desktop::{MenuRole, Shortcut},
    element::{AnyElement, desktop::perform_menu_role, os},
    platform::Os,
    prelude::*,
};

use crate::{
    app::{App, Doc},
    command::Command,
    menu::{Entry, Row, bar, entries},
};
use nmerge_core::lang::tr;

/// Windows 和 Linux 的菜单栏自己画。
///
/// NSH 0.11.0 在 Windows 上也能设系统的菜单栏，但它的窗口没有 GDI 画面，那一条只占
/// 地方、画不出来，会透出后面的窗口，所以不用。
pub fn menu_bar(app: App) -> impl IntoElement {
    if os() == Os::MacOs {
        return view().into_element();
    }
    let titles = move || -> Vec<&'static str> {
        bar(app).iter().filter_map(|r| if let Row::More(title, _) = r { Some(*title) } else { None }).collect()
    };
    toolbar()
        .accessibility_label(move || Some(SharedString::from(tr("菜单栏"))))
        .h(px(22.0))
        .flex_row()
        .child(each(titles, |t| *t, move |title, _| {
            let title = title.get_untracked();
            let rows = move || {
                let rows = bar(app).into_iter().find_map(|r| match r {
                    Row::More(t, rows) if t == title => Some(rows),
                    _ => None,
                });
                drawn(entries(rows.unwrap_or_default(), app), app)
            };
            menu()
                .popup_class("min-w-56 bg-[#f9f9f9] dark:bg-[#2f2f2f] border border-[#cccccc] dark:border-[#555555] py-0.5 shadow-md")
                .trigger(
                    view()
                        .app_class("px-2 h-[22px] justify-center text-xs text-black dark:text-[#e4e4e4] hover:bg-[#d8e6f2] dark:hover:bg-[#3a4654] aria-expanded:bg-[#c0dcf3] dark:aria-expanded:bg-[#2f5276]")
                        .child(text(move || tr(title))),
                )
                .child(dynamic(rows))
        }))
        .into_element()
}

const ITEM: &str = "px-2 h-[22px] flex-row items-center text-xs text-black dark:text-[#e4e4e4] hover:bg-[#d8e6f2] dark:hover:bg-[#3a4654] focus:bg-[#d8e6f2] dark:focus:bg-[#3a4654] disabled:opacity-40";

/// 自己画的一级菜单。
fn drawn(entries: Vec<Entry>, app: App) -> Vec<AnyElement> {
    // 有一项能打勾时，每一项前面都留出勾的位置。
    let checkable = entries.iter().any(|e| matches!(e, Entry::Item(_, Some(c)) if c.checked(app).is_some()));
    let line = move |label: String, on: bool, end: Option<String>| {
        view()
            .flex_row()
            .items_center()
            .flex_1()
            .when(checkable, |v| v.child(text(if on { "✓" } else { "" }).app_class("text-xs text-black dark:text-[#e4e4e4] w-4")))
            .child(text(label).flex_1())
            .when_some(end, |v, end| v.child(text(end).app_class("text-xs text-black dark:text-[#e4e4e4] pl-6")))
    };
    let item = |entry| match entry {
        Entry::Line => menu_separator().app_class("my-0.5 h-px bg-[#d7d7d7] dark:bg-[#4a4a4a]").into_element(),
        Entry::More(label, rows) => submenu()
            .trigger(view().app_class(ITEM).child(line(label.to_owned(), false, Some("›".to_owned()))))
            .child(drawn(rows, app))
            .into_element(),
        Entry::Item(label, command) => {
            let keys = command.and_then(|c| c.shortcut(app)).and_then(|k| Shortcut::parse(&k, false).ok());
            let checked = command.and_then(|c| c.checked(app));
            menu_item()
                .app_class(ITEM)
                .disabled(!command.is_some_and(|c| c.enabled(app)))
                .checked(checked)
                .on_select(move || match command {
                    // 作用在有焦点的那一处，可能是输入框。
                    Some(Command::Copy) => perform_menu_role(MenuRole::Copy),
                    Some(Command::SelectAll) if !matches!(app.doc(), Some(Doc::Folder(_))) => perform_menu_role(MenuRole::SelectAll),
                    Some(command) => command.run(app),
                    None => {}
                })
                .child(line(label, checked == Some(true), keys.map(|k| k.label_for(os()))))
                .into_element()
        }
    };
    entries.into_iter().map(item).collect()
}
