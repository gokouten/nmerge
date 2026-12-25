//! 选择要比较的两个文件或两个文件夹。三方和插件部分等对应功能做好再加。

use std::path::{Path, PathBuf};

use nmerge_core::Side;
use nsh_core::prelude::*;

use crate::{
    app::{App, Doc},
    store::SIDES,
    ui::form::{check, close, field, group, label, open_dialog, push},
};

/// 两个路径能不能比较；不能时说明原因。
fn verdict(paths: &[String; 2]) -> Result<&'static str, &'static str> {
    let kinds = paths.each_ref().map(|p| {
        let path = Path::new(p.trim());
        (!p.trim().is_empty() && path.exists()).then(|| path.is_dir())
    });
    match kinds {
        [None, None] => Err("两个路径都无效！"),
        [None, _] => Err("左侧路径无效！"),
        [_, None] => Err("右侧路径无效！"),
        [Some(l), Some(r)] if l != r => Err("文件和文件夹不能互相比较！"),
        [Some(true), _] => Ok("文件夹已选好"),
        _ => Ok("文件已选好"),
    }
}

pub fn open(app: App) {
    open_dialog("open", "选择要比较的内容", (466.0, 176.0), move || {
        // 先填上正在比较的一对。
        let now: [(String, bool); 2] = untracked(|| match app.doc() {
            Some(Doc::Text(store)) => SIDES.map(|s| {
                let path = store.pane(s).document.with(|d| d.path.clone());
                (path.map_or(String::new(), |p| p.display().to_string()), store.pane(s).read_only.get())
            }),
            Some(Doc::Folder(folder)) => {
                let names = folder.root_names();
                SIDES.map(|s| (names[s.index()].clone(), folder.read_only[s.index()].get()))
            }
            None => Default::default(),
        });
        let read_only = now.each_ref().map(|n| signal(n.1));
        let paths = now.map(|n| signal(n.0));
        let settings = app.shared.folder;
        let filter = signal(settings.with_untracked(|s| s.filter.clone()));
        let subfolders = signal(settings.with_untracked(|s| s.include_subfolders));
        let browse_folder = move |side: Side| {
            move || {
                spawn(async move {
                    let title = format!("打开{}文件夹", crate::store::side_name(side));
                    if let Ok(Some(path)) = file_dialog().title(title).open_folder().await {
                        paths[side.index()].set(path.display().to_string());
                    }
                });
            }
        };
        let browse = move |side: Side| {
            move || {
                spawn(async move {
                    let title = format!("打开{}文件", crate::store::side_name(side));
                    if let Ok(Some(path)) = file_dialog().title(title).open_file().await {
                        paths[side.index()].set(path.display().to_string());
                    }
                });
            }
        };
        let judged = move || verdict(&paths.map(|p| p.get()));
        let status = move || match judged() {
            Ok(text) | Err(text) => text,
        };
        let compare = move || {
            if untracked(judged).is_err() {
                return;
            }
            let chosen = paths.map(|p| PathBuf::from(p.get_untracked().trim()));
            settings.update(|s| {
                let text = filter.get_untracked().trim().to_owned();
                s.filter = if text.is_empty() { "*.*".to_owned() } else { text };
                s.include_subfolders = subfolders.get_untracked();
            });
            app.compare(chosen, read_only.map(|r| r.get_untracked()));
            close();
        };
        let swap = move || {
            let [l, r] = paths.map(|p| p.get_untracked());
            paths[0].set(r);
            paths[1].set(l);
        };
        let [left, right] = read_only;
        view().flex_1().children([
            group((6.0, 6.0, 454.0, 46.0), "左侧").into_element(),
            field((10.0, 18.0, 446.0, 13.0), "左侧路径", paths[0], true, compare).into_element(),
            check((16.0, 36.0, 100.0, 10.0), "只读", move || left.get(), move |v| left.set(v)).into_element(),
            push((120.0, 34.0, 80.0, 14.0), "交换组1与组2", false, swap).into_element(),
            push((306.0, 34.0, 73.0, 14.0), "文件夹...", false, browse_folder(Side::Left)).into_element(),
            push((383.0, 34.0, 73.0, 14.0), "浏览...", false, browse(Side::Left)).into_element(),
            group((6.0, 56.0, 454.0, 46.0), "右侧").into_element(),
            field((10.0, 68.0, 446.0, 13.0), "右侧路径", paths[1], false, compare).into_element(),
            check((16.0, 86.0, 100.0, 10.0), "只读", move || right.get(), move |v| right.set(v)).into_element(),
            push((306.0, 84.0, 73.0, 14.0), "文件夹...", false, browse_folder(Side::Right)).into_element(),
            push((383.0, 84.0, 73.0, 14.0), "浏览...", false, browse(Side::Right)).into_element(),
            label((6.0, 108.0, 100.0, 12.0), "文件夹过滤").into_element(),
            field((6.0, 120.0, 300.0, 13.0), "过滤器", filter, false, compare).into_element(),
            check((316.0, 121.0, 100.0, 10.0), "包含子目录", move || subfolders.get(), move |v| subfolders.set(v)).into_element(),
            label((6.0, 156.0, 300.0, 12.0), status).into_element(),
            push((316.0, 148.0, 70.0, 20.0), "比较", true, compare).into_element(),
            push((390.0, 148.0, 70.0, 20.0), "取消", false, close).into_element(),
        ])
    });
}
