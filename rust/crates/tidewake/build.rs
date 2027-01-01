//! On Windows, embed the Common Controls v6 manifest and the app icon.

fn main() {
    println!("cargo:rerun-if-changed=windows/tidewake.ico");
    println!("cargo:rerun-if-changed=windows/tidewake.exe.manifest");
    println!("cargo:rerun-if-changed=windows/tidewake.png");

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }
    embed_windows_resources();
}

fn embed_windows_resources() {
    // Build scripts compile for the host. `winresource` is only a dependency
    // when the Cargo target is Windows, which on Windows CI is also the host.
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_manifest_file("windows/tidewake.exe.manifest");
        res.set_icon("windows/tidewake.ico");
        res.compile().expect("embed Windows manifest and icon");
    }
    #[cfg(not(windows))]
    {
        println!("cargo:warning=Windows resource embed skipped: host is not Windows");
    }
}
