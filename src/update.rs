//! Keeps an installed browser up to date: fetches the installer of a new version, and runs it once the
//! last window is closed.

use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    thread::{self, JoinHandle},
};

use windows::{
    Win32::{
        Foundation::HANDLE,
        System::Threading::{CreateMutexW, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE},
    },
    core::{HSTRING, Owned, h},
};

use crate::{engine, history::History, report, store, system};

/// Where the releases are, such as `https://github.com/someone/surfast/releases`. Only known if it is
/// set while building, as `.github/workflows/release.yml` does.
const RELEASES: Option<&str> = option_env!("SURFAST_RELEASES");
/// How often to look for a new version, in seconds. All windows together do it once.
const EVERY: i64 = 60 * 60;
/// The setting that says when that was, in seconds since 1970.
const CHECKED: &str = "update-checked";
/// Exists while a window is open. The installer knows this name too.
const RUNNING: &HSTRING = h!("Surfast");
/// The argument to open the tabs of the last window with, whatever the settings say.
pub const REOPEN: &str = "--reopen";
/// Whether to open the browser again once it is closed.
static REOPENS: AtomicBool = AtomicBool::new(false);

/// Whether the installer put the program where it is.
pub fn is_installed() -> bool {
    let own = std::env::current_exe();
    own.is_ok_and(|own| own.with_file_name("unins000.exe").exists())
}

/// Tells the installer that the browser is open, until the result is dropped.
pub fn hold() -> Option<Owned<HANDLE>> {
    let held = is_installed().then(|| unsafe { CreateMutexW(None, false, RUNNING) });
    // SAFETY: nothing else closes it.
    report(held?).map(|held| unsafe { Owned::new(held) })
}

/// Where to get updates, unless this copy does not update itself.
fn releases() -> Option<&'static str> {
    RELEASES.filter(|_| is_installed())
}

/// Looks for a new version in the background if it is time for that.
pub fn look(history: &History) {
    if releases().is_some() && report(history.claim(CHECKED, EVERY)) == Some(true) {
        check();
    }
}

/// Fetches a new version in the background if there is one. The result is whether that worked.
pub fn check() -> Option<JoinHandle<bool>> {
    let releases = releases()?;
    Some(thread::spawn(move || {
        // Two at once would fetch the same file.
        static ONE: Mutex<()> = Mutex::new(());
        let _one = ONE.lock();
        let done = folder().and_then(|folder| fetch(releases, &folder, own()));
        report(done.map_err(|error| format!("no updates: {error}"))).is_some()
    }))
}

/// Opens the browser again after the window that is closing now, with its tabs.
pub fn reopen() {
    REOPENS.store(true, Relaxed);
}

pub fn reopens() -> bool {
    REOPENS.load(Relaxed)
}

/// Installs the version that is ready, if this was the last window.
pub fn install() {
    let is_open = unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, RUNNING) };
    // SAFETY: nothing else closes it.
    let is_last = is_open.map(|open| unsafe { Owned::new(open) }).is_err() && is_installed();
    let own = report(std::env::current_exe()).filter(|_| reopens());
    let started = ready().filter(|_| is_last).and_then(|(_, setup)| {
        let mut setup = Command::new(setup);
        setup.args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]);
        // Only the installer can open the browser again, as it can't replace a program that runs.
        if let Some(own) = &own {
            setup.arg(format!("/reopen={}", own.display()));
        }
        report(setup.spawn())
    });
    if let (Some(own), None) = (own, started) {
        report(Command::new(own).arg(REOPEN).spawn());
    }
}

/// What to say about updates on the settings page.
pub fn status() -> String {
    match ready() {
        _ if releases().is_none() => "This copy does not update itself.".into(),
        Some((version, _)) => {
            format!("Version {version} is ready. It is installed when you close all windows.")
        }
        None => "Updates itself.".into(),
    }
}

fn own() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

fn folder() -> Result<PathBuf, Box<dyn Error>> {
    Ok(engine::profile()?.join("update"))
}

/// The version that can be installed, with its installer.
pub fn ready() -> Option<(String, PathBuf)> {
    newest(&folder().ok()?, own())
}

