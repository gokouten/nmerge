//! 对磁盘的操作：复制、移动、删除、改名。文件夹连同里面的内容一起。

use std::{
    fs, io,
    path::{Component, Path, PathBuf},
};
use crate::lang::{fill, tr};

/// 复制文件或文件夹。目标的上级文件夹会自动创建，已有的同名文件被覆盖；
/// 修改时间跟着来源，这样按日期比较时两侧相同。
pub fn copy(from: &Path, to: &Path) -> io::Result<()> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    let meta = fs::metadata(from)?;
    if !meta.is_dir() {
        fs::copy(from, to)?;
        let file = fs::File::options().write(true).open(to);
        // 只读文件打不开来改时间，内容已经复制好，时间不同无妨。
        if let (Ok(file), Ok(modified)) = (file, meta.modified()) {
            let _ = file.set_modified(modified);
        }
        return Ok(());
    }
    // 先列完再建目标：把文件夹复制进它自己里面时才不会没完没了。
    let entries: Vec<_> = fs::read_dir(from)?.collect::<io::Result<_>>()?;
    fs::create_dir_all(to)?;
    for entry in entries {
        copy(&entry.path(), &to.join(entry.file_name()))?;
    }
    Ok(())
}

/// 移动。同一磁盘上目标不存在时直接改名，否则先复制再删除来源。
pub fn move_to(from: &Path, to: &Path) -> io::Result<()> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    if !to.exists() && fs::rename(from, to).is_ok() {
        return Ok(());
    }
    copy(from, to)?;
    remove(from, false)
}

/// 删除；`recycle` 时放进回收站。放不进回收站算失败，不会改为永久删除。
pub fn remove(path: &Path, recycle: bool) -> io::Result<()> {
    if recycle {
        return trash::delete(path).map_err(io::Error::other);
    }
    // 链接只删链接本身。
    if fs::symlink_metadata(path)?.is_dir() { fs::remove_dir_all(path) } else { fs::remove_file(path) }
}

/// 在原地改名。新名字不能带路径，也不能与现有的重名。
pub fn rename(path: &Path, name: &str) -> io::Result<()> {
    if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\']) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, tr("名字无效")));
    }
    let to = path.with_file_name(name);
    // 只改大小写时，不分大小写的磁盘会说目标已经存在，其实就是它自己。
    let same = fs::canonicalize(path).ok() == fs::canonicalize(&to).ok();
    if to.exists() && !same {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, fill!("{name} 已经存在", name)));
    }
    fs::rename(path, to)
}

/// 文件夹里（一层层往下）有几个文件、几个子文件夹，一共多少字节。不跟着链接走。
pub fn totals(folder: &Path) -> (u64, u64, u64) {
    let (mut files, mut folders, mut size) = (0, 0, 0);
    let mut left = vec![folder.to_owned()];
    while let Some(folder) = left.pop() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                folders += 1;
                left.push(entry.path());
            } else {
                files += 1;
                size += meta.len();
            }
        }
    }
    (files, folders, size)
}

/// 备份放在哪里、叫什么。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Backup {
    /// 统一的备份文件夹；`None` 放在原文件旁边。
    pub folder: Option<PathBuf>,
    /// 名字后面加上的时间。
    pub time: Option<String>,
    /// 名字后面加 `.bak`。
    pub bak: bool,
}

impl Backup {
    /// `path` 的备份写到哪里。
    pub fn target(&self, path: &Path) -> PathBuf {
        let mut name = path.file_name().unwrap_or_default().to_os_string();
        if let Some(time) = &self.time {
            // 时间放在扩展名前面，备份仍能用原来的程序打开。
            let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let extension = path.extension().map_or(String::new(), |e| format!(".{}", e.to_string_lossy()));
            name = format!("{stem}-{time}{extension}").into();
        }
        if self.bak {
            name.push(".bak");
        }
        match &self.folder {
            None => path.with_file_name(name),
            // 照原来的文件夹层次放，不同文件夹里的同名文件才不会互相覆盖。
            Some(folder) => {
                let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
                let inside = absolute.parent().into_iter().flat_map(Path::components).filter_map(|c| match c {
                    Component::Normal(part) => Some(part.to_owned()),
                    // 盘符去掉冒号当作一层文件夹。
                    Component::Prefix(p) => Some(p.as_os_str().to_string_lossy().replace([':', '\\', '?'], "").into()),
                    _ => None,
                });
                folder.join(inside.collect::<PathBuf>()).join(name)
            }
        }
    }

    /// 覆盖 `path` 之前留一份。文件还不存在，或备份会写到它自己头上时，什么也不做。
    pub fn make(&self, path: &Path) -> io::Result<()> {
        let target = self.target(path);
        if !path.is_file() || target == path {
            return Ok(());
        }
        copy(path, &target)
    }

    /// 把 `from` 复制到 `to` 会覆盖哪些文件，每个都留一份。
    pub fn make_all(&self, from: &Path, to: &Path) -> io::Result<()> {
        if !from.is_dir() {
            return self.make(to);
        }
        if to.is_dir() {
            for entry in fs::read_dir(from)? {
                let entry = entry?;
                self.make_all(&entry.path(), &to.join(entry.file_name()))?;
            }
        }
        Ok(())
    }
}
