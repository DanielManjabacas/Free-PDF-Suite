//! Finds and downloads the versions that are published on GitHub.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;
use std::time::Duration;

use serde::Deserialize;
use sha2::{Digest, Sha256};
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::Version;

const RELEASES: &str =
    "https://api.github.com/repos/DanielManjabacas/Free-PDF-Suite/releases?per_page=30";
const INSTALLER: &str = "free-pdf-suite-setup.exe";

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
    browser_download_url: String,
}

/// The installer of a version.
#[derive(Debug, PartialEq, Eq)]
pub struct Installer {
    pub version: Version,
    url: String,
    size: u64,
    /// The SHA-256 that GitHub took when it was published, in hexadecimal.
    sha256: String,
}

pub struct Releases {
    agent: Agent,
    url: String,
}

impl Releases {
    pub fn on_github() -> Self {
        Self::at(RELEASES.to_owned(), true)
    }

    pub fn at(url: String, https_only: bool) -> Self {
        let provider = if cfg!(windows) { TlsProvider::NativeTls } else { TlsProvider::Rustls };
        let roots = if cfg!(windows) { RootCerts::PlatformVerifier } else { RootCerts::WebPki };
        let agent = Agent::config_builder()
            .https_only(https_only)
            .tls_config(TlsConfig::builder().provider(provider).root_certs(roots).build())
            // GitHub wants a name. It says nothing about the user.
            .user_agent("Free-PDF-Suite")
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .timeout_global(Some(Duration::from_mins(30)))
            .build();
        Self { agent: agent.into(), url }
    }

    /// The newest version with an installer, whatever the order in which they were published.
    pub fn newest(&self) -> io::Result<Option<Installer>> {
        let mut answer = self.agent.get(&self.url).call().map_err(io::Error::other)?;
        let text = answer.body_mut().read_to_string().map_err(io::Error::other)?;
        Ok(newest(serde_json::from_str(&text)?))
    }

    /// Downloads an installer. The file is only there once it is complete and is the published one.
    pub fn download(&self, installer: &Installer, path: &Path) -> io::Result<()> {
        // Both apps can be downloading.
        let part = path.with_extension(format!("{}.part", std::process::id()));
        let result = self.download_part(installer, &part).and_then(|()| fs::rename(&part, path));
        if result.is_err() {
            let _ = fs::remove_file(&part);
        }
        result
    }

    fn download_part(&self, installer: &Installer, part: &Path) -> io::Result<()> {
        let answer = self.agent.get(&installer.url).call().map_err(io::Error::other)?;
        // One byte more, to notice if it is too long.
        let mut body = answer.into_body().into_reader().take(installer.size + 1);
        let mut file = File::create(part)?;
        let mut hash = Sha256::new();
        let mut size = 0;
        let mut buffer = vec![0; 64 * 1024];
        loop {
            let count = body.read(&mut buffer)?;
            if count == 0 {
                break;
            }
            hash.update(&buffer[..count]);
            file.write_all(&buffer[..count])?;
            size += count as u64;
        }
        file.sync_all()?;
        let sha256: String = hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
        if size != installer.size || sha256 != installer.sha256 {
            return Err(io::Error::other("the download is not the published file"));
        }
        Ok(())
    }
}

fn newest(releases: Vec<Release>) -> Option<Installer> {
    let ready = releases.into_iter().filter(|release| !release.draft && !release.prerelease);
    let installers = ready.filter_map(|release| {
        let version = release.tag_name.strip_prefix('v')?.parse().ok()?;
        let asset = release.assets.into_iter().find(|asset| asset.name == INSTALLER)?;
        let sha256 = asset.digest?.strip_prefix("sha256:")?.to_lowercase();
        Some(Installer { version, url: asset.browser_download_url, size: asset.size, sha256 })
    });
    installers.max_by_key(|installer| installer.version)
}
