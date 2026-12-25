//! 色彩模式和配色方案。浅色和深色外观各用一套方案，方案可以另存。

use super::theme::{Palette, Swatch};

/// 界面用哪种外观，次序与 WinMerge 相同。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ColorMode {
    #[default]
    Light,
    Dark,
    System,
}

/// 每种外观在设置里的名字和显示的名字。
pub const MODES: [(ColorMode, &str, &str); 3] =
    [(ColorMode::Light, "light", "浅色"), (ColorMode::Dark, "dark", "深色"), (ColorMode::System, "system", "跟随系统")];

/// 一套配色，和它是从哪个方案来的。
#[derive(Clone, PartialEq, Debug)]
pub struct Scheme {
    pub name: String,
    pub palette: Palette,
}

/// 与颜色有关的全部设置。
#[derive(Clone, PartialEq, Debug)]
pub struct Colors {
    pub mode: ColorMode,
    pub light: Scheme,
    pub dark: Scheme,
    /// 用户另存的方案，按名字排好。
    pub saved: Vec<Scheme>,
    /// 改一次加一，见 `pane::decorations`。
    pub version: u32,
}

impl Default for Colors {
    fn default() -> Colors {
        Colors { mode: ColorMode::Light, light: built_in(false).swap_remove(0), dark: built_in(true).swap_remove(0), saved: Vec::new(), version: 0 }
    }
}

/// 自带的方案。浅色的“默认”是 WinMerge 默认配色的数值，其余是自己配的。
pub fn built_in(dark: bool) -> Vec<Scheme> {
    let scheme = |name: &str, colors: [(u32, u32); 7]| Scheme {
        name: name.to_owned(),
        palette: Palette { shades: colors.map(|(back, ghost)| Swatch { back, ghost, text: None }), version: 0 },
    };
    if dark {
        vec![
            scheme("深色", [
                (0x5a4a14, 0x3a3a3a), (0x74302e, 0x4a2b2b), (0x3a3626, 0x303030), (0x6b431c, 0x3a3a3a),
                (0x8a3c22, 0x553024), (0x7c6a2c, 0x6b3030), (0xa04848, 0x7a4040),
            ]),
            scheme("深色蓝橙", [
                (0x1d4568, 0x35393d), (0x7a4a12, 0x4a3a26), (0x283641, 0x303234), (0x3f3a70, 0x37363f),
                (0x5d4a8c, 0x433c58), (0x2f6a9c, 0x2c4d69), (0xa8681c, 0x7a5427),
            ]),
        ]
    } else {
        vec![
            Scheme { name: "默认".to_owned(), palette: Palette::default() },
            scheme("柔和", [
                (0xfdf3c0, 0xe6e6e6), (0xfbd3d0, 0xf3e2e1), (0xfbf8ea, 0xf0f0f0), (0xf6ddc2, 0xe6e6e6),
                (0xf6c6b4, 0xf5e0d8), (0xf5dc7a, 0xf0c8c8), (0xf2a19c, 0xdfb5b3),
            ]),
            scheme("蓝橙", [
                (0xb9d9f5, 0xdadfe4), (0xffcf8a, 0xf5e3c8), (0xe3eef7, 0xededed), (0xd3cdf2, 0xe0dee8),
                (0xbcaef0, 0xdcd5f2), (0x7fb8ea, 0xa9c4da), (0xffa83a, 0xe0b980),
            ]),
        ]
    }
}

impl Colors {
    pub fn scheme(&self, dark: bool) -> &Scheme {
        if dark { &self.dark } else { &self.light }
    }

    pub fn scheme_mut(&mut self, dark: bool) -> &mut Scheme {
        if dark { &mut self.dark } else { &mut self.light }
    }

    /// 能选的方案：自带的在前，另存的在后。
    pub fn schemes(&self, dark: bool) -> Vec<Scheme> {
        let mut all = built_in(dark);
        all.extend(self.saved.iter().cloned());
        all
    }

