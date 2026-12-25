//! 补丁生成器、文件比较报告、文件夹比较报告。

use std::path::PathBuf;

use nmerge_core::Side;
use nsh_base::button;
use nsh_core::{element::{AnyElement, desktop::current_window}, prelude::*};

use crate::{
    app::{App, Doc},
    folder::Folder,
    output::{FORMATS, OutputSettings, REPORTS, ReportStyle},
    store::{SIDES, Store},
    ui::{
        form::{X, Y, check, close, field, group, label, list, open_dialog, push, words},
        theme,
    },
};

type Pair = [Option<PathBuf>; 2];

/// 带白底细框的清单。`chosen` 是标出来的一项，点一项就调用 `pick`。
fn listing(
    (x, y, w, h): (f32, f32, f32, f32),
    lines: Vec<String>,
    chosen: impl Fn() -> Option<usize> + Copy + 'static,
    pick: impl Fn(usize) + Copy + 'static,
) -> impl IntoElement {
    let line = move |(i, line): (usize, String)| {
        button()
            .px(px(3.0))
            .h(px(18.0))
            .justify_center()
            .bg(move || if chosen() == Some(i) { theme::CHROME_PRESSED } else { theme::EDITOR })
            .on_press(move || pick(i))
            .child(words(line).number_of_lines(1))
            .into_element()
    };
    let lines = lines.into_iter().enumerate().map(line).collect::<Vec<AnyElement>>();
    view()
        .absolute()
        .left(px(x * X))
        .top(px(y * Y))
        .w(px(w * X))
        .h(px(h * Y))
        .bg(theme::EDITOR)
        .border_1()
        .border_color(theme::BOX)
        .child(scroll().flex_1().child(view().children(lines)))
}

fn describe([left, right]: &Pair) -> String {
    let name = |p: &Option<PathBuf>| p.as_ref().map_or_else(|| "（没有）".to_owned(), |p| p.display().to_string());
    format!("{}  ↔  {}", name(left), name(right))
}

/// 选文件填进 `value`；`save` 时可以选还不存在的。
fn browse(value: Signal<String>, title: &'static str, save: Option<&'static str>) -> impl Fn() + Copy + 'static {
    move || {
        spawn(async move {
            let picked = match save {
                Some(name) => file_dialog().title(title).file_name(name).save_file().await,
                None => file_dialog().title(title).open_file().await,
            };
            if let Ok(Some(path)) = picked {
                value.set(path.display().to_string());
            }
        });
    }
}

/// 要写进补丁的。
enum Chosen {
    /// 每一对都写。
    All(Vec<Pair>),
    /// 三个文件两两配成的几对，挑一对。
    OneOf(Vec<Pair>),
}

/// 可以生成补丁的几对文件：文件夹对比里选中的，或正在比较的。
fn pairs(app: App) -> Chosen {
    // 一份补丁只说两个文件之间的不同。
    let each = |of: &dyn Fn(Side) -> Option<PathBuf>| {
        let two = [[Side::Left, Side::Middle], [Side::Middle, Side::Right], [Side::Left, Side::Right]];
        Chosen::OneOf(two.map(|pair| pair.map(of)).to_vec())
    };
    untracked(|| match app.doc() {
        Some(Doc::Text(store)) => {
            let path = |s: Side| store.pane(s).document.with(|d| d.path.clone());
            if store.three { each(&path) } else { Chosen::All(vec![SIDES.map(path)]) }
        }
        Some(Doc::Folder(folder)) => match (folder.selected_files(), folder.selected_texts()) {
            (one, texts) if one.len() == 1 && texts[Side::Middle.index()].len() == 1 => {
                let [left, right] = one[0].clone();
                each(&|s| match s {
                    Side::Left => left.clone(),
                    Side::Right => right.clone(),
                    Side::Middle => texts[s.index()].first().cloned(),
                })
            }
            (all, _) => Chosen::All(all),
        },
        Some(Doc::Image(_) | Doc::Binary(_)) | None => Chosen::All(Vec::new()),
    })
}

