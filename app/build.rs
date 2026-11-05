//! On Windows, the program carries its icon and a version resource naming it
//! "Music Player", so the taskbar and the media flyout show them (spec §3: no
//! installer, so this is the app's identity there). Only when building on
//! Windows itself: a check from another system doesn't need the resource.

fn main() {
    println!("cargo:rerun-if-changed=icon.ico");
    let for_windows = std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows");
    if for_windows && cfg!(windows) {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("icon.ico").set("ProductName", "Music Player").set("FileDescription", "Music Player");
        if let Err(e) = resource.compile() {
            println!("cargo:warning=Couldn't embed the icon and name: {e}");
        }
    }
}
