# Patzer manual

What every screen does. For a short tour with pictures, see the [README](../README.md).

The app is the same on Mac, Windows and Linux. Where a shortcut says `Cmd`, press `Ctrl` on Windows and Linux.

## Stockfish

At every start Patzer checks whether Stockfish is there and works. If not, a bar appears at the top of the window. **Install Stockfish** downloads the official version from GitHub, compares its checksum, and puts it into Patzer's data folder. It needs no password and changes nothing else on your computer. **Cancel** stops the download.

If you already have Stockfish, Patzer uses it. It looks in the usual places of Homebrew, winget and Linux packages and in your `PATH`; on Windows also next to `Patzer.exe`. Without Stockfish you can still play on Lichess, solve puzzles and watch games.

## Updates

Patzer looks for a new version at the start and every six hours. If there is one, a bar appears at the top of the window, but never during a live game.

- **What's new** lists every change since the version you have.
- **Update now** downloads the new version from GitHub, compares its checksum, tries it, and puts it in the place of the old one. You can keep using Patzer. **Restart now** starts the new version; otherwise it starts the next time you open the app.
- **Later** hides the bar until the next start. **Skip this version**, in the panel, hides it until the version after that.

Click the version at the bottom of the sidebar to look for updates yourself or to turn off **Look for updates automatically**. On a Mac, **Check for Updates…** is also in the Patzer menu. Your games and training are kept.

After an update, macOS can ask once whether Patzer may use its Lichess sign-in in the Keychain. Choose **Always Allow**.

If Patzer may not change the folder it is in, it says so. On a Mac, drag it into Applications and start it from there. Versions before 0.9.0 can't update themselves: install the new version by hand once.

## Use it

1. **Sign in to Lichess** to see your own games under **Games**. To review anyone else, pick Lichess or chess.com there, type a username and press Enter. chess.com needs no sign-in; Lichess only sends games to signed-in apps.
2. Click a game. Stockfish analyses every position (one engine per CPU core, about 30 seconds for a 50-move game; results are cached).
3. Review:
   - `←` / `→` step through moves, `↑` / `↓` jump to start / end
   - `N` jumps to your next mistake
   - `B` plays out the engine's better line, `Esc` returns
   - `T` lets you try again on a mistake: find a better move, `H` for a hint, then play on for eight moves against Stockfish
   - `F` flips the board
   - Click the evaluation graph or any move in the list to jump there
   - The bars under the graph show how long each move took: yours up, your opponent's down. The summary says how many of your mistakes you played fast or with little time left. Needs a game with clock times.
   - The summary lists the **key moments**, up to five moves that decided the game. Click one to see it.
   - **Play on from here** continues the position against Stockfish

**New games are reviewed by themselves.** The app looks for them when it starts, after each game on Lichess and every ten minutes, reviews them in the background and lists them on Home. The first time it takes your latest three. It uses half of the computer and waits while you play. Turn it off with the switch under **Games** or **Insights**. For chess.com, press **This is me** on your name first.

**PGN files:** drop one on the window, or press **Open a PGN file** under Games. Up to 1000 games are listed. Variants and games from another start position are left out. If your name is in a game, its mistakes become exercises; Insights leaves these games out.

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

## Openings of a player

Look up a name under **Games** and press **Openings**, or press **Check openings** on a profile under Community. It reads the player's last 200 games:

- Their moves, step by step, with the number of games and the score. Click a move to go on, or open the position on the analysis board.
- **Weak spot:** the line where they score clearly less than usual. It only shows up when there are enough games to tell.
- Their openings, and how they lose (time, checkmate, resignation).

It works for your own games too. Lichess players need a Lichess sign-in, chess.com players don't. During a live game it is switched off.

## Play on Lichess

1. Click **Sign in to play**. Lichess opens in your browser; sign in there and allow the app. The app never sees your password: it gets a key that can only play games and send or answer challenges. The key is kept in the macOS Keychain, on Windows in the Credential Manager, on Linux in the password store of the desktop. If there is none, it is a file in the data folder that only you can read. **Sign out** (Accounts) revokes it.
2. Click **Play on Lichess**, pick an opponent and a time, then start:
   - **Random opponent**: 10 minutes or longer only (Lichess rule for apps).
   - **Computer**: Lichess's own engine, level 1 to 8, Blitz allowed, always casual.
   - **Friend**: challenge a Lichess username, Blitz allowed. Challenges sent to you show up with Accept / Decline.
3. Click a piece, then a highlighted square. Resign, abort and draw offers need a second click to confirm. **← →** look back through the moves and **↑ ↓** jump to the start and back to the game. The clocks keep running, and nothing can be moved until you are back (**Esc**, **↓** or **Back to the game**).
4. When the game ends, **Review this game** runs the normal review.

Lichess forbids engine help during a game, so Stockfish never runs while you play.

In a game you have chat, takebacks, draw claims, berserk in arenas, premoves (Esc cancels), sounds and rematch. You can also play Chess960 against the computer or a friend, and correspondence games (days per move). All your ongoing games are listed in the lobby.

## Puzzles

