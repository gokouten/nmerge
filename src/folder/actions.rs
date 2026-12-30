//! 对磁盘的操作：复制、移动、删除、改名。动手前先确认，做完重新比较动过的条目。

use std::{io, path::PathBuf};

use nmerge_core::{Backup, Side, Status, copy, move_to, remove, rename};
use nsh_base::alert_dialog;
use nsh_core::prelude::*;

use super::{Folder, Key, key, shown_path};
use crate::{
    dialogs::{Transfer, confirm_transfer},
    store::side_name,
};
use nmerge_core::lang::{fill, tr};

/// 复制和移动的去处。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    Side(Side),
    /// 用户另选的文件夹。
    Elsewhere,
}

/// 菜单和工具栏要用的数目。选中的或结果变了才重算。
#[derive(Clone, Copy, PartialEq, Default)]
pub struct Counts {
    pub selected: usize,
    /// 各侧存在几个。
    pub exists: [usize; 3],
    /// 能从一侧（前一个下标）复制到另一侧（后一个下标）的有几个。
    copies: [[usize; 3]; 3],
    /// 列表里有没有不同的条目。
    pub differences: bool,
}

impl Counts {
    pub fn copies(&self, from: Side, to: Side) -> usize {
        self.copies[from.index()][to.index()]
    }
}

enum Job {
    /// 来源、去处，以及覆盖前怎样备份。
    Copy(PathBuf, PathBuf, Option<Backup>),
    Move(PathBuf, PathBuf, Option<Backup>),
    Remove(PathBuf, bool),
}

impl Job {
    fn run(&self) -> Result<(), String> {
        // 备份不成就不覆盖。
        if let Job::Copy(from, to, Some(backup)) | Job::Move(from, to, Some(backup)) = self {
            backup.make_all(from, to).map_err(|e| fill!("备份没有做成\n{0}\n{e}", e, [to.display()]))?;
        }
        let (path, done): (_, io::Result<()>) = match self {
            Job::Copy(from, to, _) => (from, copy(from, to)),
            Job::Move(from, to, _) => (from, move_to(from, to)),
            Job::Remove(path, recycle) => (path, remove(path, *recycle)),
        };
        done.map_err(|e| format!("{}\n{e}", path.display()))
    }
}

impl Folder {
    pub(super) fn count(&self) -> Counts {
        let result = self.result.get();
        let selected = self.selected.get();
        let has = |side: Side| selected.iter().filter(|&&i| result.items.get(i).is_some_and(|i| i.exists(side))).count();
        let (mut exists, mut copies) = ([0; 3], [[0; 3]; 3]);
        for &from in self.sides() {
            exists[from.index()] = has(from);
            for &to in self.sides().iter().filter(|to| **to != from && !self.read_only[to.index()].get()) {
                copies[from.index()][to.index()] = selected.iter().filter(|&&i| self.can_copy(&result, i, from, to)).count();
            }
        }
        Counts {
            selected: selected.len(),
            exists,
            copies,
            differences: result.items.iter().any(|i| i.is_difference()),
        }
    }

    /// 相同的和跳过的不用复制。
    fn can_copy(&self, result: &nmerge_core::FolderComparison, item: usize, from: Side, to: Side) -> bool {
        let Some(item) = result.items.get(item) else { return false };
        item.exists(from) && item.status != Status::Skipped && !item.same_between(from, to)
    }

    pub(super) fn selected_keys(&self) -> Vec<Key> {
        self.result.with_untracked(|r| self.selected.with_untracked(|s| s.iter().map(|&i| key(&r.items[i])).collect()))
    }

    /// 选中的条目里要处理的。上级文件夹也选中了的不单列，它会随上级一起处理。
    pub(super) fn chosen(&self, takes: impl Fn(usize) -> bool) -> Vec<usize> {
        let result = self.result.get_untracked();
        self.selected.with_untracked(|selected| {
            let covered = |mut i: usize| loop {
                match result.items[i].parent {
                    Some(p) if selected.contains(&p) && takes(p) => break true,
                    Some(p) => i = p,
                    None => break false,
                }
            };
            selected.iter().copied().filter(|&i| takes(i) && !covered(i)).collect()
        })
    }

    pub(super) fn copy(&self, from: Side, target: Target) {
        self.transfer(from, target, false);
    }

    pub(super) fn move_items(&self, from: Side, target: Target) {
        self.transfer(from, target, true);
    }

