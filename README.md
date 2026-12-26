# Chess Review

A free, native macOS app (Rust + GPUI) that reviews your chess.com and Lichess games move by move with Stockfish, and lets you play live games on Lichess.

## Run it

```bash
brew install stockfish        # once, if not installed
./scripts/bundle.sh           # builds dist/Chess Review.app
open "dist/Chess Review.app"
```

Drag `dist/Chess Review.app` into `/Applications` to keep it.

## Use it

1. **Sign in to Lichess** to see your own games under **Games**. To review anyone else, pick Lichess or chess.com there, type a username and press Enter. chess.com needs no sign-in; Lichess only sends games to signed-in apps.
2. Click a game. Stockfish analyses every position (one engine per CPU core, about 30 seconds for a 50-move game; results are cached).
3. Review:
   - `←` / `→` step through moves, `↑` / `↓` jump to start / end
   - `N` jumps to your next mistake
   - `B` plays out the engine's better line, `Esc` returns
   - `F` flips the board
   - Click the evaluation graph or any move in the list to jump there
   - The bars under the graph show how long each move took: yours up, your opponent's down. The summary says how many of your mistakes you played fast or with little time left. Needs a game with clock times.
   - **Play on from here** continues the position against Stockfish

## Move grades

Grades come from how much winning chance (0–100%) a move gave away compared with Stockfish's best move:

| Grade | Lost winning chance |
|---|---|
| Best | none |
| Excellent | under 2% |
| Good | under 5% |
| Inaccuracy | 5–10% |
| Mistake | 10–20% |
| Blunder | 20% or more |

Plus: **Brilliant** (a sound piece sacrifice), **Great** (the only good move), **Miss** (didn't punish the opponent's mistake), **Book** (normal opening move).
Accuracy uses the published Lichess formula, so numbers are close to chess.com's but not identical.

## Coach text

Explanations are written by rules, not AI: the app plays out Stockfish's lines and checks what happens. It names:

- pieces left without a defender, or moved onto an attacked square
- a piece that stopped guarding another when it moved away
- forks (one move attacking two pieces)
- checkmates allowed or missed
- the material won or lost, only when the evaluation agrees
- opening habits: early queen moves, giving up castling, undeveloped pieces

When none of these apply, it says what the opponent's best answer attacks and what the better move would have done.

## Accounts

You can connect several Lichess accounts. They are listed at the bottom left, and the one marked **Active** plays your games, solves your puzzles and fills your game list.

- Click another account there, or under **Playing as** on the Play screen, to make it active. You can't switch during a running game.
- **Add or manage accounts** adds one or signs one out. Lichess connects the account your browser is signed in to, so switch to the other account on lichess.org first.
- Challenges and game starts arrive for the active account only.

## Play on Lichess

1. Click **Sign in to play**. Lichess opens in your browser; sign in there and allow the app. The app never sees your password: it gets a key that can only play games and send or answer challenges. The key is kept in the macOS Keychain. **Sign out** (Accounts) revokes it.
2. Click **Play on Lichess**, pick an opponent and a time, then start:
   - **Random opponent**: 10 minutes or longer only (Lichess rule for apps).
   - **Computer**: Lichess's own engine, level 1 to 8, Blitz allowed, always casual.
   - **Friend**: challenge a Lichess username, Blitz allowed. Challenges sent to you show up with Accept / Decline.
3. Click a piece, then a highlighted square. Resign, abort and draw offers need a second click to confirm.
4. When the game ends, **Review this game** runs the normal review.

Lichess forbids engine help during a game, so Stockfish never runs while you play. Not supported yet: drag-and-drop, premoves, chat, takebacks, correspondence games and variants.

In a game you have chat, takebacks, draw claims, berserk in arenas, premoves (Esc cancels), sounds and rematch. You can also play Chess960 against the computer or a friend, and correspondence games (days per move). All your ongoing games are listed in the lobby.

## Puzzles

