//! 桌面版入口。

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
use nsh_platform_linux as platform;
#[cfg(target_os = "macos")]
use nsh_platform_macos as platform;
#[cfg(target_os = "windows")]
use nsh_platform_windows as platform;

use nsh_app_nmerge::{explorer, general, lang, settings};

fn main() -> std::process::ExitCode {
    use std::process::Termination;
    env_logger::init();
    let folder = settings::folder();
    lang::start(&folder);
    if explorer::answered(&folder, &std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect::<Vec<_>>()) {
        return std::process::ExitCode::SUCCESS;
    }
    settings::bring_old(&folder);
    let args = || std::env::args_os().skip(1).filter_map(|a| a.into_string().ok());
    let (single, group) = (general::single_now(&folder, args()), general::group_now(args()));
    let _lock = general::hold(&folder, &group, single);
    let ended = platform::run_app(
        platform::AppSource::Rust(platform::Root::of::<nsh_app_nmerge::App>()),
        platform::AppOptions {
            title: "nmerge".to_owned(),
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            app_id: format!("io.github.gokouten.nmerge{group}"),
            data_dir: Some(folder.clone()),
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            single_instance: single != general::Single::Off,
            size: (1100, 720),
            appearance: platform::Appearance::Light,
            ..Default::default()
        },
    );
    general::wait(&folder, &group, single);
    ended.report()
}
