fn main() {
    // 默认管理员启动：把 windows/app.manifest 嵌进 exe。
    // manifest 里的 requestedExecutionLevel=requireAdministrator 会让 Windows
    // 加载器在创建进程时就要求提权（CreateProcess 会返回 ERROR_ELEVATION_REQUIRED 740），
    // 因此双击 / 开始菜单 / 快捷方式启动一律走 UAC，进程内不再有写 APO 被拒的路径。
    println!("cargo:rerun-if-changed=windows/app.manifest");
    let windows = tauri_build::WindowsAttributes::new()
        .app_manifest(include_str!("windows/app.manifest"));
    let attrs = tauri_build::Attributes::new().windows_attributes(windows);
    tauri_build::try_build(attrs).expect("tauri-build failed");
}
