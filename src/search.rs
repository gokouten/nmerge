//! 查找、替换和书签。匹配由 NSH 编辑器完成。

use nmerge_core::Side;
use nsh_base::editor::{EditorCommand, EditorPosition, EditorSearch, EditorSearchResult, EditorSelection};
use nsh_core::prelude::*;

use crate::store::Store;
use nmerge_core::lang::{fill, tr};

/// 查找对话框的内容。查找和替换共用，关掉再开还在。
#[derive(Clone, Copy)]
pub struct Find {
    pub query: Signal<String>,
    pub replacement: Signal<String>,
    pub whole_word: Signal<bool>,
    pub match_case: Signal<bool>,
    pub regex: Signal<bool>,
    pub stop_at_end: Signal<bool>,
    pub keep_open: Signal<bool>,
    pub in_selection: Signal<bool>,
    /// 活动窗格里的匹配情况。
    pub result: Signal<EditorSearchResult>,
}

impl Find {
    pub fn new() -> Find {
        Find {
            query: signal(String::new()),
            replacement: signal(String::new()),
            whole_word: signal(false),
            match_case: signal(false),
            regex: signal(false),
            stop_at_end: signal(false),
            keep_open: signal(false),
            in_selection: signal(false),
            result: signal(EditorSearchResult::default()),
        }
    }

    /// 交给编辑器的查找条件。
    pub fn search(&self) -> Option<EditorSearch> {
        let query = self.query.get();
        if query.is_empty() {
            return None;
        }
        let mut search = EditorSearch::new(query);
        search.whole_word = self.whole_word.get();
        search.case_sensitive = self.match_case.get();
        search.regex = self.regex.get();
        search.in_selection = self.in_selection.get();
        Some(search)
    }
}

impl Store {
    /// 打开查找时，选中的文字（一行以内）就是要找的。
    pub fn prefill_query(&self) {
        if let Some(api) = self.pane(self.active.get_untracked()).focused() {
            let text = api.selected_text();
            if !text.is_empty() && !text.contains('\n') {
                self.find.query.set(text);
            }
        }
    }

    /// 选中下一个或上一个匹配。返回有没有找到。
    pub fn find_next(&self, forward: bool) -> bool {
        let Some(api) = self.pane(self.active.get_untracked()).api() else { return false };
        let query = self.find.query.get_untracked();
        if query.is_empty() {
            return false;
        }
        let place = |s: &EditorSelection| (s.head.line, s.head.column).min((s.anchor.line, s.anchor.column));
        let before = api.selections();
        api.run(if forward { EditorCommand::FindNext } else { EditorCommand::FindPrevious });
        let after = api.selections();
        let (Some(from), Some(to)) = (before.last(), after.last()) else { return false };
        if self.find.result.with_untracked(|r| r.count == 0) {
            self.say(fill!("没有找到“{query}”。", query));
            return false;
        }
        let wrapped = if forward { place(to) <= place(from) && before != after } else { place(to) >= place(from) && before != after };
        // 只有一个匹配且已选中时，选区不动，也算转了一圈。
        if self.find.stop_at_end.get_untracked() && (wrapped || (before == after && from.anchor != from.head)) {
            api.set_selections(before);
            self.say(tr("已经到头，没有更多匹配。"));
            return false;
        }
        self.say("");
        true
    }

    /// 对话框里显示的匹配数。
    pub fn find_status(&self) -> SharedString {
        if self.find.query.with(|q| q.is_empty()) {
            return SharedString::default();
        }
        self.find.result.with(|r| match (&r.error, r.count, r.current) {
            (Some(_), ..) => tr("正则表达式有误").into(),
            (_, 0, _) => tr("没有匹配").into(),
            (_, n, Some(i)) => fill!("第 {0} 个，共 {n} 个", n, [i + 1]).into(),
            (_, n, _) => fill!("共 {n} 个匹配", n).into(),
        })
    }

    fn writable(&self) -> bool {
        let side = self.active.get_untracked();
        let writable = !self.pane(side).read_only.get_untracked();
        if !writable {
            self.say(tr("当前窗格是只读的"));
        }
        writable
    }

