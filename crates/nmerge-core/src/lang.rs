//! 界面语言。源码里的文字是简体中文，也是查译文用的键；译文在 `lang/*.tsv`，每行是
//! “中文、制表符、译文”，换行写成 `\n`。查不到就照原样显示中文。
//!
//! 后台线程也要用，所以现在的语言记在一个原子变量里。

use std::{
    collections::HashMap,
    fmt::{Display, Write},
    sync::{
        LazyLock, OnceLock,
        atomic::{AtomicU8, Ordering},
    },
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Chinese,
    Traditional,
    English,
    Japanese,
    Korean,
    German,
    French,
    Spanish,
}

use Lang::*;

impl Lang {
    /// 按选项里列出的顺序。
    pub const ALL: [Lang; 8] = [English, Chinese, Traditional, Japanese, Korean, German, French, Spanish];

    /// 保存设置和网页报告用的代号。
    pub fn code(self) -> &'static str {
        match self {
            Chinese => "zh-CN",
            Traditional => "zh-TW",
            English => "en",
            Japanese => "ja",
            Korean => "ko",
            German => "de",
            French => "fr",
            Spanish => "es",
        }
    }

    /// 用这种语言写的名字，在哪种界面里都一样。
    pub fn name(self) -> &'static str {
        match self {
            Chinese => "简体中文",
            Traditional => "繁體中文",
            English => "English",
            Japanese => "日本語",
            Korean => "한국어",
            German => "Deutsch",
            French => "Français",
            Spanish => "Español",
        }
    }

    pub fn from_code(code: &str) -> Option<Lang> {
        Lang::ALL.into_iter().find(|l| l.code() == code)
    }

    /// 系统给的语言，如 `zh-Hans-CN`、`de_AT.UTF-8`。没有译文的用英文。
    pub fn of_system(tag: &str) -> Lang {
        let tag = tag.to_lowercase().replace('_', "-");
        let mut parts = tag.split(['-', '.', '@']);
        match parts.next().unwrap_or_default() {
            "zh" if parts.any(|p| matches!(p, "hant" | "tw" | "hk" | "mo")) => Traditional,
            "zh" => Chinese,
            "ja" => Japanese,
            "ko" => Korean,
            "de" => German,
            "fr" => French,
            "es" => Spanish,
            _ => English,
        }
    }
}

type Table = HashMap<String, String>;

fn read(tsv: &str) -> Table {
    let plain = |s: &str| s.replace("\\n", "\n");
    tsv.lines().filter_map(|l| l.split_once('\t')).map(|(key, value)| (plain(key), plain(value))).collect()
}

macro_rules! table {
    ($code:literal) => {{
        static TABLE: LazyLock<Table> = LazyLock::new(|| read(include_str!(concat!("../lang/", $code, ".tsv"))));
        Some(&*TABLE)
    }};
}

