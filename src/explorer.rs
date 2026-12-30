//! Windows 资源管理器右键菜单里的 nmerge。
//!
//! 只写注册表里当前用户的那部分，不用装扩展。选了几个文件时，资源管理器给每个文件各启动一次程序，
//! 所以要先凑到一起，由最早的那个来打开。

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// 菜单里的几项交给程序的参数。
const COMPARE: &str = "-explorer";
const FIRST: &str = "-explorer-first";
const WITH: &str = "-explorer-with";

/// 这次是不是从资源管理器的菜单启动的。是的话在这里办完，不用开界面。
pub fn answered(folder: &Path, args: &[String]) -> bool {
    let [command, path] = args else { return false };
    let path = PathBuf::from(path);
    let kept = folder.join("explorer-first");
    let paths = match command.as_str() {
        COMPARE => gather(&std::env::temp_dir().join("nmerge-explorer"), &path),
        FIRST => {
            let _ = fs::create_dir_all(folder).and_then(|()| fs::write(&kept, path.to_string_lossy().as_bytes()));
            #[cfg(windows)]
            registry::offer(&path);
            None
        }
        WITH => Some(fs::read_to_string(&kept).ok().map(PathBuf::from).into_iter().chain([path]).collect()),
        _ => return false,
    };
    if let (Some(paths), Ok(program)) = (paths, std::env::current_exe()) {
        // 重新启动自己，后面就和平常带着路径启动一样。
        if let Err(e) = Command::new(program).args(paths).spawn() {
            log::error!("启动不了：{e}");
        }
    }
    true
}

/// 多久没有新来的就算齐了。
const QUIET: Duration = Duration::from_millis(400);
/// 比这更早的是以前没办完留下的。
const STALE: Duration = Duration::from_secs(20);

/// 把差不多同时启动的几次给的路径凑起来。只有最早的那个得到全部，别的得到 `None`。
fn gather(folder: &Path, path: &Path) -> Option<Vec<PathBuf>> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let alone = || Some(vec![path.to_owned()]);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let name = |time: u128| format!("{time:030}");
    let mine = format!("{}-{}-{}", name(now), std::process::id(), NEXT.fetch_add(1, Relaxed));
    // 先写好再改名，别人不会读到写了一半的。
    let half = folder.join(format!("half-{mine}"));
    let written = fs::create_dir_all(folder).and_then(|()| fs::write(&half, path.to_string_lossy().as_bytes()));
    if written.and_then(|()| fs::rename(&half, folder.join(&mine))).is_err() {
        return alone();
    }
    let oldest = name(now.saturating_sub(STALE.as_nanos()));
    let (mut seen, mut since) = (0, Instant::now());
    loop {
        let entries = fs::read_dir(folder).into_iter().flatten().flatten();
        let names = entries.filter_map(|e| e.file_name().into_string().ok()).filter(|n| !n.starts_with("half-"));
        let (old, mut names): (Vec<String>, Vec<String>) = names.partition(|n| *n < oldest);
        old.iter().for_each(|n| drop(fs::remove_file(folder.join(n))));
        names.sort();
        if names.first().is_none_or(|first| *first < mine) {
            return None;
        }
        if names.len() != seen {
            (seen, since) = (names.len(), Instant::now());
        } else if since.elapsed() >= QUIET {
            let take = |n: &String| {
                let file = folder.join(n);
                let path = fs::read_to_string(&file).ok()?;
                let _ = fs::remove_file(file);
                Some(PathBuf::from(path))
            };
            return Some(names.iter().filter_map(take).collect());
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}

/// 菜单里有哪几项。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Listed {
    pub compare: bool,
    /// 分两次选文件的那两项。
    pub steps: bool,
}

#[cfg(not(windows))]
pub fn listed() -> Listed {
    Listed::default()
}

#[cfg(not(windows))]
pub fn list(_: Listed) -> Result<(), String> {
    Ok(())
}

#[cfg(windows)]
pub use registry::{list, listed};

#[cfg(windows)]
mod registry {
    use std::path::Path;

