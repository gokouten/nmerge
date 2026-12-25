//! 选择要比较的两个或三个文件，或两个或三个文件夹。插件部分等对应功能做好再加。

use std::path::{Path, PathBuf};

use nmerge_core::Project;
use nsh_core::{element::desktop::{MenuItem, popup_menu}, prelude::*};

use crate::{
    app::App,
    ui::form::{check, close, field, group, label, open_dialog, push},
};

/// 三组的标题。填两个时是左、右，填三个时是左、中、右。
const GROUPS: [&str; 3] = ["第一个", "第二个", "第三个（可以不填）"];
const FIELDS: [&str; 3] = ["第一个路径", "第二个路径", "第三个路径"];

/// 填了的路径。第三个可以空着。
fn given(paths: &[String; 3]) -> &[String] {
    if paths[2].trim().is_empty() { &paths[..2] } else { paths }
}

/// 这些路径能不能比较；不能时说明原因。
fn verdict(paths: &[String; 3]) -> Result<&'static str, &'static str> {
    let mut folders = 0;
    let paths = given(paths);
    for (path, wrong) in paths.iter().zip(["第一个路径不对", "第二个路径不对", "第三个路径不对"]) {
        let path = Path::new(path.trim());
        if path.as_os_str().is_empty() || !path.exists() {
            return Err(wrong);
        }
        folders += usize::from(path.is_dir());
    }
    match folders {
        0 => Ok("文件已选好"),
        n if n == paths.len() => Ok("文件夹已选好"),
        _ => Err("文件和文件夹不能互相比较"),
    }
}

pub fn open(app: App) {
    open_dialog("open", "选择要比较的内容", (466.0, 242.0), move || {
        // 先填上正在比较的几个。
        let now = untracked(|| app.doc().map_or_else(Vec::new, |d| d.files()));
        let shown = |(path, read_only): (Option<PathBuf>, bool)| (path.map_or_else(String::new, |p| p.display().to_string()), read_only);
        let mut now: Vec<(String, bool)> = now.into_iter().map(shown).collect();
        now.resize(3, Default::default());
        let read_only: [Signal<bool>; 3] = std::array::from_fn(|i| signal(now[i].1));
        let paths: [Signal<String>; 3] = std::array::from_fn(|i| signal(now[i].0.clone()));
        let settings = app.shared.folder;
        let filter = signal(settings.with_untracked(|s| s.filter.clone()));
        let subfolders = signal(settings.with_untracked(|s| s.include_subfolders));
        let browse = move |i: usize, folder: bool| {
            move || {
                spawn(async move {
                    let dialog = file_dialog().title(format!("选择{}", if folder { "文件夹" } else { "文件" }));
                    let picked = if folder { dialog.open_folder().await } else { dialog.open_file().await };
                    if let Ok(Some(path)) = picked {
                        paths[i].set(path.display().to_string());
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
            let typed = paths.map(|p| p.get_untracked());
            let chosen = given(&typed).iter().zip(read_only).map(|(p, lock)| (PathBuf::from(p.trim()), lock.get_untracked()));
            settings.update(|s| {
                let text = filter.get_untracked().trim().to_owned();
                s.filter = if text.is_empty() { "*.*".to_owned() } else { text };
                s.include_subfolders = subfolders.get_untracked();
            });
            app.compare(chosen.collect());
            close();
        };
        // 项目按钮：弹出菜单里打开、载入（只填进这个窗口）、保存。
        let project = move || {
            let load = move || {
                spawn(async move {
                    let Some(file) = app.pick_project().await else { return };
                    let Some(first) = app.read_project(file).await.and_then(|p| p.into_iter().next()) else { return };
                    batch(|| {
                        for i in 0..3 {
                            let (path, lock) = first.paths.get(i).cloned().unwrap_or_default();
                            paths[i].set(path.display().to_string());
                            read_only[i].set(lock);
                        }
                        if let Some(text) = first.filter {
                            filter.set(text);
                        }
                        subfolders.set(first.subfolders.unwrap_or(subfolders.get_untracked()));
                    });
                });
            };
            let save = move || {
                let typed = paths.map(|p| p.get_untracked());
                let chosen = given(&typed).iter().zip(read_only).map(|(p, lock)| (PathBuf::from(p.trim()), lock.get_untracked()));
                let project = Project {
                    paths: chosen.collect(),
                    filter: Some(filter.get_untracked().trim().to_owned()),
                    subfolders: Some(subfolders.get_untracked()),
                };
                app.start(app.store_project(project));
            };
            let _ = popup_menu(vec![
                MenuItem::new("打开项目...").on_select(move || {
                    close();
                    app.open_project();
                }),
                MenuItem::new("载入项目...").on_select(load),
                MenuItem::new("保存项目...").disabled(untracked(judged).is_err()).on_select(save),
            ]);
        };
        let swap = move |a: usize, b: usize| {
            move || {
                let (x, y) = (paths[a].get_untracked(), paths[b].get_untracked());
                paths[a].set(y);
                paths[b].set(x);
            }
        };
        // 每组旁边的交换按钮：1 与 2、2 与 3、1 与 3。
        let swaps = [("交换组1与组2", 0, 1), ("交换组2与组3", 1, 2), ("交换组1与组3", 0, 2)];
        let mut all: Vec<AnyElement> = Vec::new();
        for (i, (swap_label, a, b)) in swaps.into_iter().enumerate() {
            let top = 6.0 + 48.0 * i as f32;
            let lock = read_only[i];
            all.extend([
                group((6.0, top, 454.0, 46.0), GROUPS[i]).into_element(),
                field((10.0, top + 12.0, 446.0, 13.0), FIELDS[i], paths[i], i == 0, compare).into_element(),
                check((16.0, top + 30.0, 100.0, 10.0), "只读", move || lock.get(), move |v| lock.set(v)).into_element(),
                push((120.0, top + 28.0, 80.0, 14.0), swap_label, false, swap(a, b)).into_element(),
                push((306.0, top + 28.0, 73.0, 14.0), "文件夹...", false, browse(i, true)).into_element(),
                push((383.0, top + 28.0, 73.0, 14.0), "浏览...", false, browse(i, false)).into_element(),
            ]);
        }
        all.extend([
            label((10.0, 151.0, 100.0, 12.0), "文件夹过滤").into_element(),
            field((10.0, 163.0, 216.0, 13.0), "过滤器", filter, false, compare).into_element(),
            check((16.0, 180.0, 143.0, 10.0), "包含子目录", move || subfolders.get(), move |v| subfolders.set(v)).into_element(),
            push((10.0, 197.0, 100.0, 20.0), "项目 ▾", false, project).into_element(),
            push((316.0, 197.0, 70.0, 20.0), "比较", true, compare).into_element(),
            push((390.0, 197.0, 70.0, 20.0), "取消", false, close).into_element(),
            label((6.0, 224.0, 440.0, 12.0), status).into_element(),
        ]);
        view().flex_1().children(all)
    });
}
