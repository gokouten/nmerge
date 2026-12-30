//! 文件过滤器：填掩码，选预设的，管理过滤器文件，以及试一试。

use std::path::PathBuf;

use nmerge_core::{Filter, FilterFile};
use nsh_base::{alert_dialog, button};
use nsh_core::{element::desktop::popup_menu, prelude::*};

use super::rules;
use crate::{
    app::App,
    filter_files,
    folder::filter,
    ui::{
        form::{X, Y, check, close, field, label, open_dialog, push, words},
        theme,
    },
};
use nmerge_core::lang::{fill, tr};

/// 自带的过滤器。
const PRESETS: [(&str, &str); 6] = [
    ("所有文件", "*.*"),
    ("不看版本控制的文件夹", "*.*;!.git\\;!.svn\\;!.hg\\;!CVS\\"),
    ("不看编译结果", "*.*;!*.o;!*.obj;!*.exe;!*.dll;!*.class;!*.pyc;!target\\;!node_modules\\;!bin\\;!obj\\;!.git\\"),
    ("C/C++ 源代码", "*.c;*.cc;*.cpp;*.cxx;*.h;*.hh;*.hpp;*.hxx;*.rc;*.idl"),
    ("网页", "*.html;*.htm;*.css;*.js;*.ts;*.json;*.php"),
    ("文本和文档", "*.txt;*.md;*.rst;*.csv;*.ini;*.log"),
];

/// 掩码里有没有用到这份过滤器文件。
fn uses(mask: &str, name: &str) -> bool {
    mask.split('|').any(|g| g.trim() == format!("[F:{name}]"))
}

/// 对话框的几页。
pub const FILES: usize = 0;
pub const LINES: usize = 1;

