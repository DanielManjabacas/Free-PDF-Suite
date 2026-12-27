//! Gives the library its name and its version in Windows.

fn main() -> std::io::Result<()> {
    println!("cargo::rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set("ProductName", "Free PDF Suite")
            .set("FileDescription", "Free PDF Suite thumbnails")
            .set("LegalCopyright", "GPL-3.0")
            .compile()?;
    }
    Ok(())
}
