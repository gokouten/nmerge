//! 路径栏的右键菜单：复制路径、改标题、直接写路径打开。

use std::path::PathBuf;

use nmerge_core::Side;
use nsh_core::{element::desktop::{MenuItem, popup_menu}, prelude::*};

use crate::{
    app::{App, Doc},
    command::Command::*,
    dialogs,
    files::{Content, Files},
};
use nmerge_core::lang::tr;

/// “最近的”最多列几个。
const MOST: usize = 15;

/// `is` 认出是哪个标签里的；几个窗口一起显示时，点到的不一定是活动的。
pub fn path_menu(app: App, side: Side, is: impl Fn(&Doc) -> bool) {
    let Some(tab) = app.tabs.with_untracked(|tabs| tabs.iter().find(|t| is(&t.doc)).copied()) else { return };
    app.active.set(tab.id);
    let doc = tab.doc;
    let at = doc.sides().iter().position(|s| *s == side).unwrap_or(0);
    let path = untracked(|| doc.files())[at].0.clone();
    let at_now = path.as_ref().and_then(|p| std::path::absolute(p).ok());
    let title = untracked(|| doc.title(side));
    let copy = |label: &str, text: Option<String>| {
        MenuItem::new(label).disabled(text.is_none()).on_select(move || {
            if let Some(text) = &text {
                let _ = set_clipboard_text(text.clone());
            }
        })
    };
    let shown = title.clone();
    let edit_title = move || {
        dialogs::one_line(tr("编辑标题"), tr("标题（空着就显示路径）："), shown.clone(), move |text| {
            let caption = Some(text.trim()).filter(|t| !t.is_empty()).map(|t| SharedString::from(t.to_owned()));
            doc.set_caption(side, caption);
            true
        });
    };
    let typed = path.as_ref().map_or_else(String::new, |p| p.display().to_string());
    let edit_path = move || {
        dialogs::one_line(tr("编辑路径"), tr("打开这个路径："), typed.clone(), move |text| {
            let path = PathBuf::from(text.trim());
            let right = if matches!(doc, Doc::Folder(_)) { path.is_dir() } else { path.is_file() };
            if right {
                doc.open_path(side, path);
            } else {
                app.start(app.tell(tr("找不到"), path.display().to_string()));
            }
            right
        });
    };
    let folder = matches!(doc, Doc::Folder(_));
    let mut all = vec![
        copy(tr("复制(C)"), Some(title)),
        copy(tr("复制完整路径(F)"), path.as_ref().map(|p| p.display().to_string())),
        copy(tr("复制文件名(N)"), path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned())),
        MenuItem::separator(),
        MenuItem::new(tr("编辑标题(E)...")).on_select(edit_title),
        MenuItem::new(tr("编辑路径(P)...")).on_select(edit_path),
    ];
    if !folder {
        all.extend([
            MenuItem::separator(),
            MenuItem::new(tr("打开剪贴板(L)")).on_select(move || OpenClipboard.run(app)),
            MenuItem::new(tr("打开(O)...")).on_select(move || OpenSide(side).run(app)),
            MenuItem::new(tr("保存(S)")).disabled(!untracked(|| SaveSide(side).enabled(app))).on_select(move || SaveSide(side).run(app)),
        ]);
    }
    // 最近用过的，点一个就在这一栏里打开，和 WinMerge 一样只写名字。
    let recent = app.shared.recent.with_untracked(|r| {
        let mut all: Vec<PathBuf> = Vec::new();
        for path in r.iter().flatten().filter(|p| !crate::web::is_url(p)).map(PathBuf::from) {
            if Some(&path) != at_now.as_ref() && !all.contains(&path) && path.exists() && path.is_dir() == folder {
                all.push(path);
            }
        }
        all.truncate(MOST);
        all
    });
    if !recent.is_empty() {
        let item = |(i, path): (usize, PathBuf)| {
            let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
            MenuItem::new(format!("{} {name}", i + 1)).on_select(move || doc.open_path(side, path.clone()))
        };
        let label = if folder { tr("最近的文件夹(I)") } else { tr("最近的文件(I)") };
        all.extend([MenuItem::separator(), MenuItem::submenu(label, recent.into_iter().enumerate().map(item).collect::<Vec<_>>())]);
    }
    let _ = popup_menu(all);
}

impl Doc {
    pub fn sides(&self) -> &'static [Side] {
        match self {
            Doc::Text(store) => store.sides(),
            Doc::Image(i) => i.files.sides(),
            Doc::Binary(b) => b.files.sides(),
            Doc::Web(w) => w.sides(),
            Doc::Folder(folder) => folder.sides(),
        }
    }

    /// 路径栏上显示的。
    fn title(&self, side: Side) -> String {
        match self {
            Doc::Text(store) => store.pane(side).title(),
            Doc::Image(i) => i.files.slot(side).title(),
            Doc::Binary(b) => b.files.slot(side).title(),
            Doc::Web(w) => w.slot(side).shown_title(),
            Doc::Folder(folder) => folder.shown_title(side),
        }
    }

    /// 代替路径显示的说明；`None` 又显示路径。
    pub fn set_caption(&self, side: Side, caption: Option<SharedString>) {
        match self {
            Doc::Text(store) => store.pane(side).caption.set(caption),
            Doc::Image(i) => i.files.slot(side).caption.set(caption),
            Doc::Binary(b) => b.files.slot(side).caption.set(caption),
            Doc::Web(w) => w.slot(side).caption.set(caption),
            Doc::Folder(folder) => folder.captions.update(|c| c[side.index()] = caption),
        }
    }

    fn open_path(&self, side: Side, path: PathBuf) {
        fn into<T: Content>(files: Files<T>, side: Side, path: PathBuf) {
            files.dropped(side, vec![path]);
        }
        self.set_caption(side, None);
        match self {
            Doc::Text(store) => store.dropped(side, vec![path]),
            Doc::Image(i) => into(i.files, side, path),
            Doc::Binary(b) => into(b.files, side, path),
            Doc::Web(w) => w.load(side, &path.display().to_string()),
            Doc::Folder(folder) => folder.change_root(side, path),
        }
    }
}
