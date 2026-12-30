//! 选择要比较的两个或三个文件，或两个或三个文件夹。

use std::path::{Path, PathBuf};

use nmerge_core::{Choice, Choices, PluginKind, Project};
use nsh_base::button;
use nsh_core::{desktop::WindowFrame, element::desktop::{MenuItem, current_window, popup_menu}, element::os, keymap::When, platform::Os, prelude::*};

use super::choose_plugin;
use crate::{
    app::{App, Doc},
    general::{Complete, completions},
    web::is_url,
    ui::{form::{X, Y, candidates, check, close, drop_button, field, group, label, open_dialog, push, typed_field, words}, theme},
};
use nmerge_core::lang::{fill, tr};

/// 三组的标题。填两个时是左、右，填三个时是左、中、右。
const GROUPS: [&str; 3] = ["第一个", "第二个", "第三个（可以不填）"];
const FIELDS: [&str; 3] = ["第一个路径", "第二个路径", "第三个路径"];

const PLUGINS: [(PluginKind, &str); 3] = [(PluginKind::Unpack, "解包插件"), (PluginKind::Prediff, "预比较插件"), (PluginKind::Align, "对齐插件")];

/// 填了的路径。第三个可以空着。
fn given(paths: &[String; 3]) -> &[String] {
    if paths[2].trim().is_empty() { &paths[..2] } else { paths }
}

/// 这些路径能不能比较；不能时说明原因。
fn verdict(paths: &[String; 3]) -> Result<&'static str, &'static str> {
    let mut folders = 0;
    let paths = given(paths);
    // 网址和网页文件可以放在一起。
    let web = |p: &String| is_url(p);
    if paths.iter().any(web) {
        return if paths.iter().all(|p| web(p) || Path::new(p.trim()).is_file()) { Ok(tr("网页已选好")) } else { Err(tr("网址只能和网址或网页文件比较")) };
    }
    for (path, wrong) in paths.iter().zip([tr("第一个路径不对"), tr("第二个路径不对"), tr("第三个路径不对")]) {
        let path = Path::new(path.trim());
        if path.as_os_str().is_empty() || !path.exists() {
            return Err(wrong);
        }
        folders += usize::from(path.is_dir());
    }
    match folders {
        0 => Ok(tr("文件已选好")),
        n if n == paths.len() => Ok(tr("文件夹已选好")),
        _ => Err(tr("文件和文件夹不能互相比较")),
    }
}

/// 候选最多几个，正好不超出对话框。
const MOST: usize = 9;

/// 输入框下面的候选：哪个输入框，有哪些，用键盘选到第几个。
#[derive(Clone, PartialEq, Default)]
struct Hints {
    field: usize,
    all: Vec<String>,
    at: Option<usize>,
}

/// 第 `i` 个输入框以前用过的路径，最近的在前；`typed` 不空时只要含有它的。
fn used(app: App, i: usize, typed: &str) -> Vec<String> {
    let typed = typed.to_lowercase();
    let mut all: Vec<String> = Vec::new();
    app.shared.recent.with_untracked(|recent| {
        // 输入时不分是第几个用过的，点开列表时先给同一个输入框的。
        let same = recent.iter().filter_map(|paths| paths.get(i));
        for path in same.chain(recent.iter().flatten()) {
            if path.to_lowercase().contains(&typed) && *path != typed && !all.contains(path) {
                all.push(path.clone());
            }
        }
    });
    all.truncate(MOST);
    all
}

/// 最近的比较，新的在前。
fn recent_list(app: App, pick: impl Fn(usize, u32) + Copy + 'static) -> impl IntoElement {
    let line = move |(i, paths): (usize, &Vec<String>)| {
        let name = |p: &String| Path::new(p).file_name().map_or_else(|| p.clone(), |n| n.to_string_lossy().into_owned());
        let names = paths.iter().map(name).collect::<Vec<_>>().join(" - ");
        view()
            .role(AccessibilityRole::Button)
            .flex_row()
            .items_center()
            .px(px(3.0))
            .h(px(18.0))
            .hover(|s| s.bg(theme::CHROME_HOVER))
            .on_press(move |p: &PressEvent| pick(i, p.clicks))
            .child(words(names).number_of_lines(1).w(px(190.0)))
            .child(words(paths.join(" - ")).number_of_lines(1).flex_1())
            .into_element()
    };
    let lines = move || {
        let lines = app.shared.recent.with(|r| r.iter().enumerate().map(line).collect::<Vec<_>>());
        view().children(if lines.is_empty() { vec![words(tr("还没有比较过")).into_element()] } else { lines })
    };
    view()
        .absolute()
        .left(px(6.0 * X))
        .top(px(HEIGHT * Y))
        .w(px(454.0 * X))
        .h(px((MORE - 6.0) * Y))
        .bg(theme::EDITOR)
        .border_1()
        .border_color(theme::BOX)
        .child(scroll().flex_1().child(dynamic(lines)))
}

