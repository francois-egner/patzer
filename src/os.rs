//! Everything that differs between macOS, Windows and Linux: words, fonts, shortcuts, sounds, links,
//! the place for sign-ins and how Stockfish is found.

use crate::play::Sound;
use gpui::Modifiers;
use std::path::PathBuf;
use std::sync::OnceLock;

#[cfg(target_os = "macos")]
mod words {
    pub const HERE: &str = "this Mac";
    pub const PASTE: &str = "⌘V";
    pub const SANS: &str = "Avenir Next";
    pub const SERIF: &str = "Iowan Old Style";
    pub const GROTESK: &str = "Helvetica Neue";
    pub const MONO: &str = "Menlo";
}

#[cfg(windows)]
mod words {
    pub const HERE: &str = "this PC";
    pub const PASTE: &str = "Ctrl+V";
    pub const SANS: &str = "Segoe UI";
    pub const SERIF: &str = "Georgia";
    pub const GROTESK: &str = "Arial";
    pub const MONO: &str = "Consolas";
}

#[cfg(not(any(windows, target_os = "macos")))]
mod words {
    pub const HERE: &str = "this computer";
    pub const PASTE: &str = "Ctrl+V";
    // Distributions come with different fonts, so `font` picks one that is there.
    pub const SANS: &str = "Sans";
    pub const SERIF: &str = "Serif";
    pub const GROTESK: &str = "Grotesk";
    pub const MONO: &str = "Mono";
}

pub use words::*;

/// Shown where Stockfish would be needed. The bar at the top has the button.
pub const NO_STOCKFISH: &str = "Stockfish is missing. Install it with the button at the top of the window.";

/// On Linux: the installed font for each of the names above, best first.
const LINUX_FONTS: [(&str, &[&str]); 4] = [
    ("Sans", &["Inter", "Noto Sans", "Adwaita Sans", "Ubuntu", "Cantarell", "Open Sans", "DejaVu Sans", "Liberation Sans"]),
    ("Serif", &["Noto Serif", "Source Serif 4", "DejaVu Serif", "Liberation Serif"]),
    ("Grotesk", &["Arimo", "Liberation Sans", "Nimbus Sans", "Noto Sans", "Ubuntu", "DejaVu Sans"]),
    ("Mono", &["Noto Sans Mono", "Ubuntu Mono", "DejaVu Sans Mono", "Liberation Mono"]),
];

static FONTS: OnceLock<Vec<(&str, &str)>> = OnceLock::new();

fn pick_fonts(installed: &[String]) -> Vec<(&'static str, &'static str)> {
    LINUX_FONTS
        .iter()
        .map(|(name, options)| (*name, *options.iter().find(|o| installed.iter().any(|i| i == *o)).unwrap_or(&".SystemUIFont")))
        .collect()
}

/// Call once at the start with the names of all installed fonts.
pub fn set_installed_fonts(installed: &[String]) {
    if cfg!(target_os = "linux") {
        let _ = FONTS.set(pick_fonts(installed));
    }
}

/// The real font family for a name used in the themes.
pub fn font(name: &'static str) -> &'static str {
    FONTS.get().and_then(|f| f.iter().find(|(n, _)| *n == name)).map_or(name, |(_, real)| *real)
}

/// The shortcut key is held: Cmd on a Mac, Ctrl elsewhere.
pub fn shortcut(m: &Modifiers) -> bool {
    // AltGr arrives as Ctrl+Alt and types characters such as "@".
    if cfg!(target_os = "macos") { m.platform } else { m.control && !m.alt }
}

/// The key press types a character, instead of being a shortcut.
pub fn typing(m: &Modifiers) -> bool {
    if cfg!(target_os = "macos") { !m.platform && !m.control } else { !m.platform && m.control == m.alt }
}

/// Places to look for the Stockfish program before PATH.
#[cfg(not(windows))]
fn stockfish_places() -> Vec<PathBuf> {
    ["/opt/homebrew/bin/stockfish", "/usr/local/bin/stockfish", "/usr/bin/stockfish", "/usr/games/stockfish"].map(PathBuf::from).into()
}

#[cfg(windows)]
fn stockfish_places() -> Vec<PathBuf> {
    let mut out = Vec::new();
    // A downloaded one next to the app keeps its long name, such as stockfish-windows-x86-64-avx2.exe.
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from)) {
        out.extend(stockfish_in(&dir));
        out.extend(stockfish_in(&dir.join("stockfish")));
    }
    // winget puts its links here. PATH only has the folder after a new sign-in.
    if let Some(local) = dirs::data_local_dir() {
        out.push(local.join("Microsoft/WinGet/Links/stockfish.exe"));
    }
    if let Some(all) = std::env::var_os("ProgramFiles") {
        out.push(PathBuf::from(all).join("WinGet/Links/stockfish.exe"));
    }
    out
}

