//! 几栏一起滚动，以及“差异上下文”藏起来的行。
//!
//! 位置有两种数法。“行”是对齐后的第几行，藏起来的也算；“露出的行”不算藏起来的，
//! 乘上行高就是编辑器的滚动位置。

use std::{ops::Range, time::{Duration, Instant}};

use nmerge_core::{Side, Skip};
use nsh_base::{Editor, editor::{EditorApi, EditorFoldRange}};
use nsh_core::prelude::*;

use crate::store::{Store, Viewport};

/// 一栏停下这么久以后，另一栏才能反过来带动它。
const LEAD: Duration = Duration::from_millis(150);

/// 第 `row` 行前面露出几行。藏起来的行算在它上面露出的那一行之后。
fn shown_before(skips: &[Skip], row: f32) -> f32 {
    let hidden = |s: &Skip| (row - s.rows.start as f32).clamp(0.0, s.rows.len() as f32);
    row - skips.iter().map(hidden).sum::<f32>()
}

/// [`shown_before`] 反过来。
fn row_of_shown(skips: &[Skip], shown: f32) -> f32 {
    let mut row = shown;
    for s in skips {
        if row >= s.rows.start as f32 {
            row += s.rows.len() as f32;
        }
    }
    row
}

impl Store {
    pub fn row_height(&self) -> f32 {
        self.view.with(|v| v.line_height()) * font_scale()
    }

    /// 视口现在从第几行到第几行。
    pub fn visible_rows(&self) -> (f32, f32) {
        let (height, view) = (self.row_height(), self.viewport.get());
        self.skips.with(|s| (row_of_shown(s, view.top / height), row_of_shown(s, (view.top + view.height) / height)))
    }

    /// 让对齐后的这几行可见；已经看得见就不动，否则上方留五行。
    pub fn reveal_rows(&self, row: u32, rows: u32) {
        let height = untracked(|| self.row_height());
        let view = self.viewport.get_untracked();
        let top = self.skips.with_untracked(|s| shown_before(s, row as f32)) * height;
        let bottom = top + rows as f32 * height;
        if top >= view.top && bottom <= view.top + view.height {
            // 设光标可能已让编辑器自己滚动，仍要回到原位。
            self.scroll_to(view.top);
        } else {
            self.scroll_to((top - 5.0 * height).max(0.0));
        }
    }

    /// 让第 `row` 行到视口中间。
    pub fn center_row(&self, row: f32) {
        let shown = self.skips.with_untracked(|s| shown_before(s, row));
        self.scroll_to((shown * untracked(|| self.row_height()) - self.viewport.get_untracked().height / 2.0).max(0.0));
    }

    fn wrapped(&self) -> bool {
        self.view.with_untracked(|v| v.wrap)
    }

    /// 各栏一起滚到 `y`。
    pub fn scroll_to(&self, y: f32) {
        let shown = y / untracked(|| self.row_height());
        let row = self.skips.with_untracked(|s| row_of_shown(s, shown)) as u32;
        for &side in self.sides() {
            let Some(api) = self.pane(side).api() else { continue };
            if self.wrapped() {
                api.reveal_line_at_top(self.compared.with_untracked(|c| c.comparison.line_at(side, row)));
            } else {
                api.set_scroll_offset(point(api.scroll_offset().x, px(y)));
            }
        }
    }

    /// `side` 滚动了：别的栏跟上。
    pub fn scrolled(&self, side: Side, offset: Point<Points>, height: Points) {
        let Some(this) = self.pane(side).api() else { return };
        let others = || self.sides().iter().copied().filter(|s| *s != side).filter_map(|s| Some((s, self.pane(s).api()?)));
        // 消息比滚动晚到。编辑器已经滚到别处时这条作废，否则两栏会各按对方的旧消息
        // 互相带动，永远停不下来。
        if this.scroll_offset() != offset {
            return;
        }
        self.pane(side).scroll_x.set(offset.x.0);
        // 连续跳转时两栏各有几条消息在路上，上面的检查分不清，所以被带动的一栏
        // 在这段时间里报告的位置一律不算。
        let now = Instant::now();
        if self.leader.get().is_some_and(|(leader, at)| leader != side && now - at < LEAD) {
            self.settle(side);
            return;
        }
        self.leader.replace(Some((side, now)));
        if self.wrapped() {
            // 折行后两栏的行高不同，只能让最上面的一行对齐。
            let shown = this.visible_range();
            let (row, end) = self.compared.with_untracked(|c| {
                (c.comparison.row_of(side, shown.start.line), c.comparison.row_of(side, shown.end.line) + 1)
            });
            let line_height = untracked(|| self.row_height());
            let place = |row: u32| self.skips.with_untracked(|s| shown_before(s, row as f32)) * line_height;
            self.viewport.set(Viewport { top: place(row), height: place(end) - place(row) });
            for (s, other) in others() {
                let line = self.compared.with_untracked(|c| c.comparison.line_at(s, row));
                if other.visible_range().start.line != line {
                    other.reveal_line_at_top(line);
                }
            }
            return;
        }
        self.viewport.set(Viewport { top: offset.y.0, height: height.0 });
        if self.offsets[side.index()].replace(offset) == offset {
            return;
        }
        for (s, other) in others() {
            if other.scroll_offset() == offset {
                continue;
            }
            other.set_scroll_offset(offset);
            // 别的栏的行可能更短，横向滚不到同样远：记下它实际停的位置，
            // 它随后报告这个位置时就不会再反过来带动这一栏。
            self.offsets[s.index()].replace(other.scroll_offset());
        }
    }

