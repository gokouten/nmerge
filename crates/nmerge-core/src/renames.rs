//! 找出改了名或移了位置的文件：一侧独有的条目和另一侧独有的条目，内容或名字对得上。

use std::{collections::HashMap, path::Path};

use crate::{FolderComparison, Item, Progress, Side, folder::{name_of, same_bytes}};

/// 凭什么认定是同一个文件。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RenameKey {
    Name,
    /// 不含扩展名。
    BaseName,
    RelativePath,
    Size,
    Date,
    Content,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Renames {
    /// 找同一个文件夹里改了名的。
    pub renamed: bool,
    /// 找换了文件夹的。
    pub moved: bool,
    /// 都要对得上；空的时候看内容。
    pub keys: Vec<RenameKey>,
    /// 合成一条，放在最左侧所在的位置。
    pub merge: bool,
}

impl Renames {
    fn allows(&self, a: &str, b: &str) -> bool {
        let folder = |p: &str| p.rsplit_once('/').map_or(String::new(), |(f, _)| f.to_lowercase());
        if folder(a) == folder(b) { self.renamed } else { self.moved }
    }
}

impl FolderComparison {
    /// 要在比较之前做：合成一条的随后就按同一个文件比较。
    pub(crate) fn find_renames(&mut self, renames: &Renames, progress: &Progress) {
        if !renames.renamed && !renames.moved {
            return;
        }
        let keys = if renames.keys.is_empty() { &[RenameKey::Content][..] } else { &renames.keys };
        // 内容最后才比，先用大小分开，绝大多数文件不用读。
        let mut groups: HashMap<Vec<String>, Vec<(usize, Side)>> = HashMap::new();
        for (i, item) in self.items.iter().enumerate() {
            let present: Vec<Side> = self.sides().iter().copied().filter(|s| item.exists(*s)).collect();
            if let ([side], false, crate::Status::Pending) = (&present[..], item.is_folder, &item.status) {
                groups.entry(keys.iter().map(|k| key(item, *side, *k)).collect()).or_default().push((i, *side));
            }
        }
        let by_content = keys.contains(&RenameKey::Content);
        let mut pairs: Vec<Vec<(usize, Side)>> = Vec::new();
        for group in groups.into_values().filter(|g| g.len() > 1) {
            let mut sets: Vec<Vec<(usize, Side)>> = Vec::new();
            for one in group {
                if progress.stopped() {
                    return;
                }
                progress.at(&self.items[one.0].paths[one.1.index()]);
                let empty = |i: usize, s: Side| self.items[i].info[s.index()].as_ref().is_none_or(|i| i.size == Some(0));
                // 空文件都一样，说明不了什么。
                let alike = |a: &Path, b: &Path| same_bytes(a, b).unwrap_or(false);
                let same = |set: &Vec<(usize, Side)>| {
                    !by_content || !empty(one.0, one.1) && alike(&self.path(set[0].0, set[0].1), &self.path(one.0, one.1))
                };
                match sets.iter_mut().find(|s| same(s)) {
                    Some(set) => set.push(one),
                    None => sets.push(vec![one]),
                }
            }
            pairs.extend(sets);
        }
        for mut set in pairs {
            // 一侧有好几个一样的，说不清是哪一个变来的。
            set.sort_by_key(|(_, side)| self.sides().iter().position(|s| s == side));
            let clear = set.len() > 1 && set.windows(2).all(|w| w[0].1 != w[1].1);
            let path = |(i, side): (usize, Side)| self.items[i].paths[side.index()].clone();
            if !clear || !set.iter().skip(1).all(|one| renames.allows(&path(set[0]), &path(*one))) {
                continue;
            }
            let paths: Vec<(Side, String)> = set.iter().map(|one| (one.1, path(*one))).collect();
            let (first, own) = set[0];
            for &(other, side) in &set[1..] {
                if renames.merge {
                    let info = self.items[other].info[side.index()].take();
                    self.items[first].info[side.index()] = info;
                    self.items[first].paths[side.index()] = path_of(&paths, side);
                } else {
                    for (to, path) in paths.iter().filter(|p| p.0 != side) {
                        self.items[other].moved[to.index()] = Some(path.clone());
                    }
                }
            }
            if !renames.merge {
                for (to, path) in paths.iter().filter(|p| p.0 != own) {
                    self.items[first].moved[to.index()] = Some(path.clone());
                }
            }
        }
        self.remove_missing();
    }
}

fn path_of(paths: &[(Side, String)], side: Side) -> String {
    paths.iter().find(|p| p.0 == side).map_or(String::new(), |p| p.1.clone())
}

fn key(item: &Item, side: Side, key: RenameKey) -> String {
    let path = &item.paths[side.index()];
    let name = name_of(path).to_lowercase();
    let Some(info) = &item.info[side.index()] else { return String::new() };
    match key {
        RenameKey::Name => name,
        RenameKey::BaseName => name.rsplit_once('.').map_or(name.clone(), |(stem, _)| stem.to_owned()),
        RenameKey::RelativePath => path.to_lowercase(),
        RenameKey::Date => format!("{:?}", info.modified),
        RenameKey::Size | RenameKey::Content => info.size.unwrap_or(0).to_string(),
    }
}
