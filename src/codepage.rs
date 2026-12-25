//! 认不出编码的文件按什么读：“代码页”选项页的设置。

use nmerge_core::Unknown;

/// 默认按哪种编码。
#[derive(Clone, PartialEq, Debug, Default)]
pub enum Assume {
    #[default]
    System,
    /// 界面的语言；现在只有中文。
    Interface,
    Custom(String),
}

#[derive(Clone, PartialEq, Debug)]
pub struct CodepageSettings {
    pub assume: Assume,
    /// 看文件里自己写的编码。
    pub declared: bool,
    /// 按内容猜。
    pub guess: bool,
    /// 猜的时候偏向哪种文字，见 [`REGIONS`]。
    pub region: String,
}

impl Default for CodepageSettings {
    fn default() -> CodepageSettings {
        CodepageSettings { assume: Assume::System, declared: true, guess: true, region: String::new() }
    }
}

/// 猜编码时偏向哪种文字：值是用这种文字的地区的域名。
pub const REGIONS: [(&str, &str); 9] = [
    ("", "不限"),
    ("cn", "简体中文"),
    ("tw", "繁体中文"),
    ("jp", "日文"),
    ("kr", "韩文"),
    ("ru", "俄文"),
    ("gr", "希腊文"),
    ("tr", "土耳其文"),
    ("de", "西欧文字"),
];

impl CodepageSettings {
    pub fn ready(&self) -> Unknown {
        let assume = match &self.assume {
            Assume::System => system(),
            Assume::Interface => "GBK".to_owned(),
            Assume::Custom(name) => name.clone(),
        };
        let region = REGIONS.iter().find(|r| r.0 == self.region).map_or("", |r| r.0);
        Unknown { assume, declared: self.declared, guess: self.guess.then_some(region) }
    }

    pub fn describe(&self) -> Vec<(&'static str, String)> {
        let assume = match &self.assume {
            Assume::System => "system".to_owned(),
            Assume::Interface => "interface".to_owned(),
            Assume::Custom(name) => format!("custom {name}"),
        };
        vec![
            ("codepage", assume),
            ("codepage_declared", self.declared.to_string()),
            ("codepage_guess", self.guess.to_string()),
            ("codepage_region", self.region.clone()),
        ]
    }

    pub fn restore(&mut self, name: &str, value: &str) {
        match name {
            "codepage" => {
                self.assume = match value {
                    "interface" => Assume::Interface,
                    _ => value.strip_prefix("custom ").map_or(Assume::System, |name| Assume::Custom(name.to_owned())),
                }
            }
            "codepage_declared" => self.declared = value == "true",
            "codepage_guess" => self.guess = value == "true",
            "codepage_region" => self.region = value.to_owned(),
            _ => {}
        }
    }
}

/// 系统平常用的编码。Windows 有专门的设置，别的系统看语言。
fn system() -> String {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetACP() -> u32;
        }
        // 没有参数，只返回一个数。
        encoding(&unsafe { GetACP() }.to_string())
    }
    #[cfg(not(windows))]
    {
        let language = ["LC_ALL", "LC_CTYPE", "LANG"].iter().find_map(|name| std::env::var(name).ok().filter(|v| !v.is_empty()));
        of_language(&language.unwrap_or_default()).to_owned()
    }
}

#[cfg(any(not(windows), test))]
fn of_language(language: &str) -> &'static str {
    match language.split(['.', '@']).next().unwrap_or("") {
        "zh_TW" | "zh_HK" | "zh_MO" => "Big5",
        l if l.starts_with("zh") => "GBK",
        l if l.starts_with("ja") => "Shift_JIS",
        l if l.starts_with("ko") => "EUC-KR",
        l if ["ru", "uk", "be", "bg", "sr"].iter().any(|s| l.starts_with(s)) => "windows-1251",
        l if ["pl", "cs", "sk", "hu", "sl", "hr", "ro"].iter().any(|s| l.starts_with(s)) => "windows-1250",
        l if l.starts_with("el") => "windows-1253",
        l if l.starts_with("tr") => "windows-1254",
        _ => "windows-1252",
    }
}

/// 代码页的号码换成编码的名字。
pub fn encoding(page: &str) -> String {
    match page {
        "65001" => "UTF-8".to_owned(),
        "1200" => "UTF-16LE".to_owned(),
        "1201" => "UTF-16BE".to_owned(),
        "936" => "GBK".to_owned(),
        "54936" => "gb18030".to_owned(),
        "950" => "Big5".to_owned(),
        "932" => "Shift_JIS".to_owned(),
        "51932" => "EUC-JP".to_owned(),
        "949" => "EUC-KR".to_owned(),
        "874" => "windows-874".to_owned(),
        n if n.len() == 4 && n.starts_with("125") => format!("windows-{n}"),
        other => other.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codepage_settings_survive_saving() {
        for assume in [Assume::System, Assume::Interface, Assume::Custom("Big5".into())] {
            let old = CodepageSettings { assume, declared: false, guess: false, region: "jp".into() };
            let mut new = CodepageSettings::default();
            for (name, value) in old.describe() {
                new.restore(name, &value);
            }
            assert_eq!(new, old);
        }
        assert_eq!((of_language("zh_CN.UTF-8"), of_language("zh_TW"), of_language("C")), ("GBK", "Big5", "windows-1252"));
    }
}