pub fn filters(app: App, page: usize) {
    let shared = app.shared;
    open_dialog("filters", "过滤器", (530.0, 212.0), move || {
        let page = signal(page);
        let mask = signal(shared.folder.with_untracked(|s| s.filter.clone()));
        let wrong = signal(SharedString::from(tr("通配符或过滤表达式")));
        let folder = stored(untracked(|| filter_files::folder(shared)));
        let files = signal(folder.with(|f| filter_files::list(f)));
        // 正在选的那份文件。
        let chosen = signal(None::<PathBuf>);
        let rules = rules::Draft::new(shared.rules.get_untracked());
        let mistake = signal(SharedString::default());
        let reload = move || files.set(folder.with(|f| filter_files::list(f)));
        let apply = move || {
            let text = mask.get_untracked().trim().to_owned();
            reload();
            let known: Vec<FilterFile> = files.with_untracked(|f| f.iter().map(|f| f.1.clone()).collect());
            if let Err(e) = Filter::parse(&text, &known) {
                page.set(FILES);
                return wrong.set(fill!("有错：{e}", e).into());
            }
            let new = match rules.finish() {
                Ok(new) => new,
                Err(e) => return mistake.set(fill!("正则表达式有误：{e}", e).into()),
            };
            batch(|| {
                let text = if text.is_empty() { "*.*".to_owned() } else { text };
                // 没改就不动，免得文件夹又比较一遍。
                if shared.folder.with_untracked(|s| s.filter != text) {
                    shared.folder.update(|s| s.filter = text);
                }
                shared.rules.set(new);
            });
            close();
        };
        let line = move |on: Box<dyn Fn() -> bool>, name: String, about: String, press: Box<dyn Fn()>| {
            button()
                .flex_row()
                .items_center()
                .h(px(20.0))
                .px(px(6.0))
                .bg(move || if on() { theme::CHROME_PRESSED } else { theme::EDITOR })
                .on_press(press)
                .child(words(name).number_of_lines(1).w(px(200.0)))
                .child(words(about).number_of_lines(1).flex_1())
        };
        let presets = move || PRESETS.map(move |(name, value)| {
            line(Box::new(move || mask.with(|m| m == value)), tr(name).to_owned(), value.to_owned(), Box::new(move || {
                chosen.set(None);
                mask.set(value.to_owned());
            }))
        });
        let own = move || {
            let rows = files.get().into_iter().map(|(path, file)| {
                let (one, name) = (path.clone(), file.name.clone());
                // 用着的打勾；点一下选中，再点一下用上或去掉。
                let title = move || SharedString::from(format!("{}{name}", if mask.with(|m| uses(m, &name)) { "✓ " } else { "" }));
                let (about, name) = (file.about().to_owned(), file.name.clone());
                button()
                    .flex_row()
                    .items_center()
                    .h(px(20.0))
                    .px(px(6.0))
                    .bg(move || if chosen.with(|c| c.as_ref() == Some(&one)) { theme::CHROME_PRESSED } else { theme::EDITOR })
                    .on_press(move || {
                        if chosen.with_untracked(|c| c.as_ref() != Some(&path)) {
                            chosen.set(Some(path.clone()));
                        }
                        mask.update(|m| toggle(m, &name));
                    })
                    .child(words(title).number_of_lines(1).w(px(200.0)))
                    .child(words(about).number_of_lines(1).flex_1())
            });
            view().children(rows.collect::<Vec<_>>())
        };
        let create = move || {
            ask_name(move |name| {
                match folder.with(|f| filter_files::create(f, &name)) {
                    Ok(path) => {
                        reload();
                        chosen.set(Some(path.clone()));
                        app.start(async move { app.edit_outside(&path, 0).await });
                        true
                    }
                    Err(e) => {
                        app.start(app.tell(tr("无法新建过滤器"), e));
                        false
                    }
                }
            });
        };
        let edit = move || {
            if let Some(path) = chosen.get_untracked() {
                app.start(async move { app.edit_outside(&path, 0).await });
            }
        };
        let install = move || {
            spawn(async move {
                let Ok(Some(from)) = file_dialog().title(tr("安装过滤器文件（.flt）")).open_file().await else { return };
                let Some(name) = from.file_stem() else { return };
                let to = folder.with(|f| f.join(name).with_extension("flt"));
                if to.exists() && !app.ask(tr("已有同名的过滤器，要覆盖它吗？"), to.display().to_string(), tr("覆盖")).await {
                    return;
                }
                let copied = std::fs::create_dir_all(to.parent().unwrap_or(&to)).and_then(|()| std::fs::copy(&from, &to));
                if let Err(e) = copied {
                    app.tell(tr("无法安装过滤器"), format!("{}\n{e}", to.display())).await;
                }
                reload();
            });
        };
        let delete = move || {
            let Some(path) = chosen.get_untracked() else { return };
            spawn(async move {
                let dialog = alert_dialog().title(tr("删除这份过滤器？")).description(path.display().to_string()).destructive("delete", tr("删除")).cancel("cancel", tr("取消"));
                if app.answer(dialog).await.as_deref() != Some("delete") {
                    return;
                }
                if let Some((_, file)) = files.with_untracked(|f| f.iter().find(|f| f.0 == path).cloned())
                    && mask.with_untracked(|m| uses(m, &file.name))
                {
                    mask.update(|m| toggle(m, &file.name));
                }
                if let Err(e) = std::fs::remove_file(&path) {
                    app.tell(tr("无法删除过滤器"), format!("{}\n{e}", path.display())).await;
                }
                chosen.set(None);
                reload();
            });
        };
        let masks = move || {
            view()
                .flex_1()
                .child(label((6.0, 6.0, 500.0, 10.0), move || wrong.get()))
                .child(field((6.0, 16.0, 498.0, 13.0), "掩码", mask, true, apply))
                .child(push((505.0, 16.0, 17.0, 13.0), "=", false, move || drop(popup_menu(filter::add_menu(mask)))))
                .child(label((6.0, 34.0, 500.0, 10.0), tr("预设的过滤器（用分号隔开；! 开头是排除；\\ 结尾只管文件夹）")))
                .child(
                    scroll()
                        .absolute()
                        .left(px(6.0 * X))
                        .top(px(44.0 * Y))
                        .w(px(516.0 * X))
                        .h(px(110.0 * Y))
                        .bg(theme::EDITOR)
                        .border_1()
                        .border_color(theme::BOX)
                        .child(view().children(presets()).child(dynamic(own))),
                )
                .child(push((6.0, 156.0, 50.0, 14.0), "测试...", false, move || {
                    let known = files.with_untracked(|f| f.iter().map(|f| f.1.clone()).collect());
                    test(mask.get_untracked(), known);
                }))
                .child(push((308.0, 156.0, 50.0, 14.0), "安装...", false, install))
                .child(push((363.0, 156.0, 50.0, 14.0), "新建...", false, create))
                .child(push((418.0, 156.0, 50.0, 14.0), "编辑...", false, edit))
                .child(push((473.0, 156.0, 50.0, 14.0), "删除...", false, delete))
        };
        let shown = move || match page.get() {
            FILES => masks().into_element(),
            LINES => rules.lines_page().into_element(),
            _ => rules.pairs_page().into_element(),
        };
        view()
            .flex_1()
            .child(rules::tabs(page, &["文件过滤器", "行过滤器", "置换过滤器"]))
            .child(view().absolute().left_0().right_0().top(px(16.0 * Y)).h(px(174.0 * Y)).child(dynamic(shown)))
            .child(label((6.0, 192.0, 400.0, 14.0), move || mistake.get()))
            .child(push((418.0, 192.0, 50.0, 14.0), "确定", true, apply))
            .child(push((473.0, 192.0, 50.0, 14.0), "取消", false, close))
    });
}

