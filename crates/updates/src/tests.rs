use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::mpsc;

use sha2::{Digest, Sha256};

use super::*;

const INSTALLER: &[u8] = b"an installer";

/// Answers with these files, by their path, until the tests end.
fn serve(files: impl FnOnce(&str) -> HashMap<String, Vec<u8>>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let files = files(&address);
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
            let first = lines.next().unwrap().unwrap();
            lines.find(|line| line.as_ref().unwrap().is_empty());
            let file = files.get(first.split(' ').nth(1).unwrap());
            let status = if file.is_some() { "200 OK" } else { "404 Not Found" };
            let body = file.map_or(&[][..], |file| file);
            let length = body.len();
            write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
            stream.write_all(body).unwrap();
        }
    });
    address
}

fn release(address: &str, version: &str, digest: &str, more: &str) -> String {
    format!(
        r#"{{"tag_name": "{version}", "draft": false, "prerelease": false{more}, "assets": [
            {{"name": "free-pdf-reader.exe", "size": 1, "digest": null,
              "browser_download_url": "{address}/reader"}},
            {{"name": "free-pdf-suite-setup.exe", "size": {}, "digest": "sha256:{digest}",
              "browser_download_url": "{address}/setup"}}
        ]}}"#,
        INSTALLER.len()
    )
}

fn digest() -> String {
    Sha256::digest(INSTALLER).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A place whose newest version is 0.10.0, which is neither the first nor the last of the list.
fn releases(digest: &str) -> String {
    serve(|address| {
        let list = [
            release(address, "v0.9.0", digest, ""),
            release(address, "v0.10.0", digest, ""),
            release(address, "v0.2.0", digest, ""),
            release(address, "v2.0.0-beta", digest, ""),
            r#"{"tag_name": "v3.0.0", "draft": false, "prerelease": false, "assets": []}"#
                .to_owned(),
        ];
        let list = format!("[{}]", list.join(","));
        [("/list".to_owned(), list.into_bytes()), ("/setup".to_owned(), INSTALLER.to_vec())].into()
    })
}

/// The tests may leave it there, because Windows does not remove files that are still open.
fn folder(test: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("free-pdf-{test}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    folder
}

fn updates(address: &str, current: &str, installed: bool, folder: &Path) -> Updates {
    let releases = Releases::at(format!("{address}/list"), false);
    let current = current.parse().unwrap();
    Updates::new(releases, current, installed, folder.join("updates.txt"), folder.join("updates"))
}

fn check(updates: &Updates) -> State {
    let (sender, steps) = mpsc::channel();
    updates.check(move || sender.send(()).unwrap());
    steps.into_iter().for_each(drop);
    updates.state()
}

fn version(text: &str) -> Version {
    text.parse().unwrap()
}

#[test]
fn compares_versions_as_numbers() {
    assert!(version("0.10.0") > version("0.9.9"));
    assert!(version("1.0.0") > version("0.10.0"));
    assert_eq!(version("0.8.0").to_string(), "0.8.0");
    for text in ["", "1.2", "1.2.3.4", "1.2.x", "2.0.0-beta"] {
        assert!(text.parse::<Version>().is_err(), "{text}");
    }
}

#[test]
fn installs_the_newest_version_when_the_last_app_closes() {
    let folder = folder("installs");
    let address = releases(&digest());
    let reader = updates(&address, "0.8.0", true, &folder);
    let editor = updates(&address, "0.8.0", true, &folder);
    assert_eq!(check(&reader), State::Ready(version("0.10.0")));
    let file = folder.join("updates").join("0.10.0.exe");
    assert_eq!(fs::read(&file).unwrap(), INSTALLER);

    // The other app finds it when it starts, without the network.
    editor.start(|| panic!("there is nothing to look for"));
    assert_eq!(editor.state(), State::Ready(version("0.10.0")));

    let installation = |updates: &Updates| updates.0.as_ref().unwrap().installation();
    assert!(installation(&reader).is_none());
    let command = installation(&editor).unwrap();
    assert_eq!(command.get_program(), file);
    assert!(command.get_args().any(|option| option == "/NOCLOSEAPPLICATIONS"));

    // The new version removes its installer.
    let new = updates(&address, "0.10.0", true, &folder);
    assert!(!file.exists());
    assert_eq!(check(&new), State::Newest);
    assert!(installation(&new).is_none());
    let _ = fs::remove_dir_all(folder);
}

#[test]
fn rejects_a_download_that_is_not_the_published_one() {
    let folder = folder("rejects");
    let updates = updates(&releases(&"0".repeat(64)), "0.8.0", true, &folder);
    assert!(matches!(check(&updates), State::Failed(_)));
    let left: Vec<_> = fs::read_dir(folder.join("updates")).unwrap().flatten().collect();
    assert_eq!(left.iter().map(|file| file.file_name()).collect::<Vec<_>>(), ["open"]);
    let _ = fs::remove_dir_all(folder);
}

#[test]
fn apps_that_are_not_installed_only_tell() {
    let folder = folder("tells");
    let updates = updates(&releases(&digest()), "0.8.0", false, &folder);
    updates.start(|| panic!("only installed apps look by themselves"));
    assert_eq!(check(&updates), State::Available(version("0.10.0")));
    assert!(!folder.join("updates").join("0.10.0.exe").exists());
    let _ = fs::remove_dir_all(folder);
}

#[test]
fn does_nothing_by_itself_if_the_user_does_not_want_it() {
    let folder = folder("setting");
    let address = releases(&digest());
    let first = updates(&address, "0.8.0", true, &folder);
    assert!(first.automatic());
    assert_eq!(check(&first), State::Ready(version("0.10.0")));
    first.set_automatic(false).unwrap();
    assert!(first.0.as_ref().unwrap().installation().is_none());

    let second = updates(&address, "0.8.0", true, &folder);
    assert!(!second.automatic());
    second.start(|| panic!("the user said no"));
    assert_eq!(second.state(), State::Quiet);
    second.set_automatic(true).unwrap();
    assert!(second.automatic());
    let _ = fs::remove_dir_all(folder);
}

/// Needs the network, so it doesn't run by default: `cargo test -p updates -- --ignored`.
#[test]
#[ignore = "needs the network"]
fn downloads_the_newest_version_from_github() {
    let folder = folder("github");
    fs::create_dir_all(&folder).unwrap();
    let releases = Releases::on_github();
    let newest = releases.newest().unwrap().unwrap();
    let path = folder.join("setup.exe");
    releases.download(&newest, &path).unwrap();
    assert!(fs::read(&path).unwrap().starts_with(b"MZ"));
    let _ = fs::remove_dir_all(folder);
}
