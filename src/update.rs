//! New versions of Patzer: looks for them in the GitHub releases, reads what changed, and replaces
//! the installed app with the downloaded one.

use crate::setup::{self, Progress};
use crate::{lichess, os};
use serde::Deserialize;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::time::Duration;

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
/// Where to get it by hand.
pub const PAGE: &str = "https://github.com/francois-egner/patzer/releases/latest";
const RELEASES: &str = "https://api.github.com/repos/francois-egner/patzer/releases?per_page=50";
/// Every download must come from here.
const FILES: &str = "https://github.com/francois-egner/patzer/releases/download/";
/// Names of the scratch folders beside the app, followed by the process id.
const WORK: &str = ".patzer-update-";
const OLD: &str = ".patzer-old-";

/// The changes of one version, as in CHANGELOG.md.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub version: String,
    pub date: String,
    /// "Added", "Fixed", …, each with its points.
    pub sections: Vec<(String, Vec<String>)>,
}

/// The file for this computer.
#[derive(Clone, Debug, PartialEq)]
pub struct Package {
    name: String,
    url: String,
    pub size: u64,
    sha256: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Update {
    pub version: String,
    /// Everything that changed since the running version, newest first.
    pub news: Vec<Entry>,
    /// None when there is nothing Patzer can install by itself on this computer.
    pub package: Option<Package>,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
    digest: Option<String>,
}

/// "1.2.3" or "v1.2.3" as numbers that can be compared.
fn number(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.strip_prefix('v').unwrap_or(version).split('.').map(|p| p.parse().ok());
    let n = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(n)
}

/// The end of the file name for this computer, as the release workflow names it.
fn suffix() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Some("macos-arm64.dmg"),
        ("windows", "x86_64") => Some("windows-x64.zip"),
        ("linux", "x86_64") => Some("linux-x64.tar.gz"),
        _ => None,
    }
}

/// Development builds can ask a test server instead.
fn test_server() -> Option<String> {
    if cfg!(debug_assertions) { std::env::var("PATZER_RELEASES_URL").ok() } else { None }
}

/// Whether to look for updates by itself. Development builds don't.
pub fn automatic() -> bool {
    !cfg!(debug_assertions) || test_server().is_some()
}

/// Asks GitHub for a newer version. None: this is the newest one.
pub fn check() -> Result<Option<Update>, String> {
    let url = test_server().unwrap_or_else(|| RELEASES.into());
    let answer = lichess::agent().get(&url).set("Accept", "application/vnd.github+json").call().map_err(net_error)?;
    let list: Vec<Release> = answer.into_json().map_err(|_| "GitHub sent an answer Patzer does not understand.")?;
    Ok(newer(list, CURRENT))
}

fn net_error(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(code, _) => format!("GitHub answered with error {code}. Try again later."),
        ureq::Error::Transport(_) => "Could not reach github.com. Check your internet connection and try again.".into(),
    }
}

fn newer(list: Vec<Release>, current: &str) -> Option<Update> {
    let current = number(current)?;
    let mut new: Vec<([u32; 3], Release)> = list
        .into_iter()
        .filter(|r| !r.draft && !r.prerelease)
        .filter_map(|r| Some((number(&r.tag_name)?, r)))
        .filter(|(n, _)| *n > current)
        .collect();
    new.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
    let mut news: Vec<Entry> = Vec::new();
    for e in new.iter().flat_map(|(_, r)| entries(r.body.as_deref().unwrap_or(""))) {
        if number(&e.version).is_some_and(|n| n > current) && !news.iter().any(|x| x.version == e.version) {
            news.push(e);
        }
    }
    let (_, latest) = new.first()?;
    let version = latest.tag_name.trim_start_matches('v').to_string();
    let package = suffix().and_then(|end| {
        let name = format!("Patzer-{version}-{end}");
        let a = latest.assets.iter().find(|a| a.name == name)?;
        // Without a checksum there is no telling whether the file is the right one.
        let sha256 = a.digest.as_deref()?.strip_prefix("sha256:")?.to_lowercase();
        (a.browser_download_url.starts_with(FILES) || test_server().is_some()).then(|| Package {
            name,
            url: a.browser_download_url.clone(),
            size: a.size,
            sha256,
        })
    });
    Some(Update { version, news, package })
}