/// Programs in `dir` whose name starts with "stockfish".
#[cfg(any(windows, test))]
fn stockfish_in(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
            name.starts_with("stockfish") && name.ends_with(".exe") && p.is_file()
        })
        .collect();
    found.sort();
    found
}

/// Finds a Stockfish program on this computer.
pub fn find_stockfish() -> Option<PathBuf> {
    let name = format!("stockfish{}", std::env::consts::EXE_SUFFIX);
    let path = std::env::var_os("PATH").unwrap_or_default();
    // The one Patzer installed comes first: it is there because the button was pressed.
    std::iter::once(crate::setup::own_stockfish())
        .chain(stockfish_places())
        .chain(std::env::split_paths(&path).map(|d| d.join(&name))).find(|p| p.is_file())
}

/// The system's own tar.
pub fn tar() -> PathBuf {
    if cfg!(windows) {
        // Not the one from PATH: other tars, such as Git's, can't open zip files.
        PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join("System32").join("tar.exe")
    } else {
        "tar".into()
    }
}

/// Keeps a helper program from opening a console window.
pub fn hide_console(cmd: &mut std::process::Command) -> &mut std::process::Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// The system sound for a game event.
pub fn sound_file(s: Sound) -> PathBuf {
    if cfg!(windows) {
        let name = match s {
            Sound::Move => "Windows Navigation Start.wav",
            Sound::Capture => "Windows Balloon.wav",
            Sound::Check => "ding.wav",
            Sound::Start => "chimes.wav",
            Sound::End => "tada.wav",
            Sound::LowTime => "chord.wav",
        };
        let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        PathBuf::from(windows).join("Media").join(name)
    } else if cfg!(target_os = "linux") {
        // Not every distribution has sound files, so Patzer writes its own.
        crate::storage::data_dir().join("sounds").join(format!("{s:?}-1.wav").to_lowercase())
    } else {
        let name = match s {
            Sound::Move => "Tink",
            Sound::Capture => "Pop",
            Sound::Check => "Ping",
            Sound::Start => "Glass",
            Sound::End => "Hero",
            Sound::LowTime => "Funk",
        };
        PathBuf::from(format!("/System/Library/Sounds/{name}.aiff"))
    }
}

/// Plays a system sound without waiting for it. Silent in tests.
pub fn play_sound(s: Sound) {
    if cfg!(test) {
        return;
    }
    std::thread::spawn(move || {
        let file = sound_file(s);
        #[cfg(target_os = "linux")]
        if !file.is_file() {
            let _ = std::fs::create_dir_all(file.parent().unwrap());
            let _ = std::fs::write(&file, tones(s));
        }
        native::play(&file)
    });
}

pub use native::{delete_secret, open_url, read_secret, write_secret};

