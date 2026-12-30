//! macOS 上的快捷键：用 Ctrl 还是 ⌘，哪些有冲突，用户自己改了哪些。别的系统上总是默认的。

use std::{
    cell::Cell,
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
};

use nsh_core::{element::os, keymap::{Key, Keystroke}, platform::Os, prelude::*};
use nmerge_core::lang::{fill, tr};

/// 选项页里能改的快捷键：默认的键和做什么。几种比较里同一个键各有用处的写在一起，改的时候一起改。
pub const NAMES: &[(&str, &str)] = &[
    ("mod+n", "新建"),
    ("mod+o", "打开"),
    ("mod+j", "打开项目"),
    ("mod+s", "保存"),
    ("mod+p", "打印"),
    ("mod+w", "关闭标签"),
    ("mod+,", "选项"),
    ("ctrl+tab", "下一个标签"),
    ("ctrl+shift+tab", "上一个标签"),
    ("mod+pagedown", "下一个标签（第二组）"),
    ("mod+pageup", "上一个标签（第二组）"),
    ("mod+z", "撤销"),
    ("mod+y", "重作"),
    ("mod+shift+z", "重作（第二组）"),
    ("mod+x", "剪切"),
    ("mod+c", "复制"),
    ("mod+v", "粘贴"),
    ("mod+a", "全选"),
    ("mod+shift+c", "复制并带上行号"),
    ("mod+1", "复制左侧的差异文字"),
    ("mod+2", "复制中间（两栏时是右侧）的差异文字"),
    ("mod+3", "复制右侧的差异文字"),
    ("mod+f", "查找"),
    ("f3", "查找下一个"),
    ("shift+f3", "查找上一个"),
    ("mod+h", "替换"),
    ("mod+shift+m", "标记"),
    ("mod+g", "转到"),
    ("f12", "转到定义"),
    ("mod+shift+g", "转到移动的行"),
    ("ctrl+alt+g", "转到移动的行（中间和右侧）"),
    ("mod+f2", "切换书签"),
    ("f2", "下一个书签 / 改名"),
    ("shift+f2", "上一个书签"),
    ("mod+shift+f2", "去掉全部书签"),
    ("f5", "刷新"),
    ("mod+f5", "重新加载 / 刷新选中的"),
    ("mod+shift+l", "过滤器栏"),
    ("mod+d", "只看差异和前后几行"),
    ("mod+plus", "放大"),
    ("mod+minus", "缩小"),
    ("mod+0", "正常大小"),
    ("f4", "选取下一段行内差异"),
    ("shift+f4", "选取上一段行内差异"),
    ("f6", "下一个窗格"),
    ("alt+s", "切换同步点"),
    ("alt+down", "下一处差异"),
    ("alt+up", "上一处差异"),
    ("f8", "下一处差异（第二组）"),
    ("f7", "上一处差异（第二组）"),
    ("alt+home", "第一处差异"),
    ("alt+enter", "当前差异"),
    ("alt+end", "最后一处差异"),
    ("alt+shift+down", "下一处冲突"),
    ("alt+shift+up", "上一处冲突"),
    ("shift+f8", "下一处冲突（第二组）"),
    ("shift+f7", "上一处冲突（第二组）"),
    ("alt+1", "下一处左侧和中间的差异 / 选取左侧"),
    ("alt+shift+1", "上一处左侧和中间的差异"),
    ("alt+2", "下一处左侧和右侧的差异 / 选取中间"),
    ("alt+shift+2", "上一处左侧和右侧的差异"),
    ("alt+3", "下一处中间和右侧的差异 / 选取右侧"),
    ("alt+shift+3", "上一处中间和右侧的差异"),
    ("alt+7", "下一处只在左侧的差异"),
    ("alt+shift+7", "上一处只在左侧的差异"),
    ("alt+8", "下一处只在中间的差异"),
    ("alt+shift+8", "上一处只在中间的差异"),
    ("alt+9", "下一处只在右侧的差异"),
    ("alt+shift+9", "上一处只在右侧的差异"),
    ("alt+right", "复制到右侧"),
    ("alt+left", "复制到左侧"),
    ("alt+shift+right", "从左边一栏复制过来"),
    ("alt+shift+left", "从右边一栏复制过来"),
    ("ctrl+alt+right", "复制到右侧，跳到下一处"),
    ("ctrl+alt+left", "复制到左侧，跳到下一处"),
    ("ctrl+alt+m", "自动合并"),
    ("mod+shift+1", "选取左侧"),
    ("mod+shift+2", "选取中间（两栏时是右侧）"),
    ("mod+shift+3", "选取右侧"),
    ("f9", "合并模式"),
    ("mod+f7", "看上一个文件"),
    ("mod+f8", "看下一个文件"),
];

