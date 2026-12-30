//! 二进制比较：十六进制和字符并排，同一个位置的字节对着比，可以直接改。

mod codec;
mod command;
mod dialogs;
mod edit;
mod tools;
mod view;

use std::{ops::Range, path::Path, sync::Arc};

use nmerge_core::{ByteComparison, Bytes, Filter, Odd, Side, Stamp, html_escape};
use nsh_core::prelude::*;

pub use command::HexCommand;
pub use view::binary_view;

use crate::{
    app::App,
    command::Command::{self, *},
    files::{Content, Files},
    ui::theme::{FONT_SIZE, LINE_HEIGHT},
};
use nmerge_core::lang::{fill, tr};

/// 二进制比较的设置，会保存。
#[derive(Clone, PartialEq, Debug)]
pub struct BinarySettings {
    /// 哪些文件总按二进制比较。里面有空字节的文件不管叫什么都是。
    pub patterns: String,
    /// 每行多少个字节。
    pub row: usize,
    /// 几个字节的数，高位在前。
    pub big_endian: bool,
}

impl Default for BinarySettings {
    fn default() -> BinarySettings {
        BinarySettings { patterns: "*.bin;*.frx".to_owned(), row: 16, big_endian: false }
    }
}

impl BinarySettings {
    pub fn takes(&self, name: &str) -> bool {
        !self.patterns.trim().is_empty() && Filter::new(&self.patterns).takes_file(name)
    }
}

#[derive(Default)]
pub struct Matched {
    pub comparison: ByteComparison,
    contents: Vec<Arc<Bytes>>,
}

impl Content for Bytes {
    type Options = ();
    type Comparison = Matched;

    fn load(path: &Path) -> Result<(Bytes, Stamp), String> {
        Bytes::load(path).map_err(|e| e.to_string())
    }

    fn save(&self, path: &Path, _: bool, _: Side, (): &()) -> Result<Stamp, String> {
        self.save(path).map_err(|e| e.to_string())
    }

    fn compare(contents: &[Arc<Bytes>], (): &()) -> Matched {
        let all: Vec<&Bytes> = contents.iter().map(|c| &**c).collect();
        Matched { comparison: ByteComparison::new(&all), contents: contents.to_vec() }
    }

    fn differences(matched: &Matched) -> Vec<Odd> {
        matched.comparison.odds.clone()
    }

    fn copy(matched: &Matched, chosen: &[usize], from: Side, (_, target): (Side, &Bytes)) -> Bytes {
        matched.comparison.copy(chosen, &matched.contents[from.index()], target)
    }
}

/// 一个二进制比较。各栏的光标、选区和滚动位置是同一个。
#[derive(Clone, Copy)]
pub struct Binaries {
    pub app: App,
    pub files: Files<Bytes>,
    /// 滚到第几行、横着滚了多少点。
    top: Signal<f32>,
    left: Signal<f32>,
    /// 看得见的行数和宽度。
    viewport: Signal<(f32, f32)>,
    caret: Signal<usize>,
    /// 选区从哪里开始；没有选区时与 `caret` 相同。选区含两头。
    anchor: Signal<Option<usize>>,
    /// 光标在字符那一边，不在十六进制那边。
    in_text: Signal<bool>,
    /// 一个字节已经输入了前一半。
    half: Signal<bool>,
    /// 输入时插入，而不是盖掉原来的。
    inserting: Signal<bool>,
    /// 书签：位置和名字，按位置排。各栏共用，改了内容位置不跟着动。
    bookmarks: Signal<Vec<(usize, String)>>,
    query: Signal<String>,
    replacement: Signal<String>,
    focus: [ElementRef; 3],
}

impl Binaries {
    pub fn new(app: App, three: bool) -> Binaries {
        let files = Files::new(app, three, ());
        let b = Binaries {
            app,
            files,
            top: signal(0.0),
            left: signal(0.0),
            viewport: signal((1.0, 0.0)),
            caret: signal(0),
            anchor: signal(None),
            in_text: signal(false),
            half: signal(false),
            inserting: signal(false),
            bookmarks: signal(Vec::new()),
            query: signal(String::new()),
            replacement: signal(String::new()),
            focus: std::array::from_fn(|_| element_ref()),
        };
        effect(move || {
            if files.reveal.get() > 0 {
                untracked(|| {
                    let range = files.current.get().and_then(|i| files.compared.with(|c| c.comparison.ranges.get(i).cloned()));
                    if let Some(range) = range {
                        b.move_to(range.start, false);
                    }
                });
            }
        });
        b
    }