    /// 换成这个名字的方案；没有这个方案时不变。
    pub fn choose(&mut self, dark: bool, name: &str) {
        if let Some(scheme) = self.schemes(dark).into_iter().find(|s| s.name == name) {
            *self.scheme_mut(dark) = scheme;
        }
    }

    /// 把正在用的颜色存成一个方案，同名的换掉。名字空着或与自带的相同时不存。
    pub fn save(&mut self, dark: bool, name: &str) -> bool {
        // 设置每行一项，方案之间用制表符隔开。
        let name = name.replace(['\t', '\n', '\r', '='], " ").trim().to_owned();
        if name.is_empty() || [false, true].iter().any(|d| built_in(*d).iter().any(|s| s.name == name)) {
            return false;
        }
        let scheme = Scheme { name, palette: self.scheme(dark).palette };
        self.saved.retain(|s| s.name != scheme.name);
        self.saved.push(scheme.clone());
        self.saved.sort_by(|a, b| a.name.cmp(&b.name));
        *self.scheme_mut(dark) = scheme;
        true
    }

    pub fn can_delete(&self, dark: bool) -> bool {
        self.saved.iter().any(|s| s.name == self.scheme(dark).name)
    }

    /// 删掉正在用的方案，用到它的外观换回自带的第一个。
    pub fn delete(&mut self, dark: bool) {
        let name = self.scheme(dark).name.clone();
        self.saved.retain(|s| s.name != name);
        for dark in [false, true] {
            if self.scheme(dark).name == name {
                *self.scheme_mut(dark) = built_in(dark).swap_remove(0);
            }
        }
    }

    /// 现在画差异用的颜色。`version` 在换外观时也要变。
    pub fn effective(&self, dark: bool) -> Palette {
        Palette { version: self.version.wrapping_mul(2).wrapping_add(u32::from(dark)), ..self.scheme(dark).palette }
    }

    /// 设置里的写法：方案名、制表符、颜色。
    pub fn describe(&self, dark: bool) -> String {
        line(self.scheme(dark))
    }

    pub fn describe_saved(&self) -> String {
        self.saved.iter().map(line).collect::<Vec<_>>().join("\t")
    }

    pub fn restore(&mut self, dark: bool, text: &str) {
        // 0.8 以前只存颜色，没有名字。
        let (name, colors) = text.split_once('\t').map_or((None, text), |(n, c)| (Some(n), c));
        let scheme = self.scheme_mut(dark);
        if let Some(name) = name {
            scheme.name = name.to_owned();
        }
        scheme.palette = Palette::parse(colors, scheme.palette);
    }

    pub fn restore_saved(&mut self, text: &str) {
        let parts: Vec<&str> = text.split('\t').collect();
        self.saved = parts
            .chunks_exact(2)
            .map(|p| Scheme { name: p[0].to_owned(), palette: Palette::parse(p[1], Palette::default()) })
            .collect();
    }
}

fn line(scheme: &Scheme) -> String {
    format!("{}\t{}", scheme.name, scheme.palette.describe())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schemes_survive_saving() {
        let mut colors = Colors::default();
        assert!(!colors.save(false, "默认"));
        colors.light.palette.shades[2].text = Some(0x123456);
        assert!(colors.save(false, "我的\t方案"));
        assert_eq!(colors.light.name, "我的 方案");

        let mut back = Colors::default();
        back.restore(false, &colors.describe(false));
        back.restore(true, &colors.describe(true));
        back.restore_saved(&colors.describe_saved());
        assert_eq!(back, colors);

        back.delete(false);
        assert_eq!(back, Colors::default());
        // 旧设置只有颜色；写坏的保留默认。
        back.restore(false, &colors.light.palette.describe());
        assert_eq!(back.light.palette, colors.light.palette);
        back = Colors::default();
        back.restore(true, "xx");
        assert_eq!(back, Colors::default());
    }
}
