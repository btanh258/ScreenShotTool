fn main() {
    println!("cargo:rerun-if-changed=../icon_ScreenShotTool.ico");
    println!("cargo:rerun-if-changed=ScreenShotTool.manifest");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let mut resources = winresource::WindowsResource::new();
    resources.set_icon("../icon_ScreenShotTool.ico");
    for scene in 0..12 {
        let path = format!("assets/tray/{scene}.ico");
        println!("cargo:rerun-if-changed={path}");
        resources.set_icon_with_id(&path, &(100 + scene).to_string());
    }
    resources
        .set_manifest(include_str!("ScreenShotTool.manifest"))
        .set("FileDescription", "ScreenShotTool")
        .set("ProductName", "ScreenShotTool")
        .set("InternalName", "ScreenShotTool")
        .set("OriginalFilename", "ScreenShotTool.exe")
        .compile()
        .expect("could not embed the Windows executable resources");
}