    fn bytes(&self, side: Side) -> crate::files::Held<Bytes> {
        self.files.slot(side).content.get()
    }

    fn longest(&self) -> usize {
        self.files.sides().iter().map(|s| self.bytes(*s).len()).max().unwrap_or(0)
    }

    /// 行数。末尾多留一格，好在那里接着写。
    fn rows(&self) -> usize {
        self.longest() / self.row() + 1
    }

    /// 每行多少个字节。
    fn row(&self) -> usize {
        self.app.shared.binary.with(|s| s.row)
    }

    fn big_endian(&self) -> bool {
        self.app.shared.binary.with_untracked(|s| s.big_endian)
    }

    fn font_size(&self) -> f32 {
        self.app.shared.view.with(|v| v.font_size())
    }

    fn line_height(&self) -> f32 {
        self.font_size() * LINE_HEIGHT / FONT_SIZE
    }

    // 移动

    fn scroll_to(&self, row: f32) {
        let most = untracked(|| self.rows() as f32 - self.viewport.get().0.floor());
        self.top.set(row.min(most).max(0.0));
    }

    /// 光标移到 `at`；`select` 时把选区带过去。
    fn move_to(&self, at: usize, select: bool) {
        let at = at.min(untracked(|| self.longest()));
        let row_size = untracked(|| self.row());
        batch(|| {
            let anchor = self.anchor.get_untracked().or(select.then(|| self.caret.get_untracked()));
            self.anchor.set(anchor.filter(|_| select));
            self.caret.set(at);
            self.half.set(false);
            let (row, top, seen) = ((at / row_size) as f32, self.top.get_untracked(), self.viewport.get_untracked().0.floor());
            if row < top {
                self.scroll_to(row);
            } else if row > top + seen - 1.0 {
                self.scroll_to(row - seen + 1.0);
            }
        });
    }

    /// 选中的范围。
    fn selection(&self) -> Option<std::ops::Range<usize>> {
        let (anchor, caret) = (self.anchor.get()?, self.caret.get());
        Some(anchor.min(caret)..anchor.max(caret) + 1)
    }

    /// 选中的，或者光标处的那一个字节，不超出活动窗格的末尾。
    fn chosen(&self) -> std::ops::Range<usize> {
        let caret = self.caret.get();
        let len = self.bytes(self.files.active.get()).len();
        let range = self.selection().unwrap_or(caret..caret + 1);
        range.start.min(len)..range.end.min(len)
    }

    fn key(&self, e: &KeyEvent) {
        let (caret, m) = (self.caret.get_untracked(), e.modifiers);
        let row = untracked(|| self.row());
        let page = self.viewport.get_untracked().0.floor().max(1.0) as usize * row;
        let whole = m.ctrl || m.cmd;
        if m.alt {
            return;
        }
        let to = match &*e.key {
            "ArrowLeft" => caret.saturating_sub(1),
            "ArrowRight" => caret + 1,
            "ArrowUp" if whole => return self.scroll_to(self.top.get_untracked() - 1.0),
            "ArrowDown" if whole => return self.scroll_to(self.top.get_untracked() + 1.0),
            // 第一行再往上不动，免得列跑掉。
            "ArrowUp" => if caret >= row { caret - row } else { caret },
            "ArrowDown" => caret + row,
            "PageUp" => if caret >= page { caret - page } else { caret % row },
            "PageDown" => caret + page,
            "Home" => if whole { 0 } else { caret - caret % row },
            "End" => if whole { usize::MAX } else { caret - caret % row + row - 1 },
            "Insert" => return self.inserting.update(|i| *i = !*i),
            "Backspace" => {
                let range = untracked(|| self.selection()).unwrap_or(caret.saturating_sub(1)..caret);
                return self.replace(range, &[]);
            }
            "Delete" => return self.replace(untracked(|| self.chosen()), &[]),
            _ => return,
        };
        self.move_to(to, m.shift);
    }

    // 修改

    fn replace(&self, range: std::ops::Range<usize>, new: &[u8]) {
        let side = self.files.active.get_untracked();
        let mut bytes = Bytes::clone(&untracked(|| self.bytes(side)));
        let range = range.start.min(bytes.len())..range.end.min(bytes.len());
        if range.is_empty() && new.is_empty() {
            return;
        }
        bytes.splice(range.clone(), new);
        self.files.change(side, bytes);
        self.move_to(range.start + new.len(), false);
    }

