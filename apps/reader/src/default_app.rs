//! Offers this app to Windows as the one that opens PDFs.
//!
//! Windows only lets the user choose it, in its settings. An app can add itself to the list there,
//! and open them in the right place. The installer writes the same keys: see `installer/setup.iss`.

use std::io;
use std::os::windows::process::CommandExt;
use std::process::Command;

use windows_registry::{CURRENT_USER, Key};

/// The kind of file that PDFs are for this app.
const PDF: &str = "FreePDFSuite.Reader.pdf";
const CAPABILITIES: &str = r"Software\Free PDF Suite\Reader\Capabilities";
/// The name of the app in the list of Windows. The user sees another one.
const APP: &str = "FreePDFReader";

pub fn choose() -> io::Result<()> {
    /// Doesn't open a console next to the window.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let app = std::env::current_exe()?;
    register(CURRENT_USER, &app.display().to_string()).map_err(io::Error::other)?;
    // Windows 10 leaves out the name, and shows all apps.
    let settings = format!("ms-settings:defaultapps?registeredAppUser={APP}");
    let mut command = Command::new("cmd");
    command.args(["/c", "start", "", &settings]).creation_flags(CREATE_NO_WINDOW);
    command.spawn().map(drop)
}

fn register(user: &Key, app: &str) -> windows_registry::Result<()> {
    let kind = format!(r"Software\Classes\{PDF}");
    let set = |path: &str, name: &str, value: &str| user.create(path)?.set_string(name, value);
    set(&kind, "", "PDF")?;
    set(&format!(r"{kind}\DefaultIcon"), "", &format!("{app},0"))?;
    set(&format!(r"{kind}\shell\open\command"), "", &format!("\"{app}\" \"%1\""))?;
    set(r"Software\Classes\.pdf\OpenWithProgids", PDF, "")?;
    set(CAPABILITIES, "ApplicationName", crate::APP_NAME)?;
    set(CAPABILITIES, "ApplicationDescription", crate::APP_NAME)?;
    set(&format!(r"{CAPABILITIES}\FileAssociations"), ".pdf", PDF)?;
    set(r"Software\RegisteredApplications", APP, CAPABILITIES)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_windows_how_to_open_pdfs() {
        const PLACE: &str = r"Software\Free PDF Suite tests";

        let place = CURRENT_USER.create(PLACE).unwrap();
        register(&place, r"C:\My apps\reader.exe").unwrap();
        // Goes from the name of the app to its command, as Windows does.
        let value = |path: &str, name: &str| place.open(path).unwrap().get_string(name).unwrap();
        let capabilities = value(r"Software\RegisteredApplications", APP);
        let kind = value(&format!(r"{capabilities}\FileAssociations"), ".pdf");
        let command = value(&format!(r"Software\Classes\{kind}\shell\open\command"), "");
        CURRENT_USER.remove_tree(PLACE).unwrap();
        assert_eq!(command, r#""C:\My apps\reader.exe" "%1""#);
    }
}
