//! 生成补丁（普通、上下文、统一三种格式）和 HTML 报告。

use std::fmt::Write;

use crate::{
    CommentStyle, Comparison, Context, Options, Side, TextFile, lines_of,
    compare::Hunk,
    lang::{self, fill, tr},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PatchStyle {
    #[default]
    Normal,
    Context,
    Unified,
}

/// 补丁里的一侧。
#[derive(Clone, Debug, Default)]
pub struct PatchFile {
    /// 写在补丁里的路径。
    pub name: String,
    /// 修改时间，写在路径后面；普通格式不用。
    pub time: String,
    /// 一侧没有这个文件时是 `None`，按空文件比较。
    pub file: Option<TextFile>,
}

/// 一侧的行；补丁按“以换行结尾”计行，所以末尾那个空行不算。
struct Text<'a> {
    lines: Vec<&'a str>,
    /// 最后一行后面没有换行。
    open: bool,
}

impl<'a> Text<'a> {
    fn of(file: &'a PatchFile) -> Text<'a> {
        let text = file.file.as_ref().map_or("", |f| f.text.as_str());
        let mut lines = lines_of(text);
        let open = lines.last().is_some_and(|l| !l.is_empty());
        if !open {
            lines.pop();
        }
        Text { lines, open }
    }

    fn put(&self, out: &mut String, mark: &str, line: u32) {
        let _ = writeln!(out, "{mark}{}", self.lines[line as usize]);
        if self.open && line as usize + 1 == self.lines.len() {
            out.push_str("\\ No newline at end of file\n");
        }
    }
}

/// 两个文件的补丁，由左侧改成右侧；没有差异时是空的。`context` 是差异前后带几行。
pub fn patch(files: &[PatchFile; 2], style: PatchStyle, context: u32, options: &Options) -> String {
    let texts = [Text::of(&files[0]), Text::of(&files[1])];
    let full = |i: usize| files[i].file.as_ref().map_or("", |f| f.text.as_str());
    let options = Options { inline: false, align_similar: false, moved_blocks: false, ..*options };
    let extension = |f: &PatchFile| CommentStyle::of_extension(f.name.rsplit_once('.')?.1);
    let settings = Context { comments: files.iter().find_map(extension), ..Context::default() };
    let compared = Comparison::with_context(full(0), full(1), &options, &settings);
    // 末尾没有换行的一侧，最后一行内容相同也要写进补丁，否则打上补丁后换行对不上。
    let counts = texts.each_ref().map(|t| t.lines.len() as u32);
    let clip = |h: &Hunk| {
        let cut = |r: std::ops::Range<u32>, n: u32| r.start.min(n)..r.end.min(n);
        (cut(h.left.clone(), counts[0]), cut(h.right.clone(), counts[1]))
    };
    let mut changes: Vec<_> = compared.hunks.iter().filter(|h| !h.ignored).map(clip).filter(|(l, r)| !l.is_empty() || !r.is_empty()).collect();
    if !options.ignore_missing_trailing_eol && counts.iter().all(|n| *n > 0) {
        // 没有换行的最后一行若和对面一个带换行的行对上，这一对也算差异。它后面最多还有一处只在一侧的差异。
        let tail = changes.last().filter(|(l, r)| l.end == counts[0] && r.end == counts[1]).cloned();
        let (l, r) = tail.clone().map_or((counts[0], counts[1]), |(l, r)| (l.start, r.start));
        let open = |i: usize, end: u32| texts[i].open && end == counts[i];
        if l > 0 && r > 0 && open(0, l) != open(1, r) {
            if tail.is_some() {
                changes.pop();
            }
            changes.push((l - 1..counts[0], r - 1..counts[1]));
        }
    }
    if changes.is_empty() {
        return String::new();
    }
    let mut out = String::new();
    let heading = |i: usize| match &files[i] {
        PatchFile { file: None, .. } => "/dev/null".to_owned(),
        PatchFile { name, time, .. } if time.is_empty() => name.clone(),
        PatchFile { name, time, .. } => format!("{name}\t{time}"),
    };
    match style {
        PatchStyle::Normal => {
            for (l, r) in changes {
                let span = |r: &std::ops::Range<u32>| match r.len() {
                    0 => r.start.to_string(),
                    1 => (r.start + 1).to_string(),
                    _ => format!("{},{}", r.start + 1, r.end),
                };
                let kind = if l.is_empty() { 'a' } else if r.is_empty() { 'd' } else { 'c' };
                let _ = writeln!(out, "{}{kind}{}", span(&l), span(&r));
                l.clone().for_each(|i| texts[0].put(&mut out, "< ", i));
                if kind == 'c' {
                    out.push_str("---\n");
                }
                r.for_each(|i| texts[1].put(&mut out, "> ", i));
            }
        }
        PatchStyle::Unified => {
            let _ = writeln!(out, "--- {}\n+++ {}", heading(0), heading(1));
            for group in groups(&changes, context) {
                let (l, r) = reach(group, context, counts);
                let span = |r: &std::ops::Range<u32>| match r.len() {
                    0 => format!("{},0", r.start),
                    1 => (r.start + 1).to_string(),
                    n => format!("{},{n}", r.start + 1),
                };
                let _ = writeln!(out, "@@ -{} +{} @@", span(&l), span(&r));
                let mut at = l.start;
                for (a, b) in group {
                    (at..a.start).for_each(|i| texts[0].put(&mut out, " ", i));
                    a.clone().for_each(|i| texts[0].put(&mut out, "-", i));
                    b.clone().for_each(|i| texts[1].put(&mut out, "+", i));
                    at = a.end;
                }
                (at..l.end).for_each(|i| texts[0].put(&mut out, " ", i));
            }
        }
        PatchStyle::Context => {
            let _ = writeln!(out, "*** {}\n--- {}", heading(0), heading(1));
            for group in groups(&changes, context) {
                let (l, r) = reach(group, context, counts);
                let span = |r: &std::ops::Range<u32>| match r.len() {
                    0 | 1 => r.end.to_string(),
                    _ => format!("{},{}", r.start + 1, r.end),
                };
                out.push_str("***************\n");
                for (side, whole, stars) in [(0, l, ["*** ", " ****"]), (1, r, ["--- ", " ----"])] {
                    let _ = writeln!(out, "{}{}{}", stars[0], span(&whole), stars[1]);
                    let own = |c: &(std::ops::Range<u32>, std::ops::Range<u32>)| if side == 0 { c.0.clone() } else { c.1.clone() };
                    // 这一侧没有删或加任何行时，正文省略。
                    if group.iter().all(|c| own(c).is_empty()) {
                        continue;
                    }
                    let mut at = whole.start;
                    for change in group {
                        let mine = own(change);
                        let mark = match (change.0.is_empty() || change.1.is_empty(), side) {
                            (false, _) => "! ",
                            (true, 0) => "- ",
                            _ => "+ ",
                        };
                        (at..mine.start).for_each(|i| texts[side].put(&mut out, "  ", i));
                        mine.clone().for_each(|i| texts[side].put(&mut out, mark, i));
                        at = mine.end;
                    }
                    (at..whole.end).for_each(|i| texts[side].put(&mut out, "  ", i));
                }
            }
        }
    }
    out
}

type Change = (std::ops::Range<u32>, std::ops::Range<u32>);

/// 前后带的行会碰到一起的差异放进同一段。
fn groups(changes: &[Change], context: u32) -> impl Iterator<Item = &[Change]> {
    changes.chunk_by(move |a, b| b.0.start - a.0.end <= 2 * context)
}

/// 一段连同前后带的行，在两侧各是哪些行。
fn reach(group: &[Change], context: u32, counts: [u32; 2]) -> Change {
    let (first, last) = (&group[0], &group[group.len() - 1]);
    let above = context.min(first.0.start).min(first.1.start);
    let below = context.min(counts[0] - last.0.end).min(counts[1] - last.1.end);
    (first.0.start - above..last.0.end + below, first.1.start - above..last.1.end + below)
}

pub fn html_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

/// 各栏并排的 HTML 报告，带行号、差异底色和行内差异。`panes` 从左到右是每栏的名字和文本。
/// `hunk_context` 是差异前后带几行，`None` 全部。
pub fn html_report(panes: &[(Side, &str, &str)], comparison: &Comparison, hunk_context: Option<u32>) -> String {
    let lines: Vec<(Side, Vec<&str>)> = panes.iter().map(|(side, _, text)| (*side, lines_of(text))).collect();
    let mut out = format!(
        "<!DOCTYPE html>\n<html lang=\"{}\"><head><meta charset=\"utf-8\"><title>{}</title>\n",
        lang::current().code(),
        tr("nmerge 文件比较报告"),
    );
    out.push_str(
        "<style>\n\
         body{font:13px sans-serif;margin:12px}table{border-collapse:collapse;width:100%;table-layout:fixed}\n\
         th{background:#99b4d1;text-align:left;padding:3px 6px;font-weight:normal;word-break:break-all}\n\
         td{vertical-align:top;padding:0 4px;font:12px 'Courier New',Menlo,monospace;white-space:pre-wrap;word-break:break-all}\n\
         .n{width:4em;text-align:right;color:#606060;background:#f0f0f0}.d{background:#efcb05}.g{background:#c0c0c0}\n\
         .i{background:#fbf2bf}.w{background:#f1e2ad}.gap td{background:#e8e8e8;text-align:center;color:#606060}\n\
         *{print-color-adjust:exact;-webkit-print-color-adjust:exact}\n</style></head><body>\n<table>\n",
    );
    let _ = writeln!(out, "<colgroup>{}</colgroup>", "<col style=\"width:4em\"><col>".repeat(panes.len()));
    out.push_str("<tr>");
    for (_, name, _) in panes {
        let _ = write!(out, "<th colspan=\"2\">{}</th>", html_escape(name));
    }
    out.push_str("</tr>\n");
    let cell = |out: &mut String, (side, lines): &(Side, Vec<&str>), line: Option<u32>, class: &str| {
        let Some(line) = line else {
            out.push_str("<td class=\"n\"></td><td class=\"g\"></td>");
            return;
        };
        let _ = write!(out, "<td class=\"n\">{}</td><td class=\"{class}\">", line + 1);
        let text = lines[line as usize];
        // 行内差异的列是 UTF-16 单元，要换成字节。
        let mut done = 0;
        let spans = comparison.inline(*side);
        let from = spans.partition_point(|s| s.line < line);
        for span in spans[from..].iter().take_while(|s| s.line == line) {
            let (start, end) = (byte_at(text, span.columns.start), byte_at(text, span.columns.end));
            let _ = write!(out, "{}<span class=\"w\">{}</span>", html_escape(&text[done..start]), html_escape(&text[start..end]));
            done = end;
        }
        out.push_str(&html_escape(&text[done..]));
        out.push_str("</td>");
    };
    // 两处差异之间相同的行；太长时只留靠近差异的几行。
    let same = |out: &mut String, starts: &[u32], count: u32, first: bool, last: bool| {
        let (head, tail) = match hunk_context {
            None => (count, 0),
            Some(n) => (if first { 0 } else { n.min(count) }, if last { 0 } else { n.min(count) }),
        };
        let row = |out: &mut String, i: u32| {
            out.push_str("<tr>");
            for (pane, start) in lines.iter().zip(starts) {
                cell(out, pane, Some(start + i), "");
            }
            out.push_str("</tr>\n");
        };
        if head + tail >= count {
            (0..count).for_each(|i| row(out, i));
            return;
        }
        (0..head).for_each(|i| row(out, i));
        let left_out = fill!("…… 省略 {0} 行 ……", [count - head - tail]);
        let _ = writeln!(out, "<tr class=\"gap\"><td colspan=\"{}\">{left_out}</td></tr>", 2 * lines.len());
        (count - tail..count).for_each(|i| row(out, i));
    };
    let mut starts = vec![0; lines.len()];
    for (i, h) in comparison.hunks.iter().enumerate() {
        same(&mut out, &starts, h.range(lines[0].0).start - starts[0], i == 0, false);
        let class = if h.ignored { "i" } else { "d" };
        for row in 0..h.rows() {
            out.push_str("<tr>");
            for pane in &lines {
                let own = h.range(pane.0);
                cell(&mut out, pane, Some(own.start + row).filter(|l| *l < own.end), class);
            }
            out.push_str("</tr>\n");
        }
        starts = lines.iter().map(|(side, _)| h.range(*side).end).collect();
    }
    let rest = lines[0].1.len() as u32 - starts[0];
    same(&mut out, &starts, rest, comparison.hunks.is_empty(), true);
    let end = fill!("共 {0} 处差异。由 nmerge 生成。", [comparison.significant()]);
    let _ = writeln!(out, "</table>\n<p>{end}</p></body></html>");
    out
}

fn byte_at(text: &str, column: u32) -> usize {
    let mut left = column;
    for (at, c) in text.char_indices() {
        if left == 0 {
            return at;
        }
        left = left.saturating_sub(c.len_utf16() as u32);
    }
    text.len()
}