/// macOS 默认自己占着的键，程序收不到，或者会同时触发系统的功能。
const SYSTEM: &[(&str, &str)] = &[
    ("cmd+q", "退出程序"),
    ("cmd+h", "隐藏程序"),
    ("alt+cmd+h", "隐藏其他程序"),
    ("cmd+m", "最小化窗口"),
    ("alt+cmd+m", "最小化全部窗口"),
    ("cmd+tab", "切换程序"),
    ("shift+cmd+tab", "切换程序"),
    ("cmd+`", "切换窗口"),
    ("shift+cmd+3", "截全屏"),
    ("shift+cmd+4", "截一块屏幕"),
    ("shift+cmd+5", "截屏工具"),
    ("cmd+space", "聚焦搜索"),
    ("alt+cmd+space", "访达搜索"),
    ("ctrl+space", "切换输入法"),
    ("ctrl+alt+space", "切换输入法"),
    ("ctrl+cmd+space", "表情与符号"),
    ("alt+cmd+d", "显示或隐藏程序坞"),
    ("alt+cmd+escape", "强制退出"),
    ("shift+cmd+q", "退出登录"),
    ("ctrl+cmd+q", "锁定屏幕"),
    ("ctrl+cmd+f", "全屏"),
    ("cmd+f5", "旁白"),
    ("alt+cmd+f5", "辅助功能快捷键"),
    ("ctrl+up", "调度中心"),
    ("ctrl+down", "程序窗口"),
    ("ctrl+left", "切换桌面"),
    ("ctrl+right", "切换桌面"),
    ("ctrl+f2", "键盘控制菜单栏"),
    ("ctrl+f3", "键盘控制程序坞"),
    ("ctrl+f4", "切换窗口"),
    ("ctrl+f5", "键盘控制工具栏"),
    ("ctrl+f6", "键盘控制浮动窗口"),
    ("ctrl+f7", "切换 Tab 键的走法"),
    ("ctrl+f8", "键盘控制状态菜单"),
    ("f11", "显示桌面"),
];

/// 这几个在 macOS 上总能配 ⌘ 用，对话框的输入框也靠它们。
const EDITING: [&str; 6] = ["mod+z", "mod+shift+z", "mod+x", "mod+c", "mod+v", "mod+a"];

#[derive(Clone, Default, PartialEq, Debug)]
pub struct KeySettings {
    /// 用 ⌘ 替换 Ctrl。
    pub command: bool,
    /// 用户自己改的：默认的键 → 现在的键。
    own: BTreeMap<String, Keystroke>,
}

thread_local!(static CURRENT: Cell<Option<Signal<KeySettings>>> = const { Cell::new(None) });

/// 界面里提到快捷键的地方很多，由这里统一记着现在的设置。
pub fn remember(settings: Signal<KeySettings>) {
    CURRENT.set(Some(settings));
}

/// 默认的写法里 `mod` 和 `ctrl` 都是 Ctrl。
fn base(id: &str) -> Option<Keystroke> {
    Keystroke::parse_with(id, false).ok()
}

/// Ctrl 换成 ⌘。换标签的 Ctrl+Tab 不换：⌘Tab 由系统用来切换程序，macOS 上换标签也惯用 Ctrl+Tab。
fn with_command(mut keys: Keystroke) -> Keystroke {
    if keys.modifiers.ctrl && keys.key != Key::Tab {
        (keys.modifiers.ctrl, keys.modifiers.cmd) = (false, true);
    }
    keys
}

fn taken_by_system(keys: Keystroke) -> Option<&'static str> {
    SYSTEM.iter().find(|(k, _)| Keystroke::parse_with(k, true) == Ok(keys)).map(|(_, what)| tr(what))
}

pub fn shown(keys: Keystroke) -> String {
    keys.label(os(), os() == Os::MacOs)
}

impl KeySettings {
    /// 默认是 `id` 的快捷键现在是什么。
    pub fn now(&self, id: &str, os: Os) -> Option<Keystroke> {
        let default = base(id)?;
        if os != Os::MacOs {
            return Some(default);
        }
        if let Some(own) = self.own.get(id) {
            return Some(*own);
        }
        let swapped = with_command(default);
        // 换了就和系统冲突的先不换，等用户自己定。
        Some(if self.command && taken_by_system(swapped).is_none() { swapped } else { default })
    }