    /// 键盘输入。十六进制那边两下一个字节；字符那边按 UTF-8 写进去。
    fn typed(&self, text: &str) {
        let side = self.files.active.get_untracked();
        if self.files.slot(side).read_only.get_untracked() {
            return self.files.say(tr("这一栏是只读的"));
        }
        let (caret, inserting) = (self.caret.get_untracked(), self.inserting.get_untracked());
        if self.in_text.get_untracked() {
            let end = if inserting { caret } else { caret + text.len() };
            return self.replace(untracked(|| self.selection()).unwrap_or(caret..end), text.as_bytes());
        }
        for digit in text.chars().filter_map(|c| c.to_digit(16)) {
            let (caret, digit) = (self.caret.get_untracked(), digit as u8);
            if self.half.get_untracked() {
                let first = untracked(|| self.bytes(side)).get(caret).unwrap_or(0);
                self.replace(caret..caret + 1, &[first & 0xF0 | digit]);
            } else {
                let old = untracked(|| self.bytes(side)).get(caret).filter(|_| !inserting).unwrap_or(0);
                let end = if inserting { caret } else { caret + 1 };
                self.replace(untracked(|| self.selection()).unwrap_or(caret..end), &[digit << 4 | old & 0x0F]);
                let at = self.caret.get_untracked() - 1;
                self.move_to(at, false);
                self.half.set(true);
            }
        }
    }

    /// 在十六进制那边复制成 `0A 1B`，字符那边复制成文字。
    fn copy(&self) {
        let bytes = untracked(|| self.bytes(self.files.active.get()).slice(self.chosen()));
        let _ = set_clipboard_text(if self.in_text.get_untracked() {
            String::from_utf8_lossy(&bytes).into_owned()
        } else {
            bytes.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
        });
    }

    fn paste(&self) {
        let this = *self;
        self.app.start(async move {
            let text = clipboard_text().await;
            let new = if this.in_text.get_untracked() { Some(text.into_bytes()) } else { parse_hex(&text) };
            let Some(new) = new else { return this.files.say(tr("剪贴板里不是十六进制数")) };
            let caret = this.caret.get_untracked();
            let end = if this.inserting.get_untracked() { caret } else { caret + new.len() };
            this.replace(untracked(|| this.selection()).unwrap_or(caret..end), &new);
        });
    }

    /// 找下一处或上一处。查的是十六进制数，写在引号里的是文字。
    fn find(&self, forward: bool) -> bool {
        let query = self.query.get_untracked();
        let Some(what) = bytes_of(&query).filter(|w| !w.is_empty()) else {
            self.files.say(tr("请填十六进制数，如 0D 0A，或引号里的文字，如 \"abc\""));
            return false;
        };
        let bytes = untracked(|| self.bytes(self.files.active.get()));
        let start = untracked(|| self.selection()).map_or(self.caret.get_untracked(), |s| s.start);
        let from = if forward && self.anchor.get_untracked().is_some() { start + 1 } else { start };
        // 到头以后绕回来。
        let around = if forward { 0 } else { bytes.len() };
        let found = bytes.find(&what, from, forward).or_else(|| bytes.find(&what, around, forward));
        match found {
            Some(at) => {
                self.move_to(at, false);
                self.move_to(at + what.len() - 1, true);
                self.anchor.set(Some(at));
                self.files.say(tr("找到了"));
            }
            None => self.files.say(tr("没有找到")),
        }
        found.is_some()
    }

    // 书签

    /// 同一个位置只留一个书签，新名字换掉旧的。
    fn mark(&self, at: usize, name: String) {
        self.bookmarks.update(|b| match b.binary_search_by_key(&at, |(at, _)| *at) {
            Ok(i) => b[i].1 = name,
            Err(i) => b.insert(i, (at, name)),
        });
    }

    fn toggle_bookmark(&self) {
        let at = self.caret.get_untracked();
        match self.bookmarks.with_untracked(|b| b.binary_search_by_key(&at, |(at, _)| *at)) {
            Ok(i) => self.bookmarks.update(|b| drop(b.remove(i))),
            Err(_) => self.mark(at, String::new()),
        }
    }

    /// 到头以后绕回来。
    fn next_bookmark(&self, forward: bool) {
        let at = self.caret.get_untracked();
        let target = self.bookmarks.with_untracked(|b| {
            let all = || b.iter().map(|(at, _)| *at);
            if forward { all().find(|b| *b > at).or(all().next()) } else { all().rev().find(|b| *b < at).or(all().next_back()) }
        });
        if let Some(at) = target {
            self.move_to(at, false);
        }
    }

    /// 替换选中的那一处，再找下一处。
    fn replace_one(&self) {
        let Some((what, new)) = self.exchange() else { return };
        let range = untracked(|| self.chosen());
        if untracked(|| self.bytes(self.files.active.get())).slice(range.clone()) == what {
            self.replace(range, &new);
        }
        self.find(true);
    }

