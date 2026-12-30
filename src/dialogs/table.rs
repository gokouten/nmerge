use nmerge_core::Table;
use nsh_core::prelude::*;

use crate::{
    app::Shared,
    ui::form::{check, choice, close, field, group, label, open_dialog, push},
};
use nmerge_core::lang::tr;

/// 输入框里的一个字符；`\t` 是制表符。
pub fn character(text: &str) -> Option<char> {
    if text.trim() == r"\t" { Some('\t') } else { text.chars().next() }
}

pub fn shown(c: Option<char>) -> String {
    match c {
        Some('\t') => r"\t".to_owned(),
        Some(c) => c.to_string(),
        None => String::new(),
    }
}

/// 问一次按哪种表格打开，再做 `open`。
pub fn table(shared: Shared, open: impl Fn(Table) + Clone + 'static) {
    open_dialog("table", "表格", (234.0, 180.0), move || {
        let saved = shared.table.get_untracked();
        let kind = signal(0);
        let csv = signal(shown(Some(saved.csv_delimiter)));
        let other = signal(shown(Some(saved.other_delimiter)));
        let quote = signal(shown(saved.quote));
        let newlines = signal(saved.newlines);
        let open = open.clone();
        let apply = move || {
            let delimiter = match kind.get_untracked() {
                0 => character(&csv.get_untracked()).unwrap_or(','),
                1 => '\t',
                _ => character(&other.get_untracked()).unwrap_or(';'),
            };
            open(Table { delimiter, quote: character(&quote.get_untracked()), newlines: newlines.get_untracked() });
            close();
        };
        let kinds = [("CSV", 18.0), ("TSV", 58.0), (tr("自己指定分隔符"), 70.0)];
        let kinds = kinds.into_iter().enumerate().map(move |(i, (name, top))| {
            choice((12.0, top, 210.0, 10.0), name, move || kind.get() == i, move || kind.set(i)).into_element()
        });
        view()
            .flex_1()
            .child(group((6.0, 6.0, 222.0, 108.0), "文件类型"))
            .children(kinds)
            .children([
                label((24.0, 30.0, 198.0, 10.0), tr("分隔符：")).into_element(),
                field((24.0, 42.0, 30.0, 14.0), "CSV 的分隔符", csv, false, apply.clone()).into_element(),
                label((24.0, 82.0, 198.0, 10.0), tr("分隔符：")).into_element(),
                field((24.0, 94.0, 30.0, 14.0), "指定的分隔符", other, false, apply.clone()).into_element(),
                check((6.0, 118.0, 222.0, 10.0), "引号里可以换行", move || newlines.get(), move |on| newlines.set(on)).into_element(),
                label((6.0, 130.0, 222.0, 10.0), tr("引号：")).into_element(),
                field((6.0, 142.0, 30.0, 14.0), "引号", quote, false, apply.clone()).into_element(),
                push((93.0, 154.0, 66.0, 18.0), "确定", true, apply).into_element(),
                push((165.0, 154.0, 66.0, 18.0), "取消", false, close).into_element(),
            ])
    });
}
