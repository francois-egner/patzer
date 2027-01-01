# Developing Patzer

Patzer is written in Rust with [GPUI](https://www.gpui.rs), the UI framework of the Zed editor. No web view, no Electron.

## Build and run

```bash
brew install stockfish        # once, if not installed
./scripts/bundle.sh           # builds dist/Patzer.app
./scripts/dmg.sh              # packs it into dist/Patzer-<version>-macos-arm64.dmg
open "dist/Patzer.app"
```

Drag `dist/Patzer.app` into `/Applications` to keep it.

On Windows you need [Rust](https://rustup.rs) with the Visual Studio C++ build tools and a Windows SDK (its `fxc.exe` compiles the shaders):

```powershell
winget install Stockfish.Stockfish   # once, if not installed
./scripts/bundle.ps1                 # builds dist\Patzer\Patzer.exe
```

On Linux (names for Ubuntu and Debian):

```bash
sudo apt install clang mold pkg-config libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
  libx11-xcb-dev libxcb1-dev libfontconfig-dev libfreetype-dev
./scripts/bundle-linux.sh            # builds dist/Patzer-<version>-linux-<arch>.tar.gz
```

Everything that differs between the systems is in `src/os.rs`: fonts, shortcuts, how sounds are played, sign-in storage and where Stockfish is. The window buttons for Windows and Linux are in `src/ui.rs`.

Problems of the window system and the graphics driver are printed to the terminal. If the window stays empty on Ubuntu 22.04 without a graphics card (virtual machines, `xvfb`), the software Vulkan driver is the cause. Start the app with OpenGL instead: `VK_ICD_FILENAMES=/none patzer`.

## Stockfish installation

`src/setup.rs` checks Stockfish and installs it, `src/ui_setup.rs` is the bar in the window. The version, sizes and checksums of the downloads are at the top of `src/setup.rs`; take them from the [Stockfish releases](https://github.com/official-stockfish/Stockfish/releases). To try the real download: `cargo test installs_the_real_stockfish -- --ignored`.

## Updates

`src/update.rs` looks for new versions and installs them, `src/ui_update.rs` is the bar and the panel. It reads the GitHub releases: the version is the tag, the changes come from the changelog entries at the start of the notes, and the file must be named `Patzer-<version>-macos-arm64.dmg`, `-windows-x64.zip` or `-linux-x64.tar.gz`. Keep these names and the form of `CHANGELOG.md`, or installed apps stop finding updates.

The download is compared with the SHA-256 checksum GitHub gives for it. Then the new program runs once with `--version`; only if it answers with the right version does it replace the old one. CI tests this with the finished package on all three systems.

Builds made with `cargo run` don't look for updates by themselves. To try the whole thing, set `PATZER_RELEASES_URL` to a file in the form of the [releases API](https://docs.github.com/en/rest/releases/releases#list-releases) (debug builds only). Only a packaged app can replace itself.

## Piece art

The painted sets are in `assets/gfx/skins`. `scripts/gfx_cut.py … --pieces` cuts a generated sheet and gives each piece the height it has in the standard Lichess sets (king 85 % of the square, pawn 68 %). A test checks every set.

## Develop

```bash
cargo test
cargo run
./scripts/dev.sh   # runs the app, rebuilds and restarts it on every save
```

`dev.sh` uses its own data folder (`Patzer-dev`), so sign in to Lichess once there if you need it.

## Versions and releases

[`CHANGELOG.md`](../CHANGELOG.md) lists what changed in each version. Its top entry, `Cargo.toml` and `Cargo.lock` must have the same version (check with `.github/scripts/check-version.sh`; `cargo check` updates the lock file).

`publish` is the main branch. GitHub Actions tests every push and pull request to it on macOS, Windows and Linux. After a push it also builds the app, and if the version has no release yet, it creates one under **Releases**: the changelog entries since the last release, and `Patzer-<version>-macos-arm64.dmg`, `Patzer-<version>-windows-x64.zip` and `Patzer-<version>-linux-x64.tar.gz` to download. To publish a new version, add an entry on top of `CHANGELOG.md`, set the same version in `Cargo.toml`, and push.

The Mac build is not notarized: on another Mac, right-click the app and pick **Open** the first time, or allow it in System Settings → Privacy & Security.

## Notarized build

`./scripts/release.sh` builds `dist/Patzer-<version>.dmg`, signed and notarized by Apple, so other Macs open it without a warning. The version comes from `Cargo.toml`.

One-time setup:

1. Join the [Apple Developer Program](https://developer.apple.com/programs/) (paid, yearly). A free "Personal Team" can't sign apps for other people's Macs.
2. In Xcode → Settings → Accounts → your team → **Manage Certificates**, click **+** and pick **Developer ID Application**.
3. Create an app-specific password at [account.apple.com](https://account.apple.com), then save the notary login in the Keychain (it asks for the password):

```bash
xcrun notarytool store-credentials patzer --apple-id YOUR_APPLE_ID --team-id YOUR_TEAM_ID
```

The Mac app is built for Apple silicon. Stockfish is not part of the app; Patzer offers to install it.

The icon is `assets/icon/AppIcon.icon`. Edit it in Icon Composer, then run `./scripts/icon.sh`.

## Sounds

`assets/sounds` is made by `python3 scripts/make_sounds.py` (needs numpy). Change the script, run it, build.