/// 把 `[F:名字]` 加进掩码，已经有就去掉。
fn toggle(mask: &mut String, name: &str) {
    let mut groups: Vec<String> = mask.split('|').map(|g| g.trim().to_owned()).filter(|g| !g.is_empty() && g != "*.*").collect();
    let own = format!("[F:{name}]");
    let before = groups.len();
    groups.retain(|g| *g != own);
    if groups.len() == before {
        groups.push(own);
    }
    *mask = if groups.is_empty() { "*.*".to_owned() } else { groups.join("|") };
}

/// 问新过滤器的名字；`go` 返回做成了没有。
fn ask_name(go: impl Fn(String) -> bool + Copy + 'static) {
    open_dialog("filter-name", "新建过滤器", (200.0, 48.0), move || {
        let name = signal(String::new());
        let done = move || {
            if go(name.get_untracked()) {
                close();
            }
        };
        view()
            .flex_1()
            .child(label((7.0, 9.0, 30.0, 10.0), tr("名字：")))
            .child(field((38.0, 7.0, 155.0, 14.0), "过滤器的名字", name, true, done))
            .child(push((88.0, 28.0, 50.0, 14.0), "确定", true, done))
            .child(push((143.0, 28.0, 50.0, 14.0), "取消", false, close))
    });
}

/// 填一个名字，看过滤器要不要它。
fn test(mask: String, files: Vec<FilterFile>) {
    open_dialog("filter-test", "测试过滤器", (249.0, 142.0), move || {
        let (name, folder) = (signal(String::new()), signal(false));
        let result = signal(String::new());
        let (mask, files) = (mask.clone(), files.clone());
        let shown = mask.clone();
        let go = std::rc::Rc::new(move || {
            let typed = name.get_untracked().trim().to_owned();
            let said = match Filter::parse(&mask, &files) {
                Err(e) => fill!("过滤器有错：{e}", e),
                Ok(_) if typed.is_empty() => tr("先填一个名字。").to_owned(),
                Ok(filter) => {
                    let takes = if folder.get_untracked() { filter.takes_folder(&typed) } else { filter.takes_file(&typed) };
                    fill!("{typed}：{0}", typed, [if takes { tr("要") } else { tr("不要") }])
                }
            };
            result.update(|r| *r = if r.is_empty() { said } else { format!("{said}\n{r}") });
        });
        let again = go.clone();
        view()
            .flex_1()
            .child(label((7.0, 7.0, 90.0, 10.0), tr("正在测试：")))
            .child(label((100.0, 7.0, 142.0, 10.0), shown))
            .child(label((7.0, 21.0, 90.0, 10.0), tr("要试的名字：")))
            .child(field((100.0, 19.0, 142.0, 12.0), "要试的名字", name, true, move || go()))
            .child(check((7.0, 36.0, 92.0, 10.0), "这是文件夹", move || folder.get(), move |v| folder.set(v)))
            .child(label((7.0, 49.0, 235.0, 10.0), tr("结果（大小、日期这类条件这里试不了）：")))
            .child(
                scroll()
                    .absolute()
                    .left(px(7.0 * X))
                    .top(px(59.0 * Y))
                    .w(px(235.0 * X))
                    .h(px(57.0 * Y))
                    .px(px(4.0))
                    .bg(theme::EDITOR)
                    .border_1()
                    .border_color(theme::BOX)
                    .child(words(move || result.get())),
            )
            .child(push((133.0, 121.0, 50.0, 14.0), "测试", true, move || again()))
            .child(push((192.0, 121.0, 50.0, 14.0), "关闭", false, close))
    });
}
