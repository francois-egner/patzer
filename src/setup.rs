//! What Patzer needs besides itself: Stockfish. Checks that it is there and works, and installs
//! the official build into Patzer's own folder, so no package manager or password is needed.

use crate::{lichess, os, storage};
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

/// Name of the scratch folders, followed by the process id.
const SCRATCH: &str = "stockfish-new-";
const RELEASE: &str = "https://github.com/official-stockfish/Stockfish/releases/download/sf_19/";
/// Where to get it by hand.
pub const STOCKFISH_PAGE: &str = "https://stockfishchess.org/download/";

/// One official download. The checksum pins it: anything else is refused.
struct Download {
    file: &'static str,
    size: u64,
    sha256: &'static str,
}

/// The download for this computer, None when there is no official one.
fn download() -> Option<Download> {
    let d = |file, size, sha256| Some(Download { file, size, sha256 });
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", _) => d(
            "stockfish-macos-universal.tar.gz",
            82_323_876,
            "a1f0e3bcc5a6927a11fe6fc8e54a779754645f3c2bae2cf13420fd1957adaa77",
        ),
        ("windows", "x86_64") => d(
            "stockfish-windows-x86-64-universal.zip",
            81_431_614,
            "3c8bf1f9ea66a09350a40df4f632288285ac206d99f33ab5842c408fc30b48a7",
        ),
        ("windows", "aarch64") => d(
            "stockfish-windows-arm64-universal.zip",
            80_190_536,
            "8372ad3f0d7276deb2c70f801f541ec7db463219fc6d9c7592864e542aa4f401",
        ),
        ("linux", "x86_64") => d(
            "stockfish-linux-x86-64-universal.tar.gz",
            81_388_977,
            "9defc0d4e55d49c65a6d042f3e571a39fcea499ade6dbe741b53b8c65e03611f",
        ),
        ("linux", "aarch64") => d(
            "stockfish-linux-arm64-universal.tar.gz",
            80_181_250,
            "fe26cfd1d9db4c8af3d21e24d9ff34cacb31c1f940085a7583da11796f2bac01",
        ),
        _ => None,
    }
}

