//! Remembers usernames and settings, keeps the Lichess sign-in in the Keychain,
//! and caches finished engine analysis on disk.

use crate::engine::EngineLine;
use crate::games::Source;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Bump when analysis settings change so old cache files are ignored.
const CACHE_VERSION: u32 = 1;

/// Set to use another data folder (used for testing, so real data is never touched).
const DATA_DIR_ENV: &str = "PATZER_DATA_DIR";
/// Its name before the app was called Patzer.
const OLD_DATA_DIR_ENV: &str = "CHESS_REVIEW_DATA_DIR";

fn test_dir() -> Option<PathBuf> {
    std::env::var_os(DATA_DIR_ENV).or_else(|| std::env::var_os(OLD_DATA_DIR_ENV)).map(PathBuf::from)
}

fn support_dir() -> PathBuf {
    dirs::data_dir().unwrap_or_else(std::env::temp_dir)
}

pub fn data_dir() -> PathBuf {
    let dir = test_dir().unwrap_or_else(|| support_dir().join("Patzer"));
    let _ = std::fs::create_dir_all(dir.join("analysis"));
    dir
}

/// Takes over the data folder from when the app was called Chess Review. Call it before anything is read.
pub fn move_old_data() {
    if test_dir().is_none() {
        move_folder(&support_dir().join("ChessAnalyzer"), &support_dir().join("Patzer"));
    }
}

/// Renames `old` to `new`, unless `new` already holds something.
fn move_folder(old: &Path, new: &Path) {
    if !old.is_dir() {
        return;
    }
    // These only remove empty folders.
    let _ = std::fs::remove_dir(new.join("analysis"));
    let _ = std::fs::remove_dir(new);
    if !new.exists() {
        let _ = std::fs::rename(old, new);
    }
}

/// What the play screen was last set to.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaySettings {
    /// 0 random opponent, 1 computer, 2 friend.
    pub mode: u8,
    /// Index into the time-control list.
    pub time: usize,
    pub rated: bool,
    /// "random", "white" or "black".
    pub color: String,
    pub ai_level: u8,
    pub friend: String,
}

impl Default for PlaySettings {
    fn default() -> Self {
        PlaySettings { mode: 0, time: 0, rated: false, color: "random".into(), ai_level: 2, friend: String::new() }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// The chess.com player last looked up (the field name predates Lichess support).
    pub username: String,
    /// The active Lichess account.
    pub lichess_username: String,
    /// All connected Lichess accounts, in the order they were added.
    pub accounts: Vec<String>,
    /// The site last used to look up a player.
    pub tab: Source,
    pub play: PlaySettings,
    pub look: Look,
    /// Width and height the window was last left at.
    pub window: Option<(f32, f32)>,
    /// Small settings of the newer screens, by key (e.g. "puzzle.rated" = "false").
    #[serde(default)]
    pub prefs: std::collections::BTreeMap<String, String>,
}

impl Config {
    pub fn is_connected(&self, name: &str) -> bool {
        self.accounts.iter().any(|a| a.eq_ignore_ascii_case(name))
    }

    pub fn add_account(&mut self, name: &str) {
        if !self.is_connected(name) {
            self.accounts.push(name.to_string());
        }
    }

    /// Takes an account off the list. When it was the active one, the first that is left becomes active.
    pub fn remove_account(&mut self, name: &str) {
        self.accounts.retain(|a| !a.eq_ignore_ascii_case(name));
        if self.lichess_username.eq_ignore_ascii_case(name) {
            self.lichess_username = self.accounts.first().cloned().unwrap_or_default();
        }
    }
}

/// Board, pieces and window colours.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    /// Skin id: a built-in one ("night", "pixel", ...) or "custom:<folder>".
    pub skin: String,
    /// Skin id whose pieces are drawn on that board; empty means the board's own pieces.
    pub pieces: String,
    /// Pieces slide to their new square.
    pub animate: bool,
    /// "both", "drag" or "click".
    pub move_input: String,
    pub legal_dots: bool,
    pub coords: bool,
    pub light_theme: bool,
    /// Window theme: "classic", "pixel", "analog" or "swiss".
    pub app_theme: String,
    /// Puzzle difficulty sent to Lichess.
    pub puzzle_difficulty: String,
}