    /// 要登记的全部键：现在的，加上总能用的 ⌘。系统留着的登记不了，跳过。
    pub fn all(&self, id: &str, os: Os) -> Vec<Keystroke> {
        let mut all: Vec<Keystroke> = self.now(id, os).into_iter().collect();
        if os == Os::MacOs && EDITING.contains(&id) {
            all.extend(base(id).map(with_command).filter(|k| !all.contains(k) && self.user_of(*k, id).is_none()));
        }
        all.retain(|k| k.reserved(os).is_none());
        all
    }

    /// 菜单里写的那个。
    pub fn in_menu(&self, id: &str, os: Os) -> Option<Keystroke> {
        // 系统的“编辑”菜单在对话框里也管用，要一直配着 ⌘。
        self.all(id, os).pop()
    }

    /// 除了 `id`，还有谁用着 `keys`。
    fn user_of(&self, keys: Keystroke, id: &str) -> Option<&'static str> {
        NAMES.iter().find(|(other, _)| *other != id && self.now(other, Os::MacOs) == Some(keys)).map(|(_, name)| tr(name))
    }

    /// macOS 上这一项有什么冲突。
    pub fn conflict(&self, id: &str) -> Option<String> {
        let now = self.now(id, Os::MacOs)?;
        let label = |k: Keystroke| k.label(Os::MacOs, true);
        if self.command && !self.own.contains_key(id) {
            let wanted = base(id).map(with_command)?;
            if let Some(what) = taken_by_system(wanted) {
                let still = if taken_by_system(now).is_some() { tr("Ctrl 也被占用") } else { tr("先保留 Ctrl") };
                return Some(fill!("{0} 是系统的“{what}”，{still}", what, still, [label(wanted)]));
            }
        }
        if let Some(what) = taken_by_system(now) {
            return Some(fill!("{0} 是系统的“{what}”", what, [label(now)]));
        }
        self.user_of(now, id).map(|other| fill!("和“{other}”重复", other))
    }

    pub fn changed(&self, id: &str) -> bool {
        self.own.contains_key(id)
    }

    /// 改成 `keys`；`None` 改回默认。
    pub fn change(&mut self, id: &str, keys: Option<Keystroke>) {
        match keys {
            Some(keys) => drop(self.own.insert(id.to_owned(), keys)),
            None => drop(self.own.remove(id)),
        }
    }

    pub fn describe(&self) -> Vec<(&'static str, String)> {
        let own = self.own.iter().map(|(id, keys)| ("key", format!("{id} {keys}")));
        std::iter::once(("key_command", self.command.to_string())).chain(own).collect()
    }

    pub fn restore(&mut self, name: &str, value: &str) {
        match name {
            "key_command" => self.command = value == "true",
            "key" => {
                if let Some((id, keys)) = value.split_once(' ')
                    && NAMES.iter().any(|n| n.0 == id)
                    && let Ok(keys) = Keystroke::parse_with(keys, true)
                {
                    self.change(id, Some(keys));
                }
            }
            _ => {}
        }
    }

    /// 存成文件给别的 Mac 用。
    pub fn save(&self, file: &Path) -> io::Result<()> {
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::write(file, self.describe().iter().map(|(name, value)| format!("{name}={value}\n")).collect::<String>())
    }

    pub fn load(file: &Path) -> io::Result<KeySettings> {
        let text = std::fs::read_to_string(file)?;
        let mut new = KeySettings::default();
        text.lines().filter_map(|l| l.split_once('=')).for_each(|(name, value)| new.restore(name, value));
        Ok(new)
    }
}

pub const FILE_NAME: &str = "nmerge shortcuts.txt";
/// 0.15 用的名字。
const OLD_NAME: &str = "nmerge 快捷键.txt";

/// iCloud 云盘里放快捷键的文件；没有打开 iCloud 云盘时没有。`save` 是要存，否则是要读。
pub fn cloud_file(save: bool) -> Option<PathBuf> {
    let drive = std::env::home_dir()?.join("Library/Mobile Documents/com~apple~CloudDocs");
    let [new, old] = [FILE_NAME, OLD_NAME].map(|name| drive.join("nmerge").join(name));
    drive.is_dir().then(|| if !save && !new.exists() && old.exists() { old } else { new })
}

/// 能不能当快捷键：单独的字母、方向键这些要留给输入和列表。
pub fn usable(keys: &str) -> Option<Keystroke> {
    let keys = Keystroke::parse_with(keys, true).ok()?;
    (matches!(keys.key, Key::F(_)) || keys.modifiers.holds_shortcut()).then_some(keys)
}

