//! 过滤器栏：不重新比较，只决定列表里显示哪些；以及往过滤器里添条件的菜单。

use std::collections::BTreeSet;

use nmerge_core::Filter;
use nsh_base::{button, input};
use nsh_core::{
    element::desktop::{MenuItem, popup_menu},
    prelude::{text as text_line, *},
};

use super::Folder;
use crate::{app::Shot, ui::{
    form::{X, Y, close, field, label, open_dialog, push, words},
    theme,
}};

/// 栏里的控件照 WinMerge 的次序：掩码、菜单、应用、关闭。
pub fn bar(folder: Folder) -> impl IntoElement {
    let text = signal(folder.wanted.get_untracked());
    let wrong = signal(SharedString::from(""));
    let apply = move || {
        let error = folder.narrow(text.get_untracked().trim().to_owned()).err();
        wrong.set(error.map_or("".into(), |e| format!("过滤器：{e}").into()));
    };
    let tool = |title: &'static str, width: f32, on_press: Box<dyn Fn()>| {
        button()
            .w(px(width * X))
            .h(px(12.0 * Y))
            .items_center()
            .justify_center()
            .bg(rgb(theme::BUTTON))
            .border_1()
            .border_color(rgb(theme::BOX))
            .hover(|s| s.bg(rgb(theme::CHROME_HOVER)))
            .on_press(on_press)
            .child(words(title))
    };
    let shared = folder.app.shared;
    view()
        .flex_row()
        .items_center()
        .gap(px(3.0))
        .px(px(6.0))
        .py(px(3.0))
        .bg(rgb(theme::CHROME))
        .border_b_1()
        .border_color(rgb(theme::LINE))
        .child(
            input()
                .label("只显示符合的条目")
                .placeholder("*.*")
                .value(move || text.get())
                .on_change(move |v: &str| text.set(v.to_owned()))
                .submit_behavior(SubmitBehavior::Submit)
                .on_submit(move |_: &str| apply())
                .on_focus(move || folder.typing.set(true))
                .on_blur(move || folder.typing.set(false))
                .auto_focus(true)
                .flex_1()
                .h(px(12.0 * Y))
                .px(px(3.0))
                .bg(rgb(theme::EDITOR))
                .border_1()
                .border_color(rgb(theme::BOX))
                .text_size(theme::UI_TEXT)
                .text_color(rgb(theme::TEXT)),
        )
        .child(when(move || wrong.with(|w| !w.is_empty()), move || {
            text_line(move || wrong.get()).text_size(theme::UI_TEXT).text_color(rgb(0xb0_1020))
        }))
        .child(tool("=", 17.0, Box::new(move || drop(popup_menu(add_menu(text))))))
        .child(tool("应用", 65.0, Box::new(apply)))
        .child(tool("关闭", 65.0, Box::new(move || {
            let _ = folder.narrow(String::new());
            shared.folder.update(|s| s.filter_bar = false);
            folder.typing.set(false);
            folder.focus();
        })))
}

