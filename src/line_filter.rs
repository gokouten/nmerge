//! 文本对比的过滤器栏：只显示符合条件的行。

use nmerge_core::{LineFilter, Lines, Side, Skip, lines_of};
use nsh_core::{element::desktop::MenuItem, prelude::*};

use crate::{
    command::ColumnKind,
    filter_bar::{self, ask_range, ask_text, range},
    store::{Compared, Store},
};
use nmerge_core::lang::{fill, tr};

pub fn bar(store: Store) -> impl IntoElement {
    filter_bar::bar(
        (tr("只显示符合的行"), tr("文字、/正则/ 或 le: 条件")),
        store.filter,
        store.typing,
        move |text| store.narrow(text),
        add_menu,
        move || store.close_filter_bar(),
    )
}

/// 往条件里添东西的菜单，改的是输入框里的文字。
fn add_menu(text: Signal<String>) -> Vec<MenuItem> {
    let join = move |part: String, with: &str| {
        text.update(|t| {
            let old = t.trim();
            *t = if old.is_empty() { part } else { format!("{old}{with}{part}") };
        });
    };
    let add = move |part: String| join(part, " | ");
    let item = move |title: &str, part: String| MenuItem::new(title.to_owned()).on_select(move || add(part.clone()));
    let ask = move |title: String, make: fn(&str, &str) -> String, of: String| {
        MenuItem::new(title).on_select(move || {
            let of = stored(of.clone());
            ask_text(tr("行里的文字"), move |value| add(make(&of.get(), &value)));
        })
    };
    let compare = move |title: &str, of: &str, wrap: fn(&str) -> String| {
        let signs = [(tr("等于"), "="), (tr("不等于"), "!="), (tr("小于"), "<"), (tr("小于等于"), "<="), (tr("大于"), ">"), (tr("大于等于"), ">=")];
        let one = |(name, sign): (&str, &str)| {
            let [left, right] = ["left", "right"].map(|side| wrap(&format!("{side}{of}")));
            item(&fill!("左侧{name}右侧", name), format!("le:{left} {sign} {right}"))
        };
        MenuItem::submenu(title.to_owned(), signs.map(one).into_iter().collect::<Vec<_>>())
    };
    let plain: fn(&str) -> String = str::to_owned;
    let status = |title: &str, names: &[(&str, &str)]| {
        MenuItem::submenu(title.to_owned(), names.iter().map(|(t, c)| item(t, format!("le:{c}"))).collect::<Vec<_>>())
    };
    let columns = (1..=10).map(|n| {
        MenuItem::submenu(fill!("第 {n} 列", n), vec![
            ask(tr("有...").to_owned(), |of, v| format!("le:contains({of}, \"{v}\")"), format!("Column{n}")),
            ask(tr("没有...").to_owned(), |of, v| format!("!le:contains({of}, \"{v}\")"), format!("Column{n}")),
            MenuItem::separator(),
            compare(tr("左右的文字"), &format!("Column{n}"), plain),
            compare(tr("左右的数字"), &format!("Column{n}"), |c| format!("number({c})")),
            compare(tr("左右的日期"), &format!("Column{n}"), |c| format!("date({c})")),
        ])
    });
    let mut lengths = Vec::new();
    for n in [10, 100, 1000] {
        lengths.push(item(&fill!("不到 {n} 个字", n), format!("le:Length < {n}")));
        lengths.push(item(&fill!("{n} 个字以上", n), format!("le:Length >= {n}")));
    }
    lengths.push(range(tr("自己填范围..."), "le:", "Length", "", add));
    let sides = [(tr("左侧"), "left"), (tr("中间"), "middle"), (tr("右侧"), "right")];
    let missing: Vec<(String, String)> = sides.iter().map(|(t, p)| (fill!("{t}没有的行", t), format!("{p}Missing"))).collect();
    let mut states = vec![(tr("不同的"), "Different"), (tr("相同的"), "Identical"), (tr("被忽略的差异"), "Trivial"), (tr("移动过的"), "Moved"), (tr("有书签的"), "Bookmarked")];
    states.extend(missing.iter().map(|(t, c)| (t.as_str(), c.as_str())));
    let refine = |title: &str, all: &[(&str, &str)]| {
        MenuItem::submenu(title.to_owned(), all.iter().map(|(t, part)| item(t, (*part).to_owned())).collect::<Vec<_>>())
    };
    vec![
        MenuItem::new(tr("全部清掉")).on_select(move || text.set(String::new())),
        MenuItem::new(tr("去掉最后一组")).on_select(move || text.update(|t| t.truncate(t.rfind(" | ").unwrap_or(0)))),
        MenuItem::separator(),
        MenuItem::submenu(tr("加行的条件"), vec![
            ask(tr("有这些字...").to_owned(), |of, v| format!("le:contains({of}, \"{v}\")"), "Line".to_owned()),
            ask(tr("没有这些字...").to_owned(), |of, v| format!("!le:contains({of}, \"{v}\")"), "Line".to_owned()),
            ask(tr("符合正则...").to_owned(), |of, v| format!("le:matches({of}, \"{v}\")"), "Line".to_owned()),
            MenuItem::submenu(tr("行的长度"), lengths),
            range(tr("词数..."), "le:", "WordCount", "", add),
            range(tr("行号..."), "le:", "LineNumber", "", add),
            status(tr("行的状态"), &states),
            status(tr("换行符"), &[("Windows (CRLF)", "EOL = \"CRLF\""), ("Unix (LF)", "EOL = \"LF\""), ("Mac (CR)", "EOL = \"CR\""), (tr("没有换行"), "EOL = \"\"")]),
        ]),
        MenuItem::submenu(tr("加左右比较的条件"), vec![
            compare(tr("行的文字"), "Line", plain),
            compare(tr("行的长度"), "Length", plain),
            status(tr("换行符"), &[(tr("相同"), "leftEOL = rightEOL"), (tr("不同"), "leftEOL != rightEOL")]),
        ]),
        MenuItem::submenu(tr("表格的列"), columns.collect::<Vec<_>>()),
        MenuItem::separator(),
        refine(tr("前后多显示"), &[(tr("1 行"), "context:1"), (tr("3 行"), "context:3"), (tr("5 行"), "context:5"), (tr("7 行"), "context:7")]),
        refine(tr("只要其中的"), &[(tr("第一个"), "first:1"), (tr("最后一个"), "last:1"), (tr("前 5 个"), "first:5"), (tr("前 5 个以后的"), "after:5")]),
    ]
}