    /// 光标后面（或前面）的全部替换。
    fn replace_all(&self, after: bool) {
        let Some((what, new)) = self.exchange() else { return };
        let bytes = untracked(|| self.bytes(self.files.active.get()));
        let at = untracked(|| self.chosen()).start;
        let range = if after { at..bytes.len() } else { 0..at };
        let (count, done) = edit::replaced(&bytes.slice(range.clone()), &what, &new);
        if count > 0 {
            self.replace(range, &done);
        }
        self.files.say(fill!("替换了 {count} 处", count));
    }

    /// 找什么、换成什么；换成空的就是删掉。
    fn exchange(&self) -> Option<(Vec<u8>, Vec<u8>)> {
        let what = bytes_of(&self.query.get_untracked()).filter(|w| !w.is_empty());
        let both = what.zip(bytes_of(&self.replacement.get_untracked()));
        if both.is_none() {
            self.files.say(tr("请填十六进制数，如 0D 0A，或引号里的文字，如 \"abc\""));
        }
        both
    }

    /// 网页报告：有差异的几行和它们前后各三行。
    pub async fn report(self) -> String {
        const AROUND: usize = 3;
        /// 差异到处都是时只写前面这么多行，免得网页大得打不开。
        const MOST: usize = 20_000;
        let per_row = untracked(|| self.row());
        let (ranges, contents) = self.files.compared.with_untracked(|c| (c.comparison.ranges.clone(), c.contents.clone()));
        let names: Vec<String> = untracked(|| self.files.sides().iter().map(|s| self.files.slot(*s).title()).collect());
        let sides = self.files.sides();
        let made = blocking(move || {
            let mut rows: Vec<Range<usize>> = Vec::new();
            for r in &ranges {
                let (from, to) = ((r.start / per_row).saturating_sub(AROUND), r.end.div_ceil(per_row) + AROUND);
                match rows.last_mut().filter(|last| from <= last.end) {
                    Some(last) => last.end = last.end.max(to),
                    None => rows.push(from..to),
                }
            }
            let longest = sides.iter().filter_map(|s| contents.get(s.index())).map(|b| b.len()).max().unwrap_or(0);
            let mut out = String::new();
            let mut written = 0;
            'all: for part in &rows {
                if part.start > 0 {
                    out.push_str(&format!("<tr class=\"gap\"><td colspan=\"{}\">……</td></tr>\n", sides.len()));
                }
                for row in part.start..part.end.min(longest.div_ceil(per_row)) {
                    out.push_str("<tr>");
                    for side in sides {
                        let line = contents.get(side.index()).map(|b| b.slice(row * per_row..(row + 1) * per_row));
                        out.push_str(&edit::row_html(row * per_row, line.as_deref().unwrap_or_default(), per_row, &ranges));
                    }
                    out.push_str("</tr>\n");
                    written += 1;
                    if written == MOST {
                        out.push_str(&format!("<tr class=\"gap\"><td colspan=\"{}\">{}</td></tr>\n", sides.len(), tr("…… 后面的省略 ……")));
                        break 'all;
                    }
                }
            }
            (ranges.len(), out)
        });
        let (count, rows) = made.await.unwrap_or_default();
        let heads: String = names.iter().map(|n| format!("<th>{}</th>", html_escape(n))).collect();
        format!(
            "<!DOCTYPE html>\n<html lang=\"{}\"><head><meta charset=\"utf-8\"><title>{}</title>\n<style>\n\
             body{{font:13px sans-serif;margin:12px}}table{{border-collapse:collapse}}\n\
             th{{background:#99b4d1;text-align:left;padding:3px 6px;font-weight:normal;word-break:break-all}}\n\
             td{{padding:0 8px;font:12px 'Courier New',Menlo,monospace;white-space:pre}}\n\
             .w{{background:#efcb05}}.gap td{{background:#e8e8e8;text-align:center;color:#606060}}\n\
             *{{print-color-adjust:exact;-webkit-print-color-adjust:exact}}\n</style></head><body>\n\
             <p>{}</p>\n<table>\n<tr>{heads}</tr>\n{rows}</table>\n</body></html>\n",
            nmerge_core::lang::current().code(),
            tr("nmerge 二进制比较报告"),
            if count == 0 { tr("完全相同").to_owned() } else { fill!("有 {count} 处差异", count) },
        )
    }

    // 命令

    pub fn enabled(&self, command: Command) -> bool {
        let writable = || !self.files.slot(self.files.active.get()).read_only.get();
        match command {
            GenerateReport => true,
            Copy => !self.chosen().is_empty(),
            Cut => !self.chosen().is_empty() && writable(),
            Paste | Replace => writable(),
            Hex(command) => self.hex_enabled(command),
            ToggleBookmark => true,
            NextBookmark | PreviousBookmark | ClearBookmarks => self.bookmarks.with(|b| !b.is_empty()),
            SelectAll | ZoomIn | ZoomOut | ZoomNormal | Find | FindAgain(_) | GoTo | LockPanes | SelectFont | DefaultFont => true,
            _ => self.files.enabled(command),
        }
    }

    pub fn checked(&self, command: Command) -> Option<bool> {
        match command {
            Hex(HexCommand::InsertMode) => Some(self.inserting.get()),
            LockPanes => Some(self.app.shared.view.with(|v| v.lock_panes)),
            _ => self.files.checked(command),
        }
    }

    pub fn run(&self, command: Command) {
        let view = |f: &dyn Fn(&mut crate::store::ViewOptions)| self.app.shared.view.update(|v| f(v));
        match command {
            Copy => self.copy(),
            Cut => {
                self.copy();
                self.replace(untracked(|| self.chosen()), &[]);
            }
            Paste => self.paste(),
            Replace => dialogs::replace(*self),
            Hex(command) => self.run_hex(command),
            ToggleBookmark => self.run_hex(HexCommand::ToggleBookmark),
            NextBookmark | PreviousBookmark => self.run_hex(HexCommand::NextBookmark(command == NextBookmark)),
            ClearBookmarks => self.run_hex(HexCommand::ClearBookmarks),
            SelectAll => {
                let len = untracked(|| self.bytes(self.files.active.get()).len());
                if len > 0 {
                    batch(|| {
                        self.anchor.set(Some(0));
                        self.caret.set(len - 1);
                    });
                }
            }
            ZoomIn => view(&|v| v.zoom = (v.zoom + 1).min(24)),
            ZoomOut => view(&|v| v.zoom = (v.zoom - 1).max(-6)),
            ZoomNormal => view(&|v| v.zoom = 0),
            LockPanes => view(&|v| v.lock_panes = !v.lock_panes),
            FindAgain(forward) if !self.query.with_untracked(|q| q.is_empty()) => drop(self.find(forward)),
            Find | FindAgain(_) => dialogs::find(*self),
            GenerateReport => crate::dialogs::report(self.app),
            GoTo => dialogs::go_to(*self),
            NextPane => {
                self.files.run(command);
                self.take_focus();
            }
            _ => self.files.run(command),
        }
    }

    fn take_focus(&self) {
        self.focus[self.files.active.get_untracked().index()].focus();
    }
}