/// 往过滤器里添东西的菜单，改的是输入框里的文字。
pub fn add_menu(text: Signal<String>) -> Vec<MenuItem> {
    // 每次添一组，几组都要符合。
    let add = move |part: String| {
        text.update(|t| {
            let old = t.trim();
            *t = if old.is_empty() || old == "*.*" { part } else { format!("{old}|{part}") };
        });
    };
    let item = move |title: &str, part: &str| {
        let part = part.to_owned();
        MenuItem::new(title.to_owned()).on_select(move || add(part.clone()))
    };
    let group = move |title: &str, all: &[(&str, &str)]| {
        MenuItem::submenu(title.to_owned(), all.iter().map(|(t, part)| item(t, part)).collect::<Vec<_>>())
    };
    let sizes = move |title: &str, prefix: &'static str, name: &'static str| {
        let mut menu = Vec::new();
        for size in ["1KB", "10KB", "100KB", "1MB", "10MB", "100MB", "1GB"] {
            menu.push(item(&format!("不到 {size}"), &format!("{prefix}{name} < {size}")));
            menu.push(item(&format!("{size} 以上"), &format!("{prefix}{name} >= {size}")));
        }
        menu.push(range("自己填范围...", prefix, name, "", add));
        MenuItem::submenu(title.to_owned(), menu)
    };
    let dates = move |prefix: &'static str| {
        let hours = [("一小时以前", "Date < now() - hours(1)".to_owned()), ("一小时以内", "Date >= now() - hours(1)".to_owned())];
        let mut menu = vec![MenuItem::submenu("小时", hours.iter().map(|(t, c)| item(t, &format!("{prefix}{c}"))).collect::<Vec<_>>())];
        for (title, now, before, names) in [
            ("天", "today()", "today() - days(1)", ["今天以前", "今天", "昨天以前", "昨天", "昨天和今天"]),
            ("星期", "startOfWeek(today())", "startOfWeek(today()) - days(7)", ["这星期以前", "这星期", "上星期以前", "上星期", "上星期和这星期"]),
            ("月", "startOfMonth(today())", "startOfMonth(startOfMonth(today()) - days(1))", ["这个月以前", "这个月", "上个月以前", "上个月", "上个月和这个月"]),
            ("年", "startOfYear(today())", "startOfYear(startOfYear(today()) - days(1))", ["今年以前", "今年", "去年以前", "去年", "去年和今年"]),
        ] {
            let parts = [
                format!("Date < {now}"),
                format!("Date >= {now}"),
                format!("Date < {before}"),
                format!("Date >= {before} and Date < {now}"),
                format!("Date >= {before}"),
            ];
            menu.push(MenuItem::submenu(title, names.iter().zip(parts).map(|(t, c)| item(t, &format!("{prefix}{c}"))).collect::<Vec<_>>()));
        }
        menu.push(range("自己填范围...", prefix, "Date", "\"", add));
        MenuItem::submenu("改动时间", menu)
    };
    let counts = move |title: &str, name: &'static str| {
        MenuItem::submenu(title.to_owned(), vec![
            item("一个也没有", &format!("de:{name} = 0")),
            item("至少一个", &format!("de:{name} >= 1")),
            range("自己填范围...", "de:", name, "", add),
        ])
    };
    let mut lines = Vec::new();
    for n in [10, 100, 1000, 10000, 100_000] {
        lines.push(item(&format!("不到 {n} 行"), &format!("fe:LineCount < {n}")));
        lines.push(item(&format!("{n} 行以上"), &format!("fe:LineCount >= {n}")));
    }
    lines.push(range("自己填范围...", "fe:", "LineCount", "", add));
    let mut content = Vec::new();
    for (where_, of) in [
        ("全文", "Content"),
        ("第一行", "firstLines(Content, 1)"),
        ("前十行", "firstLines(Content, 10)"),
        ("后十行", "lastLines(Content, 10)"),
        ("最后一行", "lastLines(Content, 1)"),
    ] {
        for (title, not) in [("有...", ""), ("没有...", "!")] {
            content.push(MenuItem::new(format!("{where_}里{title}")).on_select(move || ask_text(of, not, add)));
        }
    }
    let attributes = group("属性", &[
        ("只读的", "fe:ReadOnly"),
        ("不是只读的", "!fe:ReadOnly"),
        ("隐藏的", "fe:Hidden"),
        ("不是隐藏的", "!fe:Hidden"),
        ("系统文件", "fe:System"),
        ("不是系统文件", "!fe:System"),
    ]);
    vec![
        MenuItem::new("全部清掉").on_select(move || text.set(String::new())),
        MenuItem::new("去掉最后一组").on_select(move || {
            text.update(|t| t.truncate(last_group(t)));
        }),
        MenuItem::new("恢复成 *.*").on_select(move || text.set("*.*".to_owned())),
        MenuItem::separator(),
        group("不要这些文件", &[
            ("系统自己生成的", "!Thumbs.db;!desktop.ini;!.DS_Store"),
            ("编辑器的备份", "!*.bak;!*~;!*.swp;!*.orig"),
            ("编译出来的", "!*.exe;!*.dll;!*.obj;!*.o;!*.so;!*.dylib;!*.lib;!*.a;!*.pdb;!*.class;!*.pyc"),
            ("日志", "!*.log"),
            ("临时文件和缓存", "!*.tmp;!*.temp;!*.cache"),
        ]),
        group("不要这些文件夹", &[
            ("版本控制", "!.git\\;!.svn\\;!.hg\\;!CVS\\"),
            ("编译结果", "!target\\;!build\\;!out\\;!bin\\;!obj\\;!dist\\;!Debug\\;!Release\\"),
            ("开发工具", "!.vs\\;!.vscode\\;!.idea\\"),
        ]),
        MenuItem::separator(),
        MenuItem::submenu("加文件的条件", vec![
            sizes("大小", "fe:", "Size"),
            dates("fe:"),
            attributes,
            MenuItem::submenu("内容", content),
            MenuItem::submenu("行数", lines),
        ]),
        MenuItem::submenu("加文件夹的条件", vec![
            dates("de:"),
            counts("文件数", "Files"),
            counts("条目数", "Items"),
            sizes("总大小", "de:", "TotalSize"),
        ]),
    ]
}

/// 最后一组从哪里开始，连同前面的 `|`。
fn last_group(text: &str) -> usize {
    let bytes = text.as_bytes();
    let lone = |i: &usize| {
        bytes[*i] == b'|' && bytes.get(i + 1) != Some(&b'|') && (*i == 0 || bytes[i - 1] != b'|')
            && text[..*i].matches('"').count().is_multiple_of(2)
    };
    (0..bytes.len()).rev().find(lone).unwrap_or(0)
}