    fn transfer(&self, from: Side, target: Target, moving: bool) {
        let result = self.result.get_untracked();
        let items = match target {
            Target::Side(to) => self.chosen(|i| self.can_copy(&result, i, from, to)),
            Target::Elsewhere => self.chosen(|i| result.items[i].exists(from)),
        };
        if items.is_empty() {
            return;
        }
        let this = *self;
        self.start(async move {
            let (to_name, to_root) = match target {
                Target::Side(to) => (side_name(to).to_owned(), result.roots[to.index()].clone()),
                Target::Elsewhere => {
                    let title = fill!("{0}：放到哪个文件夹", [side_name(from)]);
                    match file_dialog().title(title).open_folder().await {
                        Ok(Some(folder)) => (tr("另一个文件夹").to_owned(), folder),
                        Ok(None) => return,
                        Err(e) => return this.fail(tr("无法打开对话框"), e).await,
                    }
                }
            };
            let settings = this.app.shared.folder;
            let confirm = settings.with_untracked(|s| if moving { s.confirm_move } else { s.confirm_copy });
            // 只有一个时显示它的完整路径，多个时显示根文件夹。
            let (from_path, to_path) = match items[..] {
                [one] => {
                    let name = match target {
                        Target::Side(to) => &result.items[one].paths[to.index()],
                        Target::Elsewhere => &result.items[one].paths[from.index()],
                    };
                    (result.path(one, from), to_root.join(shown_path(name)))
                }
                _ => (result.roots[from.index()].clone(), to_root.clone()),
            };
            let transfer = Transfer {
                moving,
                count: items.len(),
                from: (side_name(from).to_owned(), from_path.display().to_string()),
                to: (to_name, to_path.display().to_string()),
            };
            let go = move |stop_asking: bool| {
                if stop_asking {
                    settings.update(|s| *if moving { &mut s.confirm_move } else { &mut s.confirm_copy } = false);
                }
                let files = this.app.shared.files.get_untracked();
                let job = |&i: &usize| {
                    let source = result.path(i, from);
                    let destination = match target {
                        Target::Side(to) => result.path(i, to),
                        // 保留它在子文件夹里的位置。
                        Target::Elsewhere => to_root.join(shown_path(&result.items[i].paths[from.index()])),
                    };
                    let backup = files.backup_folders.then(|| files.backup());
                    if moving { Job::Move(source, destination, backup) } else { Job::Copy(source, destination, backup) }
                };
                let jobs = items.iter().map(job).collect();
                let touched = items.iter().map(|&i| key(&result.items[i])).collect();
                this.start(async move { this.perform(jobs, touched).await });
            };
            if confirm { confirm_transfer(transfer, go) } else { go(false) }
        });
    }

    pub(super) fn delete(&self, sides: &[Side]) {
        let result = self.result.get_untracked();
        let sides: Vec<Side> = sides.iter().copied().filter(|s| !self.read_only[s.index()].get_untracked()).collect();
        let items = self.chosen(|i| sides.iter().any(|s| result.items[i].exists(*s)));
        let recycle = self.app.shared.folder.with_untracked(|s| s.recycle);
        let paths: Vec<PathBuf> = items
            .iter()
            .flat_map(|&i| sides.iter().map(move |&s| (i, s)))
            .filter(|&(i, s)| result.items[i].exists(s))
            .map(|(i, s)| result.path(i, s))
            .collect();
        if paths.is_empty() {
            return;
        }
        let this = *self;
        self.start(async move {
            const LISTED: usize = 8;
            let mut lines: Vec<String> = paths.iter().take(LISTED).map(|p| p.display().to_string()).collect();
            if paths.len() > LISTED {
                lines.push(fill!("……共 {0} 个", [paths.len()]));
            }
            lines.push(if recycle { tr("删除后可以从回收站找回。") } else { tr("会永久删除，不能找回。") }.to_owned());
            let dialog = alert_dialog()
                .title(fill!("删除这 {0} 个条目？", [items.len()]))
                .description(lines.join("\n"))
                .destructive("delete", tr("删除"))
                .cancel("cancel", tr("取消"));
            let answer = this.app.answer(dialog).await;
            if answer.as_deref() != Some("delete") {
                return;
            }
            let touched = this.result.with_untracked(|r| items.iter().map(|&i| key(&r.items[i])).collect());
            this.perform(paths.into_iter().map(|p| Job::Remove(p, recycle)).collect(), touched).await;
        });
    }

    /// 在后台逐个做完，一个失败不影响后面的，最后一起报告。
    async fn perform(&self, jobs: Vec<Job>, touched: Vec<Key>) {
        self.busy.set(true);
        let count = jobs.len();
        self.message.set(fill!("条目：{count}", count).into());
        let failed = blocking(move || jobs.iter().filter_map(|j| j.run().err()).collect::<Vec<_>>()).await;
        self.busy.set(false);
        // 失败的也可能做了一半，一样要重新看。
        self.update(touched);
        match failed {
            Ok(failed) if failed.is_empty() => {
                self.message.set(tr("已完成").into());
                self.app.log(fill!("文件操作已完成，共 {count} 项", count));
            }
            Ok(failed) => self.fail(tr("文件操作没有全部完成"), failed.join("\n")).await,
            Err(e) => self.fail(tr("文件操作没有全部完成"), e.to_string()).await,
        }
    }

    /// 改名的输入框确认了。各侧有的一起改。
    pub(super) fn finish_rename(&self, name: &str) {
        let Some(item) = self.renaming.get_untracked() else { return };
        self.renaming.set(None);
        self.focus();
        let result = self.result.get_untracked();
        let name = name.trim().to_owned();
        if name == result.items[item].name() || name.is_empty() {
            return;
        }
        let this = *self;
        self.start(async move {
            let mut failed = Vec::new();
            for side in this.sides().iter().copied().filter(|s| result.items[item].exists(*s)) {
                if this.read_only[side.index()].get_untracked() {
                    failed.push(fill!("{0}是只读的", [side_name(side)]));
                } else if let Err(e) = rename(&result.path(item, side), &name) {
                    failed.push(format!("{}\n{e}", result.path(item, side).display()));
                }
            }
            // 新名字可能和别的条目配成一对，要从头列一遍。
            this.refresh();
            if !failed.is_empty() {
                this.fail(tr("无法改名"), failed.join("\n")).await;
            }
        });
    }
}
