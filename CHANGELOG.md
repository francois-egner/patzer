# Changelog

## [0.9.0] - 2027-01-01

### Added
- Patzer tells you when there is a new version: a bar at the top says how much is new, and "What's new" lists every change since the version you have.
- "Update now" downloads the new version, checks it and installs it while you keep using the app. Restart when it suits you. During a live game the bar stays away.
- The version at the bottom of the sidebar opens the same panel. There you can look for updates yourself, skip a version or turn the automatic check off. On a Mac it is also in the Patzer menu.

## [0.8.0] - 2026-12-26

### Modified
- The Mac download is a disk image (`.dmg`) instead of a zip: open it and drag Patzer onto Applications.

## [0.7.0] - 2026-12-26

### Added
- Live games: the arrow keys look back through the moves (← → one move, ↑ ↓ start and back), while the clocks keep running.
- Today's 10 minutes: one button on Home takes you through your waiting mistakes, safe-or-blunder positions, opening lines, a won game and five puzzles.
- Puzzles, "Your weak spots": themes picked from the mistakes in your reviewed games, such as forks or hanging pieces.
- "In your games", on a review and on the analysis board: every game of yours that reached the position, what was played there and how it went.
- Play offline, "Players like you": the opponent opens with the moves players of your rating really play, then Stockfish takes over. Also from Training, Openings with "Spar against real replies". Needs a Lichess sign-in.
- Play offline, blindfold practice: hide your opponent's pieces or all of them, type your moves and peek when you lose track.

## [0.6.0] - 2026-12-26

### Added
- Training, Safe or blunder: two moves in a position from your own games, and one of them loses. Pick the safe one, then see why the other one fails.
- Training, Won games: positions where you were clearly winning but did not win. Play them out against Stockfish at full strength until you do. The review of such a game has a "Win it now" button.
- Openings of any player: look somebody up under Games and press "Openings". It shows what they play in their last 200 games, how they score with it, how they lose, and the line they do worst in. It is switched off while you play a live game.
- Training, Openings, "Find gaps": lists the common replies your saved lines have no answer to, from what players of your strength play on Lichess. One click adds Stockfish's answer.

### Modified
- New sounds: soft, felted pieces for moves and captures, and music-box notes for check and for the start and end of a game. They replace the system alert sounds and are the same on Mac, Windows and Linux.

### Fixed
- Signing in to Lichess works on Windows. It failed in 0.5.0.
- Looking up another Lichess player shows their games again when you are signed in.

## [0.5.0] - 2026-12-26

### Added
- Patzer checks at the start whether Stockfish is there and works. If not, a bar at the top has a button that downloads and installs it. No Homebrew, Terminal or password needed.
- Patzer for Windows 10 and 11: unzip the download and start Patzer.exe. Shortcuts use Ctrl, and Lichess sign-ins are kept in the Credential Manager.
- Patzer for Linux, on Wayland and X11: unpack the download and run `./install.sh`. Lichess sign-ins are kept in the password store of your desktop.

### Modified
- All nine piece sets have new proportions, like the standard Lichess pieces: wider bodies, shorter pawns, and kings and queens that are easier to tell apart. The six painted sets are drawn anew.

## [0.4.0] - 2026-12-26

### Added
- Your new games are reviewed by themselves: after a game on Lichess, when the app starts and every ten minutes. Home lists the results, and the mistakes are ready to practise. It uses half of the computer, waits while you play, and can be turned off under Games or Insights.
- "Try again" (`T`) on a mistake in a review: find a better move on the board, with a hint if you need one, then play on for eight moves against Stockfish. Moves that give too much away are taken back.
- Key moments: the summary of a review lists up to five moves that decided the game. Click one to see it.
- Learn, Openings: twelve openings, six for White and six for Black. Each one is explained move by move, then you play it from memory, then you find the answers when the opponent plays something else. Save one to your openings with one click.
- Insights: your rating as a curve, results with White and with Black, and a choice of 30 days, 3 months, 1 year or all time.
- Open PGN files: drop one on the window or press "Open a PGN file" under Games. Games of yours in it count for Training.
- Move sounds in reviews, puzzles, lessons, training and offline games. Appearance has a switch.

### Modified
- The summary of a review only lists the move grades that occur in the game. The move list appears with the first move.

### Fixed
- The title bar of a review no longer pushes the "Board & pieces" button out of the window.

## [0.3.0] - 2026-12-26

### Modified
- The app is now called Patzer (before: Chess Review). Settings, reviews, training and Lichess sign-ins are taken over on the first start. macOS may ask once whether Patzer may read the old sign-in: pick Always Allow. Delete the old "Chess Review" app yourself.

## [0.2.0] - 2026-12-26

### Added
- Training, My mistakes: the worst mistakes of your reviewed games become exercises that come back after 1, 3, 7 and 21 days. Home shows what is waiting today.
- Training, Openings: save lines from the analysis board or paste a PGN, drill them, and see in a review where the game left your lines.
- Training, Insights: accuracy per game and per phase, kinds of mistakes and results per opening. "Review my last 20 games" fills it in the background.
- Play offline: Stockfish at eight strengths, with take-back, from any position. "Play on from here" starts from a review or the analysis board.
- Reviews show how long each move took, and how many mistakes were played fast or with little time left.
- "This is me" marks a chess.com player as you, so those games count for Training.
- Painted icons, badges and mascots for the four window themes.

### Modified
- Switching boards is faster, pieces are bigger, and the window remembers its size.
- Lichess only sends games to signed-in apps now; the app says so instead of "No Lichess player with that username".

### Fixed
- Live games: a dropped connection reconnects instead of freezing, a move Lichess refused no longer stays on the board, and no engine runs beside a live game.
- Reviews: an older analysis no longer takes over the screen, even trades are no longer explained as lost pieces, and "Next mistake" follows your colour when the board is flipped.
- A stray `}` in a PGN no longer freezes the app.
- Puzzles and Learn: a failed download can no longer rate a replayed puzzle, and promotion lessons no longer fail winning positions.
- Watch, Community and Tournaments: no messages sent twice, and late answers no longer replace a newer choice.
- Long names, chat text and links stay inside their cards.

## [0.1.0] - 2026-12-25

### Added
- Review chess.com and Lichess games move by move with Stockfish: move grades, accuracy, coach text and an evaluation graph.
- Play on Lichess: random opponents, the computer and friends, with chat, takebacks, premoves, Chess960 and correspondence games.
- Lichess puzzles, lessons and drills, and an analysis board with opening explorer, endgame tablebase and studies.
- Lichess TV, broadcasts, player profiles, teams and tournaments.
- Several Lichess accounts, four window themes, eight boards and piece sets, and your own skins.
