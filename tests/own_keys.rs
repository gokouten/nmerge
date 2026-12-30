//! 自己改过的快捷键。`-inifile` 对整个进程有效，所以单独一个文件。

mod common;

use common::start_mac_args;

#[test]
fn own_keys_are_kept() {
    let file = std::env::temp_dir().join(format!("nmerge-own-keys-{}.ini", std::process::id()));
    std::fs::write(&file, "[settings]\nkey_command=true\nkey=mod+h alt+cmd+f\n").unwrap();
    let mut t = start_mac_args("own-keys", &["-inifile", file.to_str().unwrap()], &[("left.txt", "a\n"), ("right.txt", "b\n")]);
    t.keys(&["cmd+,"]);
    t.app.press("快捷键").unwrap();
    t.see("有 3 个和系统或别的快捷键冲突");
    t.app.press("取消").unwrap();
    t.keys(&["alt+cmd+f"]);
    t.see("替换为：");
    t.app.press("取消").unwrap();
    assert!(std::fs::read_to_string(&file).unwrap().contains("key=mod+h alt+cmd+f"));
}