/// Reads the changelog entries at the start of release notes. What follows them, such as the
/// download instructions, is left out.
fn entries(notes: &str) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    let mut inside = false;
    for line in notes.lines().map(str::trim_end) {
        if let Some(head) = line.strip_prefix("## ") {
            inside = false;
            if let Some((version, date)) = head.strip_prefix('[').and_then(|h| h.split_once(']')) {
                let date = date.trim_start_matches([' ', '-']).to_string();
                out.push(Entry { version: version.into(), date, sections: Vec::new() });
                inside = true;
            }
            continue;
        }
        let Some(entry) = out.last_mut().filter(|_| inside) else { continue };
        if let Some(name) = line.strip_prefix("### ") {
            entry.sections.push((name.into(), Vec::new()));
        } else if let Some((_, points)) = entry.sections.last_mut() {
            if let Some(point) = line.strip_prefix("- ") {
                points.push(plain(point));
            } else if let (Some(point), false) = (points.last_mut(), line.trim().is_empty()) {
                // A point that goes on in the next line.
                point.push(' ');
                point.push_str(&plain(line.trim()));
            }
        }
    }
    out
}

/// Text without Markdown signs.
fn plain(s: &str) -> String {
    s.replace("**", "").replace('`', "")
}

/// The installed app: the folder "Patzer.app" on a Mac, the program elsewhere.
/// None when this is not a packaged app, such as one started with cargo.
pub fn installed() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    if cfg!(target_os = "macos") {
        let app = exe.parent()?.parent()?.parent()?;
        (app.extension()? == "app").then(|| app.to_path_buf())
    } else {
        exe.parent()?.join("fonts").is_dir().then_some(exe)
    }
}

