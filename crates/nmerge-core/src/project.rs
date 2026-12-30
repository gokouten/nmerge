//! 项目文件：记下比较的是哪几个路径，以后一次打开。写法与 WinMerge 的 `.WinMerge` 文件相同（XML）。

use std::{fmt::Write, io, path::{Path, PathBuf}};

use quick_xml::{Reader, escape::escape, events::Event};
use crate::lang::{fill, tr};

/// 项目里的一组比较。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Project {
    /// 左、中、右，没有中间就是两个；还有是不是只读。
    pub paths: Vec<(PathBuf, bool)>,
    /// 文件夹比较的过滤器。
    pub filter: Option<String>,
    pub subfolders: Option<bool>,
}

/// 按名字看是不是项目文件。
pub fn is_project(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("WinMerge"))
}

/// 读出项目里的各组。相对路径从项目文件所在的文件夹算起。
pub fn load_project(path: &Path) -> io::Result<Vec<Project>> {
    let bytes = std::fs::read(path)?;
    let bad = |e: String| io::Error::new(io::ErrorKind::InvalidData, e);
    let text = String::from_utf8(bytes).map_err(|_| bad(tr("不是 UTF-8 编码的项目文件").to_owned()))?;
    let home = path.parent().unwrap_or(Path::new(""));
    let mut reader = Reader::from_str(text.trim_start_matches('\u{feff}'));
    let (mut all, mut now) = (Vec::new(), None::<Fields>);
    // 正在读的那一项，和它的内容。
    let (mut name, mut value) = (String::new(), String::new());
    loop {
        match reader.read_event().map_err(|e| bad(fill!("项目文件的格式不对：{e}", e)))? {
            Event::Start(start) => {
                name = start.local_name().as_ref().to_lowercase();
                value.clear();
                if name == "paths" {
                    now = Some(Fields::default());
                }
            }
            Event::Text(part) => value += &part,
            Event::CData(part) => value += &part,
            Event::GeneralRef(entity) => {
                value += &quick_xml::escape::unescape(&format!("&{};", &*entity)).map_err(|e| bad(e.to_string()))?;
            }
            Event::End(end) => {
                let ended = end.local_name().as_ref().to_lowercase();
                if ended == "paths" {
                    all.extend(now.take().and_then(|f| f.finish(home)));
                } else if ended == name
                    && let Some(fields) = &mut now
                {
                    fields.set(&name, value.trim());
                }
                name.clear();
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if all.is_empty() { Err(bad(tr("项目文件里没有要比较的路径").to_owned())) } else { Ok(all) }
}

#[derive(Default)]
struct Fields {
    paths: [String; 3],
    locks: [bool; 3],
    filter: Option<String>,
    subfolders: Option<bool>,
}

impl Fields {
    fn set(&mut self, name: &str, value: &str) {
        match name {
            "left" => self.paths[0] = value.to_owned(),
            "middle" => self.paths[1] = value.to_owned(),
            "right" => self.paths[2] = value.to_owned(),
            "left-readonly" => self.locks[0] = value == "1",
            "middle-readonly" => self.locks[1] = value == "1",
            "right-readonly" => self.locks[2] = value == "1",
            "filter" if !value.is_empty() => self.filter = Some(value.to_owned()),
            "subfolders" => self.subfolders = Some(value != "0"),
            _ => {}
        }
    }

    fn finish(self, home: &Path) -> Option<Project> {
        let given = self.paths.iter().zip(self.locks).filter(|(p, _)| !p.is_empty());
        let paths: Vec<_> = given.map(|(p, lock)| (home.join(p), lock)).collect();
        (!paths.is_empty()).then_some(Project { paths, filter: self.filter, subfolders: self.subfolders })
    }
}

pub fn save_project(path: &Path, projects: &[Project]) -> io::Result<()> {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<project>\n");
    let line = |out: &mut String, name: &str, value: &str| {
        let _ = writeln!(out, "    <{name}>{}</{name}>", escape(value));
    };
    let flag = |on: bool| if on { "1" } else { "0" };
    for project in projects {
        out += "  <paths>\n";
        let names: &[&str] = if project.paths.len() > 2 { &["left", "middle", "right"] } else { &["left", "right"] };
        for (name, (path, lock)) in names.iter().zip(&project.paths) {
            line(&mut out, name, &path.display().to_string());
            line(&mut out, &format!("{name}-readonly"), flag(*lock));
        }
        if let Some(filter) = &project.filter {
            line(&mut out, "filter", filter);
        }
        if let Some(on) = project.subfolders {
            line(&mut out, "subfolders", flag(on));
        }
        out += "  </paths>\n";
    }
    out += "</project>\n";
    std::fs::write(path, out)
}
