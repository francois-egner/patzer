---
description: "Keep CHANGELOG.md and the Cargo version in sync with app changes"
---

# Keep changelog and version in sync

Every change to the app itself (`src/`, `assets/`, `build.rs`, dependencies, `scripts/bundle.sh`) needs an entry in `CHANGELOG.md` and the same version in `Cargo.toml` and `Cargo.lock`. Skip it for tests, docs, CI and agent files only.

CI creates the GitHub release from this: a push to `publish` with a version that has no release yet publishes `vX.Y.Z` with every entry since the last release. A version that is already released creates nothing.

1. **Base version:** `git show origin/publish:Cargo.toml`.
2. **New version** (stays on `0.x.y`): only fixes → patch (`0.2.0` → `0.2.1`); anything added, modified or removed → minor (`0.2.1` → `0.3.0`).
3. **Same unpushed batch:** if the top entry already has that version, add bullets to it and set its date to today. Don't bump again.
4. **Entry**, newest first, only the sections that have bullets:

   ```markdown
   ## [X.Y.Z] - YYYY-MM-DD

   ### Added
   ### Modified
   ### Fixed
   ### Removed
   ```

   Bullets say what changes for the person using the app, not which files changed.
5. **Version:** set it in `Cargo.toml`, then run `cargo check` to update `Cargo.lock`.
6. **Check:** `.github/scripts/check-version.sh` must pass before the task is done.