/// Size of the download in megabytes, None when Patzer can't install Stockfish on this computer.
pub fn download_mb() -> Option<u64> {
    download().map(|d| d.size / 1_000_000)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Health {
    Ready,
    Missing,
    /// A program is there, but it does not start or is not Stockfish.
    Broken,
}

/// Looks for Stockfish and starts it once. Takes a moment, so call it off the main thread.
pub fn check() -> Health {
    clean_up();
    match os::find_stockfish() {
        None => Health::Missing,
        Some(p) if works(&p) => Health::Ready,
        Some(_) => Health::Broken,
    }
}

/// Removes what an interrupted installation left behind.
fn clean_up() {
    for e in std::fs::read_dir(storage::data_dir()).into_iter().flatten().flatten() {
        let old = || e.metadata().and_then(|m| m.modified()).ok()?.elapsed().ok().map(|a| a > Duration::from_secs(3600));
        if e.file_name().to_string_lossy().starts_with(SCRATCH) && old() == Some(true) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// The program answers like a chess engine within a few seconds.
fn works(program: &Path) -> bool {
    let mut cmd = Command::new(program);
    os::hide_console(&mut cmd).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    let Ok(mut child) = cmd.spawn() else { return false };
    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else { return false };
    let _ = stdin.write_all(b"uci\n").and_then(|_| stdin.flush());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let ok = BufReader::new(stdout).lines().map_while(Result::ok).any(|l| l.trim() == "uciok");
        let _ = tx.send(ok);
    });
    // The first start is slow while the system scans the new program.
    let ok = rx.recv_timeout(Duration::from_secs(20)).unwrap_or(false);
    let _ = child.kill();
    let _ = child.wait();
    ok
}

/// How far an installation is, shared with the window.
#[derive(Default)]
pub struct Progress {
    pub bytes: AtomicU64,
    pub cancel: AtomicBool,
}

impl Progress {
    /// 0 to 1, for the download of Stockfish.
    pub fn share(&self) -> f32 {
        self.share_of(download().map_or(1, |d| d.size))
    }

    /// 0 to 1, for a download of `total` bytes.
    pub fn share_of(&self, total: u64) -> f32 {
        (self.bytes.load(Ordering::Relaxed) as f32 / total.max(1) as f32).min(1.0)
    }
}

/// The folder for the Stockfish that Patzer installed.
fn folder() -> PathBuf {
    storage::data_dir().join("stockfish")
}

/// Where the Stockfish installed by Patzer is, or would be.
pub fn own_stockfish() -> PathBuf {
    folder().join(format!("stockfish{}", std::env::consts::EXE_SUFFIX))
}

/// Downloads, checks, unpacks and tries Stockfish. An empty error means it was cancelled.
pub fn install(progress: &Progress) -> Result<(), String> {
    let d = download().ok_or("There is no Stockfish download for this computer.")?;
    // Everything happens in a scratch folder, so a failure never leaves half an engine behind.
    let work = storage::data_dir().join(format!("{SCRATCH}{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(cant_save)?;
    let done = fetch(&d, &work, progress).and_then(|archive| unpack(&archive, &work)).and_then(|()| {
        let _ = std::fs::remove_dir_all(folder());
        std::fs::rename(work.join("ready"), folder()).map_err(cant_save)
    });
    let _ = std::fs::remove_dir_all(&work);
    done
}

fn cant_save(e: std::io::Error) -> String {
    format!("Could not save Stockfish: {e}")
}

fn fetch(d: &Download, work: &Path, progress: &Progress) -> Result<PathBuf, String> {
    let url = format!("{RELEASE}{}", d.file);
    let answer = lichess::agent().get(&url).call().map_err(|e| match e {
        ureq::Error::Status(code, _) => format!("GitHub answered with error {code}. Try again later."),
        ureq::Error::Transport(_) => "Could not reach github.com. Check your internet connection and try again.".into(),
    })?;
    let path = work.join(d.file);
    save_checked(&mut answer.into_reader().take(d.size + 1), &path, d.sha256, progress)?;
    Ok(path)
}

/// Copies `from` to `path` and fails unless its checksum is `sha256`.
pub fn save_checked(from: &mut dyn Read, path: &Path, sha256: &str, progress: &Progress) -> Result<(), String> {
    let cant_save = |e: std::io::Error| format!("Could not save the download: {e}");
    let mut file = std::fs::File::create(path).map_err(cant_save)?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 128 * 1024];
    progress.bytes.store(0, Ordering::Relaxed);
    loop {
        if progress.cancel.load(Ordering::Relaxed) {
            return Err(String::new());
        }
        let n = from.read(&mut buf).map_err(|_| "The download stopped. Check your internet connection and try again.")?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(cant_save)?;
        progress.bytes.fetch_add(n as u64, Ordering::Relaxed);
    }
    let got: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got == sha256 { Ok(()) } else { Err("The download was damaged. Try again.".into()) }
}

/// Unpacks `archive` and puts the tested program and its licence into `work`/ready.
fn unpack(archive: &Path, work: &Path) -> Result<(), String> {
    let all = work.join("all");
    let ready = work.join("ready");
    for dir in [&all, &ready] {
        std::fs::create_dir_all(dir).map_err(cant_save)?;
    }
    // Every supported system has this program. The one in Windows also opens zip files.
    let mut cmd = Command::new(os::tar());
    let out = os::hide_console(&mut cmd)
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(&all)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Could not unpack Stockfish: {e}"))?;
    if !out.status.success() {
        return Err(format!("Could not unpack Stockfish: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let inside = all.join("stockfish");
    let program = std::fs::read_dir(&inside)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.is_file() && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("stockfish-")))
        .ok_or("Could not unpack Stockfish: the program is missing.")?;
    let to = ready.join(own_stockfish().file_name().unwrap());
    std::fs::rename(program, &to).map_err(cant_save)?;
    let _ = std::fs::rename(inside.join("Copying.txt"), ready.join("Copying.txt"));
    if works(&to) { Ok(()) } else { Err("Stockfish was downloaded, but it does not start on this computer.".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("patzer-setup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn only_the_right_file_is_accepted() {
        let dir = temp("sum");
        let p = Progress::default();
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(save_checked(&mut &b"abc"[..], &dir.join("a"), abc, &p), Ok(()));
        assert_eq!(p.bytes.load(Ordering::Relaxed), 3);
        assert!(save_checked(&mut &b"abd"[..], &dir.join("b"), abc, &p).unwrap_err().contains("damaged"));
        p.cancel.store(true, Ordering::Relaxed);
        assert_eq!(save_checked(&mut &b"abc"[..], &dir.join("c"), abc, &p), Err(String::new()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_program_that_is_no_engine_is_noticed() {
        assert!(!works(Path::new("/does/not/exist")));
        // The test program itself starts, but it does not speak UCI.
        assert!(!works(&os::tar()));
        if let Some(p) = os::find_stockfish() {
            assert!(works(&p));
        }
    }

    #[test]
    fn this_computer_has_a_download() {
        assert!(download_mb().is_some_and(|mb| mb > 50));
    }

    /// Downloads 80 MB: cargo test installs_the_real_stockfish -- --ignored
    #[test]
    #[ignore]
    fn installs_the_real_stockfish() {
        let work = temp("real");
        let d = download().unwrap();
        let p = Progress::default();
        let archive = fetch(&d, &work, &p).unwrap();
        assert_eq!(p.bytes.load(Ordering::Relaxed), d.size);
        assert_eq!(p.share(), 1.0);
        unpack(&archive, &work).unwrap();
        assert!(work.join("ready/Copying.txt").is_file());
        std::fs::remove_dir_all(work).unwrap();
    }
}
