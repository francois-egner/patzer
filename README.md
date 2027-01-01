<div align="center">

<img src="docs/images/icon.png" width="128" alt="Patzer app icon: a knight in front of an evaluation graph">

# Patzer

**Find the move that lost your game, understand why, and don't play it again.**

A free, native app for Mac, Windows and Linux, for your chess.com and Lichess games.

[**Download for Mac, Windows or Linux**](https://github.com/francois-egner/patzer/releases/latest) · [Install](#install) · [Manual](docs/manual.md) · [What's new](CHANGELOG.md)

</div>

![Reviewing a game in Patzer: the board shows the move played and the better one, the coach explains the mistake](docs/images/review.webp)

*Patzer* is what German chess players call a blunder, and the person who keeps playing them. The app is for the second kind.

- **Unlimited reviews.** Stockfish runs on your own computer, so there is no daily limit and no subscription.
- **Reasons, not only numbers.** "Your rook on c5 was left without a defender, and Bxc5 takes it" says more than +6.3.
- **Your mistakes become exercises.** They come back until you stop making them.
- **chess.com and Lichess in one place.** Play live on Lichess from the same window.
- **A real desktop app.** For macOS, Windows and Linux, written in Rust, drawn on the GPU, no browser inside.

## See where the game turned

Pick a game and Patzer checks every move. You get accuracy for both players, a grade for each move from Brilliant to Blunder, and the evaluation as a graph. The summary lists the few moves that decided the game. Press `N` to jump to your next mistake and `B` to watch the better line on the board.

The bars under the graph show how long you thought about each move, so you see which mistakes came from playing too fast.

![The better line played out on the board after a mistake](docs/images/better-line.webp)

Or press `T` and find the better move yourself. Then play on against Stockfish and see whether you can hold what you found.

**You don't have to start any of this.** Finish a game on Lichess, and a minute later its review waits on Home. chess.com games are picked up too.

## Train on your own mistakes

Every review saves your worst moves as exercises. Find the better move, and the position returns after 1, 3, 7 and 21 days. Miss it, and it is back tomorrow. Other moves that are just as good count too.

![An exercise made from a mistake in an earlier game, solved, with the better line](docs/images/training.webp)

Two more exercises come from the same games:

- **Safe or blunder:** two moves that look fine, and one of them loses. Pick the safe one before you see why.
- **Won games:** positions you were winning and still did not win. Play them out against Stockfish until you do.

## Know what costs you points

Insights puts your reviewed games side by side: accuracy over time, opening, middlegame and endgame, the kinds of mistakes you make, your rating, and how you score with each colour and each opening. One button reviews your last 20 games in the background.

![Insights: accuracy per game, per phase, kinds of mistakes and results per opening](docs/images/insights.webp)

## Learn and remember your openings

Twelve openings are explained move by move, with the answers to what opponents play instead. Save one, add your own lines, or paste a PGN with all its variations. Patzer plays the other side and asks for your moves until you know them. Reviews then tell you where a game left your lines, and "Find gaps" lists the replies people really play that you have no answer to yet.

![An opening lesson: the opponent leaves the main line of the Italian Game, and the lesson explains the answer](docs/images/opening-lesson.webp)

![Drilling a saved opening line](docs/images/openings.webp)

## Prepare for an opponent

Look up any Lichess or chess.com player and press "Openings": what they play in their last 200 games, how they score with it, how they lose, and the line they do worst in.

## Ten minutes a day

One button on Home runs a short session from your own games: waiting mistakes, safe-or-blunder positions, opening lines, a won game and puzzles on your weak theme. And from any position you can ask which of your games were there before.

## Play, online or off

- **On Lichess:** random opponents, friends, the computer, and arena and Swiss tournaments, with chat, premoves and rematches.
- **Offline:** Stockfish in eight strengths, from half-random moves to full power. Or an opponent that opens like players of your rating, and blindfold practice with hidden pieces. No account, no internet, no clock. Start from any position, including the one you just lost.

![An offline game against Stockfish](docs/images/offline.webp)

## Learn the basics, solve puzzles

Drills for coordinates and board vision, basic checkmates, tactic motifs and the endgames you need first, with Stockfish defending. Lichess puzzles come with every theme and opening, and count on your Lichess puzzle rating.

<table>
<tr>
<td width="50%"><img src="docs/images/lesson.webp" alt="An endgame lesson: the Philidor position"></td>
<td width="50%"><img src="docs/images/puzzle.webp" alt="A Lichess puzzle"></td>
</tr>
</table>

There is more: PGN files you drop on the window, an analysis board with opening explorer and endgame tablebase, Lichess TV, live broadcasts, studies, teams and player profiles. The [manual](docs/manual.md) covers all of it.

## Make it yours

Four themes that change the whole app, light and dark, and nine boards and piece sets you can mix. Or drop in your own pictures.

![The same review in four themes: Classic, Pixel arcade, Analog scoresheet and Minimal Swiss](docs/images/themes.webp)

## Install

Reviews need Stockfish, a free chess engine. If it is missing, Patzer shows a bar at the top: click **Install Stockfish** and it downloads and sets up the official version (about 82 MB). Nothing else to install.

### Mac

You need Apple silicon (M1 or newer) and macOS 12 or later.

1. Download the `.dmg` from the [latest release](https://github.com/francois-egner/patzer/releases/latest), open it and drag **Patzer** onto Applications.
2. The first time, right-click the app and choose **Open**. If macOS still blocks it, allow it in System Settings → Privacy & Security. The app is not notarized by Apple yet.

### Windows

You need Windows 10 or 11, 64-bit.

1. Download the Windows zip from the [latest release](https://github.com/francois-egner/patzer/releases/latest), right-click it and choose **Extract All**.
2. Start **Patzer.exe** in the new folder. If SmartScreen stops it, choose **More info → Run anyway**. The app is not signed yet.

### Linux

You need a 64-bit Intel or AMD computer, Ubuntu 22.04 or a similarly recent distribution, and a graphics driver with Vulkan. It runs on Wayland and X11.

1. Download the `linux-x64.tar.gz` from the [latest release](https://github.com/francois-egner/patzer/releases/latest) and unpack it.
2. Run `./install.sh` in the new folder. Patzer is then in your app menu. `./install.sh --remove` removes it.

### Updates

Patzer tells you when there is a new version, shows what changed, and installs it with one click. From a version before 0.9.0, download the new one by hand once.

### First game

Click **Games**, pick chess.com, type your username and open a game. For Lichess games, sign in first.

## Your data, and fair play

- **It stays on your computer.** Reviews, exercises and statistics are files in your user folder. There is no Patzer account, no ads and no tracking.
- **It only talks to the chess sites.** Lichess and chess.com for games, puzzles, explorer and tablebase. The one exception is GitHub: Patzer looks there for a new version of itself, which you can turn off, and downloads it or Stockfish when you press the button. Your Lichess password is never seen by the app; the sign-in key is kept in the macOS Keychain, the Windows Credential Manager or the password store of your Linux desktop.
- **No help during games.** Stockfish never runs while you play a live game on Lichess.

## Build it yourself

```bash
./scripts/bundle.sh       # Mac: builds dist/Patzer.app
./scripts/bundle.ps1      # Windows: builds dist\Patzer\Patzer.exe
./scripts/bundle-linux.sh # Linux: builds dist/Patzer-<version>-linux-<arch>.tar.gz
```

Everything else is in [docs/development.md](docs/development.md). Patzer is not affiliated with Lichess or chess.com. The players in the pictures are made up.
