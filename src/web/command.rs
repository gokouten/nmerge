//! 网页比较才有的命令：换一种东西来比较、网页的大小、一起做哪些动作。

use std::path::PathBuf;

use nmerge_core::{Odd, Side};
use nsh_core::prelude::*;

use super::{BLANK, Pages, Together, capture::{browser, shoot}, serve::path_of, settings::{SIZES, TOGETHER}};
use crate::{
    app::Kind,
    command::Command::{self, *},
    menu::Row::{self, Line, More, Run},
};

/// 拿网页的什么去比较。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum What {
    Screenshots { whole: bool },
    Html,
    Texts,
    Resources,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WebCommand {
    Compare(What),
    Fit,
    Size(u32, u32),
    Sync,
    Together(Together),
    Highlight,
    /// 每栏各用各的浏览数据。
    Apart,
    Forget,
    Back,
    Forward,
}

use WebCommand as W;
use nmerge_core::lang::{fill, tr};

pub fn compare_rows() -> Vec<Row> {
    vec![
        Run("截图(S)", Web(W::Compare(What::Screenshots { whole: false }))),
        Run("整页截图(F)", Web(W::Compare(What::Screenshots { whole: true }))),
        Run("网页源码(H)", Web(W::Compare(What::Html))),
        Run("文字(T)", Web(W::Compare(What::Texts))),
        Run("用到的文件(R)", Web(W::Compare(What::Resources))),
    ]
}

pub fn sync_rows() -> Vec<Row> {
    let mut rows = vec![Run("启用(E)", Web(W::Sync)), Line];
    rows.extend(TOGETHER.iter().map(|t| Run(t.2, Web(W::Together(t.0)))));
    rows
}

/// 右键菜单，也是菜单栏里的“网页”。
pub fn rows() -> Vec<Row> {
    let mut sizes = vec![Run("适应窗格(F)", Web(W::Fit)), Line];
    sizes.extend(SIZES.iter().map(|&(w, h, title)| Run(title, Web(W::Size(w, h)))));
    vec![
        Run("标出差异(V)", Web(W::Highlight)),
        More("比较(C)", compare_rows()),
        Line,
        More("大小(S)", sizes),
        More("同步动作(E)", sync_rows()),
        Line,
        Run("后退(B)", Web(W::Back)),
        Run("前进(F)", Web(W::Forward)),
        Run("重新打开(R)", Refresh),
        Line,
        Run("各栏分开存浏览数据(A)", Web(W::Apart)),
        Run("清除这些网站的数据(D)", Web(W::Forget)),
    ]
}

impl Pages {
    pub fn enabled(&self, command: Command) -> bool {
        let any = || self.differences() > 0;
        let active = || self.slot(self.active.get());
        let open = || self.sides().iter().all(|s| self.slot(*s).url.get() != BLANK);
        match command {
            Web(W::Compare(_) | W::Forget) => open(),
            Web(W::Back) => active().can_back.get(),
            Web(W::Forward) => active().can_forward.get(),
            Web(_) | Refresh | NextPane | LockPanes | ZoomIn | ZoomOut | ZoomNormal => true,
            OpenSide(Side::Middle) => self.three,
            OpenSide(_) => true,
            Next | Previous | First | Last => any(),
            Current => self.current.get().is_some(),
            NextOnly(_) | PreviousOnly(_) | NextConflict | PreviousConflict => self.three && any(),
            SwapPanes(a, b) => self.three || (a != Side::Middle && b != Side::Middle),
            OpenOutside { folder } => active().url.get() != BLANK && !folder,
            _ => false,
        }
    }