pub fn patch(app: App) {
    let chosen = pairs(app);
    let unsaved = matches!(untracked(|| app.doc()), Some(Doc::Text(s)) if s.sides().iter().any(|p| s.pane(*p).modified.get_untracked()));
    if unsaved {
        let body = "还有没保存的修改。\n补丁按磁盘上的文件生成，先保存再来。".to_owned();
        return app.start(app.tell("补丁生成器", body));
    }
    let (chosen, pick) = match chosen {
        Chosen::All(all) => (all, false),
        Chosen::OneOf(all) => (all, true),
    };
    open_dialog("patch", "补丁生成器", (340.0, 294.0), move || {
        let output = app.shared.output;
        let draft = signal(output.get_untracked());
        let shown = |pair: &Pair| pair.clone().map(|p| p.map_or_else(String::new, |p| p.display().to_string()));
        let one = match &chosen[..] {
            [pair, ..] if pick => shown(pair),
            [pair] => shown(pair),
            // 选了几对时不能改路径。
            many if many.len() > 1 => [format!("[选中 {} 个文件]", many.len()), format!("[选中 {} 个文件]", many.len())],
            _ => Default::default(),
        };
        let files = one.map(signal);
        let result = signal(String::new());
        let context = signal(draft.with_untracked(|d| d.context).to_string());
        let many = (chosen.len() > 1 && !pick).then(|| chosen.clone());
        let flag = move |y: f32, x: f32, title, get: fn(&OutputSettings) -> bool, set: fn(&mut OutputSettings, bool)| {
            check((x, y, 230.0, 10.0), title, move || draft.with(get), move |v| draft.update(|d| set(d, v))).into_element()
        };
        let picked = signal(pick.then_some(0));
        let choices = stored(chosen.clone());
        let choose_pair = move |i: usize| {
            if pick {
                picked.set(Some(i));
                files.iter().zip(choices.with(|c| shown(&c[i]))).for_each(|(file, path)| file.set(path));
            }
        };
        let window = current_window();
        let go = move || {
            draft.update(|d| d.context = context.get_untracked().trim().parse().unwrap_or(d.context).min(1000));
            let settings = draft.get_untracked();
            output.set(settings.clone());
            let typed = files.map(|f| Some(f.get_untracked().trim().to_owned()).filter(|t| !t.is_empty()).map(PathBuf::from));
            let pairs = many.clone().unwrap_or_else(|| vec![typed]);
            let to = result.get_untracked();
            let window = window.clone();
            app.start(async move {
                if let Some(missing) = pairs.iter().flatten().flatten().find(|p| pairs.len() == 1 && !p.is_file()) {
                    return app.tell("补丁生成器", format!("找不到文件\n{}", missing.display())).await;
                }
                if app.write_patch(pairs, to, settings).await {
                    window.close();
                }
            });
        };
        let swap = move || {
            let [l, r] = files.map(|f| f.get_untracked());
            files[0].set(r);
            files[1].set(l);
        };
        let formats = FORMATS.iter().map(|f| (f.1.to_owned(), f.2.to_owned())).collect();
        let format = move || draft.with(|d| FORMATS.iter().find(|f| f.0 == d.format).map_or("", |f| f.1).to_owned());
        let choose = move |name: &str| draft.update(|d| d.format = FORMATS.iter().find(|f| f.1 == name).map_or(d.format, |f| f.0));
        view().flex_1().children([
            label((7.0, 7.0, 254.0, 10.0), if pick { "挑两个文件写进补丁：" } else { "要写进补丁的文件：" }).into_element(),
            listing((7.0, 18.0, 327.0, 90.0), chosen.iter().map(describe).collect(), move || picked.get(), choose_pair).into_element(),
            label((7.0, 114.0, 36.0, 10.0), "文件 1：").into_element(),
            field((48.0, 111.0, 230.0, 14.0), "文件 1", files[0], false, || {}).into_element(),
            push((283.0, 111.0, 52.0, 14.0), "浏览...", false, browse(files[0], "文件 1", None)).into_element(),
            label((7.0, 131.0, 36.0, 10.0), "文件 2：").into_element(),
            field((48.0, 128.0, 230.0, 14.0), "文件 2", files[1], false, || {}).into_element(),
            push((283.0, 128.0, 52.0, 14.0), "浏览...", false, browse(files[1], "文件 2", None)).into_element(),
            push((283.0, 145.0, 52.0, 14.0), "上下交换", false, swap).into_element(),
            flag(144.0, 48.0, "复制到剪贴板", |d| d.clipboard, |d, v| d.clipboard = v),
            flag(155.0, 48.0, "接在已有文件后面", |d| d.append, |d, v| d.append = v),
            label((7.0, 170.0, 37.0, 10.0), "结果：").into_element(),
            field((48.0, 167.0, 230.0, 14.0), "结果", result, true, go.clone()).into_element(),
            push((283.0, 167.0, 52.0, 14.0), "浏览...", false, browse(result, "结果", Some("changes.patch"))).into_element(),
            group((7.0, 185.0, 142.0, 46.0), "格式").into_element(),
            label((13.0, 197.0, 46.0, 12.0), "样式：").into_element(),
            list((63.0, 196.0, 80.0, 13.0), "样式", formats, format, choose).into_element(),
            label((13.0, 213.0, 46.0, 12.0), "上下文：").into_element(),
            field((63.0, 212.0, 80.0, 13.0), "上下文", context, false, || {}).into_element(),
            flag(238.0, 7.0, "包含命令行", |d| d.command_line, |d, v| d.command_line = v),
            flag(248.0, 7.0, "写好后用编辑器打开", |d| d.edit, |d, v| d.edit = v),
            push((7.0, 274.0, 74.0, 14.0), "默认", false, move || {
                draft.update(|d| {
                    let new = OutputSettings::default();
                    (d.format, d.command_line, d.clipboard, d.append, d.edit) = (new.format, false, false, false, false);
                });
                context.set("0".to_owned());
            })
            .into_element(),
            push((230.0, 274.0, 52.0, 14.0), "确定", true, go.clone()).into_element(),
            push((283.0, 274.0, 52.0, 14.0), "取消", false, close).into_element(),
        ])
    });
}