    /// 不算数的滚动里也可能有用户自己滚的。等路上的消息都到了再看一次，
    /// 两栏还没对齐就以 `side` 为准。
    fn settle(&self, side: Side) {
        if self.settling.replace(true) {
            return;
        }
        let this = *self;
        let check = move || {
            this.settling.replace(false);
            if this.leader.get().is_some_and(|(_, at)| at.elapsed() < LEAD) {
                return this.settle(side);
            }
            let Some(moved) = this.pane(side).api() else { return };
            let offset = moved.scroll_offset();
            let apart = |s: &Side| this.pane(*s).api().is_some_and(|o| o.scroll_offset().y != offset.y);
            if this.wrapped() || this.sides().iter().any(apart) {
                this.scrolled(side, offset, px(this.viewport.get_untracked().height));
            }
        };
        self.owner.run(|| drop(set_timeout(LEAD, check)));
    }

    // 差异上下文

    /// 在编辑器里把该藏的行折叠起来。对比结果或上下文一变就重来。
    pub fn keep_folded(&self, side: Side, editor: &ComponentRef<Editor>) {
        let (this, editor) = (*self, editor.clone());
        let api = move || editor.api::<EditorApi>();
        effect(move || {
            this.compared.with(|_| {});
            let folds = this.skips.with(|s| folds(s, side));
            if api().is_some_and(|api| api.folds() == folds) {
                return;
            }
            // 刚打开上下文时，编辑器要到下一轮才接受折叠。
            let api = api.clone();
            set_timeout(Duration::ZERO, move || {
                if let Some(api) = api() {
                    let offset = api.scroll_offset();
                    api.set_folds(folds.clone());
                    api.set_scroll_offset(offset);
                }
            });
        });
    }

    /// 光标或查找到了藏起来的行，编辑器会自己展开那一段：另一栏也展开。
    pub fn folds_changed(&self, side: Side, folds: &[EditorFoldRange]) {
        // 打字时折叠跟着文本移动，段数不变，等重新对比后再摆。
        if folds.len() < self.skips.with_untracked(|s| self::folds(s, side).len()) {
            let within = |lines: &Range<u32>| {
                let at = folds.partition_point(|f| f.end_line < lines.start);
                folds.get(at).is_some_and(|f| f.start_line < lines.start && lines.end - 1 <= f.end_line)
            };
            self.skips.update(|s| s.retain(|s| s.range(side).is_empty() || within(&s.range(side))));
        }
    }
}

/// 编辑器从露在外面的那一行开始折叠。挨在一起的几段（中间露出来的是补的空行）并成一段。
fn folds(skips: &[Skip], side: Side) -> Vec<EditorFoldRange> {
    let mut folds: Vec<EditorFoldRange> = Vec::new();
    for lines in skips.iter().map(|s| s.range(side)).filter(|r| !r.is_empty()) {
        match folds.last_mut().filter(|f| f.end_line + 1 == lines.start) {
            Some(fold) => fold.end_line = lines.end - 1,
            None => folds.push(EditorFoldRange::new(lines.start - 1, lines.end - 1)),
        }
    }
    folds
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_and_shown_rows_are_inverse() {
        let skip = |rows: std::ops::Range<u32>| Skip { left: rows.clone(), right: rows.clone(), middle: 0..0, rows };
        let skips = [skip(1..4), skip(8..10)];
        assert_eq!(shown_before(&skips, 5.0), 2.0);
        assert_eq!(shown_before(&skips, 12.0), 7.0);
        for (shown, row) in [(0.0, 0.0), (1.0, 4.0), (2.5, 5.5), (5.0, 10.0)] {
            assert_eq!(row_of_shown(&skips, shown), row);
            assert_eq!(shown_before(&skips, row), shown);
        }
    }
}
