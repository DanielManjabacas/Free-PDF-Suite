//! Gives the app its icon and its name in Windows.

fn main() -> std::io::Result<()> {
    println!("cargo::rerun-if-changed=../../assets/editor.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("../../assets/editor.ico")
            .set("ProductName", "Free PDF Suite")
            .set("FileDescription", "Free PDF Editor")
            .set("LegalCopyright", "GPL-3.0")
            .compile()?;
    }
    Ok(())
}