impl Default for Look {
    fn default() -> Self {
        Look {
            skin: "night".into(),
            pieces: String::new(),
            animate: true,
            move_input: "both".into(),
            legal_dots: true,
            coords: true,
            light_theme: false,
            app_theme: "classic".into(),
            puzzle_difficulty: "normal".into(),
        }
    }
}

pub fn load_config() -> Config {
    std::fs::read_to_string(data_dir().join("config.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<Config>(&s).ok())
        .unwrap_or_default()
}

pub fn save_config(cfg: &Config) {
    if let Ok(s) = serde_json::to_string(cfg) {
        let _ = std::fs::write(data_dir().join("config.json"), s);
    }
}

// ----- Lichess sign-ins, one key per account in the macOS Keychain -----

const KEYCHAIN_SERVICE: &str = "local.patzer.app.lichess";
/// Used while the app was called Chess Review.
const OLD_KEYCHAIN_SERVICE: &str = "local.chessreview.app.lichess";
/// Where the only sign-in was kept before several accounts were possible.
const OLD_KEY: &str = "lichess-token";

fn key_of(user: &str) -> String {
    let id: String = user.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-')).collect();
    format!("{OLD_KEY}-{id}")
}

/// With a test data folder, the keys live there instead of in the Keychain.
fn test_file(key: &str) -> Option<PathBuf> {
    test_dir().map(|_| data_dir().join(key))
}

fn keychain(service: &str, key: &str) -> Option<String> {
    let bytes = security_framework::passwords::get_generic_password(service, key).ok()?;
    String::from_utf8(bytes).ok()
}

fn read_key(key: &str) -> Option<String> {
    match test_file(key) {
        Some(f) => std::fs::read_to_string(f).ok(),
        None => keychain(KEYCHAIN_SERVICE, key).or_else(|| {
            // Take over a sign-in saved under the old name.
            let token = keychain(OLD_KEYCHAIN_SERVICE, key)?;
            if write_key(key, &token).is_ok() {
                let _ = security_framework::passwords::delete_generic_password(OLD_KEYCHAIN_SERVICE, key);
            }
            Some(token)
        }),
    }
    .filter(|t| !t.is_empty())
}

fn write_key(key: &str, token: &str) -> Result<(), String> {
    match test_file(key) {
        Some(f) => std::fs::write(f, token).map_err(|e| e.to_string()),
        None => security_framework::passwords::set_generic_password(KEYCHAIN_SERVICE, key, token.as_bytes())
            .map_err(|e| format!("Could not save the sign-in in the Keychain: {e}")),
    }
}

fn delete_key(key: &str) {
    match test_file(key) {
        Some(f) => {
            let _ = std::fs::remove_file(f);
        }
        None => {
            for service in [KEYCHAIN_SERVICE, OLD_KEYCHAIN_SERVICE] {
                let _ = security_framework::passwords::delete_generic_password(service, key);
            }
        }
    }
}

pub fn load_token(user: &str) -> Option<String> {
    read_key(&key_of(user))
}

pub fn save_token(user: &str, token: &str) -> Result<(), String> {
    write_key(&key_of(user), token)
}

pub fn delete_token(user: &str) {
    delete_key(&key_of(user))
}

/// Turns the single sign-in of older versions into the first connected account.
pub fn migrate_sign_in(cfg: &mut Config) {
    if !cfg.accounts.is_empty() || cfg.lichess_username.is_empty() {
        return;
    }
    let Some(token) = read_key(OLD_KEY) else { return };
    let user = cfg.lichess_username.clone();
    if save_token(&user, &token).is_ok() {
        cfg.add_account(&user);
        save_config(cfg);
        delete_key(OLD_KEY);
    }
}

/// Reads one of the app's own files ("mistakes.json"). A damaged file is kept aside, not overwritten.
pub fn load_json<T: serde::de::DeserializeOwned + Default>(name: &str) -> T {
    let path = data_dir().join(name);
    let Ok(s) = std::fs::read_to_string(&path) else { return T::default() };
    serde_json::from_str(&s).unwrap_or_else(|_| {
        let _ = std::fs::rename(&path, path.with_extension("damaged.json"));
        T::default()
    })
}

/// Writes one of the app's own files, in one step so a crash can't leave half of it.
pub fn save_json<T: Serialize>(name: &str, value: &T) {
    let path = data_dir().join(name);
    let tmp = path.with_extension("tmp");
    if let Ok(s) = serde_json::to_string(value) {
        if std::fs::write(&tmp, s).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

/// Seconds since 1970.
pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

#[derive(Serialize, Deserialize)]
struct CachedAnalysis {
    version: u32,
    positions: usize,
    lines: Vec<Vec<EngineLine>>,
}

fn cache_path(game_id: &str) -> PathBuf {
    let safe: String = game_id.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    data_dir().join("analysis").join(format!("{safe}.json"))
}

pub fn load_analysis(game_id: &str, positions: usize) -> Option<Vec<Vec<EngineLine>>> {
    let s = std::fs::read_to_string(cache_path(game_id)).ok()?;
    let c: CachedAnalysis = serde_json::from_str(&s).ok()?;
    (c.version == CACHE_VERSION && c.positions == positions).then_some(c.lines)
}

pub fn has_analysis(game_id: &str) -> bool {
    cache_path(game_id).exists()
}

pub fn save_analysis(game_id: &str, lines: &[Vec<EngineLine>]) {
    let c = CachedAnalysis { version: CACHE_VERSION, positions: lines.len(), lines: lines.to_vec() };
    if let Ok(s) = serde_json::to_string(&c) {
        let _ = std::fs::write(cache_path(game_id), s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_config_still_loads() {
        let cfg: Config = serde_json::from_str(r#"{"username":"TheWalkingFat"}"#).unwrap();
        assert_eq!(cfg.username, "TheWalkingFat");
        assert_eq!(cfg.lichess_username, "");
        assert_eq!(cfg.tab, Source::ChessCom);
        assert_eq!(cfg.play.color, "random");
        assert!(!cfg.play.rated);
        assert_eq!(cfg.look.skin, "night");
        assert!(cfg.look.legal_dots);
    }

    #[test]
    fn accounts_are_unique_and_removing_the_active_one_picks_the_next() {
        let mut cfg = Config { lichess_username: "Anna".into(), ..Config::default() };
        cfg.add_account("Anna");
        cfg.add_account("anna");
        cfg.add_account("Ben");
        assert_eq!(cfg.accounts, ["Anna", "Ben"]);
        assert!(cfg.is_connected("ANNA"));
        // Removing another account keeps the active one.
        cfg.remove_account("ben");
        assert_eq!(cfg.lichess_username, "Anna");
        cfg.add_account("Ben");
        cfg.remove_account("anna");
        assert_eq!(cfg.lichess_username, "Ben");
        cfg.remove_account("Ben");
        assert_eq!(cfg.lichess_username, "");
        assert!(cfg.accounts.is_empty());
    }

    #[test]
    fn the_old_data_folder_is_taken_over_once() {
        let root = std::env::temp_dir().join(format!("patzer-move-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (old, new) = (root.join("ChessAnalyzer"), root.join("Patzer"));
        move_folder(&old, &new);
        assert!(!new.exists(), "nothing to move");

        std::fs::create_dir_all(old.join("analysis")).unwrap();
        std::fs::write(old.join("config.json"), "old").unwrap();
        std::fs::write(old.join("analysis/a.json"), "a").unwrap();
        // An empty new folder doesn't stand in the way.
        std::fs::create_dir_all(new.join("analysis")).unwrap();
        move_folder(&old, &new);
        assert!(!old.exists());
        assert_eq!(std::fs::read_to_string(new.join("config.json")).unwrap(), "old");
        assert_eq!(std::fs::read_to_string(new.join("analysis/a.json")).unwrap(), "a");

        // A new folder in use is never replaced.
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("config.json"), "older").unwrap();
        move_folder(&old, &new);
        assert_eq!(std::fs::read_to_string(new.join("config.json")).unwrap(), "old");
        assert!(old.join("config.json").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn every_account_has_its_own_key() {
        assert_eq!(key_of("Anna_1"), key_of("anna_1"));
        assert_ne!(key_of("anna"), key_of("ben"));
        assert_ne!(key_of("anna"), OLD_KEY);
    }

    #[test]
    fn old_config_gets_classic_theme() {
        let cfg: Config = serde_json::from_str(r#"{"look":{"skin":"walnut","light_theme":true}}"#).unwrap();
        assert_eq!(cfg.look.app_theme, "classic");
        assert_eq!(cfg.look.skin, "walnut");
    }
}