fn table(lang: Lang) -> Option<&'static Table> {
    match lang {
        Chinese => None,
        Traditional => table!("zh-TW"),
        English => table!("en"),
        Japanese => table!("ja"),
        Korean => table!("ko"),
        German => table!("de"),
        French => table!("fr"),
        Spanish => table!("es"),
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(Chinese as u8);
static WATCH: OnceLock<fn()> = OnceLock::new();

pub fn current() -> Lang {
    let now = CURRENT.load(Ordering::Relaxed);
    Lang::ALL.into_iter().find(|l| *l as u8 == now).unwrap_or(English)
}

pub fn set(lang: Lang) {
    CURRENT.store(lang as u8, Ordering::Relaxed);
}

/// 每次查译文时先调用 `watch`，界面靠它知道哪些文字要跟着语言换。
pub fn watch(watch: fn()) {
    let _ = WATCH.set(watch);
}

/// `text` 在现在的语言里怎么说。
pub fn tr(text: &'static str) -> &'static str {
    find(text).unwrap_or(text)
}

/// 和 [`tr`] 一样，用在不知道是自己的文字还是用户的文字时。
pub fn tr_or(text: &str) -> &str {
    find(text).unwrap_or(text)
}

fn find(text: &str) -> Option<&'static str> {
    if let Some(watch) = WATCH.get() {
        watch();
    }
    table(current())?.get(text).map(String::as_str)
}

/// 把 `{名字}` 和 `{0}` 换成内容。请用 [`fill!`](crate::fill)。
pub fn fill_with(template: &'static str, named: &[(&str, &dyn Display)], numbered: &[&dyn Display]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = tr(template);
    while let Some(start) = rest.find('{') {
        let end = rest[start..].find('}').map_or(rest.len() - 1, |n| start + n);
        let name = &rest[start + 1..end];
        out += &rest[..start];
        let number = || numbered.get(name.parse::<usize>().ok()?);
        match named.iter().find(|n| n.0 == name).map(|n| &n.1).or_else(number) {
            Some(value) => drop(write!(out, "{value}")),
            None => out += &rest[start..=end],
        }
        rest = &rest[end + 1..];
    }
    out + rest
}

/// 带内容的译文：`fill!("{name} 有 {0} 处", name, [count + 1])`。
#[macro_export]
macro_rules! fill {
    ($text:literal $(, $name:ident)* $(, [$($value:expr),* $(,)?])? $(,)?) => {
        $crate::lang::fill_with(
            $text,
            &[$((stringify!($name), &$name as &dyn ::std::fmt::Display)),*],
            &[$($(&$value as &dyn ::std::fmt::Display),*)?],
        )
    };
}

pub use fill;

#[cfg(test)]
mod tests {
    use super::*;

    /// 一段文字里的 `{…}`，排好序。
    fn holes(text: &str) -> Vec<&str> {
        let mut all: Vec<&str> = text.split('{').skip(1).filter_map(|p| p.split_once('}')).map(|p| p.0).collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    /// 括号里的快捷键，如 `(Ctrl+S)`。
    fn keys(text: &str) -> Vec<&str> {
        text.split('(').skip(1).filter_map(|p| p.split_once(')')).map(|p| p.0).filter(|k| k.contains('+')).collect()
    }

    #[test]
    fn every_language_says_the_same_things() {
        let english = table(English).unwrap();
        for lang in Lang::ALL.into_iter().filter(|l| *l != Chinese) {
            let table = table(lang).unwrap();
            for key in english.keys() {
                assert!(table.contains_key(key), "{lang:?} 没有 {key}");
            }
            for (key, value) in table {
                assert!(english.contains_key(key), "{lang:?} 多了 {key}");
                assert!(!value.trim().is_empty(), "{lang:?} {key}");
                assert_eq!(holes(key), holes(value), "{lang:?} {key}");
                assert_eq!(keys(key), keys(value), "{lang:?} {key}");
                assert_eq!(key.ends_with("..."), value.ends_with("..."), "{lang:?} {key}");
                // 已经翻译过的再查一次也不能变。
                assert_eq!(table.get(value).unwrap_or(value), value, "{lang:?} {key}");
            }
        }
    }

    #[test]
    fn the_system_language_picks_the_nearest() {
        let of = Lang::of_system;
        assert_eq!([of("zh-Hans-CN"), of("zh_CN.UTF-8"), of("zh-Hant-HK"), of("zh_TW")], [Chinese, Chinese, Traditional, Traditional]);
        assert_eq!([of("de_AT.UTF-8"), of("fr-CA"), of("es-419"), of("ja"), of("ko-KR")], [German, French, Spanish, Japanese, Korean]);
        assert_eq!([of("C"), of("pt-BR"), of("en-GB"), of("")], [English; 4]);
        assert!(Lang::ALL.into_iter().all(|l| Lang::from_code(l.code()) == Some(l) && Lang::of_system(l.code()) == l));
    }

    #[test]
    fn values_go_where_the_translation_wants_them() {
        let (n, name) = (3, "a.txt");
        assert_eq!(fill!("{name} 有 {n} 处，{0} 行，{{}", name, n, [n + 1]), "a.txt 有 3 处，4 行，{{}");
        assert_eq!(fill!("没有"), "没有");
    }
}