/// The installer in this folder with the highest version above `own`.
fn newest(folder: &Path, own: &str) -> Option<(String, PathBuf)> {
    let files = fs::read_dir(folder).ok()?.flatten().map(|file| file.path());
    let found = files.filter_map(|file| {
        let version = file.file_name()?.to_str()?.strip_suffix(".exe")?.to_owned();
        store::is_newer(&version, own).then_some((version, file))
    });
    found.reduce(|a, b| if store::is_newer(&b.0, &a.0) { b } else { a })
}

/// Puts the installer of the newest version into `folder`, if that is newer than `own`.
fn fetch(releases: &str, folder: &Path, own: &str) -> Result<(), Box<dyn Error>> {
    let latest = system::download(&format!("{releases}/latest/download/latest.txt"))?;
    let latest = String::from_utf8(latest)?;
    let mut words = latest.split_whitespace();
    let (Some(version), Some(hash)) = (words.next(), words.next()) else {
        return Err("the newest version is not described".into());
    };
    // It becomes the name of a file.
    if !version.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return Err("the newest version is not a number".into());
    }
    let setup = folder.join(format!("{version}.exe"));
    let is_new = store::is_newer(version, own);
    // Older ones are installed by now, or not needed any more.
    for file in fs::read_dir(folder).into_iter().flatten().flatten() {
        if !is_new || file.path() != setup {
            report(fs::remove_file(file.path()));
        }
    }
    if !is_new || setup.exists() {
        return Ok(());
    }
    let data = system::download(&format!("{releases}/download/v{version}/Surfast-Setup.exe"))?;
    let found: String = store::sha256(&data)?
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if !found.eq_ignore_ascii_case(hash) {
        return Err("the installer is damaged".into());
    }
    fs::create_dir_all(folder)?;
    // Never a half-written one under the final name, also if another window fetches it too.
    let part = folder.join(format!("part-{}", std::process::id()));
    fs::write(&part, data)?;
    Ok(fs::rename(part, setup)?)
}

#[cfg(test)]
mod tests {
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };

    use super::*;

    #[test]
    fn fetches_only_a_whole_and_newer_installer() {
        let folder = std::env::temp_dir().join(format!("surfast-update-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let releases = format!("http://{}", server.local_addr().unwrap());
        // As the hash of "setup".
        let hash = store::sha256(b"setup").unwrap().map(|b| format!("{b:02x}"));
        let right = format!("1.10.0 {}", hash.concat());
        let answers = [
            // The same version, and then one that is no version.
            "1.9.0 00",
            "../1.10.0 00",
            // Not what was announced.
            &right,
            "set",
            &right,
            "setup",
            // It is there by now.
            &right,
            // And is installed.
            &right,
        ]
        .map(String::from);
        let serve = thread::spawn(move || {
            answers.map(|answer| {
                let mut to = server.accept().unwrap().0;
                let mut asked = [0; 4096];
                let size = to.read(&mut asked).unwrap();
                let length = answer.len();
                write!(
                    to,
                    "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{answer}"
                )
                .unwrap();
                let asked = String::from_utf8_lossy(&asked[..size]).into_owned();
                asked.split(' ').nth(1).unwrap().to_owned()
            })
        });
        let get = |own| fetch(&releases, &folder, own).is_ok();
        let ready = |own| newest(&folder, own).map(|(version, _)| version);
        assert!(get("1.9.0") && ready("1.9.0").is_none());
        assert!(!get("1.9.0") && ready("1.9.0").is_none());
        assert!(!get("1.9.0") && ready("1.9.0").is_none());
        assert!(get("1.9.0"));
        assert_eq!(ready("1.9.0").as_deref(), Some("1.10.0"));
        assert_eq!(fs::read(folder.join("1.10.0.exe")).unwrap(), b"setup");
        assert!(get("1.9.0") && ready("1.9.0").is_some());
        assert!(ready("1.10.0").is_none());
        assert!(get("1.10.0"));
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
        let asked = serve.join().unwrap();
        assert_eq!(asked[0], "/latest/download/latest.txt");
        assert_eq!(asked[5], "/download/v1.10.0/Surfast-Setup.exe");
        fs::remove_dir_all(folder).unwrap();
    }
}
