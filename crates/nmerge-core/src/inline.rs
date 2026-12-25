//! 行内差异：按单词比较，中日韩文字逐字比较。

use std::ops::Range;

use imara_diff::{Algorithm, Diff, InternedInput};

use crate::compare::{Options, Whitespace, normalize};

#[derive(PartialEq, Eq, Clone, Copy)]
enum Class {
    Word,
    Space,
    Single,
}

fn class(c: char) -> Class {
    // 中日韩文字、假名、谚文没有空格分词，逐字成词。
    let cjk = matches!(c as u32,
        0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0x20000..=0x3FFFF);
    if c.is_whitespace() {
        Class::Space
    } else if !cjk && (c.is_alphanumeric() || c == '_') {
        Class::Word
    } else {
        Class::Single
    }
}

struct Token<'a> {
    text: &'a str,
    columns: Range<u32>,
}

fn tokens<'a>(line: &'a str, options: &Options) -> Vec<Token<'a>> {
    let mut out: Vec<(Class, Range<usize>, Range<u32>)> = Vec::new();
    let mut column = 0;
    for (at, c) in line.char_indices() {
        let kind = class(c);
        let end = at + c.len_utf8();
        let end_column = column + c.len_utf16() as u32;
        match out.last_mut() {
            Some((k, bytes, columns)) if *k == kind && kind != Class::Single => {
                bytes.end = end;
                columns.end = end_column;
            }
            _ => out.push((kind, at..end, column..end_column)),
        }
        column = end_column;
    }
    out.into_iter()
        .filter(|(k, ..)| *k != Class::Space || options.whitespace != Whitespace::IgnoreAll)
        .map(|(kind, bytes, columns)| {
            let same_space = kind == Class::Space && options.whitespace == Whitespace::IgnoreChanges;
            Token { text: if same_space { " " } else { &line[bytes] }, columns }
        })
        .collect()
}

/// 两行各自不同的片段（UTF-16 列），相邻的合并。
pub fn inline_diff(left: &str, right: &str, options: &Options) -> (Vec<Range<u32>>, Vec<Range<u32>>) {
    let (a, b) = (tokens(left, options), tokens(right, options));
    // 空白已由分词处理，这里只统一大小写。
    let case = Options { whitespace: Whitespace::Compare, ..*options };
    let keys = |tokens: &[Token]| -> Vec<String> {
        tokens.iter().map(|t| normalize(t.text, &case).into_owned()).collect()
    };
    let (a_keys, b_keys) = (keys(&a), keys(&b));
    let mut input = InternedInput::<&str>::default();
    input.update_before(a_keys.iter().map(String::as_str));
    input.update_after(b_keys.iter().map(String::as_str));
    // 一行的词不多，用最短编辑结果。
    let diff = Diff::compute(Algorithm::MyersMinimal, &input);
    let (mut l, mut r) = (Vec::new(), Vec::new());
    for h in diff.hunks() {
        push(&mut l, &a, h.before);
        push(&mut r, &b, h.after);
    }
    (l, r)
}

fn push(out: &mut Vec<Range<u32>>, tokens: &[Token], range: Range<u32>) {
    let changed = &tokens[range.start as usize..range.end as usize];
    let (Some(first), Some(last)) = (changed.first(), changed.last()) else {
        return;
    };
    out.push(first.columns.start..last.columns.end);
}