    /// 替换选中的匹配并找下一个；没有选中匹配时先找。
    pub fn replace_one(&self) {
        let side = self.active.get_untracked();
        let Some(api) = self.pane(side).api().filter(|_| self.writable()) else { return };
        if self.find.result.with_untracked(|r| r.current.is_none()) {
            self.find_next(true);
            return;
        }
        api.replace(self.find.replacement.get_untracked());
        // 替换后编辑器自己会选中下一个。
        self.edited(side, api.value().into());
    }

    pub fn replace_all(&self) {
        let side = self.active.get_untracked();
        let Some(api) = self.pane(side).api().filter(|_| self.writable()) else { return };
        let done = api.replace_all(self.find.replacement.get_untracked());
        self.edited(side, api.value().into());
        self.say(fill!("替换了 {0} 处", [done.count]));
    }

    // 书签

    pub fn toggle_bookmark(&self) {
        let pane = self.pane(self.active.get_untracked());
        let (line, _) = pane.caret.get_untracked();
        pane.bookmarks.update(|b| match b.binary_search(&line) {
            Ok(i) => drop(b.remove(i)),
            Err(i) => b.insert(i, line),
        });
    }

    /// 到下一个或上一个书签，到头后从另一头继续。
    pub fn next_bookmark(&self, forward: bool) {
        let side = self.active.get_untracked();
        let pane = self.pane(side);
        let (line, _) = pane.caret.get_untracked();
        let target = pane.bookmarks.with_untracked(|b| {
            if forward {
                b.iter().find(|l| **l > line).or(b.first()).copied()
            } else {
                b.iter().rev().find(|l| **l < line).or(b.last()).copied()
            }
        });
        match target {
            Some(line) => self.go_to_line(side, line),
            None => self.say(tr("没有书签")),
        }
    }

    pub fn clear_bookmarks(&self) {
        self.pane(self.active.get_untracked()).bookmarks.set(Vec::new());
    }

    // 同步点

    /// 在各栏光标所在的行切开，前后两段分开比较。活动窗格的光标已经在同步点上时去掉它。
    pub fn toggle_sync(&self) {
        let active = self.active.get_untracked().index();
        let mut point = [0; 3];
        let mut counts = [usize::MAX; 3];
        for side in self.sides() {
            let pane = self.pane(*side);
            point[side.index()] = pane.caret.get_untracked().0;
            counts[side.index()] = pane.text.with_untracked(|t| t.split('\n').count());
        }
        let mut points = self.sync.get_untracked();
        if let Some(i) = points.iter().position(|p| p[active] == point[active]) {
            points.remove(i);
            self.say(tr("已去掉同步点"));
        } else {
            points.push(point);
            points.sort_by_key(|p| p[active]);
            // 每一栏的次序都要一致，不然对不齐。
            let in_order = self.sides().iter().map(|s| s.index()).all(|s| {
                let lines: Vec<u32> = points.iter().map(|p| p[s]).collect();
                lines[0] > 0 && lines.is_sorted_by(|a, b| a < b) && (lines[lines.len() - 1] as usize) < counts[s]
            });
            if !in_order {
                return self.say(tr("这几行不能加同步点：开头不行，也不能与已有的同步点交叉"));
            }
            self.say(tr("已添加同步点：从各栏光标所在的行起，前后分开比较"));
        }
        self.sync.set(points);
    }

    pub fn clear_sync(&self) {
        if self.sync.with_untracked(|s| !s.is_empty()) {
            self.sync.set(Vec::new());
        }
    }

    /// 给每个匹配所在的行加书签（“标记所有”）。
    pub fn bookmark_matches(&self) {
        let pane = self.pane(self.active.get_untracked());
        let Some(api) = pane.api() else { return };
        let count = self.find.result.with_untracked(|r| r.count);
        if count == 0 {
            self.say(tr("没有匹配"));
            return;
        }
        // 编辑器不给出全部匹配的位置，只能逐个走一遍再回到原处。
        let (selections, offset) = (api.selections(), api.scroll_offset());
        let mut lines = pane.bookmarks.get_untracked();
        for _ in 0..count {
            api.run(EditorCommand::FindNext);
            lines.extend(api.selections().last().map(|s| s.anchor.line.min(s.head.line)));
        }
        lines.sort_unstable();
        lines.dedup();
        api.set_selections(selections);
        api.set_scroll_offset(offset);
        pane.bookmarks.set(lines);
    }