fn range(title: &'static str, prefix: &'static str, name: &'static str, quote: &'static str, add: impl Fn(String) + Copy + 'static) -> MenuItem {
    MenuItem::new(title).on_select(move || {
        open_dialog("range", "范围", (200.0, 62.0), move || {
            let (from, to) = (signal(String::new()), signal(String::new()));
            let go = move || {
                let bound = |value: Signal<String>, sign: &str| {
                    let value = value.get_untracked().trim().replace('"', "");
                    (!value.is_empty()).then(|| format!("{name} {sign} {quote}{value}{quote}"))
                };
                // 日期只写到天，“到”那天整天都算。
                let last = if quote.is_empty() {
                    bound(to, "<=")
                } else {
                    let day = to.get_untracked().trim().replace('"', "");
                    (!day.is_empty()).then(|| format!("{name} < date(\"{day}\") + days(1)"))
                };
                let parts: Vec<String> = [bound(from, ">="), last].into_iter().flatten().collect();
                if !parts.is_empty() {
                    add(format!("{prefix}{}", parts.join(" and ")));
                }
                close();
            };
            let about = if !quote.is_empty() {
                "日期写成 2026-01-31；不限的一头空着。"
            } else if name.ends_with("Size") {
                "可以写 10KB、1.5MB；不限的一头空着。"
            } else {
                "不限的一头空着。"
            };
            view()
                .flex_1()
                .child(label((7.0, 9.0, 14.0, 10.0), "从"))
                .child(field((22.0, 7.0, 74.0, 14.0), "从", from, true, go))
                .child(label((102.0, 9.0, 14.0, 10.0), "到"))
                .child(field((117.0, 7.0, 74.0, 14.0), "到", to, false, go))
                .child(label((7.0, 26.0, 186.0, 10.0), about))
                .child(push((88.0, 42.0, 50.0, 14.0), "确定", true, go))
                .child(push((143.0, 42.0, 50.0, 14.0), "取消", false, close))
        });
    })
}

/// 问要找什么字。
fn ask_text(of: &'static str, not: &'static str, add: impl Fn(String) + Copy + 'static) {
    open_dialog("contains", "文件内容", (200.0, 48.0), move || {
        let value = signal(String::new());
        let go = move || {
            let value = value.get_untracked().replace('"', "\"\"");
            if !value.is_empty() {
                add(format!("{not}fe:contains({of}, \"{value}\")"));
            }
            close();
        };
        view()
            .flex_1()
            .child(label((7.0, 9.0, 30.0, 10.0), "文字："))
            .child(field((38.0, 7.0, 155.0, 14.0), "要找的文字", value, true, go))
            .child(push((88.0, 28.0, 50.0, 14.0), "确定", true, go))
            .child(push((143.0, 28.0, 50.0, 14.0), "取消", false, close))
    });
}

impl Folder {
    /// 换过滤器栏里的条件；写错了说明原因，列表不变。
    pub fn narrow(&self, text: String) -> Result<(), String> {
        Filter::parse(&text)?;
        self.wanted.set(text);
        Ok(())
    }

    /// 条件可能要读文件，放在后台算；结果或条件变了就重算。
    pub(super) fn keep_narrowed(&self) {
        let this = *self;
        effect(move || {
            let (text, result) = (this.wanted.get(), this.result.get());
            let turn = this.narrowing.get() + 1;
            this.narrowing.replace(turn);
            if text.is_empty() || text == "*.*" {
                this.unwanted.set(None);
                return;
            }
            let found = nmerge_core::FolderComparison::clone(&result.0);
            this.start(async move {
                let unwanted = blocking(move || {
                    let filter = Filter::new(&text);
                    let one = |i: usize| {
                        let (item, facts) = (&found.items[i], found.facts(i));
                        let out = filter.excludes(item.name(), item.is_folder, &facts);
                        (out || !filter.takes(item.name(), item.is_folder, &facts)).then(|| (super::key(item), out))
                    };
                    (0..found.items.len()).filter_map(one).collect()
                });
                if let Ok(unwanted) = unwanted.await
                    && this.narrowing.get() == turn
                {
                    this.unwanted.set(Some(Shot(std::rc::Rc::new(unwanted))));
                    // 藏起来的不能还算选中，免得删掉看不见的东西。
                    let listed: BTreeSet<usize> = this.listed().into_iter().collect();
                    batch(|| {
                        this.selected.update(|s| s.retain(|i| listed.contains(i)));
                        this.lead.update(|l| *l = l.filter(|i| listed.contains(i)));
                    });
                }
            });
        });
    }
}