    pub fn checked(&self, command: Command) -> Option<bool> {
        let is = |f: &dyn Fn(&super::WebSettings) -> bool| Some(self.app.shared.web.with(|w| f(w)));
        match command {
            Web(W::Fit) => is(&|w| w.fit),
            Web(W::Size(x, y)) => is(&|w| !w.fit && (w.width, w.height) == (x, y)),
            Web(W::Sync) => is(&|w| w.sync),
            Web(W::Together(t)) => is(&|w| w.together[t as usize]),
            Web(W::Highlight) => is(&|w| w.highlight),
            Web(W::Apart) => is(&|w| w.apart),
            LockPanes => Some(self.app.shared.view.with(|v| v.lock_panes)),
            _ => None,
        }
    }

    pub fn run(&self, command: Command) {
        let web = |f: &dyn Fn(&mut super::WebSettings)| self.app.shared.web.update(|w| f(w));
        let alone = |side: Side| move |h: &nmerge_core::Hunk| h.odd == Odd::One(side);
        match command {
            Web(W::Compare(what)) => {
                let pages = *self;
                self.app.start(async move { pages.compare_as(what).await });
            }
            Web(W::Fit) => web(&|w| w.fit = !w.fit),
            Web(W::Size(x, y)) => web(&|w| (w.fit, w.width, w.height) = (false, x, y)),
            Web(W::Sync) => web(&|w| w.sync = !w.sync),
            Web(W::Together(t)) => web(&|w| w.together[t as usize] = !w.together[t as usize]),
            Web(W::Highlight) => web(&|w| w.highlight = !w.highlight),
            Web(W::Apart) => web(&|w| w.apart = !w.apart),
            Web(W::Forget) => self.forget(),
            Web(W::Back) => self.travel(false),
            Web(W::Forward) => self.travel(true),
            Refresh => self.sides().iter().for_each(|s| self.slot(*s).page.reload()),
            NextPane => {
                let sides = self.sides();
                let at = sides.iter().position(|s| *s == self.active.get_untracked()).unwrap_or(0);
                self.active.set(sides[(at + 1) % sides.len()]);
            }
            LockPanes => self.app.shared.view.update(|v| v.lock_panes = !v.lock_panes),
            ZoomIn => web(&|w| w.zoom = (w.zoom + 10).min(500)),
            ZoomOut => web(&|w| w.zoom = w.zoom.saturating_sub(10).max(25)),
            ZoomNormal => web(&|w| w.zoom = 100),
            OpenSide(side) => self.pick(side),
            Next => self.step(true, |_| true),
            Previous => self.step(false, |_| true),
            First => {
                self.current.set(None);
                self.step(true, |_| true);
            }
            Last => {
                self.current.set(None);
                self.step(false, |_| true);
            }
            Current => self.go_to(self.current.get_untracked()),
            NextOnly(side) => self.step(true, alone(side)),
            PreviousOnly(side) => self.step(false, alone(side)),
            NextConflict => self.step(true, crate::store::conflict),
            PreviousConflict => self.step(false, crate::store::conflict),
            SwapPanes(a, b) => {
                let url = |s: Side| self.slot(s).url.get_untracked();
                let (one, two) = (url(a), url(b));
                batch(|| {
                    self.load(a, &two);
                    self.load(b, &one);
                });
            }
            OpenOutside { .. } => {
                let (pages, url) = (*self, self.slot(self.active.get_untracked()).url.get_untracked());
                self.app.start(async move {
                    if !open_url(url).await {
                        pages.say(tr("没有打开浏览器"));
                    }
                });
            }
            _ => {}
        }
    }

    /// 后退或前进；选了一起做时几栏都动。
    pub(super) fn travel(&self, forward: bool) {
        let active = self.active.get_untracked();
        let together = self.app.shared.web.with_untracked(|w| w.does(Together::History));
        for side in self.sides().iter().filter(|s| together || **s == active) {
            let slot = self.slot(*side);
            match forward {
                true if slot.can_forward.get_untracked() => slot.page.go_forward(),
                false if slot.can_back.get_untracked() => slot.page.go_back(),
                _ => {}
            }
        }
    }