/// A short tone per event, as a WAV file: the pitches one after the other, each fading out.
#[cfg(any(target_os = "linux", test))]
fn tones(s: Sound) -> Vec<u8> {
    const RATE: u32 = 44_100;
    let (notes, seconds): (&[f32], f32) = match s {
        Sound::Move => (&[620.0], 0.07),
        Sound::Capture => (&[430.0], 0.10),
        Sound::Check => (&[880.0, 1175.0], 0.10),
        Sound::Start => (&[523.0, 659.0, 784.0], 0.14),
        Sound::End => (&[784.0, 659.0, 523.0], 0.18),
        Sound::LowTime => (&[330.0, 330.0], 0.14),
    };
    let each = (RATE as f32 * seconds) as u32;
    let mut pcm = Vec::new();
    for f in notes {
        for i in 0..each {
            let t = i as f32 / RATE as f32;
            // Starts within 3 ms and fades out, so nothing clicks.
            let loud = (t / 0.003).min(1.0) * (1.0 - i as f32 / each as f32).powi(2);
            let wave = (std::f32::consts::TAU * f * t).sin() + 0.3 * (std::f32::consts::TAU * 2.0 * f * t).sin();
            pcm.extend(((wave * loud * 9000.0) as i16).to_le_bytes());
        }
    }
    let mut wav = Vec::with_capacity(44 + pcm.len());
    wav.extend(b"RIFF");
    wav.extend((36 + pcm.len() as u32).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    // PCM, one channel.
    wav.extend(1u16.to_le_bytes());
    wav.extend(1u16.to_le_bytes());
    wav.extend(RATE.to_le_bytes());
    wav.extend((RATE * 2).to_le_bytes());
    wav.extend(2u16.to_le_bytes());
    wav.extend(16u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend((pcm.len() as u32).to_le_bytes());
    wav.extend(pcm);
    wav
}

#[cfg(target_os = "macos")]
mod native {
    use std::path::Path;
    use std::process::{Command, Stdio};

    pub fn play(file: &Path) {
        let _ = Command::new("afplay").arg(file).stdout(Stdio::null()).stderr(Stdio::null()).status();
    }

    pub fn open_url(url: &str) -> Result<(), String> {
        Command::new("open").arg(url).status().map(|_| ()).map_err(|e| format!("Could not open the browser: {e}"))
    }

    pub fn read_secret(service: &str, key: &str) -> Option<String> {
        let bytes = security_framework::passwords::get_generic_password(service, key).ok()?;
        String::from_utf8(bytes).ok()
    }

    pub fn write_secret(service: &str, key: &str, secret: &str) -> Result<(), String> {
        security_framework::passwords::set_generic_password(service, key, secret.as_bytes())
            .map_err(|e| format!("Could not save the sign-in in the Keychain: {e}"))
    }

    pub fn delete_secret(service: &str, key: &str) {
        let _ = security_framework::passwords::delete_generic_password(service, key);
    }
}

#[cfg(target_os = "linux")]
mod native {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::time::Duration;

    pub fn play(file: &Path) {
        // PipeWire, PulseAudio, ALSA: the first one that is installed and works.
        for player in ["pw-play", "paplay", "aplay"] {
            let run = Command::new(player).arg(file).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
            if run.is_ok_and(|s| s.success()) {
                return;
            }
        }
    }

    pub fn open_url(url: &str) -> Result<(), String> {
        let run = Command::new("xdg-open").arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
        match run {
            Ok(s) if s.success() => Ok(()),
            Ok(_) => Err("Could not open the browser. Set a default browser and try again.".into()),
            Err(e) => Err(format!("Could not open the browser with xdg-open: {e}")),
        }
    }

    /// Runs a request to the desktop's password store (GNOME Keyring, KWallet, KeePassXC).
    /// It may ask for a password, so it gets a while, but never blocks the app for good.
    fn ask<T: Send + 'static>(request: impl Future<Output = oo7::Result<T>> + Send + 'static) -> Option<T> {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(pollster::block_on(request));
        });
        rx.recv_timeout(Duration::from_secs(60)).ok()?.ok()
    }

    fn attributes(service: &str, key: &str) -> HashMap<String, String> {
        [("service", service), ("key", key)].map(|(k, v)| (k.to_string(), v.to_string())).into()
    }

    /// Without a password store, the sign-in is a file only this user can read.
    fn file(service: &str, key: &str) -> PathBuf {
        crate::storage::data_dir().join("keys").join(format!("{service}-{key}"))
    }

    pub fn read_secret(service: &str, key: &str) -> Option<String> {
        if let Ok(s) = std::fs::read_to_string(file(service, key)) {
            return Some(s);
        }
        let attributes = attributes(service, key);
        let bytes = ask(async move {
            let ring = oo7::Keyring::new().await?;
            ring.unlock().await?;
            match ring.search_items(&attributes).await?.first() {
                Some(item) => Ok(Some(item.secret().await?.to_vec())),
                None => Ok(None),
            }
        })??;
        String::from_utf8(bytes).ok()
    }

    pub fn write_secret(service: &str, key: &str, secret: &str) -> Result<(), String> {
        let (attributes, value) = (attributes(service, key), secret.to_string());
        let stored = ask(async move {
            let ring = oo7::Keyring::new().await?;
            ring.unlock().await?;
            ring.create_item("Patzer: Lichess sign-in", &attributes, value, true).await
        });
        if stored.is_some() {
            let _ = std::fs::remove_file(file(service, key));
            return Ok(());
        }
        write_private(&file(service, key), secret).map_err(|e| format!("Could not save the sign-in: {e}"))
    }

    fn write_private(path: &Path, secret: &str) -> std::io::Result<()> {
        use std::io::Write;
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
        let dir = path.parent().unwrap();
        if !dir.is_dir() {
            std::fs::DirBuilder::new().mode(0o700).create(dir)?;
        }
        // A new file, because the mode only counts when it is created.
        let _ = std::fs::remove_file(path);
        std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)?.write_all(secret.as_bytes())
    }

    pub fn delete_secret(service: &str, key: &str) {
        let _ = std::fs::remove_file(file(service, key));
        let attributes = attributes(service, key);
        ask(async move {
            let ring = oo7::Keyring::new().await?;
            ring.unlock().await?;
            ring.delete(&attributes).await
        });
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_sign_in_file_is_private() {
            use std::os::unix::fs::PermissionsExt;
            let dir = std::env::temp_dir().join(format!("patzer-keys-{}", std::process::id()));
            let path = dir.join("key");
            write_private(&path, "one").unwrap();
            write_private(&path, "two").unwrap();
            assert_eq!(std::fs::read_to_string(&path).unwrap(), "two");
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
            std::fs::remove_dir_all(dir).unwrap();
        }
    }
}

