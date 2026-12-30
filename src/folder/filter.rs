//! 过滤器栏：不重新比较，只决定列表里显示哪些；以及往过滤器里添条件的菜单。

use std::collections::BTreeSet;

use nmerge_core::Filter;
use nsh_core::{element::desktop::MenuItem, prelude::*};

use super::Folder;
use crate::{app::Shot, filter_bar::{self, ask_text, range}, filter_files};
use nmerge_core::lang::{fill, tr};

pub fn bar(folder: Folder) -> impl IntoElement {
    let shared = folder.app.shared;
    filter_bar::bar(
        (tr("只显示符合的条目"), "*.*"),
        folder.wanted,
        folder.typing,
        move |text| folder.narrow(text),
        add_menu,
        move || {
            let _ = folder.narrow(String::new());
            shared.folder.update(|s| s.filter_bar = false);
            folder.typing.set(false);
            folder.focus();
        },
    )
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
            menu.push(item(&fill!("不到 {size}", size), &format!("{prefix}{name} < {size}")));
            menu.push(item(&fill!("{size} 以上", size), &format!("{prefix}{name} >= {size}")));
        }
        menu.push(range(tr("自己填范围..."), prefix, name, "", add));
        MenuItem::submenu(title.to_owned(), menu)
    };
    let dates = move |prefix: &'static str| {
        let hours = [(tr("一小时以前"), "Date < now() - hours(1)".to_owned()), (tr("一小时以内"), "Date >= now() - hours(1)".to_owned())];
        let mut menu = vec![MenuItem::submenu(tr("小时"), hours.iter().map(|(t, c)| item(t, &format!("{prefix}{c}"))).collect::<Vec<_>>())];
        for (title, now, before, names) in [
            (tr("天"), "today()", "today() - days(1)", [tr("今天以前"), tr("今天"), tr("昨天以前"), tr("昨天"), tr("昨天和今天")]),
            (tr("星期"), "startOfWeek(today())", "startOfWeek(today()) - days(7)", [tr("这星期以前"), tr("这星期"), tr("上星期以前"), tr("上星期"), tr("上星期和这星期")]),
            (tr("月"), "startOfMonth(today())", "startOfMonth(startOfMonth(today()) - days(1))", [tr("这个月以前"), tr("这个月"), tr("上个月以前"), tr("上个月"), tr("上个月和这个月")]),
            (tr("年"), "startOfYear(today())", "startOfYear(startOfYear(today()) - days(1))", [tr("今年以前"), tr("今年"), tr("去年以前"), tr("去年"), tr("去年和今年")]),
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
        menu.push(range(tr("自己填范围..."), prefix, "Date", "\"", add));
        MenuItem::submenu(tr("改动时间"), menu)
    };
    let counts = move |title: &str, name: &'static str| {
        MenuItem::submenu(title.to_owned(), vec![
            item(tr("一个也没有"), &format!("de:{name} = 0")),
            item(tr("至少一个"), &format!("de:{name} >= 1")),
            range(tr("自己填范围..."), "de:", name, "", add),
        ])
    };
    let mut lines = Vec::new();
    for n in [10, 100, 1000, 10000, 100_000] {
        lines.push(item(&fill!("不到 {n} 行", n), &format!("fe:LineCount < {n}")));
        lines.push(item(&fill!("{n} 行以上", n), &format!("fe:LineCount >= {n}")));
    }
    lines.push(range(tr("自己填范围..."), "fe:", "LineCount", "", add));
    let mut content = Vec::new();
    for (where_, of) in [
        (tr("全文"), "Content"),
        (tr("第一行"), "firstLines(Content, 1)"),
        (tr("前十行"), "firstLines(Content, 10)"),
        (tr("后十行"), "lastLines(Content, 10)"),
        (tr("最后一行"), "lastLines(Content, 1)"),
    ] {
        for (title, not) in [(tr("有..."), ""), (tr("没有..."), "!")] {
            content.push(MenuItem::new(fill!("{where_}里{title}", where_, title)).on_select(move || {
                ask_text(tr("文件内容"), move |value| add(format!("{not}fe:contains({of}, \"{value}\")")));
            }));
        }
    }
    let attributes = group("属性", &[
        (tr("只读的"), "fe:ReadOnly"),
        (tr("不是只读的"), "!fe:ReadOnly"),
        (tr("隐藏的"), "fe:Hidden"),
        (tr("不是隐藏的"), "!fe:Hidden"),
        (tr("系统文件"), "fe:System"),
        (tr("不是系统文件"), "!fe:System"),
    ]);
    vec![
        MenuItem::new(tr("全部清掉")).on_select(move || text.set(String::new())),
        MenuItem::new(tr("去掉最后一组")).on_select(move || {
            text.update(|t| t.truncate(last_group(t)));
        }),
        MenuItem::new(tr("恢复成 *.*")).on_select(move || text.set("*.*".to_owned())),
        MenuItem::separator(),
        group("不要这些文件", &[
            (tr("系统自己生成的"), "!Thumbs.db;!desktop.ini;!.DS_Store"),
            (tr("编辑器的备份"), "!*.bak;!*~;!*.swp;!*.orig"),
            (tr("编译出来的"), "!*.exe;!*.dll;!*.obj;!*.o;!*.so;!*.dylib;!*.lib;!*.a;!*.pdb;!*.class;!*.pyc"),
            (tr("日志"), "!*.log"),
            (tr("临时文件和缓存"), "!*.tmp;!*.temp;!*.cache"),
        ]),
        group("不要这些文件夹", &[
            (tr("版本控制"), "!.git\\;!.svn\\;!.hg\\;!CVS\\"),
            (tr("编译结果"), "!target\\;!build\\;!out\\;!bin\\;!obj\\;!dist\\;!Debug\\;!Release\\"),
            (tr("开发工具"), "!.vs\\;!.vscode\\;!.idea\\"),
        ]),
        MenuItem::separator(),
        MenuItem::submenu(tr("加文件的条件"), vec![
            sizes(tr("大小"), "fe:", "Size"),
            dates("fe:"),
            attributes,
            MenuItem::submenu(tr("内容"), content),
            MenuItem::submenu(tr("行数"), lines),
        ]),
        MenuItem::submenu(tr("加文件夹的条件"), vec![
            dates("de:"),
            counts(tr("文件数"), "Files"),
            counts(tr("条目数"), "Items"),
            sizes(tr("总大小"), "de:", "TotalSize"),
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

impl Folder {
    /// 换过滤器栏里的条件；写错了说明原因，列表不变。
    pub fn narrow(&self, text: String) -> Result<(), String> {
        Filter::parse(&text, &filter_files::used_by(self.app.shared, &text))?;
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
            let files = filter_files::used_by(this.app.shared, &text);
            this.start(async move {
                let unwanted = blocking(move || {
                    let filter = Filter::with(&text, &files);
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
