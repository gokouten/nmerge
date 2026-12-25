//! 用户自己的过滤器文件（`.flt`），放在一个文件夹里。

use std::path::{Path, PathBuf};

use nmerge_core::FilterFile;

use crate::app::Shared;

/// 新建过滤器时先写好的内容。
const TEMPLATE: &str = "## nmerge 的过滤器。## 开头是注释。
name: {name}
desc: 在这里写一句说明

## include：除了下面列出的都要；exclude：只要下面列出的。
def: include

## 文件名，写正则表达式。f!: 是例外。
## f: \\.bak$

## 文件夹名。d!: 是例外。
## d: ^\\.git$

## 条件，fe: 是文件的，de: 是文件夹的。
## fe: Size > 10MB
";

/// 放过滤器文件的文件夹：选项里填的，没填时放在用户的设置文件夹里。
pub fn folder(shared: Shared) -> PathBuf {
    let chosen = shared.files.with(|f| f.filter_dir.trim().to_owned());
    if chosen.is_empty() { default_folder() } else { chosen.into() }
}

pub fn default_folder() -> PathBuf {
    let home = || std::env::home_dir().unwrap_or_default();
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let settings = if cfg!(windows) {
        var("APPDATA").unwrap_or_else(|| home().join("AppData/Roaming"))
    } else if cfg!(target_os = "macos") {
        home().join("Library/Application Support")
    } else {
        var("XDG_CONFIG_HOME").unwrap_or_else(|| home().join(".config"))
    };
    settings.join("nmerge").join("filters")
}

/// 文件夹里的每一份过滤器，按名字排。读不出来的跳过。
pub fn list(folder: &Path) -> Vec<(PathBuf, FilterFile)> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path());
    let ours = entries.filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("flt")));
    let mut all: Vec<_> = ours.filter_map(|path| {
        let text = String::from_utf8_lossy(&std::fs::read(&path).ok()?).into_owned();
        let file = FilterFile::new(&path.file_stem()?.to_string_lossy(), text);
        Some((path, file))
    }).collect();
    all.sort_by_key(|(_, f)| f.name.to_lowercase());
    all
}

/// `text` 里用到过滤器文件时把它们读进来。
pub fn used_by(shared: Shared, text: &str) -> Vec<FilterFile> {
    if text.contains("[F:") { list(&folder(shared)).into_iter().map(|(_, f)| f).collect() } else { Vec::new() }
}

/// 新建一份，返回它的路径。
pub fn create(folder: &Path, name: &str) -> Result<PathBuf, String> {
    // 名字里不能当文件名的字符换掉；方括号会和 `[F:名字]` 混在一起。
    let name: String = name.trim().chars().map(|c| if c.is_control() || r#"\/:*?"<>|[]"#.contains(c) { '_' } else { c }).collect();
    if name.is_empty() || name.chars().all(|c| c == '.') {
        return Err("请写一个名字。".to_owned());
    }
    let path = folder.join(format!("{name}.flt"));
    let text = TEMPLATE.replace("{name}", &name);
    let put = || {
        use std::io::Write;
        std::fs::create_dir_all(folder)?;
        std::fs::File::create_new(&path)?.write_all(text.as_bytes())
    };
    put().map_err(|e| if e.kind() == std::io::ErrorKind::AlreadyExists { "已经有同名的过滤器。".to_owned() } else { format!("{}\n{e}", path.display()) })?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_filter_file_is_listed_once() {
        let folder = std::env::temp_dir().join(format!("nmerge-flt-{}", std::process::id()));
        let path = create(&folder, "a/b").unwrap();
        assert!(create(&folder, "a/b").is_err());
        assert!(create(&folder, " ").is_err());
        let all = list(&folder);
        assert_eq!(all.len(), 1);
        assert_eq!((&all[0].0, all[0].1.name.as_str(), all[0].1.about()), (&path, "a_b", "在这里写一句说明"));
        // 模板本身没有写错的地方。
        assert!(nmerge_core::Filter::parse("[F:a_b]", &[all[0].1.clone()]).unwrap().takes_file("x"));
    }
}