    fn pick(&self, side: Side) {
        let pages = *self;
        self.app.start(async move {
            if let Ok(Some(path)) = file_dialog().title(tr("选择网页文件")).open_file().await {
                pages.load(side, &path.display().to_string());
            }
        });
    }

    fn forget(&self) {
        let pages = *self;
        self.app.start(async move {
            for side in pages.sides() {
                let _ = pages.ask(*side, "window.__nmerge?.forget()").await;
            }
            if pages.app.shared.web.with_untracked(|w| w.apart) {
                // 网页重做一遍，分开存的数据就都没了。
                pages.round.update(|r| *r += 1);
            } else {
                pages.sides().iter().for_each(|s| pages.slot(*s).page.reload());
            }
            pages.say(tr("清掉了这几个网站的 Cookie 和存储"));
        });
    }

    // 换一种东西来比较

    async fn compare_as(self, what: What) {
        self.say(tr("正在从网页取内容……"));
        let folder = crate::app::scratch();
        let mut given = Vec::new();
        for (n, side) in self.sides().iter().enumerate() {
            let own = folder.join(n.to_string());
            let made = match what {
                What::Html => self.save_text(*side, own, "html", "'<!DOCTYPE html>\\n' + document.documentElement.outerHTML").await,
                What::Texts => self.save_text(*side, own, "txt", "document.body?.innerText ?? ''").await,
                What::Screenshots { whole } => self.screenshot(*side, own, whole).await,
                What::Resources => self.save_resources(*side, own).await,
            };
            match made {
                Ok(path) => given.push((path, true)),
                Err(e) => {
                    self.say(tr("没有取到网页的内容"));
                    return self.app.tell(tr("没有取到网页的内容"), format!("{}\n{e}", self.slot(*side).url.get_untracked())).await;
                }
            }
        }
        let captions: Vec<SharedString> = self.sides().iter().map(|s| untracked(|| self.slot(*s).shown_title()).into()).collect();
        self.say("");
        let files = |given: Vec<(PathBuf, bool)>| given.into_iter().map(|(p, lock)| (Some(p), lock)).collect();
        match what {
            What::Html | What::Texts => self.app.show_files(Kind::Text, files(given), None, None),
            What::Screenshots { .. } => self.app.show_files(Kind::Image, files(given), None, None),
            What::Resources => self.app.compare(given),
        }
        if let Some(doc) = untracked(|| self.app.doc()) {
            doc.sides().iter().zip(captions).for_each(|(s, caption)| doc.set_caption(*s, Some(caption)));
        }
    }

    async fn save_text(&self, side: Side, folder: PathBuf, extension: &str, script: &str) -> Result<PathBuf, String> {
        let text = self.ask(side, script).await?;
        let text = text.as_str().unwrap_or_default().to_owned();
        let path = folder.join(format!("page.{extension}"));
        write(path, text.into_bytes()).await
    }

    async fn screenshot(&self, side: Side, folder: PathBuf, whole: bool) -> Result<PathBuf, String> {
        let browser = browser().ok_or(tr("截图要用电脑上的 Edge 或 Chrome，没有找到。"))?;
        let slot = self.slot(side);
        let url = slot.url.get_untracked();
        let settings = self.app.shared.web.get_untracked();
        let size = |v: Option<f64>, or: u32| v.filter(|v| *v >= 1.0).map_or(or, |v| v.min(16_000.0) as u32);
        let (mut width, mut height) = (settings.width, settings.height);
        if settings.fit {
            width = size(self.ask(side, "innerWidth").await?.as_f64(), width);
            height = size(self.ask(side, "innerHeight").await?.as_f64(), height);
        }
        if whole {
            height = size(self.ask(side, "__nmerge.height()").await?.as_f64(), height);
        }
        let made = blocking(move || {
            std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
            let to = folder.join("page.png");
            shoot(&browser, &super::address(&url), (width, height), &settings.agent, &to, &folder.join("browser"))?;
            Ok(to)
        });
        made.await.map_err(|e| e.to_string())?
    }

