//! 与压缩包有关的操作：把选中的条目打成压缩包。

use std::path::PathBuf;

use nmerge_core::{Side, pack};
use nsh_core::prelude::*;

use super::Folder;
use crate::store::side_name;
use nmerge_core::lang::tr;

/// 哪些东西放进压缩包。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pack {
    Side(Side),
    /// 各侧都放，分在各自的文件夹里。
    Every,
    /// 各侧里不同的文件。
    Different,
}

impl Folder {
    pub(super) fn pack(&self, what: Pack) {
        let result = self.result.get_untracked();
        let mut items: Vec<(String, PathBuf)> = Vec::new();
        for &side in self.sides() {
            let label = side_name(side);
            match what {
                Pack::Side(only) if only != side => {}
                Pack::Side(_) => {
                    let chosen = self.chosen(|i| result.items[i].exists(side));
                    items.extend(chosen.into_iter().map(|i| (result.items[i].paths[side.index()].clone(), result.path(i, side))));
                }
                Pack::Every => {
                    let chosen = self.chosen(|i| result.items[i].exists(side));
                    items.extend(chosen.into_iter().map(|i| (format!("{label}/{}", result.items[i].paths[side.index()]), result.path(i, side))));
                }
                Pack::Different => {
                    let mut all: Vec<usize> = self.chosen(|_| true).into_iter().flat_map(|i| result.subtree(i)).collect();
                    all.sort_unstable();
                    let differs = |i: &usize| {
                        let item = &result.items[*i];
                        item.exists(side) && item.is_difference() && (!item.is_folder || result.subtree(*i).len() == 1)
                    };
                    items.extend(all.into_iter().filter(differs).map(|i| (format!("{label}/{}", result.items[i].paths[side.index()]), result.path(i, side))));
                }
            }
        }
        let this = *self;
        self.start(async move {
            if items.is_empty() {
                return this.message.set(tr("没有可以打包的条目").into());
            }
            this.message.set(match this.app.save_archive(items).await {
                None => return,
                Some(true) => tr("压缩包已经做好").into(),
                Some(false) => tr("压缩包没有做成").into(),
            });
        });
    }
}

impl crate::app::App {
    /// 问存到哪里，打成压缩包。用户取消时是 `None`；没做成时已经说过原因。
    pub async fn save_archive(self, items: Vec<(String, PathBuf)>) -> Option<bool> {
        let picked = file_dialog().title(tr("生成压缩包")).file_name("nmerge.zip").save_file().await;
        let mut to = match picked {
            Ok(picked) => picked?,
            Err(e) => {
                self.tell(tr("无法打开对话框"), e).await;
                return Some(false);
            }
        };
        if to.extension().is_none() {
            to.set_extension("zip");
        }
        let failed = match blocking(move || pack(&to, &items)).await {
            Ok(Ok(())) => return Some(true),
            Ok(Err(e)) => e.to_string(),
            Err(e) => e.to_string(),
        };
        self.tell(tr("压缩包没有做成"), failed).await;
        Some(false)
    }
}