    /// 光标到 `line` 并滚到可见处。
    pub fn go_to_line(&self, side: Side, line: u32) {
        let compared = self.fresh();
        let line = line.min(compared.comparison.line_counts[side.index()].saturating_sub(1));
        self.active.set(side);
        if let Some(api) = self.pane(side).api() {
            api.set_selections(vec![EditorSelection::caret(EditorPosition::new(line, 0))]);
            api.focus();
        }
        self.reveal_rows(compared.comparison.row_of(side, line), 1);
    }

    /// 光标所在的行移到了哪一栏的哪一行，见 `Command::GoToMoved`。
    pub fn moved_from_caret(&self, later: bool) -> Option<(Side, u32)> {
        let pair = match (self.three, later) {
            (false, false) => [Side::Left, Side::Right],
            (false, true) => return None,
            (true, false) => [Side::Left, Side::Middle],
            (true, true) => [Side::Middle, Side::Right],
        };
        let from = self.active.get();
        let to = *pair.iter().find(|s| **s != from).filter(|_| pair.contains(&from))?;
        let line = self.pane(from).focused()?.selections().last()?.head.line;
        self.compared.with(|c| c.comparison.moved_line(from, line, to)).map(|line| (to, line))
    }

    pub fn go_to_moved(&self, later: bool) {
        if let Some((side, line)) = untracked(|| self.moved_from_caret(later)) {
            self.go_to_line(side, line);
        }
    }

    /// 选中离对齐后的第 `row` 行最近的差异。
    pub fn go_to_nearest(&self, row: u32) {
        let compared = self.fresh();
        let away = |h: &nmerge_core::Hunk| if row < h.row { h.row - row } else { row.saturating_sub(h.row + h.rows().max(1) - 1) };
        let found = compared.comparison.hunks.iter().enumerate().filter(|(_, h)| !h.ignored).min_by_key(|(_, h)| away(h));
        if let Some((i, _)) = found {
            self.go_to(i);
        }
    }

    /// 光标放到一行里的一列，都从 0 数。
    pub fn go_to_position(&self, side: Side, line: u32, column: u32) {
        self.go_to_line(side, line);
        if let Some(api) = self.pane(side).api() {
            let line = api.selections().last().map_or(line, |s| s.head.line);
            api.set_selections(vec![EditorSelection::caret(EditorPosition::new(line, column))]);
        }
    }

    /// 选中计数里的第 `n` 处差异（从 0 数）。
    pub fn go_to_ordinal(&self, n: usize) {
        let compared = self.fresh();
        let found = compared.comparison.hunks.iter().enumerate().filter(|(_, h)| !h.ignored).nth(n).map(|(i, _)| i);
        if let Some(i) = found {
            self.go_to(i);
        }
    }
}

/// 文本从 `old` 改成 `new` 后书签跟着行走：改动之后的整体平移，删掉的行去掉书签。
pub fn moved(lines: &[u32], old: &str, new: &str) -> Vec<u32> {
    let (a, b): (Vec<_>, Vec<_>) = (old.split('\n').collect(), new.split('\n').collect());
    let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let room = a.len().min(b.len()) - head;
    let tail = a.iter().rev().zip(b.iter().rev()).take(room).take_while(|(x, y)| x == y).count();
    let (old_end, new_end) = (a.len() - tail, b.len() - tail);
    let mut out: Vec<u32> = lines
        .iter()
        .filter_map(|&l| {
            let l = l as usize;
            let to = if l < head {
                l
            } else if l >= old_end {
                l - old_end + new_end
            } else if l < new_end {
                l
            } else {
                return None;
            };
            Some(to as u32)
        })
        .collect();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::moved;

    #[test]
    fn bookmarks_follow_their_lines() {
        // 前面插入两行，后面的书签下移。
        assert_eq!(moved(&[0, 2], "a\nb\nc", "a\nx\ny\nb\nc"), [0, 4]);
        // 删掉的行带走书签。
        assert_eq!(moved(&[1, 2], "a\nb\nc", "a\nc"), [1]);
        // 改字不影响。
        assert_eq!(moved(&[1], "a\nb\nc", "a\nB\nc"), [1]);
    }
}
