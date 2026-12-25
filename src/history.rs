//! 两栏合在一起的撤销和重做。
//!
//! 编辑器各有各的历史，而复制差异改的是另一栏。这里记下两栏改动的先后，
//! 撤销时先撤最后改的那一栏，不管光标在哪边，与 WinMerge 相同。

use nmerge_core::Side;
use nsh_base::editor::EditorCommand;
use nsh_core::prelude::*;

use crate::{search::moved, store::{DocumentRef, Store}};

/// 一栏连续的一串改动，和它往回（或往前）走到头时的文本。
#[derive(Clone, PartialEq)]
struct Run {
    side: Side,
    until: SharedString,
}

/// 复制差异时带过去的换行符。它不在编辑器的文本里，撤销和重做时要另外换回来。
/// 两份依次是复制之前和之后的。
#[derive(Clone)]
pub struct EolStep {
    pub side: Side,
    pub texts: [SharedString; 2],
    pub documents: [DocumentRef; 2],
}

#[derive(Clone, Copy)]
pub struct History {
    eols: Stored<Vec<EolStep>>,
    undo: Signal<Vec<Run>>,
    redo: Signal<Vec<Run>>,
}

fn push(runs: Signal<Vec<Run>>, side: Side, until: SharedString) {
    if runs.with_untracked(|r| r.last().is_none_or(|r| r.side != side)) {
        runs.update(|r| r.push(Run { side, until }));
    }
}

fn clear(runs: Signal<Vec<Run>>) {
    if runs.with_untracked(|r| !r.is_empty()) {
        runs.set(Vec::new());
    }
}

impl History {
    pub fn new() -> History {
        History { eols: stored(Vec::new()), undo: signal(Vec::new()), redo: signal(Vec::new()) }
    }

    pub fn can_undo(&self) -> bool {
        self.undo.with(|r| !r.is_empty())
    }

    pub fn can_redo(&self) -> bool {
        self.redo.with(|r| !r.is_empty())
    }

    pub fn forget(&self) {
        clear(self.undo);
        clear(self.redo);
        self.eols.replace(Vec::new());
    }

    pub fn eols_copied(&self, step: EolStep) {
        self.eols.with(|e| e.push(step));
    }

    /// `side` 的文本从 `from` 撤销或重做成 `to`，而且文件的换行符还是那次复制留下的：
    /// 要换成哪一份。
    fn eols_for(&self, side: Side, from: &SharedString, to: &SharedString, now: &DocumentRef) -> Option<DocumentRef> {
        self.eols.with(|steps| {
            steps.iter().rev().filter(|s| s.side == side).find_map(|s| {
                [(1, 0), (0, 1)].into_iter().find_map(|(a, b)| {
                    (s.texts[a] == *from && s.texts[b] == *to && s.documents[a] == *now).then(|| s.documents[b].clone())
                })
            })
        })
    }
}

impl Store {
    /// `side` 的文本改成了 `text`（输入、粘贴或复制差异）。
    pub fn edited(&self, side: Side, text: SharedString) {
        let pane = self.pane(side);
        let before = pane.text.get_untracked();
        // 打开文件、撤销之后编辑器也会报告一次，那时文本已经是新的。
        if before == text {
            return;
        }
        batch(|| {
            push(self.history.undo, side, before.clone());
            clear(self.history.redo);
            self.follow(side, &before, &text);
            pane.text.set(text);
        });
    }

    /// 书签和同步点跟着文本的改动走，行删掉了就没有了。
    fn follow(&self, side: Side, old: &str, new: &str) {
        let bookmarks = self.pane(side).bookmarks;
        if bookmarks.with_untracked(|b| !b.is_empty()) {
            bookmarks.update(|b| *b = moved(b, old, new));
        }
        if self.sync.with_untracked(|s| !s.is_empty()) {
            self.sync.update(|s| {
                s.retain_mut(|point| {
                    let line = &mut point[side.index()];
                    let to = moved(&[*line], old, new).first().copied();
                    *line = to.unwrap_or(*line);
                    to.is_some()
                });
            });
        }
    }

    pub fn undo(&self) {
        if self.result_command(EditorCommand::Undo) {
            return;
        }
        self.travel(self.history.undo, self.history.redo, EditorCommand::Undo);
    }

    pub fn redo(&self) {
        if self.result_command(EditorCommand::Redo) {
            return;
        }
        self.travel(self.history.redo, self.history.undo, EditorCommand::Redo);
    }

    fn travel(&self, from: Signal<Vec<Run>>, to: Signal<Vec<Run>>, command: EditorCommand) {
        while let Some(run) = from.with_untracked(|r| r.last().cloned()) {
            let pane = self.pane(run.side);
            let before = pane.text.get_untracked();
            let Some(api) = pane.api() else { return };
            api.run(command.clone());
            let after = SharedString::from(api.value());
            batch(|| {
                if after != before {
                    push(to, run.side, before.clone());
                    self.follow(run.side, &before, &after);
                    pane.text.set(after.clone());
                    let now = pane.document.get_untracked();
                    if let Some(document) = self.history.eols_for(run.side, &before, &after, &now) {
                        pane.document.set(document);
                    }
                }
                if after == before || after == run.until {
                    from.update(|r| drop(r.pop()));
                }
            });
            if after != before {
                return;
            }
        }
    }
}