    /// 网页用到的文件，按网址里的文件夹放好。取不到的写进输出窗格。
    async fn save_resources(&self, side: Side, folder: PathBuf) -> Result<PathBuf, String> {
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let all = self.ask(side, "__nmerge.resources()").await?;
        let page = self.ask(side, "location.href").await?;
        let page = page.as_str().unwrap_or_default();
        let urls: Vec<String> = all.as_array().into_iter().flatten().filter_map(|u| Some(u.as_str()?.to_owned())).collect();
        let mut missing = Vec::new();
        for url in urls {
            let body = match path_of(&url) {
                Some(path) => std::fs::read(path).map_err(|e| e.to_string()),
                None => fetch(url.as_str()).await.map(|r| r.body),
            };
            let saved = match body {
                Ok(body) => write(folder.join(place(&url, page)), body).await.map(drop),
                Err(e) => Err(e),
            };
            if let Err(e) = saved {
                missing.push(fill!("{url}：{e}", url, e));
            }
        }
        if !missing.is_empty() {
            self.app.log(fill!("这些文件没有取到：\n{0}", [missing.join("\n")]));
        }
        Ok(folder)
    }
}

async fn write(path: PathBuf, bytes: Vec<u8>) -> Result<PathBuf, String> {
    let made = blocking(move || {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::write(&path, bytes)?;
        Ok::<_, std::io::Error>(path)
    });
    made.await.map_err(|e| e.to_string())?.map_err(|e| e.to_string())
}

/// 一个网址存成哪个文件：路径里的每一段是一层，不能用在文件名里的字换掉。
///
/// 和网页 `page` 在同一个网站的不带网站的名字，否则两栏一个也对不上；别的网站的放在它名字的文件夹里。
/// 本机的文件从网页所在的文件夹算起。
fn place(url: &str, page: &str) -> PathBuf {
    let site = |url: &str| url.split('/').take(3).collect::<Vec<_>>().join("/");
    let near = path_of(page).and(page.rsplit_once('/')).and_then(|(folder, _)| url.strip_prefix(folder));
    let rest = match near {
        Some(rest) => rest.to_owned(),
        None if site(url) == site(page) => url.split_once("://").map_or(url, |(_, rest)| rest).to_owned(),
        None => format!("/{}", url.split_once("://").map_or(url, |(_, rest)| rest)),
    };
    let rest = rest.as_str();
    let rest = rest.split('#').next().unwrap_or_default();
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let path = path.split_once('/').map_or("", |(_, p)| p);
    let clean = |part: &str| {
        let safe = |c: char| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c };
        part.chars().take(80).map(safe).collect::<String>().trim_end_matches(['.', ' ']).to_owned()
    };
    let mut parts: Vec<String> = path.split('/').map(clean).filter(|p| !p.is_empty()).collect();
    // 文件夹的地址，里面是它的首页；换个名字，免得和同名的文件夹撞上。
    if path.is_empty() || path.ends_with('/') || !parts.last().is_some_and(|p| p.contains('.')) {
        parts.push("index.html".to_owned());
    }
    if !query.is_empty() && let Some(last) = parts.last_mut() {
        let (name, extension) = last.rsplit_once('.').map_or((last.clone(), String::new()), |(n, e)| (n.to_owned(), format!(".{e}")));
        *last = format!("{name}_{}{extension}", clean(query));
    }
    parts.iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_become_safe_file_names() {
        let is = |url: &str, path: &str| assert_eq!(place(url, "https://a.com/x"), path.split('/').collect::<PathBuf>(), "{url}");
        is("https://a.com", "index.html");
        is("https://a.com/x/y.css?v=1&w=/2#top", "x/y_v=1&w=_2.css");
        is("https://a.com/../../etc/pass.wd", "etc/pass.wd");
        is("https://a.com/docs", "docs/index.html");
        is("https://a.com/a:b.js", "a_b.js");
        is("https://cdn.com/a.js", "cdn.com/a.js");
    }
}