/// 十六进制数，或引号里的文字。
fn bytes_of(text: &str) -> Option<Vec<u8>> {
    let quoted = text.trim().strip_prefix('"').map(|q| q.strip_suffix('"').unwrap_or(q));
    quoted.map(|q| q.as_bytes().to_vec()).or_else(|| parse_hex(text))
}

/// `0A 1B`、`0a1b`、`0x0A, 0x1B` 都认。
fn parse_hex(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    for part in text.split(|c: char| c.is_whitespace() || c == ',').filter(|p| !p.is_empty()) {
        let digits = part.strip_prefix("0x").or(part.strip_prefix("0X")).unwrap_or(part);
        if !digits.is_ascii() || digits.len() % 2 != 0 && digits.len() != 1 {
            return None;
        }
        for i in (0..digits.len()).step_by(2) {
            out.push(u8::from_str_radix(&digits[i..(i + 2).min(digits.len())], 16).ok()?);
        }
    }
    Some(out)
}

/// 位置的写法：十进制，或 `0x` 开头的十六进制。
fn parse_offset(text: &str) -> Option<usize> {
    let text = text.trim();
    match text.strip_prefix("0x").or(text.strip_prefix("0X")) {
        Some(hex) => usize::from_str_radix(hex, 16).ok(),
        None => text.parse().ok(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_is_read_in_the_usual_spellings() {
        for text in ["0A 1b", "0a1B", "0x0A, 0x1B", "\nA 1B"] {
            assert_eq!(parse_hex(text), Some(vec![0x0A, 0x1B]), "{text}");
        }
        assert_eq!((parse_hex("xyz"), parse_hex("123"), parse_hex("汉")), (None, None, None));
        assert_eq!((parse_offset(" 0x10 "), parse_offset("10"), parse_offset("ff")), (Some(16), Some(10), None));
    }
}
