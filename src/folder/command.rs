//! 文件夹对比的命令：共用的命令在这里怎样执行，加上它独有的。

use nmerge_core::Side;

use super::{Expand, Folder, FolderSettings, Show, actions::Target};
use crate::{
    command::Command::{self, *},
    dialogs,
    toolbar::Button,
    ui::icons::Icon,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FolderCommand {
    Open,
    RefreshSelected,
    Show(Show),
    Expand(Expand),
    Collapse,
    Statistics,
    Columns,
    Filters,
    Copy(Side, Target),
    Move(Side, Target),
    Delete(Side),
    /// 各侧的都删。
    DeleteAll,
    Rename,
    /// 把选中的条目从列表里藏起来。
    Hide,
    /// 退到上一级文件夹。
    Up,
    /// 方向键展开或收起。
    Fold(bool),
    /// 多选或少选一行。
    Extend(isize),
    OpenOutside { side: Side, folder: bool },
    CopyPaths(Side),
    CopyAllPaths,
    CopyNames,
    CopyColumns,
}

use FolderCommand as F;

impl Folder {
    pub fn enabled(&self, command: Command) -> bool {
        let any = || self.selected.with(|s| !s.is_empty());
        let idle = || !self.busy.get() && self.running.with(|r| r.is_none());
        // 菜单一次问很多条，各侧能处理几个只数一遍就够，见 `counts`。
        let exists = |side: Side| self.counts.get().exists[side.index()] > 0;
        match command {
            Refresh => !self.busy.get(),
            SwapPanes(a, b) => !self.busy.get() && [a, b].iter().all(|s| self.sides().contains(s)),
            ReadOnly(side) => self.sides().contains(&side),
            SelectAll => true,
            GenerateReport => idle(),
            Next | Previous | First | Last => self.counts.get().differences,
            Current => self.lead.get().is_some(),
            CopyFrom(side) => idle() && self.counts.get().copies(side, side.other()) > 0,
            Folder(own) => match own {
                F::Open => any(),
                F::RefreshSelected => any() && idle(),
                F::Copy(side, Target::Side(to)) | F::Move(side, Target::Side(to)) => {
                    let locked = matches!(own, F::Move(..)) && self.read_only[side.index()].get();
                    idle() && !locked && self.counts.get().copies(side, to) > 0
                }
                F::Copy(side, Target::Elsewhere) => idle() && exists(side),
                F::Move(side, Target::Elsewhere) | F::Delete(side) => {
                    idle() && exists(side) && !self.read_only[side.index()].get()
                }
                F::DeleteAll => {
                    idle() && self.sides().iter().copied().any(|s| exists(s) && !self.read_only[s.index()].get())
                }
                F::Rename => idle() && self.selected.with(|s| s.len() == 1),
                F::OpenOutside { side, .. } => exists(side),
                F::Hide | F::CopyPaths(_) | F::CopyAllPaths | F::CopyNames | F::CopyColumns => any(),
                F::Expand(_) | F::Collapse => self.app.shared.folder.with(|s| s.tree),
                F::Show(Show::Only(Side::Middle) | Show::Odd(_) | Show::Missing(_)) => self.three,
                _ => true,
            },
            _ => false,
        }
    }

    pub fn checked(&self, command: Command) -> Option<bool> {
        match command {
            ReadOnly(side) => Some(self.read_only[side.index()].get()),
            Folder(F::Show(what)) => Some(*self.app.shared.folder.get().show(what)),
            _ => None,
        }
    }

    pub fn run(&self, command: Command) {
        let settings = |f: &dyn Fn(&mut FolderSettings)| self.app.shared.folder.update(|s| f(s));
        match command {
            Refresh => self.refresh(),
            SwapPanes(a, b) => self.swap(a, b),
            ReadOnly(side) => self.read_only[side.index()].update(|r| *r = !*r),
            SelectAll => self.select_all(),
            First => self.jump(self.differences().first().copied()),
            Last => self.jump(self.differences().last().copied()),
            Next => self.jump(self.beside(&self.differences(), true)),
            Previous => self.jump(self.beside(&self.differences(), false)),
            Current => self.jump(self.lead.get_untracked()),
            GenerateReport => dialogs::report(self.app),
            CopyFrom(side) => self.copy(side, Target::Side(side.other())),
            Folder(own) => match own {
                F::Open => self.open(),
                F::RefreshSelected => self.update(self.selected_keys()),
                F::Show(what) => settings(&|s| {
                    let on = s.show(what);
                    *on = !*on;
                }),
                F::Expand(which) => self.expand(which),
                F::Collapse => self.expand(Expand::None),
                F::Statistics => dialogs::statistics(*self),
                F::Columns => dialogs::columns(self.app.shared, self.three),
                F::Filters => dialogs::filters(self.app.shared),
                F::Copy(side, to) => self.copy(side, to),
                F::Move(side, to) => self.move_items(side, to),
                F::Delete(side) => self.delete(&[side]),
                F::DeleteAll => self.delete(self.sides()),
                F::Rename => self.renaming.set(self.selected.with_untracked(|s| s.first().copied())),
                F::Hide => {
                    let keys = self.selected_keys();
                    self.selected.set(Default::default());
                    self.hidden.update(|h| h.extend(keys));
                }
                F::Up => self.up(),
                F::Fold(open) => self.fold_lead(open),
                F::Extend(by) => self.extend(by),
                F::OpenOutside { side, folder } => self.open_outside(side, folder),
                F::CopyPaths(side) => self.copy_paths(&[side]),
                F::CopyAllPaths => self.copy_paths(self.sides()),
                F::CopyNames => self.copy_names(),
                F::CopyColumns => self.copy_columns(),
            },
            _ => {}
        }
    }
}

/// 工具栏，按钮和顺序照 WinMerge 的文件夹对比。
pub const BUTTONS: &[Button] = &[
    Some((Icon::New, "新建 (Ctrl+N)", New)),
    Some((Icon::Open, "打开 (Ctrl+O)", Command::Open)),
    Some((Icon::Save, "保存 (Ctrl+S)", Save)),
    None,
    Some((Icon::Undo, "撤销 (Ctrl+Z)", Undo)),
    None,
    Some((Icon::Next, "下一处差异 (Alt+Down)", Next)),
    Some((Icon::Previous, "上一处差异 (Alt+Up)", Previous)),
    None,
    Some((Icon::First, "第一处差异 (Alt+Home)", First)),
    Some((Icon::Current, "当前差异 (Alt+Enter)", Current)),
    Some((Icon::Last, "最后一处差异 (Alt+End)", Last)),
    None,
    Some((Icon::ToRight, "复制到右侧 (Alt+Right)", CopyFrom(Side::Left))),
    Some((Icon::ToLeft, "复制到左侧 (Alt+Left)", CopyFrom(Side::Right))),
    None,
    Some((Icon::Options, "选项 (Ctrl+,)", Options)),
    None,
    Some((Icon::Refresh, "刷新 (F5)", Refresh)),
];