Puzzles come from Lichess (Puzzles in the sidebar, or the daily puzzle on Home). Signed in, they count on your Lichess puzzle rating exactly as on lichess.org:
- The first wrong move counts as a miss right away.
- A hint makes the puzzle unrated.
- Show solution counts as a miss.
- The Rated switch turns rating off.
- Replays of puzzles you already played never change your rating.

The panel has three tabs:
- **Train:** every theme and opening, five difficulties, and the next puzzles already loaded.
- **Dashboard:** strengths and weak themes over 7/30/90 days, plus "Retry your mistakes".
- **History:** your recent puzzles; click one to play it again.

Storm, Streak and Racer can't be sent through the Lichess API.

## Training

Training (sidebar) works on your own games. Your connected Lichess accounts count as you. For chess.com, look up your name under **Games** and press **This is me**. Home shows what is waiting today.

- **My mistakes:** reviewing a game of yours saves its worst mistakes (up to 5) as exercises. Find a better move; other moves that are as good count too. Each one comes back after 1, 3, 7 and 21 days. A miss, a hint (`H`) or showing the answer brings it back the next day.
- **Openings:** save lines from the analysis board (**Save this line to your openings**) or paste a PGN, where every variation becomes a line. The app plays the other side. Reviews then say where the game left your lines.
- **Insights:** accuracy per game and per phase, the kinds of mistakes you make, and results per opening. **Review my last 20 games** fills it in the background, about half a minute per game. It pauses while you play on Lichess.

## Play offline

Play Stockfish on this Mac: no account, no internet, no clock. Eight strengths, from half-random moves to full strength. Take moves back, start from any position, and review the game afterwards. An unfinished game is kept when you close the app.

## Learn

Learn (sidebar, or the tile on Home) has short lessons and drills, in the order most coaches recommend:

1. **Coordinates** (start here):
   - *Find the square*: a square name is shown, click it.
   - *Name the square*: a square is highlighted, type its name (`e4`) or pick one of 4 choices.
   - Play as White, Black or random; questions from the whole board, ranks 1–4, ranks 5–8 or the centre; labels on or off.
   - 30-second rounds keep your best score and the average of your last 10. Stopping a round by hand doesn't count.
2. **Board vision**: light or dark square by name (`L` / `D`), and knight routes in the fewest jumps.
3. **Basic checkmates**: queen, two rooks, rook and two bishops against a lone king. Stockfish defends.
4. **Tactic motifs**: fork, pin, skewer, discovered attack, back-rank mate, hanging piece. Each opens Lichess puzzles on that theme.
5. **Essential endgames**: key squares, opposition, the rule of the square, defending king and pawn, Lucena and Philidor. Stockfish plays the other side.

Lessons earn up to three stars by move count; each hint (`H`) costs a star. `Esc` goes back. Lessons need Stockfish; the drills don't.

## Analysis

The analysis board (sidebar, or "Analysis board" on a review):
- Free moves with variations, and FEN/PGN paste and copy.
- Local Stockfish with arrows, and Lichess cloud eval.
- The opening explorer: Masters, Lichess and your own games. The Lichess and personal explorers need a Lichess sign-in.
- The endgame tablebase for 7 pieces or fewer.
- Your studies: open chapters, or add the current analysis as a chapter.

## Watch, Community, Tournaments

- **Watch:** Lichess TV channels, any game by link or username, live broadcasts of real tournaments (round grids, every game), and live streamers.
- **Community:**
  - Player profiles with a rating chart, activity, recent games (review them), and your score against them.
  - Follow, message and challenge players, and keep a private note on them. Lichess doesn't let apps read your inbox.
  - Teams (join, leave, members) and leaderboards.
- **Tournaments:**
  - Arena and Swiss events with standings. Join, withdraw and pause.
  - Your games open on the Play screen by themselves.
  - Apps may only play rapid and classical tournament games.

Sign-ins made before these features lack their permissions: Home shows "Sign in to Lichess again".

