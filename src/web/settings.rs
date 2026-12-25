//! 网页比较的设置。

use regex::RegexBuilder;

use crate::settings::pick;

/// 哪些动作几栏一起做。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Together {
    Scroll,
    Click,
    Input,
    History,
}

pub const TOGETHER: [(Together, &str, &str); 4] = [
    (Together::Scroll, "scroll", "滚动(S)"),
    (Together::Click, "click", "点击(C)"),
    (Together::Input, "input", "输入(I)"),
    (Together::History, "history", "后退和前进(G)"),
];

/// 可选的几种网页大小。
pub const SIZES: [(u32, u32, &str); 5] =
    [(320, 512, "320×512"), (375, 600, "375×600"), (1024, 640, "1024×640"), (1280, 800, "1280×800"), (1440, 900, "1440×900")];

#[derive(Clone, PartialEq, Debug)]
pub struct WebSettings {
    /// 网页跟窗格一样大；否则用下面的宽和高。
    pub fit: bool,
    pub width: u32,
    pub height: u32,
    /// 百分比。
    pub zoom: u32,
    /// 对网站说自己是什么浏览器；空的照系统的。
    pub agent: String,
    pub highlight: bool,
    /// 总开关；关着时记得下面选了哪些。
    pub sync: bool,
    pub together: [bool; 4],
    /// 每栏各用各的数据，关掉就没有了。
    pub apart: bool,
    /// 名字符合前一个、不符合后一个正则表达式的文件，打开时就按网页比较；前一个空着就都不。
    pub include: String,
    pub exclude: String,
}

impl Default for WebSettings {
    fn default() -> WebSettings {
        WebSettings {
            fit: true,
            width: 1024,
            height: 600,
            zoom: 100,
            agent: String::new(),
            highlight: true,
            sync: true,
            together: [true; 4],
            apart: false,
            include: String::new(),
            exclude: String::new(),
        }
    }
}

impl WebSettings {
    pub fn does(&self, what: Together) -> bool {
        self.sync && self.together[what as usize]
    }

    /// 这个文件打开时是不是按网页比较。写错的表达式谁也不认。
    pub fn takes(&self, path: &str) -> bool {
        let fits = |pattern: &str| {
            let made = (!pattern.is_empty()).then(|| RegexBuilder::new(pattern).case_insensitive(true).build().ok()).flatten();
            made.is_some_and(|r| r.is_match(path))
        };
        fits(&self.include) && !fits(&self.exclude)
    }

    pub fn describe(&self) -> Vec<(&'static str, String)> {
        let chosen = TOGETHER.iter().filter(|t| self.together[t.0 as usize]).map(|t| t.1).collect::<Vec<_>>();
        vec![
            ("web_fit", self.fit.to_string()),
            ("web_size", format!("{}x{}", self.width, self.height)),
            ("web_zoom", self.zoom.to_string()),
            ("web_agent", self.agent.clone()),
            ("web_highlight", self.highlight.to_string()),
            ("web_sync", self.sync.to_string()),
            ("web_together", chosen.join(",")),
            ("web_apart", self.apart.to_string()),
            ("web_include", self.include.clone()),
            ("web_exclude", self.exclude.clone()),
        ]
    }

    pub fn restore(&mut self, name: &str, value: &str) {
        let on = value == "true";
        match name {
            "web_fit" => self.fit = on,
            "web_size" => {
                if let Some((w, h)) = value.split_once('x').and_then(|(w, h)| Some((side(w)?, side(h)?))) {
                    (self.width, self.height) = (w, h);
                }
            }
            "web_zoom" => self.zoom = zoom(value).unwrap_or(self.zoom),
            "web_agent" => self.agent = value.to_owned(),
            "web_highlight" => self.highlight = on,
            "web_sync" => self.sync = on,
            "web_together" => {
                self.together = [false; 4];
                for name in value.split(',').filter(|n| !n.is_empty()) {
                    self.together[pick(&TOGETHER, name, Together::Scroll) as usize] = true;
                }
            }
            "web_apart" => self.apart = on,
            "web_include" => self.include = value.to_owned(),
            "web_exclude" => self.exclude = value.to_owned(),
            _ => {}
        }
    }
}

/// 宽或高，1 到 9999。
pub fn side(text: &str) -> Option<u32> {
    text.trim().parse().ok().filter(|n| (1..=9999).contains(n))
}

/// 缩放的百分比，25 到 500，写不写百分号都行。
pub fn zoom(text: &str) -> Option<u32> {
    text.trim().trim_end_matches('%').parse().ok().filter(|n| (25..=500).contains(n))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_saving() {
        let old = WebSettings {
            fit: false,
            width: 375,
            zoom: 150,
            agent: "a=b".to_owned(),
            together: [true, false, false, true],
            apart: true,
            include: r"\.html?$".to_owned(),
            exclude: "template".to_owned(),
            ..WebSettings::default()
        };
        let mut new = WebSettings::default();
        old.describe().iter().for_each(|(name, value)| new.restore(name, value));
        assert_eq!(new, old);
        assert!(new.takes("/a/B.HTM") && !new.takes("/a/template.html") && !new.takes("/a/b.txt"));
        assert!(!WebSettings::default().takes("/a/b.html"));
        assert_eq!((zoom("150%"), zoom("9"), side("0")), (Some(150), None, None));
    }
}
