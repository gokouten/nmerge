//! 桌面版入口。

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
use nsh_platform_linux as platform;
#[cfg(target_os = "macos")]
use nsh_platform_macos as platform;
#[cfg(target_os = "windows")]
use nsh_platform_windows as platform;

use nsh_app_nmerge::{general, settings};

fn main() -> impl std::process::Termination {
    env_logger::init();
    let folder = settings::folder();
    settings::bring_old(&folder);
    let single = general::single_now(&folder, std::env::args_os().skip(1).filter_map(|a| a.into_string().ok()));
    let _lock = general::hold(&folder, single);
    let ended = platform::run_app(
        platform::AppSource::Rust(platform::Root::of::<nsh_app_nmerge::App>()),
        platform::AppOptions {
            title: "nmerge".to_owned(),
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            app_id: "io.github.gokouten.nmerge".to_owned(),
            data_dir: Some(folder.clone()),
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            single_instance: single != general::Single::Off,
            size: (1100, 720),
            appearance: platform::Appearance::Light,
            ..Default::default()
        },
    );
    general::wait(&folder, single);
    ended
}
