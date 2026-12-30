//! 打开和保存项目文件。

use std::path::PathBuf;

use nmerge_core::{Project, load_project, save_project};
use nsh_core::prelude::*;

use crate::{app::{App, Doc}, settings};
use nmerge_core::lang::tr;

impl App {
    pub fn open_project(&self) {
        let app = *self;
        self.start(async move {
            if let Some(path) = app.pick_project().await {
                app.show_project(path).await;
            }
        });
    }

    pub async fn pick_project(self) -> Option<PathBuf> {
        match file_dialog().title(tr("打开项目")).open_file().await {
            Ok(picked) => picked,
            Err(e) => {
                self.tell(tr("无法打开对话框"), e).await;
                None
            }
        }
    }

    pub async fn read_project(self, path: PathBuf) -> Option<Vec<Project>> {
        let from = path.clone();
        let failed = match blocking(move || load_project(&from)).await {
            Ok(Ok(projects)) => return Some(projects),
            Ok(Err(e)) => e.to_string(),
            Err(e) => e.to_string(),
        };
        self.tell(tr("无法打开项目"), format!("{}\n{failed}", path.display())).await;
        None
    }

    /// 项目里的每一组各开一个标签。
    pub async fn show_project(self, path: PathBuf) {
        let Some(projects) = self.read_project(path.clone()).await else { return };
        settings::remember_project(self.shared, &std::path::absolute(&path).unwrap_or(path));
        for project in projects {
            if let Some((missing, _)) = project.paths.iter().find(|(p, _)| !p.exists()) {
                self.tell(tr("已不存在"), missing.display().to_string()).await;
                continue;
            }
            // 与在“打开”窗口里填的一样，会留作以后的设置。
            self.shared.folder.update(|s| {
                if let Some(filter) = project.filter {
                    s.filter = filter;
                }
                s.include_subfolders = project.subfolders.unwrap_or(s.include_subfolders);
            });
            if let [(_, _)] = project.paths[..] {
                self.dropped(project.paths.into_iter().map(|p| p.0).collect());
            } else {
                self.compare(project.paths);
            }
        }
    }

    /// 把正在看的这一组比较存成项目。
    pub fn save_project(&self) {
        let Some(doc) = untracked(|| self.doc()) else { return };
        let (filter, subfolders) = match doc {
            Doc::Folder(_) => self.shared.folder.with_untracked(|s| (Some(s.filter.clone()), Some(s.include_subfolders))),
            _ => (None, None),
        };
        let paths = untracked(|| doc.files()).into_iter().filter_map(|(path, lock)| Some((path?, lock))).collect();
        self.start(self.store_project(Project { paths, filter, subfolders }));
    }

    /// 问存到哪里，再写。
    pub async fn store_project(self, project: Project) {
        let picked = match file_dialog().title(tr("保存项目")).file_name("nmerge.WinMerge").save_file().await {
            Ok(Some(path)) => path,
            Ok(None) => return,
            Err(e) => return self.tell(tr("无法打开对话框"), e).await,
        };
        let to = picked.clone();
        let failed = match blocking(move || save_project(&to, &[project])).await {
            Ok(done) => done.err().map(|e| e.to_string()),
            Err(e) => Some(e.to_string()),
        };
        if let Some(e) = failed {
            self.tell(tr("无法保存项目"), format!("{}\n{e}", picked.display())).await;
        } else {
            settings::remember_project(self.shared, &picked);
        }
    }
}
