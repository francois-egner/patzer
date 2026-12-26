# Developing Patzer

Patzer is written in Rust with [GPUI](https://www.gpui.rs), the UI framework of the Zed editor. No web view, no Electron.

## Build and run

```bash
brew install stockfish        # once, if not installed
./scripts/bundle.sh           # builds dist/Patzer.app
open "dist/Patzer.app"
```

Drag `dist/Patzer.app` into `/Applications` to keep it.

## Develop

```bash
cargo test
cargo run
./scripts/dev.sh   # runs the app, rebuilds and restarts it on every save
```

`dev.sh` uses its own data folder (`Patzer-dev`), so sign in to Lichess once there if you need it.

## Versions and releases

[`CHANGELOG.md`](../CHANGELOG.md) lists what changed in each version. Its top entry, `Cargo.toml` and `Cargo.lock` must have the same version (check with `.github/scripts/check-version.sh`; `cargo check` updates the lock file).

`publish` is the main branch. GitHub Actions tests every push and pull request to it. After a push it also builds the app, and if the version has no release yet, it creates one under **Releases**: the changelog entries since the last release, and `Patzer-<version>-macos-arm64.zip` to download. To publish a new version, add an entry on top of `CHANGELOG.md`, set the same version in `Cargo.toml`, and push.

That build is not notarized: on another Mac, right-click the app and pick **Open** the first time, or allow it in System Settings → Privacy & Security.

## Notarized build

`./scripts/release.sh` builds `dist/Patzer-<version>.dmg`, signed and notarized by Apple, so other Macs open it without a warning. The version comes from `Cargo.toml`.

One-time setup:

1. Join the [Apple Developer Program](https://developer.apple.com/programs/) (paid, yearly). A free "Personal Team" can't sign apps for other people's Macs.
2. In Xcode → Settings → Accounts → your team → **Manage Certificates**, click **+** and pick **Developer ID Application**.
3. Create an app-specific password at [account.apple.com](https://account.apple.com), then save the notary login in the Keychain (it asks for the password):

```bash
xcrun notarytool store-credentials patzer --apple-id YOUR_APPLE_ID --team-id YOUR_TEAM_ID
```

The app is built for Apple silicon. Players need Stockfish from Homebrew: it is not part of the app.

The icon is `assets/icon/AppIcon.icon`. Edit it in Icon Composer, then run `./scripts/icon.sh`.
