//! nmerge：对标 WinMerge 的文件和文件夹对比工具。界面用 NSH，对比引擎在 `nmerge-core`。

use std::{cell::{Cell, RefCell}, rc::Rc};

use nsh_core::{desktop::{QuitMode, WindowAttributes, WindowMode}, element::desktop::{current_window, WindowRef, on_reopen, set_quit_mode, window}, prelude::*};

mod app;
mod binary;
mod codepage;
mod command;
mod detail;
mod dialogs;
pub mod explorer;
mod files;
mod filter_bar;
mod filter_files;
mod folder;
mod frames;
pub mod general;
mod history;
mod image;
mod keys;
mod launch;
mod line_filter;
mod location;
mod log;
mod menu;
mod menu_bar;
mod merge_result;
mod output;
mod outside;
mod pane;
mod plugins;
mod path_menu;
mod project;
pub mod lang;
mod ruler;
mod scroll;
mod search;
mod rules;
pub mod settings;
#[cfg(windows)]
mod shell_menu;
mod status;
mod split;
mod store;
mod table;
mod tabs;
mod toolbar;
mod ui;
mod web;

use app::{App as State, Doc};
use store::Store;

#[native_module("nmerge/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

/// 命令行里的参数和文件，见 [`launch`]。
fn launch_files() -> Vec<String> {
    std::env::args_os().skip(1).filter_map(|a| a.into_string().ok()).collect()
}

#[component]
pub fn App() -> impl IntoElement {
    workspace().files(launch_files())
}

#[derive(Clone, PartialEq, Props)]
pub struct WorkspaceProps {
    /// 命令行：参数，和启动时打开的文件，从左到右。
    pub files: Prop<Vec<String>>,
}

/// 主窗口。
#[component]
pub fn Workspace(props: WorkspaceProps) -> impl IntoElement {
    let launch = launch::Launch::parse(props.files.get_untracked());
    let (minimized, mode) = (launch.minimized, if launch.maximized { WindowMode::Maximized } else { WindowMode::Normal });
    let minimized = Cell::new(minimized);
    if launch.has_work() {
        // macOS 上也关窗口就退出，等着结果的程序（比如 Git）才能接着走。
        set_quit_mode(QuitMode::LastWindowClosed);
    }
    let app = State::new(launch.fresh, launch.settings.clone());
    app.launch(launch);
    general::listen(app);
    command::ask_before_quitting(app);
    menu::install(app);
    let main = Rc::new(RefCell::new(None::<WindowRef>));
    let front = main.clone();
    // 点 macOS 的 Dock 图标。窗口关着就重新打开，不然系统只会把程序切到前面。
    on_reopen(move || {
        if app.shown.get_untracked() {
            front.borrow().iter().for_each(WindowRef::focus);
        } else {
            app.shown.set(true);
        }
    });
    window()
        .id("main")
        .open(app.shown)
        .on_open_change(move |change| {
            if !change.open {
                app.put_away();
            }
        })
        .default_size(size(px(1100.0), px(720.0)))
        .default_mode(mode)
        .attributes(move || {
            let mut attributes = WindowAttributes::default();
            attributes.title = Some(match app.tab() {
                Some(tab) => format!("{} - nmerge", tab.title()),
                None => "nmerge".to_owned(),
            });
            // 有没保存的修改时先问，见 `close_window`。
            attributes.close_on_press = Some(false);
            attributes
        })
        .on_close_press(move |_| command::close_window(app))
        .content(move || {
            main.replace(Some(current_window()));
            if minimized.replace(false) {
                current_window().minimize();
            }
            if app.opens_with_dialog() {
                app.start(async move { dialogs::open(app) });
            }
            current_window().on_focus_change(move |focused| {
                if focused {
                    app.returned();
                }
            });
            content(app)
        })
}

fn content(app: State) -> impl IntoElement {
    command::bind_shortcuts(app);
    view()
        .flex_1()
        .bg(ui::theme::CHROME)
        .child(when(move || app.shared.view.with(|v| v.menu_bar), move || menu_bar::menu_bar(app)))
        .child(toolbar::toolbar(app))
        .child(when(move || app.shared.view.with(|v| v.tab_bar) && app.tab().is_some(), move || tabs::tab_bar(app)))
        .child(frames::frames(app, |tab| match tab.doc {
            Doc::Text(store) => text_view(store).into_element(),
            Doc::Folder(folder) => folder::folder_view(folder).into_element(),
            Doc::Image(images) => image::image_view(images).into_element(),
            Doc::Binary(binaries) => binary::binary_view(binaries).into_element(),
            Doc::Web(pages) => web::web_view(pages).into_element(),
        }))
        .child(when(move || app.tab().is_none(), move || tabs::empty(app)))
        .child(when(move || app.shared.view.with(|v| v.output_pane), move || log::log_pane(app)))
}

/// 双栏或三栏文本对比。
fn text_view(store: Store) -> impl IntoElement {
    let shows = move |f: fn(&store::ViewOptions) -> bool| move || store.view.with(f);
    view()
        .flex_1()
        .min_h(px(0.0))
        .child(when(shows(|v| v.filter_bar), move || line_filter::bar(store)))
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .flex_row()
                .child(when(shows(|v| v.location_pane), move || location::location_pane(store)))
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .child(
                            view()
                                .flex_1()
                                .min_h(px(0.0))
                                .style_when(shows(|v| !v.stacked), |s| s.flex_row())
                                .on_layout(move |b: &Bounds<Points>| store.panes_length.set(pane::length(store.app, b)))
                                .children(pane::columns(store, move || store.panes_length.get_untracked(), move |side| {
                                    view()
                                        .flex_1()
                                        .flex_grow(move || pane::share(store, side))
                                        .min_w(px(0.0))
                                        .min_h(px(0.0))
                                        .child(pane::pane(store, side))
                                        .child(when(shows(|v| v.status_bar), move || status::pane_status(store, side)))
                                })),
                        )
                        .child(when(move || store.split.get(), move || split::below(store)))
                        .child(when(shows(|v| v.diff_pane), move || detail::diff_pane(store)))
                        // 只是藏起来的话，窗格里的撤销记录还要留着。
                        .child(dynamic(move || match store.session.get() {
                            Some(session) => view()
                                .style_when(move || !store.view.with(|v| v.result_pane), |s| s.hidden())
                                .child(merge_result::result_pane(store, session))
                                .into_element(),
                            None => view().into_element(),
                        })),
                ),
        )
        .child(when(shows(|v| v.status_bar), move || status::main_status(store)))
}