#[cfg(windows)]
mod native {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_FILENAME, SND_NODEFAULT, SND_SYNC};
    use windows_sys::Win32::Security::Credentials::{
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW, CredWriteW,
    };
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    /// Text the way Windows wants it: UTF-16 with a zero at the end.
    fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
        s.as_ref().encode_wide().chain([0]).collect()
    }

    pub fn play(file: &Path) {
        let file = wide(file);
        // SAFETY: `file` ends with a zero and lives until the call returns (SND_SYNC).
        unsafe { PlaySoundW(file.as_ptr(), null_mut(), SND_FILENAME | SND_NODEFAULT | SND_SYNC) };
    }

    pub fn open_url(url: &str) -> Result<(), String> {
        let (verb, url) = (wide("open"), wide(url));
        // SAFETY: both texts end with a zero and outlive the call.
        let code = unsafe { ShellExecuteW(null_mut(), verb.as_ptr(), url.as_ptr(), null(), null(), SW_SHOWNORMAL) };
        // Values up to 32 are errors.
        if code as usize > 32 { Ok(()) } else { Err(format!("Could not open the browser (error {})", code as usize)) }
    }

    /// The name of an entry in the Windows Credential Manager.
    fn target(service: &str, key: &str) -> Vec<u16> {
        wide(format!("{service}/{key}"))
    }

    pub fn read_secret(service: &str, key: &str) -> Option<String> {
        let name = target(service, key);
        let mut found: *mut CREDENTIALW = null_mut();
        // SAFETY: on success `found` points to one entry, which is copied and then freed once.
        unsafe {
            if CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut found) == 0 || found.is_null() {
                return None;
            }
            let (data, len) = ((*found).CredentialBlob, (*found).CredentialBlobSize as usize);
            let bytes = if data.is_null() { Vec::new() } else { std::slice::from_raw_parts(data, len).to_vec() };
            CredFree(found.cast());
            String::from_utf8(bytes).ok()
        }
    }

    pub fn write_secret(service: &str, key: &str, secret: &str) -> Result<(), String> {
        let (mut name, mut user, mut data) = (target(service, key), wide(key), secret.as_bytes().to_vec());
        let entry = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: name.as_mut_ptr(),
            UserName: user.as_mut_ptr(),
            CredentialBlob: data.as_mut_ptr(),
            CredentialBlobSize: data.len() as u32,
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..Default::default()
        };
        // SAFETY: every pointer in `entry` belongs to a buffer that outlives the call.
        if unsafe { CredWriteW(&entry, 0) } != 0 {
            return Ok(());
        }
        Err(format!("Could not save the sign-in in the Credential Manager: {}", std::io::Error::last_os_error()))
    }

    pub fn delete_secret(service: &str, key: &str) {
        let name = target(service, key);
        // SAFETY: `name` ends with a zero and outlives the call.
        unsafe { CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_and_typing_are_told_apart() {
        let none = Modifiers::default();
        assert!(typing(&none) && !shortcut(&none));
        let ctrl = Modifiers { control: true, ..none };
        let cmd = Modifiers { platform: true, ..none };
        let alt_gr = Modifiers { control: true, alt: true, ..none };
        assert!(!typing(&ctrl) && !typing(&cmd));
        if cfg!(target_os = "macos") {
            assert!(shortcut(&cmd) && !shortcut(&ctrl));
        } else {
            assert!(shortcut(&ctrl) && !shortcut(&cmd));
            assert!(typing(&alt_gr) && !shortcut(&alt_gr), "AltGr types");
        }
    }

    #[test]
    fn every_sound_exists() {
        for s in [Sound::Move, Sound::Capture, Sound::Check, Sound::Start, Sound::End, Sound::LowTime] {
            let f = sound_file(s);
            // Windows servers come without the media files.
            assert!(f.is_file() || !cfg!(target_os = "macos"), "{}", f.display());
            let wav = tones(s);
            assert_eq!(&wav[..4], b"RIFF");
            assert_eq!(u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize, wav.len() - 8);
            assert!(wav.len() > 5_000);
        }
    }

    #[test]
    fn linux_fonts_are_ones_that_exist() {
        let have = ["DejaVu Sans", "Ubuntu", "DejaVu Serif"].map(String::from);
        let picked = pick_fonts(&have);
        assert_eq!(picked[0], ("Sans", "Ubuntu"));
        assert_eq!(picked[1], ("Serif", "DejaVu Serif"));
        assert_eq!(picked[3], ("Mono", ".SystemUIFont"));
        assert_eq!(font("Silkscreen"), "Silkscreen");
    }

    #[test]
    fn a_downloaded_stockfish_is_found_by_its_long_name() {
        let dir = std::env::temp_dir().join(format!("patzer-sf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["stockfish-windows-x86-64-avx2.exe", "Stockfish.txt", "other.exe"] {
            std::fs::write(dir.join(f), "").unwrap();
        }
        let found = stockfish_in(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(found.len(), 1);
        assert!(found[0].ends_with("stockfish-windows-x86-64-avx2.exe"));
    }

    #[test]
    #[cfg(windows)]
    fn sign_ins_survive_in_the_credential_manager() {
        let (service, key) = ("local.patzer.app.test", format!("key-{}", std::process::id()));
        assert_eq!(read_secret(service, &key), None);
        write_secret(service, &key, "lip_tést").unwrap();
        assert_eq!(read_secret(service, &key).as_deref(), Some("lip_tést"));
        delete_secret(service, &key);
        assert_eq!(read_secret(service, &key), None);
    }
}
