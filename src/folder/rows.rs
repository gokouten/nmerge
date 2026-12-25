//! 按当前设置决定列出哪些条目，以及先后。

use std::{cmp::Ordering, collections::{BTreeMap, BTreeSet}};

use nmerge_core::FolderComparison;

use super::{FolderSettings, Key, columns, key};

pub fn rows(
    result: &FolderComparison,
    settings: &FolderSettings,
    expanded: &BTreeSet<String>,
    hidden: &BTreeSet<Key>,
    unwanted: Option<&BTreeMap<Key, bool>>,
) -> Vec<usize> {
    let items = &result.items;
    // 倒着走，下级先有结论，上级才知道自己是不是空的。
    let mut shown = vec![false; items.len()];
    let mut holds = vec![false; items.len()];
    for i in (0..items.len()).rev() {
        let item = &items[i];
        let taken = if item.is_folder && settings.include_subfolders {
            // 里面有要显示的，它就得在；里面空着时看自己的结果和“显示空文件夹”。
            holds[i] || settings.empty_folders && settings.lists(item)
        } else {
            settings.lists(item)
        };
        // 过滤器栏不要的：文件不列；文件夹看里面有没有要的，写明排除的连里面的都不列。
        let taken = match unwanted {
            None => taken,
            Some(unwanted) => match unwanted.get(&key(item)) {
                Some(true) => false,
                Some(false) => taken && item.is_folder && holds[i],
                None => taken && (holds[i] || !item.is_folder || items.get(i + 1).is_none_or(|n| n.parent != Some(i))),
            },
        };
        shown[i] = taken && (settings.hidden || hidden.is_empty() || !hidden.contains(&key(item)));
        if let Some(parent) = item.parent.filter(|_| shown[i]) {
            holds[parent] = true;
        }
    }
    // 上级被手工隐藏时，下级也不显示。
    for i in 0..items.len() {
        shown[i] &= items[i].parent.is_none_or(|p| shown[p]);
    }
    let mut rows = Vec::with_capacity(items.len());
    if settings.tree {
        let mut children: Vec<Vec<usize>> = vec![Vec::new(); items.len()];
        let mut top = Vec::new();
        for i in (0..items.len()).filter(|&i| shown[i]) {
            match items[i].parent {
                Some(parent) => children[parent].push(i),
                None => top.push(i),
            }
        }
        sort(&mut top, result, settings);
        top.reverse();
        // 倒着放进栈里，取出来就是正的。
        while let Some(i) = top.pop() {
            rows.push(i);
            if items[i].is_folder && expanded.contains(&items[i].paths[0]) {
                let mut below = std::mem::take(&mut children[i]);
                sort(&mut below, result, settings);
                top.extend(below.into_iter().rev());
            }
        }
    } else {
        // 平铺时子文件夹里的文件都列出来，文件夹自己就不列了。
        rows.extend((0..items.len()).filter(|&i| shown[i] && !(items[i].is_folder && settings.include_subfolders)));
        sort(&mut rows, result, settings);
    }
    rows
}

/// 文件夹总在前面；同类按选定的列排，一样时保持按名字的次序。
fn sort(rows: &mut [usize], result: &FolderComparison, settings: &FolderSettings) {
    let Some((column, ascending)) = settings.sort else { return };
    let Some(column) = columns::find(column) else { return };
    let roots: Vec<String> = result.roots.iter().map(|r| r.display().to_string()).collect();
    rows.sort_by(|&a, &b| {
        let (a, b) = (&result.items[a], &result.items[b]);
        let order = columns::compare(column.kind, a, b, &roots);
        let order = if ascending { order } else { order.reverse() };
        match b.is_folder.cmp(&a.is_folder) {
            Ordering::Equal => order,
            kind => kind,
        }
    });
}