Puzzles come from Lichess (Puzzles in the sidebar, or the daily puzzle on Home). Signed in, they count on your Lichess puzzle rating exactly as on lichess.org:
- The first wrong move counts as a miss right away.
- A hint makes the puzzle unrated.
- Show solution counts as a miss.
- The Rated switch turns rating off.
- Replays of puzzles you already played never change your rating.

The panel has three tabs:
- **Your weak spots:** themes picked from the mistakes in your reviewed games.
- **Train:** every theme and opening, five difficulties, and the next puzzles already loaded.
- **Dashboard:** strengths and weak themes over 7/30/90 days, plus "Retry your mistakes".
- **History:** your recent puzzles; click one to play it again.

Storm, Streak and Racer can't be sent through the Lichess API.

## Training

Training (sidebar) works on your own games. Your connected Lichess accounts count as you. For chess.com, look up your name under **Games** and press **This is me**. Home shows what is waiting today.

- **My mistakes:** reviewing a game of yours saves its worst mistakes (up to 5) as exercises. Find a better move; other moves that are as good count too. Each one comes back after 1, 3, 7 and 21 days. A miss, a hint (`H`) or showing the answer brings it back the next day.
- **Safe or blunder:** two moves in a position from your reviewed games, and one of them loses. Pick one (`1` / `2`, or play it on the board), then step through what happens (`→`). Blunders of your opponents are used too. Right answers come back later and later, wrong ones the next day.
- **Won games:** positions where your winning chance was 85% or more, but you lost or drew. Play them out against Stockfish at full strength. Checkmate, or 12 moves that keep you clearly winning, count as won. Below 60% the win is gone, and you see which reply took it away. Taking a move back is fine for practice, but the position then stays on the list.
- **Openings:** save lines from the analysis board (**Save this line to your openings**) or paste a PGN, where every variation becomes a line. The app plays the other side. Reviews then say where the game left your lines. **Find gaps** lists common replies you have no answer to, counted from Lichess games of players around your rating. **Add an answer** saves the reply Stockfish recommends. It needs a Lichess sign-in.
- **Insights:** accuracy per game and per phase, your rating, results with White and with Black, the kinds of mistakes you make, and results per opening, for a time you choose. **Review my last 20 games** fills it in the background, about half a minute per game. It pauses while you play on Lichess.

## Today's 10 minutes

The card on Home makes one session from what is waiting: up to 5 of your mistakes, 5 safe-or-blunder positions, 3 opening lines, 1 won game, and 5 puzzles on your weakest theme. A bar at the top shows the step you are on. **Next step** moves on, **Skip** leaves a step out, **Show** brings you back to it.

## Have I had this before?

**In your games** on a review or on the analysis board lists your games that reached the position, by any order of moves, with what was played from there and your score. It searches the games Patzer has seen: your recent ones, reviewed ones, offline games and your games in PGN files. **Fetch my last 200 games** adds older ones from Lichess and chess.com.

## Play offline

Play Stockfish on your own computer: no account, no internet, no clock. Eight strengths, from half-random moves to full strength. Take moves back, start from any position, and review the game afterwards. An unfinished game is kept when you close the app.

- **Players like you:** the opponent picks each opening move as often as players around your Lichess rating play it. Once fewer than 30 games go on from a position, Stockfish takes over at the strength you chose. It needs a Lichess sign-in and the normal start position.
- **Blindfold:** under **You see**, choose only your own pieces, or none. Type moves (`Nf3`, `exd5`, `o-o`) and press Enter. **Peek** shows the board; the app counts how often.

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
6. **Openings**: twelve openings, six for each colour. Watch the line with a reason for every move, play it from memory, then answer what happens when the opponent plays something else. **Save to my openings** puts the line and its answers under Training.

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

Nine boards and piece sets: Night Hall, Walnut Club, Pixel Arcade, Handheld, Dungeon, Swiss, Bauhaus, Marble Atelier and Ink and Paper. There is also a dark or light window theme, and settings for moving pieces (drag, click or both), legal-move dots, coordinates and move sounds.

**Your own skin:** in Appearance, drop pictures on Board and Pieces, or use Choose files.
- Board: one picture of the whole board, or two square pictures with "light" and "dark" in their names.
- Pieces: files or a folder named like `wK.png`, `bN.svg`, `white-king.png` or `black_knight.png`.
- Missing pieces use Night Hall's. Small PNGs (128 px wide or less) are drawn with sharp pixels.
- Saved skins are copied to `skins/` in the data folder.

## Data

Saved in `~/Library/Application Support/Patzer/`, on Windows in `%APPDATA%\Patzer\`, on Linux in `~/.local/share/Patzer/` (account names, play settings, cached analyses, and your training in `mistakes.json`, `drills.json`, `library.json`, `openings.json`, `insights.json`, `offline.json` and `fresh.json`). Delete that folder to reset. The Lichess sign-ins are in the Keychain (Windows: Credential Manager, Linux: password store) under `local.patzer.app.lichess`.

Set `PATZER_DATA_DIR=/some/folder` to use another data folder (for testing). In that mode the Lichess key is stored as a file in that folder instead of the password store.