    use windows::{
        Win32::{
            Foundation::ERROR_FILE_NOT_FOUND,
            System::Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteTreeW, RegGetValueW, RegSetKeyValueW},
            UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify},
        },
        core::{HSTRING, PCWSTR, Result},
    };

    use nmerge_core::lang::{fill, tr};

    use super::{COMPARE, FIRST, Listed, WITH};

    const CLASSES: &str = r"Software\Classes";
    /// 文件和文件夹各一份。
    const KINDS: [&str; 2] = ["*", "Directory"];
    /// 三项的键名。系统按键名的先后排。
    const KEYS: [&str; 3] = ["nmerge", "nmerge.1", "nmerge.2"];

    fn key(classes: &str, kind: &str, key: &str) -> String {
        format!(r"{classes}\{kind}\shell\{key}")
    }

    fn write(key: &str, name: &str, value: &str) -> Result<()> {
        let value: Vec<u16> = value.encode_utf16().chain([0]).collect();
        let name = HSTRING::from(name);
        // SAFETY: 各个字符串在调用期间都有效，长度按字节算。
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &name, REG_SZ.0, Some(value.as_ptr().cast()), size_of_val(&value[..]) as u32) }.ok()
    }

    fn exists(key: &str) -> bool {
        // SAFETY: 只问有没有，不要内容。
        unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), PCWSTR::null(), RRF_RT_REG_SZ, None, None, None) }.is_ok()
    }

    fn remove(key: &str) -> Result<()> {
        // SAFETY: 字符串在调用期间有效。
        let done = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key)) };
        if done == ERROR_FILE_NOT_FOUND { Ok(()) } else { done.ok() }
    }

    fn add(classes: &str, n: usize, title: &str, argument: &str) -> Result<()> {
        let program = std::env::current_exe()?.display().to_string();
        for kind in KINDS {
            let key = key(classes, kind, KEYS[n]);
            write(&key, "MUIVerb", title)?;
            write(&key, "Icon", &format!("\"{program}\""))?;
            // 选了很多也显示；不写的话超过 15 个就没有了。
            write(&key, "MultiSelectModel", if n == 0 { "Player" } else { "Single" })?;
            write(&format!(r"{key}\command"), "", &format!("\"{program}\" {argument} \"%1\""))?;
        }
        Ok(())
    }

    pub fn listed() -> Listed {
        found(CLASSES)
    }

    fn found(classes: &str) -> Listed {
        let has = |n: usize| KINDS.iter().all(|kind| exists(&format!(r"{}\command", key(classes, kind, KEYS[n]))));
        Listed { compare: has(0), steps: has(1) }
    }

    /// 照 `wanted` 加上或去掉。
    pub fn list(wanted: Listed) -> std::result::Result<(), String> {
        put(CLASSES, wanted).map_err(|e| e.message())?;
        // SAFETY: 这种通知不带数据。
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
        Ok(())
    }

    fn put(classes: &str, wanted: Listed) -> Result<()> {
        for (n, on) in [(0, wanted.compare), (1, wanted.steps), (2, false)] {
            // “和它比较”要先选过一个才有；重新加的时候等下次选。
            if !on {
                KINDS.iter().try_for_each(|kind| remove(&key(classes, kind, KEYS[n])))?;
            }
        }
        if wanted.compare {
            add(classes, 0, tr("用 nmerge 比较"), COMPARE)?;
        }
        if wanted.steps {
            add(classes, 1, tr("nmerge：先选这个"), FIRST)?;
        }
        Ok(())
    }

    /// 选好了第一个，菜单里就多一项“和它比较”。
    pub fn offer(first: &Path) {
        let name = first.file_name().map_or_else(|| first.display().to_string(), |n| n.to_string_lossy().into_owned());
        // 菜单里 `&` 是下划线的意思。
        let title = fill!("nmerge：和“{0}”比较", [name.replace('&', "&&")]);
        if let Err(e) = add(CLASSES, 2, &title, WITH) {
            log::error!("改不了右键菜单：{e}");
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_items_can_be_added_and_removed() {
            let classes = format!(r"Software\nmerge-test-{}", std::process::id());
            assert_eq!(found(&classes), Listed::default());
            for wanted in [Listed { compare: true, steps: true }, Listed { compare: true, steps: false }, Listed::default()] {
                put(&classes, wanted).unwrap();
                assert_eq!(found(&classes), wanted);
            }
            remove(&classes).unwrap();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_opened_together_are_gathered_by_the_first() {
        let folder = std::env::temp_dir().join(format!("nmerge-gather-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        // 以前留下的不算。
        fs::write(folder.join(format!("{:030}-1-1", 5)), "old").unwrap();
        let given: Vec<_> = (0..3)
            .map(|i| {
                let folder = folder.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(i * 60));
                    gather(&folder, Path::new(&format!("文件 {i}")))
                })
            })
            .collect();
        let found: Vec<_> = given.into_iter().filter_map(|t| t.join().unwrap()).collect();
        assert_eq!(found, [["文件 0", "文件 1", "文件 2"].map(PathBuf::from).to_vec()]);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
        fs::remove_dir_all(folder).unwrap();
    }
}