/// 对话框的高度，和下面“最近的比较”多出来的。
const HEIGHT: f32 = 242.0;
const MORE: f32 = 86.0;

pub fn open(app: App) {
    let general = app.shared.general;
    let height = if general.with_untracked(|g| g.show_recent) { HEIGHT + MORE } else { HEIGHT };
    open_dialog("open", "选择要比较的内容", (466.0, height), move || {
        // 先填上正在比较的几个。
        let now = untracked(|| app.doc().map_or_else(Vec::new, |d| d.files()));
        let shown = |(path, read_only): (Option<PathBuf>, bool)| (path.map_or_else(String::new, |p| p.display().to_string()), read_only);
        let mut now: Vec<(String, bool)> = now.into_iter().map(shown).collect();
        now.resize(3, Default::default());
        let read_only: [Signal<bool>; 3] = std::array::from_fn(|i| signal(now[i].1));
        let paths: [Signal<String>; 3] = std::array::from_fn(|i| signal(now[i].0.clone()));
        let settings = app.shared.folder;
        // 各种插件的流水线，空的看设置。
        let before = untracked(|| match app.doc() {
            Some(Doc::Text(store)) => store.choices.get(),
            _ => Choices::default(),
        });
        let pipelines = PLUGINS.map(|(kind, _)| signal(if let Choice::Use(p) = before.of(kind) { p.clone() } else { String::new() }));
        let tab = signal(0_usize);
        let filter = signal(settings.with_untracked(|s| s.filter.clone()));
        let subfolders = signal(settings.with_untracked(|s| s.include_subfolders));
        let browse = move |i: usize, folder: bool| {
            move || {
                spawn(async move {
                    let dialog = file_dialog().title(fill!("选择{0}", [if folder { tr("文件夹") } else { tr("文件") }]));
                    let picked = if folder { dialog.open_folder().await } else { dialog.open_file().await };
                    if let Ok(Some(path)) = picked {
                        paths[i].set(path.display().to_string());
                    }
                });
            }
        };
        // 设置里不要边输入边检查时，等按了“比较”再说。
        let pressed = signal(false);
        let judged = move || verdict(&paths.map(|p| p.get()));
        let hints = signal(Hints::default());
        let ask = stored(0_u32);
        let hint = move |i: usize, typed: &str| {
            ask.replace(ask.get() + 1);
            let mine = ask.get();
            match general.with_untracked(|g| g.complete) {
                Complete::Nothing => {}
                Complete::Recent if typed.is_empty() => hints.set(Hints::default()),
                Complete::Recent => hints.set(Hints { field: i, all: used(app, i, typed), at: None }),
                Complete::Files => {
                    let typed = typed.to_owned();
                    spawn(async move {
                        let all = blocking(move || completions(&typed, MOST)).await.unwrap_or_default();
                        // 又输入了别的，这份就不用了。
                        if ask.get() == mine {
                            hints.set(Hints { field: i, all, at: None });
                        }
                    });
                }
            }
        };
        let hide = move || {
            ask.replace(ask.get() + 1);
            hints.set(Hints::default());
        };
        let take = move |path: String| {
            paths[hints.with_untracked(|h| h.field)].set(path);
            hide();
        };
        let showing = move || hints.with(|h| !h.all.is_empty());
        let step = move |down: bool| {
            hints.update(|h| {
                let last = h.all.len() - 1;
                h.at = match h.at {
                    None => Some(if down { 0 } else { last }),
                    Some(i) if down => (i < last).then_some(i + 1),
                    Some(i) => i.checked_sub(1),
                };
            });
        };
        let status = move || match judged() {
            _ if !general.with(|g| g.verify) && !pressed.get() => "",
            Ok(text) | Err(text) => text,
        };
        let compare = move || {
            if let Some(path) = hints.with_untracked(|h| Some(h.all[h.at?].clone())) {
                return take(path);
            }
            hide();
            pressed.set(true);
            if untracked(judged).is_err() {
                return;
            }
            let typed = paths.map(|p| p.get_untracked());
            let chosen = given(&typed).iter().zip(read_only).map(|(p, lock)| (PathBuf::from(p.trim()), lock.get_untracked()));
            settings.update(|s| {
                let text = filter.get_untracked().trim().to_owned();
                s.filter = if text.is_empty() { "*.*".to_owned() } else { text };
                s.include_subfolders = subfolders.get_untracked();
            });
            let chosen: Vec<_> = chosen.collect();
            let mut choices = Choices::default();
            for ((kind, _), pipeline) in PLUGINS.iter().zip(pipelines) {
                let text = pipeline.get_untracked().trim().to_owned();
                if !text.is_empty() {
                    choices.set(*kind, Choice::Use(text));
                }
            }
            app.choose_for(chosen.iter().map(|c| c.0.as_path()), &choices);
            app.compare(chosen);
            if general.with_untracked(|g| g.close_open) {
                close();
            }
        };
        // 项目按钮：弹出菜单里打开、载入（只填进这个窗口）、保存。
        let project = move || {
            let load = move || {
                spawn(async move {
                    let Some(file) = app.pick_project().await else { return };
                    let Some(first) = app.read_project(file).await.and_then(|p| p.into_iter().next()) else { return };
                    batch(|| {
                        for i in 0..3 {
                            let (path, lock) = first.paths.get(i).cloned().unwrap_or_default();
                            paths[i].set(path.display().to_string());
                            read_only[i].set(lock);
                        }
                        if let Some(text) = first.filter {
                            filter.set(text);
                        }
                        subfolders.set(first.subfolders.unwrap_or(subfolders.get_untracked()));
                    });
                });
            };
            let save = move || {
                let typed = paths.map(|p| p.get_untracked());
                let chosen = given(&typed).iter().zip(read_only).map(|(p, lock)| (PathBuf::from(p.trim()), lock.get_untracked()));
                let project = Project {
                    paths: chosen.collect(),
                    filter: Some(filter.get_untracked().trim().to_owned()),
                    subfolders: Some(subfolders.get_untracked()),
                };
                app.start(app.store_project(project));
            };
            let _ = popup_menu(vec![
                MenuItem::new(tr("打开项目...")).on_select(move || {
                    close();
                    app.open_project();
                }),
                MenuItem::new(tr("载入项目...")).on_select(load),
                MenuItem::new(tr("保存项目...")).disabled(untracked(judged).is_err()).on_select(save),
            ]);
        };
        let swap = move |a: usize, b: usize| {
            move || {
                let (x, y) = (paths[a].get_untracked(), paths[b].get_untracked());
                paths[a].set(y);
                paths[b].set(x);
            }
        };
        // 每组旁边的交换按钮：1 与 2、2 与 3、1 与 3。
        let swaps = [(tr("交换组1与组2"), 0, 1), (tr("交换组2与组3"), 1, 2), (tr("交换组1与组3"), 0, 2)];
        let window = current_window();
        // 勾上时窗口往下长一截，正好放下清单。
        let show_recent = move |on: bool| {
            general.update(|g| g.show_recent = on);
            if let Some(state) = window.state() {
                let content = px(if on { HEIGHT + MORE } else { HEIGHT } * Y);
                // Linux 上设的是里面的高度，别处连标题栏一起算。
                let bar = if os() == Os::Linux { px(0.0) } else { state.bounds.size.height - state.content_bounds.size.height };
                window.set_bounds(WindowFrame { height: Some(content + bar), ..WindowFrame::default() });
            }
        };
        // 点一下填进上面，连点两下就比较。
        let pick_recent = move |i: usize, clicks: u32| {
            let Some(all) = app.shared.recent.with_untracked(|r| r.get(i).cloned()) else { return };
            hide();
            batch(|| {
                for n in 0..3 {
                    paths[n].set(all.get(n).cloned().unwrap_or_default());
                    read_only[n].set(false);
                }
            });
            if clicks == 2 {
                compare();
            }
        };
        let mut all: Vec<AnyElement> = Vec::new();
        for (i, (swap_label, a, b)) in swaps.into_iter().enumerate() {
            let top = 6.0 + 48.0 * i as f32;
            let lock = read_only[i];
            all.extend([
                group((6.0, top, 454.0, 46.0), GROUPS[i]).into_element(),
                typed_field((10.0, top + 12.0, 434.0, 13.0), FIELDS[i], paths[i], i == 0, move |v| hint(i, v), compare).into_element(),
                drop_button((443.0, top + 12.0, 13.0, 13.0), "以前用过的", move || {
                    let open = untracked(showing);
                    hide();
                    if !open {
                        hints.set(Hints { field: i, all: used(app, i, ""), at: None });
                    }
                })
                .into_element(),
                check((16.0, top + 30.0, 100.0, 10.0), "只读", move || lock.get(), move |v| lock.set(v)).into_element(),
                push((120.0, top + 28.0, 80.0, 14.0), swap_label, false, swap(a, b)).into_element(),
                push((306.0, top + 28.0, 73.0, 14.0), "文件夹...", false, browse(i, true)).into_element(),
                push((383.0, top + 28.0, 73.0, 14.0), "浏览...", false, browse(i, false)).into_element(),
            ]);
        }
        all.extend([
            label((10.0, 151.0, 100.0, 12.0), tr("文件夹过滤")).into_element(),
            field((10.0, 163.0, 216.0, 13.0), "过滤器", filter, false, compare).into_element(),
            check((16.0, 180.0, 143.0, 10.0), "包含子目录", move || subfolders.get(), move |v| subfolders.set(v)).into_element(),
            view()
                .absolute()
                .left(px(236.0 * X))
                .top(px(149.0 * Y))
                .flex_row()
                .children((0..3).map(|i| {
                    button()
                        .h(px(12.0 * Y))
                        .px(px(8.0))
                        .justify_center()
                        .border_1()
                        .border_color(theme::LINE)
                        .bg(move || if tab.get() == i { theme::EDITOR } else { theme::CHROME })
                        .on_press(move || tab.set(i))
                        .child(words(tr(PLUGINS[i].1)))
                }))
                .into_element(),
            dynamic(move || field((236.0, 163.0, 144.0, 13.0), "插件流水线", pipelines[tab.get()], false, compare)).into_element(),
            push((383.0, 163.0, 73.0, 13.0), "选择...", false, move || {
                let i = tab.get_untracked();
                let names = paths.iter().filter_map(|p| Some(Path::new(p.get_untracked().trim()).file_name()?.to_string_lossy().into_owned())).collect();
                choose_plugin(app, PLUGINS[i].0, pipelines[i].get_untracked(), names, move |p| pipelines[i].set(p));
            })
            .into_element(),
            label((236.0, 180.0, 220.0, 10.0), tr("只用在文件上，空着时看插件设置")).into_element(),
            push((10.0, 197.0, 100.0, 20.0), "项目 ▾", false, project).into_element(),
            check((116.0, 202.0, 150.0, 10.0), "显示最近的比较", move || general.with(|g| g.show_recent), show_recent).into_element(),
            when(move || general.with(|g| g.show_recent), move || recent_list(app, pick_recent)).into_element(),
            push((316.0, 197.0, 70.0, 20.0), "比较", true, compare).into_element(),
            push((390.0, 197.0, 70.0, 20.0), "取消", false, close).into_element(),
            label((6.0, 224.0, 440.0, 12.0), status).into_element(),
            dynamic(move || {
                let (i, all) = hints.with(|h| (h.field, h.all.clone()));
                if all.is_empty() {
                    return view().into_element();
                }
                for key in ["down", "up"] {
                    on_key_with(key, KeyOptions { when: When::Always, over_focused: true.into(), ..KeyOptions::default() }, move |_| step(key == "down"));
                }
                on_key_with("escape", KeyOptions { over_focused: true.into(), ..KeyOptions::default() }, move |_| hide());
                candidates((10.0, 6.0 + 48.0 * i as f32 + 25.0, 446.0), all, move || hints.with(|h| h.at), take).into_element()
            })
            .into_element(),
        ]);
        view().flex_1().children(all)
    });
}