pub fn report(app: App) {
    match untracked(|| app.doc()) {
        Some(Doc::Text(store)) => file_report(store),
        Some(Doc::Folder(folder)) => folder_report(folder),
        Some(Doc::Image(_) | Doc::Binary(_)) | None => {}
    }
}

fn file_report(store: Store) {
    open_dialog("report", "文件比较报告", (268.0, 216.0), move || {
        let app = store.app;
        let output = app.shared.output;
        let file = signal(String::new());
        let draft = signal(output.get_untracked());
        let window = current_window();
        let go = move || {
            let settings = draft.get_untracked();
            output.set(settings.clone());
            let (to, window) = (file.get_untracked(), window.clone());
            app.start(async move {
                if store.write_report(to, settings).await {
                    window.close();
                }
            });
        };
        let names: Vec<String> = untracked(|| store.sides().iter().map(|s| store.pane(*s).title()).collect());
        view().flex_1().children([
            label((7.0, 7.0, 254.0, 10.0), "包含以下比较：").into_element(),
            listing((7.0, 18.0, 254.0, 90.0), vec![names.join("  ↔  ")], || None, |_| {}).into_element(),
            label((7.0, 114.0, 100.0, 10.0), "报告文件：").into_element(),
            field((7.0, 126.0, 198.0, 14.0), "报告文件", file, true, go.clone()).into_element(),
            push((210.0, 126.0, 51.0, 14.0), "浏览...", false, browse(file, "报告文件", Some("report.html"))).into_element(),
            check((7.0, 144.0, 254.0, 10.0), "复制到剪贴板", move || draft.with(|d| d.report_clipboard), move |v| {
                draft.update(|d| d.report_clipboard = v);
            })
            .into_element(),
            check((7.0, 156.0, 254.0, 10.0), "写好后打开报告", move || draft.with(|d| d.report_open), move |v| {
                draft.update(|d| d.report_open = v);
            })
            .into_element(),
            push((157.0, 194.0, 50.0, 14.0), "确定", true, go.clone()).into_element(),
            push((211.0, 194.0, 50.0, 14.0), "取消", false, close).into_element(),
        ])
    });
}

fn folder_report(folder: Folder) {
    open_dialog("report", "文件夹比较报告", (268.0, 109.0), move || {
        let app = folder.app;
        let output = app.shared.output;
        let file = signal(String::new());
        let draft = signal(output.get_untracked());
        let window = current_window();
        let go = move || {
            let settings = draft.get_untracked();
            output.set(settings.clone());
            let (to, window) = (file.get_untracked(), window.clone());
            let (result, rows) = (folder.result.get_untracked().0, folder.rows.get_untracked().0.to_vec());
            app.start(async move {
                if app.write_folder_report(result, rows, to, settings).await {
                    window.close();
                }
            });
        };
        let styles = REPORTS.iter().map(|r| (r.1.to_owned(), r.2.to_owned())).collect();
        let extension = move || draft.with(|d| REPORTS.iter().find(|r| r.0 == d.report_style).map_or("", |r| r.1).to_owned());
        let choose = move |name: &str| {
            draft.update(|d| d.report_style = REPORTS.iter().find(|r| r.1 == name).map_or(d.report_style, |r| r.0));
        };
        let html = move || draft.with(|d| d.report_style == ReportStyle::Html);
        view().flex_1().children([
            label((7.0, 6.0, 100.0, 10.0), "报告文件：").into_element(),
            field((7.0, 17.0, 197.0, 14.0), "报告文件", file, true, go.clone()).into_element(),
            push((211.0, 18.0, 50.0, 14.0), "浏览...", false, browse(file, "报告文件", Some("report"))).into_element(),
            label((7.0, 36.0, 50.0, 12.0), "样式：").into_element(),
            list((60.0, 35.0, 144.0, 13.0), "样式", styles, extension, choose).into_element(),
            // 只有网页能带链接，别的格式选了也没有用。
            check((7.0, 53.0, 200.0, 10.0), "附上每个文件的比较报告", move || html() && draft.with(|d| d.report_files), move |v| {
                draft.update(|d| d.report_files = v);
            })
            .into_element(),
            check((7.0, 65.0, 133.0, 10.0), "复制到剪贴板", move || draft.with(|d| d.report_clipboard), move |v| {
                draft.update(|d| d.report_clipboard = v);
            })
            .into_element(),
            check((7.0, 77.0, 254.0, 10.0), "写好后打开报告", move || draft.with(|d| d.report_open), move |v| {
                draft.update(|d| d.report_open = v);
            })
            .into_element(),
            push((157.0, 89.0, 50.0, 14.0), "确定", true, go.clone()).into_element(),
            push((211.0, 89.0, 50.0, 14.0), "取消", false, close).into_element(),
        ])
    });
}