impl Store {
    /// 换过滤的条件；写错了说明原因，显示的不变。
    pub fn narrow(&self, text: String) -> Result<(), String> {
        LineFilter::parse(&text)?;
        self.filter.set(text);
        Ok(())
    }

    pub fn close_filter_bar(&self) {
        self.view.update(|v| v.filter_bar = false);
        self.filter.set(String::new());
        self.typing.set(false);
        self.focus();
    }

    /// 问这一列要什么，加到过滤器栏里。
    pub fn filter_column(&self, column: u32, by: ColumnKind) {
        let this = *self;
        let name = format!("Column{}", column + 1);
        let of = stored(match by {
            ColumnKind::Text => name,
            ColumnKind::Number => format!("number({name})"),
            ColumnKind::Date => format!("date({name})"),
        });
        let add = move |part: String| {
            let old = this.filter.get_untracked();
            this.view.update(|v| v.filter_bar = true);
            // 标题一行总在最上面，本来就藏不掉。
            let _ = this.narrow(if old.is_empty() { part } else { format!("{old} | {part}") });
        };
        match by {
            ColumnKind::Text => ask_text(tr("这一列里的文字"), move |value| add(format!("le:contains({}, \"{value}\")", of.get()))),
            ColumnKind::Number => ask_range("le:", of.get(), "", add),
            ColumnKind::Date => ask_range("le:", of.get(), "\"", add),
        }
    }

    /// 该藏起来的行：差异上下文之外的，和不符合过滤器的。
    pub fn hidden_lines(&self) -> Vec<Skip> {
        let (context, invert) = self.view.with(|v| (v.context, v.invert));
        let filter = self.filter.with(|f| LineFilter::parse(f).unwrap_or_default());
        self.compared.with(|c| {
            let around = context.filter(|_| !invert).map_or_else(Vec::new, |n| c.comparison.skips(n));
            if !invert && filter.is_empty() {
                return around;
            }
            let mut hidden = if filter.is_empty() { vec![false; c.comparison.rows as usize] } else { self.unwanted(c, &filter) };
            for rows in around.iter().map(|s| s.rows.clone()) {
                hidden[rows.start as usize..rows.end as usize].fill(true);
            }
            if invert {
                for h in c.comparison.hunks.iter().filter(|h| !h.ignored) {
                    hidden[h.row as usize..(h.row + h.rows()) as usize].fill(true);
                }
            }
            c.comparison.hide(&hidden)
        })
    }

    fn unwanted(&self, compared: &Compared, filter: &LineFilter) -> Vec<bool> {
        let texts = compared.source.texts.each_ref().map(|t| lines_of(t));
        let eols = compared.source.eols();
        let bookmarks = [Side::Left, Side::Right, Side::Middle].map(|s| self.pane(s).bookmarks.get());
        let lines = Lines {
            comparison: &compared.comparison,
            texts: texts.each_ref().map(|t| &t[..]),
            eols: &eols,
            bookmarks,
            cell: &|side, line, column| self.cell_text(side, texts[side.index()].get(line as usize)?, line, column),
        };
        filter.keeps(&lines).into_iter().map(|k| !k).collect()
    }

    /// 过滤器或“反转”藏起了这几处差异里的行。只看得见一部分时不能整处复制。
    pub fn hides(&self, compared: &Compared, chosen: &[usize]) -> bool {
        self.skips.with_untracked(|skips| {
            chosen.iter().map(|&i| &compared.comparison.hunks[i]).any(|h| {
                let at = skips.partition_point(|s| s.rows.end <= h.row);
                skips.get(at).is_some_and(|s| s.rows.start < h.row + h.rows())
            })
        })
    }
}
