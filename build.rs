//! Windows 程序的图标和版本信息。

fn main() {
    println!("cargo::rerun-if-changed=assets/icon.ico");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        // NSH 用编号 1 的图标当窗口图标。
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon_with_id("assets/icon.ico", "1");
        resource.set("ProductName", "nmerge").set("FileDescription", "nmerge");
        resource.compile().expect("写入图标");
    }
}