/// Removes what earlier updates left behind. On Windows, the replaced program can only be deleted
/// once it has ended.
pub fn clean_up() {
    let Some(dir) = installed().and_then(|a| a.parent().map(PathBuf::from)) else { return };
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name();
        let name = name.to_string_lossy();
        // Another window may be installing right now, so a work folder has to be old.
        let idle = || e.metadata().and_then(|m| m.modified()).ok()?.elapsed().ok().map(|a| a > Duration::from_secs(3600));
        if name.starts_with(OLD) || (name.starts_with(WORK) && idle() == Some(true)) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// Downloads, checks, tries and installs the update. An empty error means it was cancelled.
/// The running app goes on; the returned path starts the new one.
pub fn install(update: &Update, progress: &Progress) -> Result<PathBuf, String> {
    let (Some(package), Some(app)) = (&update.package, installed()) else {
        return Err("Patzer can't update itself on this computer. Download the new version instead.".into());
    };
    install_over(&app, package, &update.version, progress)?;
    Ok(app)
}

fn install_over(app: &Path, package: &Package, version: &str, progress: &Progress) -> Result<(), String> {
    let dir = app.parent().ok_or("Patzer does not know its own folder.")?;
    // Beside the app, so putting it in place is a rename, and a folder without write access shows at once.
    let work = dir.join(format!("{WORK}{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir(&work).map_err(|_| no_access())?;
    let done = fetch(package, &work, progress).and_then(|file| {
        let parts = unpack(&file, &work, app)?;
        runs_as(&program_in(&parts[0].0), version)?;
        if progress.cancel.load(Ordering::Relaxed) {
            return Err(String::new());
        }
        let old = dir.join(format!("{OLD}{}", std::process::id()));
        swap(&parts, &old)
    });
    let _ = std::fs::remove_dir_all(&work);
    done
}

fn no_access() -> String {
    let fix = if cfg!(target_os = "macos") {
        "Move Patzer into the Applications folder and start it from there"
    } else {
        "Move it to a folder of yours"
    };
    format!("Patzer may not change the folder it is in. {fix}, or download the new version.")
}

fn fetch(p: &Package, work: &Path, progress: &Progress) -> Result<PathBuf, String> {
    let answer = lichess::agent().get(&p.url).call().map_err(net_error)?;
    let path = work.join(&p.name);
    setup::save_checked(&mut answer.into_reader().take(p.size + 1), &path, &p.sha256, progress)?;
    Ok(path)
}

fn run(cmd: &mut Command) -> Result<(), String> {
    let out = os::hide_console(cmd).stdin(Stdio::null()).output().map_err(|e| format!("Could not unpack the update: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    Err(format!("Could not unpack the update: {}", String::from_utf8_lossy(&out.stderr).trim()))
}

/// Unpacks the download inside `work`. Returns what replaces what, the program or app first.
fn unpack(file: &Path, work: &Path, app: &Path) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    let all = work.join("new");
    std::fs::create_dir(&all).map_err(|e| format!("Could not unpack the update: {e}"))?;
    let parts = if cfg!(target_os = "macos") {
        let disk = work.join("disk");
        std::fs::create_dir(&disk).map_err(|e| format!("Could not unpack the update: {e}"))?;
        run(Command::new("/usr/bin/hdiutil").args(["attach", "-nobrowse", "-readonly", "-noautoopen", "-mountpoint"]).arg(&disk).arg(file))?;
        let copied = run(Command::new("/usr/bin/ditto").arg(disk.join("Patzer.app")).arg(all.join("Patzer.app")));
        let detach = |force: &[&str]| run(Command::new("/usr/bin/hdiutil").arg("detach").arg(&disk).args(force));
        let _ = detach(&[]).or_else(|_| detach(&["-force"]));
        copied?;
        vec![(all.join("Patzer.app"), app.to_path_buf())]
    } else {
        run(Command::new(os::tar()).arg("-xf").arg(file).arg("-C").arg(&all))?;
        let inside = all.join("Patzer");
        let program = inside.join(if cfg!(windows) { "Patzer.exe" } else { "patzer" });
        vec![(program, app.to_path_buf()), (inside.join("fonts"), app.with_file_name("fonts"))]
    };
    match parts.iter().find(|(new, _)| !new.exists()) {
        Some(_) => Err("The update is incomplete. Download the new version instead.".into()),
        None => Ok(parts),
    }
}

/// The program to run for `app`.
fn program_in(app: &Path) -> PathBuf {
    if cfg!(target_os = "macos") { app.join("Contents/MacOS/Patzer") } else { app.to_path_buf() }
}

/// Starts the new program with `--version`, to see that it works here before the old one goes.
fn runs_as(program: &Path, version: &str) -> Result<(), String> {
    let broken = || "The new version does not start on this computer, so Patzer stays as it is.".to_string();
    let mut cmd = Command::new(program);
    os::hide_console(&mut cmd).arg("--version").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = cmd.spawn().map_err(|_| broken())?;
    let mut out = child.stdout.take().ok_or_else(broken)?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut s = String::new();
        let _ = out.read_to_string(&mut s);
        let _ = tx.send(s);
    });
    // The first start is slow while the system scans the new program.
    let said = rx.recv_timeout(Duration::from_secs(30)).unwrap_or_default();
    let _ = child.kill();
    let _ = child.wait();
    if said.trim() == version { Ok(()) } else { Err(broken()) }
}

/// Puts each new part in the place of the old one. If one step fails, everything goes back.
fn swap(parts: &[(PathBuf, PathBuf)], old: &Path) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(old);
    std::fs::create_dir(old).map_err(|_| no_access())?;
    let mut undo: Vec<(PathBuf, PathBuf)> = Vec::new();
    for (i, (new, place)) in parts.iter().enumerate() {
        let kept = old.join(i.to_string());
        let step = (|| {
            if place.exists() {
                // Works for a running program too, also on Windows, where deleting it does not.
                std::fs::rename(place, &kept)?;
                undo.push((kept.clone(), place.clone()));
            }
            std::fs::rename(new, place)?;
            // Undone by moving it back where it came from, before the old part returns.
            undo.push((place.clone(), new.clone()));
            std::io::Result::Ok(())
        })();
        if let Err(e) = step {
            let restored = undo.iter().rev().all(|(from, to)| std::fs::rename(from, to).is_ok());
            if restored {
                let _ = std::fs::remove_dir_all(old);
                return Err(format!("Could not replace the app: {e}. Patzer stays as it is."));
            }
            return Err(format!("Could not replace the app: {e}. Download the new version to repair it."));
        }
    }
    let _ = std::fs::remove_dir_all(old);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("patzer-update-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn release(version: &str, body: &str) -> Release {
        let name = format!("Patzer-{version}-{}", suffix().unwrap_or("none"));
        Release {
            tag_name: format!("v{version}"),
            body: Some(body.into()),
            draft: false,
            prerelease: false,
            assets: vec![Asset {
                browser_download_url: format!("{FILES}v{version}/{name}"),
                name,
                size: 5,
                digest: Some("sha256:AB".into()),
            }],
        }
    }

    const NOTES: &str = "## [0.10.0] - 2027-01-02\r\n\r\n### Added\r\n- The `.dmg` is **new**:\r\n  really.\r\n- Two\r\n\r\n### Fixed\r\n- Three\r\n\r\n## Download\r\n\r\n- Not a change\r\n";

    #[test]
    fn versions_compare_as_numbers() {
        assert!(number("0.10.0") > number("v0.9.9"));
        assert_eq!(number("1.2"), None);
        assert_eq!(number("1.2.3.4"), None);
        assert_eq!(number("1.2.3-beta"), None);
        assert!(number(CURRENT).is_some());
    }

    #[test]
    fn release_notes_become_a_list_of_changes() {
        let e = entries(NOTES);
        assert_eq!(e.len(), 1);
        assert_eq!((e[0].version.as_str(), e[0].date.as_str()), ("0.10.0", "2027-01-02"));
        assert_eq!(e[0].sections[0], ("Added".into(), vec!["The .dmg is new: really.".into(), "Two".into()]));
        assert_eq!(e[0].sections[1], ("Fixed".into(), vec!["Three".into()]));
        assert!(entries("Just text\n- a point").is_empty());
        // The real changelog has the same form.
        let all = entries(include_str!("../CHANGELOG.md"));
        assert_eq!(all[0].version, CURRENT);
        assert!(all.iter().all(|e| !e.sections.is_empty() && e.sections.iter().all(|(_, p)| !p.is_empty())));
    }

    #[test]
    fn the_newest_release_wins_and_skipped_versions_are_listed() {
        let list = || {
            vec![
                release("0.9.0", "## [0.9.0] - 2027-01-01\n### Fixed\n- Nine"),
                // Its notes repeat an entry and contain one that is already installed.
                release("0.10.0", &format!("{NOTES}\n## [0.9.0] - 2027-01-01\n### Fixed\n- Nine\n## [0.8.0] - x\n### Fixed\n- Old")),
                release("0.8.0", "## [0.8.0] - x\n### Fixed\n- Old"),
            ]
        };
        let u = newer(list(), "0.8.0").unwrap();
        assert_eq!(u.version, "0.10.0");
        assert_eq!(u.news.iter().map(|e| e.version.as_str()).collect::<Vec<_>>(), ["0.10.0", "0.9.0"]);
        assert_eq!(newer(list(), "0.10.0"), None);
        assert_eq!(newer(list(), "1.0.0"), None);
        let mut beta = list();
        beta[1].prerelease = true;
        assert_eq!(newer(beta, "0.8.0").unwrap().version, "0.9.0");
        if suffix().is_some() {
            assert_eq!(u.package.unwrap().sha256, "ab");
        }
    }

    #[test]
    fn only_a_checked_file_from_the_right_place_is_installed() {
        let mut r = release("9.0.0", NOTES);
        r.assets[0].digest = None;
        assert_eq!(newer(vec![r], "0.8.0").unwrap().package, None);
        let mut r = release("9.0.0", NOTES);
        r.assets[0].browser_download_url = "https://example.com/Patzer.zip".into();
        assert_eq!(newer(vec![r], "0.8.0").unwrap().package, None);
    }

    #[test]
    fn a_failed_swap_puts_everything_back() {
        let dir = temp("undo");
        let p = |n: &str| dir.join(n);
        for (f, text) in [("app", "old"), ("fonts", "old fonts"), ("new-app", "new")] {
            std::fs::write(p(f), text).unwrap();
        }
        let parts = [(p("new-app"), p("app")), (p("new-fonts"), p("fonts"))];
        // The second new part is missing.
        assert!(swap(&parts, &p("kept")).unwrap_err().contains("stays as it is"));
        assert_eq!(std::fs::read_to_string(p("app")).unwrap(), "old");
        assert_eq!(std::fs::read_to_string(p("fonts")).unwrap(), "old fonts");
        std::fs::write(p("new-fonts"), "new fonts").unwrap();
        swap(&parts, &p("kept")).unwrap();
        assert_eq!(std::fs::read_to_string(p("app")).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(p("fonts")).unwrap(), "new fonts");
        assert!(!p("kept").exists() && !p("new-app").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Helper of the next test: a program that runs for a while.
    #[test]
    #[ignore]
    fn stays_busy() {
        std::thread::sleep(Duration::from_secs(20));
    }

    #[test]
    fn a_running_program_can_be_replaced() {
        let dir = temp("running");
        let app = dir.join(format!("app{}", std::env::consts::EXE_SUFFIX));
        let new = dir.join("new");
        std::fs::copy(std::env::current_exe().unwrap(), &app).unwrap();
        std::fs::write(&new, "new").unwrap();
        let mut child = Command::new(&app)
            .args(["--ignored", "--exact", "update::tests::stays_busy"])
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(500));
        let running = child.try_wait().unwrap().is_none();
        let swapped = swap(&[(new, app.clone())], &dir.join("kept"));
        let _ = child.kill();
        let _ = child.wait();
        assert!(running);
        swapped.unwrap();
        assert_eq!(std::fs::read_to_string(&app).unwrap(), "new");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Installs a finished package over an older app, as the button does:
    /// PATZER_PACKAGE=dist/Patzer-….dmg cargo test installs_a_package -- --ignored
    #[test]
    #[ignore]
    fn installs_a_package() {
        let file = std::path::absolute(std::env::var("PATZER_PACKAGE").expect("PATZER_PACKAGE")).unwrap();
        assert!(suffix().is_some_and(|end| file.to_string_lossy().ends_with(&format!("Patzer-{CURRENT}-{end}"))), "the updater looks for another name");
        let dir = temp("package");
        let app = dir.join(if cfg!(target_os = "macos") { "Patzer.app".into() } else { format!("app{}", std::env::consts::EXE_SUFFIX) });
        let fonts = dir.join("fonts");
        if cfg!(target_os = "macos") {
            std::fs::create_dir(&app).unwrap();
        } else {
            std::fs::write(&app, "old").unwrap();
            std::fs::create_dir(&fonts).unwrap();
        }
        let work = dir.join("work");
        std::fs::create_dir(&work).unwrap();
        let parts = unpack(&file, &work, &app).unwrap();
        assert!(runs_as(&program_in(&parts[0].0), "0.0.1").is_err());
        runs_as(&program_in(&parts[0].0), CURRENT).unwrap();
        swap(&parts, &dir.join("kept")).unwrap();
        runs_as(&program_in(&app), CURRENT).unwrap();
        if !cfg!(target_os = "macos") {
            assert!(fonts.join("Silkscreen-Regular.ttf").is_file());
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// cargo test live_releases -- --ignored
    #[test]
    #[ignore]
    fn live_releases() {
        let list: Vec<Release> = lichess::agent().get(RELEASES).call().unwrap().into_json().unwrap();
        let u = newer(list, "0.5.0").unwrap();
        assert!(u.news.len() >= 3, "{u:?}");
        assert!(suffix().is_none() || u.package.is_some_and(|p| p.size > 10_000_000 && p.sha256.len() == 64));
    }
}
