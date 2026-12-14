fn main() {
    println!("cargo:rerun-if-changed=../icon_ScreenShotTool.ico");
    println!("cargo:rerun-if-changed=ScreenShotTool.manifest");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    winresource::WindowsResource::new()
        .set_icon("../icon_ScreenShotTool.ico")
        .set_manifest(include_str!("ScreenShotTool.manifest"))
        .set("FileDescription", "ScreenShotTool")
        .set("ProductName", "ScreenShotTool")
        .set("InternalName", "ScreenShotTool")
        .set("OriginalFilename", "ScreenShotTool.exe")
        .compile()
        .expect("could not embed the Windows executable resources");
}
