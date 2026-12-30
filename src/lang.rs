//! 界面用哪种语言：选项里定的，没有定就跟随系统。译文在引擎的 `lang` 里。

use std::{cell::Cell, fs, path::Path, sync::OnceLock};

use nmerge_core::lang::{self, Lang};
use nsh_core::prelude::*;

use crate::{explorer::{self, Listed}, general::{GeneralSettings, language_name}, settings};

static SYSTEM: OnceLock<Lang> = OnceLock::new();
thread_local!(static CURRENT: Cell<Option<Signal<Lang>>> = const { Cell::new(None) });

/// 系统的语言；没有译文的算英文。
pub fn system() -> Lang {
    *SYSTEM.get_or_init(|| Lang::of_system(&sys_locale::get_locale().unwrap_or_default()))
}

/// 测试里当作系统是这种语言。要在界面启动前调用。
pub fn pretend(system: Lang) {
    let _ = SYSTEM.set(system);
}

/// 从资源管理器的菜单启动时不读设置，所以选了哪种语言另外记一个小文件。
const NOTE: &str = "language";

/// 界面启动前用的语言。
pub fn start(folder: &Path) {
    lang::set(fs::read_to_string(folder.join(NOTE)).ok().and_then(|code| Lang::from_code(&code)).unwrap_or_else(system));
}

fn note(language: Option<Lang>) {
    let (file, text) = (settings::folder().join(NOTE), language_name(language));
    if fs::read_to_string(&file).map_or(language.is_some(), |old| old != text) && fs::write(&file, text).is_err() {
        log::warn!("没有记下界面语言");
    }
}

/// 跟着设置换语言，`keeps` 时也记下来。界面上的文字都从 `tr` 来，它读这里的信号，所以换了马上就变。
pub fn follow(general: Signal<GeneralSettings>, keeps: bool) {
    let wanted = move || general.with(|g| g.language).unwrap_or_else(system);
    let now = signal(untracked(wanted));
    lang::set(now.get_untracked());
    CURRENT.set(Some(now));
    lang::watch(|| {
        // 后台线程上没有信号，只用记着的语言。
        if let Some(now) = CURRENT.get() {
            let _ = now.get();
        }
    });
    let wanted = computed(wanted);
    effect(move || {
        let new = wanted.get();
        if new != now.get_untracked() {
            lang::set(new);
            now.set(new);
            // 右键菜单里的字是写在注册表里的，重新写一遍。
            let listed = explorer::listed();
            if keeps && listed != Listed::default() && let Err(e) = explorer::list(listed) {
                log::warn!("改不了右键菜单：{e}");
            }
        }
    });
    if keeps {
        effect(move || note(general.with(|g| g.language)));
    }
}

/// 读屏软件念的名字，跟着语言换。
pub fn spoken(text: &'static str) -> impl Fn() -> Option<SharedString> + 'static {
    move || Some(SharedString::from(lang::tr(text)))
}