## Appearance

Four window themes change the whole app: Classic, Pixel arcade (pixel fonts, icons, badges and a knight mascot), Analog scoresheet and Minimal Swiss. Picking one also picks its matching board, which you can still change. The pixel fonts (Silkscreen, Departure Mono, SIL Open Font License) are in `assets/fonts`.

**On any board:** right-click and drag to draw an arrow (knight jumps bend), right-click a square to mark it. Hold Shift (green), Option (blue) or Command (yellow) for other colours; the same arrow again removes it, a left click clears them all. Pieces slide to their new square (turn off with Animate moves).

**Mid-game:** the **Board & pieces** button in the title bar (review, play, analysis, puzzles, watch) changes the board and the pieces separately without leaving the game, so any board can carry any piece set.

Eight boards and piece sets: Night Hall, Walnut Club, Pixel Arcade, Handheld, Dungeon, Bauhaus, Marble Atelier and Ink and Paper. There is also a dark or light window theme, and settings for moving pieces (drag, click or both), legal-move dots and coordinates.

**Your own skin:** in Appearance, drop pictures on Board and Pieces, or use Choose files.
- Board: one picture of the whole board, or two square pictures with "light" and "dark" in their names.
- Pieces: files or a folder named like `wK.png`, `bN.svg`, `white-king.png` or `black_knight.png`.
- Missing pieces use Night Hall's. Small PNGs (128 px wide or less) are drawn with sharp pixels.
- Saved skins are copied to `skins/` in the data folder.

## Data

Saved in `~/Library/Application Support/ChessAnalyzer/` (account names, play settings, cached analyses, and your training in `mistakes.json`, `openings.json`, `insights.json` and `offline.json`). Delete that folder to reset. The Lichess sign-ins are in the Keychain under `local.chessreview.app.lichess`.

Set `CHESS_REVIEW_DATA_DIR=/some/folder` to use another data folder (for testing). In that mode the Lichess key is stored as a file in that folder instead of the Keychain.

## Develop

```bash
cargo test
cargo run
./scripts/dev.sh   # runs the app, rebuilds and restarts it on every save
```

`dev.sh` uses its own data folder (`ChessAnalyzer-dev`), so sign in to Lichess once there if you need it.

## Versions and releases

`CHANGELOG.md` lists what changed in each version. Its top entry, `Cargo.toml` and `Cargo.lock` must have the same version (check with `.github/scripts/check-version.sh`; `cargo check` updates the lock file).

`publish` is the main branch. GitHub Actions tests every push and pull request to it. After a push it also builds the app, and if the version has no release yet, it creates one under **Releases**: the changelog entries since the last release, and `Chess-Review-<version>-macos-arm64.zip` to download. To publish a new version, add an entry on top of `CHANGELOG.md`, set the same version in `Cargo.toml`, and push.

That build is not notarized: on another Mac, right-click the app and pick **Open** the first time, or allow it in System Settings → Privacy & Security.

## Notarized build

`./scripts/release.sh` builds `dist/Chess-Review-<version>.dmg`, signed and notarized by Apple, so other Macs open it without a warning. The version comes from `Cargo.toml`.

One-time setup:

1. Join the [Apple Developer Program](https://developer.apple.com/programs/) (paid, yearly). A free "Personal Team" can't sign apps for other people's Macs.
2. In Xcode → Settings → Accounts → your team → **Manage Certificates**, click **+** and pick **Developer ID Application**.
3. Create an app-specific password at [account.apple.com](https://account.apple.com), then save the notary login in the Keychain (it asks for the password):

```bash
xcrun notarytool store-credentials chess-review --apple-id YOUR_APPLE_ID --team-id YOUR_TEAM_ID
```

The app is built for Apple silicon. Players need Stockfish from Homebrew: it is not part of the app.

The icon is `assets/icon/AppIcon.icon`. Edit it in Icon Composer, then run `./scripts/icon.sh`.