/// 文字里提到的快捷键（按 Windows 的写法），在 macOS 上换成现在真正的键。
pub fn keys_in(text: &str) -> String {
    let current = CURRENT.get().filter(|_| os() == Os::MacOs);
    let Some(settings) = current.map(|s| s.get()) else { return text.to_owned() };
    let swap = |word: &str| -> Option<String> {
        let keys = base(&word.to_lowercase())?;
        let id = NAMES.iter().find(|(id, _)| base(id) == Some(keys))?.0;
        Some(shown(settings.now(id, Os::MacOs)?))
    };
    let ends = |c: char| matches!(c, ' ' | '(' | ')');
    text.split_inclusive(ends)
        .map(|part| {
            let word = part.trim_end_matches(ends);
            swap(word).map_or_else(|| part.to_owned(), |new| new + &part[word.len()..])
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mac(settings: &KeySettings, id: &str) -> String {
        settings.now(id, Os::MacOs).unwrap().to_string()
    }

    fn conflicts(settings: &KeySettings) -> Vec<&'static str> {
        NAMES.iter().map(|n| n.0).filter(|id| settings.conflict(id).is_some()).collect()
    }

    #[test]
    fn every_key_can_be_read() {
        for (id, _) in NAMES {
            assert!(base(id).is_some(), "{id}");
            assert_eq!(NAMES.iter().filter(|n| base(n.0) == base(id)).count(), 1, "{id}");
        }
        for (keys, _) in SYSTEM {
            assert!(Keystroke::parse_with(keys, true).is_ok(), "{keys}");
        }
    }

    #[test]
    fn control_stays_until_the_user_swaps_it() {
        let mut s = KeySettings::default();
        assert_eq!(mac(&s, "mod+s"), "ctrl+s");
        // 编辑用的几个两样都行。
        assert_eq!(s.all("mod+c", Os::MacOs).iter().map(ToString::to_string).collect::<Vec<_>>(), ["ctrl+c", "cmd+c"]);
        assert_eq!(conflicts(&s), ["mod+f2", "mod+f5", "mod+f7", "mod+f8"]);
        s.command = true;
        assert_eq!(mac(&s, "mod+s"), "cmd+s");
        assert_eq!(mac(&s, "ctrl+alt+g"), "alt+cmd+g");
        assert_eq!(mac(&s, "ctrl+tab"), "ctrl+tab");
        assert_eq!(mac(&s, "alt+down"), "alt+down");
        assert_eq!(s.now("mod+s", Os::Windows).unwrap().to_string(), "ctrl+s");
    }

    #[test]
    fn what_the_system_takes_is_left_for_the_user() {
        let mut s = KeySettings { command: true, ..Default::default() };
        assert_eq!(conflicts(&s), ["mod+h", "mod+f5", "ctrl+alt+m", "mod+shift+3"]);
        assert_eq!(mac(&s, "mod+h"), "ctrl+h");
        assert_eq!(s.conflict("mod+h").unwrap(), "⌘H 是系统的“隐藏程序”，先保留 Ctrl");
        s.change("mod+h", Keystroke::parse_with("cmd+s", true).ok());
        assert_eq!(s.conflict("mod+h").unwrap(), "和“保存”重复");
        assert_eq!(s.conflict("mod+s").unwrap(), "和“替换”重复");
        s.change("mod+h", Keystroke::parse_with("alt+cmd+f", true).ok());
        assert_eq!(s.conflict("mod+h"), None);
        s.change("mod+h", None);
        assert!(s.conflict("mod+h").is_some());
    }

    #[test]
    fn a_file_carries_the_keys_to_another_mac() {
        let mut s = KeySettings { command: true, ..Default::default() };
        s.change("mod+plus", Keystroke::parse_with("shift+cmd+=", true).ok());
        s.change("mod+h", Keystroke::parse_with("alt+cmd+f", true).ok());
        let file = std::env::temp_dir().join(format!("nmerge-keys-{}/nmerge/keys.txt", std::process::id()));
        s.save(&file).unwrap();
        assert_eq!(KeySettings::load(&file).unwrap(), s);
    }

    #[test]
    fn a_letter_alone_is_not_a_shortcut() {
        assert_eq!(usable("s"), None);
        assert_eq!(usable("shift+s"), None);
        assert_eq!(usable(""), None);
        assert!(usable("alt+s").is_some() && usable("f13").is_some());
    }
}
