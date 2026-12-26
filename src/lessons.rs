//! Opening lessons: a main line with a reason for every move, and the best answer when the
//! opponent plays something else.

use shakmaty::san::San;
use shakmaty::{Chess, Color, Move, Position};

/// The opponent leaves the main line.
pub struct WhatIf {
    /// Moves of the main line on the board before it.
    pub after: usize,
    pub theirs: &'static str,
    pub answer: &'static str,
    pub why: &'static str,
}

pub struct Opening {
    pub id: &'static str,
    pub name: &'static str,
    pub side: Color,
    /// What you are trying to do, in one or two sentences.
    pub idea: &'static str,
    /// Moves of both sides, each with its reason.
    pub line: &'static [(&'static str, &'static str)],
    pub what_ifs: &'static [WhatIf],
}

const fn wi(after: usize, theirs: &'static str, answer: &'static str, why: &'static str) -> WhatIf {
    WhatIf { after, theirs, answer, why }
}

pub static OPENINGS: &[Opening] = &[
    Opening {
        id: "italian",
        name: "Italian Game",
        side: Color::White,
        idea: "Develop quickly, castle early and aim the bishop at f7, the weakest square in Black's camp. Later you push d4.",
        line: &[
            ("e4", "Takes space in the centre and opens lines for the queen and the bishop."),
            ("e5", "Black claims the same share of the centre."),
            ("Nf3", "Develops a knight and attacks the pawn on e5."),
            ("Nc6", "Defends e5 and develops a knight."),
            ("Bc4", "The Italian bishop: it looks at f7, which only the king protects."),
            ("Bc5", "Black does the same, looking at f2."),
            ("c3", "Prepares d4, so that you can take back with a pawn and keep a strong centre."),
            ("Nf6", "Develops and attacks your pawn on e4."),
            ("d3", "Guards e4 and opens the way for the bishop on c1. You play d4 later, when you are ready."),
            ("d6", "Supports e5 and lets the other bishop out."),
            ("O-O", "The king is safe, and the rook joins the game."),
            ("O-O", "Black's king is safe as well."),
            ("Re1", "The rook supports e4. Next come Nbd2, Nf1 and Ng3, and then d4."),
        ],
        what_ifs: &[
            wi(5, "Nf6", "d3", "The Two Knights Defense. d3 calmly protects e4, and you reach the same set-up as in the main line."),
            wi(5, "Nd4", "Nxd4", "A trap: taking on e5 runs into Qg5, which hits the knight and g2. Simply trade the knight. After exd4 you are ahead in development."),
            wi(3, "d6", "d4", "The Philidor Defense. Black's bishop on f8 is blocked now, so take more of the centre at once."),
            wi(3, "f6", "Nxe5", "f6 weakens the king. If Black takes the knight, Qh5+ wins back more than you gave."),
        ],
    },
    Opening {
        id: "ruy-lopez",
        name: "Ruy Lopez",
        side: Color::White,
        idea: "Put pressure on the knight that defends e5, castle, and build a centre with c3 and d4.",
        line: &[
            ("e4", "Takes space in the centre and opens lines for the queen and the bishop."),
            ("e5", "Black claims the same share of the centre."),
            ("Nf3", "Develops and attacks e5."),
            ("Nc6", "Defends e5."),
            ("Bb5", "Attacks the defender of e5. Black has to think about that pawn from now on."),
            ("a6", "Asks the bishop what it wants."),
            ("Ba4", "Keeps the pressure. Taking on c6 is possible, but gives up the bishop."),
            ("Nf6", "Attacks e4."),
            ("O-O", "Castles first. The pawn on e4 can be won back if Black takes it."),
            ("Be7", "Black prepares to castle."),
            ("Re1", "Protects e4, and now you really threaten to take on c6 and then e5."),
            ("b5", "Drives the bishop away from the knight."),
            ("Bb3", "From here the bishop looks at f7."),
            ("d6", "Protects e5 for good."),
            ("c3", "Prepares d4 and gives the bishop the square c2 to hide on."),
            ("O-O", "Black castles."),
            ("h3", "Stops Bg4, which would pin your knight and make d4 harder. Next is d4."),
        ],
        what_ifs: &[
            wi(5, "Nf6", "O-O", "The Berlin Defense. If Black takes on e4, Re1 or d4 wins the pawn back while you develop."),
            wi(5, "d6", "d4", "Black's knight is now pinned to the king, so opening the centre with d4 is strong."),
            wi(5, "Nd4", "Nxd4", "Trade it. After exd4 you castle, and Black's extra pawn move has not developed anything."),
            wi(9, "Nxe4", "d4", "The Open Defense. Don't hurry to take back: d4 opens the centre while Black's king is still there."),
        ],
    },
    Opening {
        id: "scotch",
        name: "Scotch Game",
        side: Color::White,
        idea: "Open the centre on move three and get free play for your pieces, without learning long theory.",
        line: &[
            ("e4", "Takes space in the centre and opens lines for the queen and the bishop."),
            ("e5", "Black claims the same share of the centre."),
            ("Nf3", "Develops and attacks e5."),
            ("Nc6", "Defends e5."),
            ("d4", "Opens the centre at once."),
            ("exd4", "Black takes, or e5 would fall."),
            ("Nxd4", "Takes back with a knight in the centre, and your bishops are free."),
            ("Nf6", "Attacks e4."),
            ("Nxc6", "Trades before Black gets comfortable."),
            ("bxc6", "Taking towards the centre is best. Taking with the d-pawn would lose the right to castle after a queen trade."),
            ("e5", "Pushes the knight away and takes space."),
            ("Qe7", "Pins the pawn to your king, so the knight can stay for now."),
            ("Qe2", "Protects e5 and breaks the pin. The knight has to move."),
            ("Nd5", "The best square for the knight."),
            ("c4", "Attacks the knight again and takes even more space."),
        ],
        what_ifs: &[
            wi(5, "Nxd4", "Nxd4", "Take back. After exd4 your queen comes to d4, where no knight can attack it."),
            wi(7, "Bc5", "Be3", "Protects the knight and sets a trap: Nxc6 next would uncover an attack on the bishop on c5."),
            wi(7, "Qh4", "Nc3", "The queen attacks e4 too early. Develop, and go for the queen with Nb5 or g3."),
            wi(7, "Nxd4", "Qxd4", "Your queen stands proudly in the centre, and Black has no knight left to chase it."),
        ],
    },
    Opening {
        id: "queens-gambit",
        name: "Queen's Gambit",
        side: Color::White,
        idea: "Offer the c-pawn to pull Black's pawn away from the centre. It is not a real sacrifice: you can win it back.",
        line: &[
            ("d4", "Takes the centre. This pawn is already protected by the queen."),
            ("d5", "Stops e4."),
            ("c4", "Attacks d5 from the side. If it goes away, you get the whole centre."),
            ("e6", "Supports d5, but locks in the bishop on c8."),
            ("Nc3", "A third look at d5."),
            ("Nf6", "Defends d5 again."),
            ("Bg5", "Pins the knight that guards d5."),
            ("Be7", "Breaks the pin."),
            ("e3", "Supports d4 and opens the way for the last bishop."),
            ("O-O", "Black's king is safe."),
            ("Nf3", "Develops, and you are nearly ready to castle."),
            ("h6", "Asks the bishop to decide."),
            ("Bh4", "Keeps the bishop and the pressure. Rc1, Bd3 and castling come next."),
        ],
        what_ifs: &[
            wi(3, "dxc4", "e3", "Accepted. e3 attacks the pawn with your bishop. If Black holds it with b5, a4 breaks that chain."),
            wi(3, "c6", "Nf3", "The Slav Defense. Develop calmly; your c-pawn is still not in danger."),
            wi(3, "Nf6", "cxd5", "Take now: when the knight takes back, you gain time with Nf3 and e4."),
            wi(3, "e5", "dxe5", "A gambit in return. Take the pawn, and after d4 play Nf3. Don't play e3 there: Bb4+ is strong."),
            wi(7, "Nbd7", "e3", "Careful: winning a pawn on d5 with your knight loses a piece to Nxd5 and Bb4+. Just develop."),
        ],
    },
    Opening {
        id: "london",
        name: "London System",
        side: Color::White,
        idea: "The same healthy set-up against almost everything: bishop to f4, a pawn triangle on d4, e3 and c3, then Ne5 or an attack on the king.",
        line: &[
            ("d4", "Takes the centre."),
            ("d5", "Stops e4."),
            ("Bf4", "The bishop comes out before e3 would lock it in. That is the point of the London."),
            ("Nf6", "A normal developing move."),
            ("e3", "Supports d4 and lets the other bishop out."),
            ("c5", "Attacks your centre."),
            ("c3", "Holds d4 with a second pawn. If Black takes, you take back towards the centre."),
            ("Nc6", "Adds pressure on d4."),
            ("Nd2", "Keeps the way open for the c-pawn and the queen, and prepares Ngf3 and e4."),
            ("e6", "Prepares to develop the bishop."),
            ("Ngf3", "Develops and looks at e5, the best square for this knight."),
            ("Bd6", "Offers to trade your good bishop."),
            ("Bg3", "Keep it. If Black takes, the h-file opens for your rook."),
            ("O-O", "Black castles."),
            ("Bd3", "Points at h7. Ne5 and f4 come next, with an attack on the king."),
        ],
        what_ifs: &[
            wi(3, "c5", "e3", "Protects d4 at once. After a trade on d4 you take with the e-pawn and get the half-open e-file."),
            wi(5, "Bf5", "c4", "Black's bishop has left b7. c4 followed by Qb3 attacks both d5 and b7."),
            wi(7, "Qb6", "Qb3", "Protects b2 and offers a queen trade that is good for you."),
            wi(3, "Bf5", "e3", "Black copies you. Keep building, then c4 hits the centre first."),
        ],
    },
    Opening {
        id: "vienna",
        name: "Vienna Game",
        side: Color::White,
        idea: "Protect e4 first and then attack the centre with f4, a safer version of the King's Gambit.",
        line: &[
            ("e4", "Takes space in the centre and opens lines for the queen and the bishop."),
            ("e5", "Black claims the same share of the centre."),
            ("Nc3", "Protects e4 and keeps the f-pawn free to move."),
            ("Nf6", "The most common answer."),
            ("f4", "Attacks e5. Taking on f4 is bad for Black here, as the next moves of the knight show."),
            ("d5", "The right reaction: strike back in the centre."),
            ("fxe5", "Takes the pawn and attacks the knight."),
            ("Nxe4", "The knight jumps into the centre."),
            ("Nf3", "Develops and stops Qh4+."),
            ("Be7", "Prepares to castle."),
            ("d4", "Supports e5, and your bishops are free."),
            ("O-O", "Black castles."),
            ("Bd3", "Attacks the strong knight and points at the king. You castle next."),
        ],
        what_ifs: &[
            wi(5, "exf4", "e5", "Now the knight has no good square and usually goes back to g8. You are far ahead."),
            wi(5, "d6", "Nf3", "Black holds e5. Develop and castle; the f-file will open for your rook."),
            wi(3, "Nc6", "Bc4", "Develop the bishop towards f7 first. f4 or d3 follows."),
            wi(5, "Nc6", "fxe5", "Take: after Nxe5 you push d4 and chase the knight while taking the centre."),
        ],
    },
    Opening {
        id: "caro-kann",
        name: "Caro-Kann Defense",
        side: Color::Black,
        idea: "Challenge e4 with d5, supported by a pawn, and bring the light bishop out before you play e6. Solid and easy to learn.",
        line: &[
            ("e4", "White takes the centre."),
            ("c6", "Prepares d5. The bishop on c8 stays free, unlike in the French Defense."),
            ("d4", "White takes the whole centre."),
            ("d5", "Attacks e4 with a protected pawn."),
            ("Nc3", "Protects e4."),
            ("dxe4", "Trades the pawn, so White's centre is only half as big."),
            ("Nxe4", "White takes back."),
            ("Bf5", "The bishop comes out with an attack on the knight."),
            ("Ng3", "The knight moves away and attacks the bishop."),
            ("Bg6", "Steps back to a safe square."),
            ("h4", "Threatens h5, which would trap the bishop."),
            ("h6", "Makes a hole on h7 for the bishop."),
            ("Nf3", "Threatens Ne5."),
            ("Nd7", "Controls e5, so the knight can't jump there."),
            ("h5", "Takes space."),
            ("Bh7", "The bishop is safe."),
            ("Bd3", "Offers a trade."),
            ("Bxd3", "Trade it. White has more space, so fewer pieces suit you."),
            ("Qxd3", "White takes back."),
            ("e6", "Now that the bishop is out, close the chain. Ngf6, Be7 and castling follow."),
        ],
        what_ifs: &[
            wi(4, "e5", "Bf5", "The Advance Variation. Your bishop gets out before e6. Later attack the chain with c5."),
            wi(4, "exd5", "cxd5", "Take towards the centre. You get an easy game with Nc6 and Nf6."),
            wi(4, "f3", "e6", "White holds the centre at the cost of a weak king. Protect d5 and hit back with c5."),
            wi(2, "Nf3", "d5", "The plan stays the same: attack e4."),
        ],
    },
    Opening {
        id: "french",
        name: "French Defense",
        side: Color::Black,
        idea: "Let White build a pawn chain and then attack its base with c5 and f6.",
        line: &[
            ("e4", "White takes the centre."),
            ("e6", "Prepares d5."),
            ("d4", "White takes the whole centre."),
            ("d5", "Attacks e4."),
            ("Nc3", "Protects e4."),
            ("Nf6", "Attacks e4 a second time, so White has to decide."),
            ("e5", "White closes the centre and chases the knight."),
            ("Nfd7", "The knight goes back, ready to support c5."),
            ("f4", "White protects e5."),
            ("c5", "Attack the chain at its base, d4. This is the key move of the French."),
            ("Nf3", "Protects d4."),
            ("Nc6", "Attacks d4 again."),
            ("Be3", "White protects d4 once more."),
            ("cxd4", "Opens the c-file for your rook."),
            ("Nxd4", "White takes back."),
            ("Bc5", "Develops and pins down the knight on d4."),
            ("Qd2", "White prepares to castle on the queen's side."),
            ("O-O", "Your king is safe. Next, a6 and b5 start your attack."),
        ],
        what_ifs: &[
            wi(4, "e5", "c5", "The Advance Variation. Attack d4 at once, then Nc6 and Qb6 add pressure."),
            wi(4, "exd5", "exd5", "The Exchange Variation. Your bishop on c8 is free now: develop and castle."),
            wi(4, "Nd2", "c5", "The knight on d2 blocks the queen's view of d4, so c5 comes with extra force."),
            wi(6, "Bg5", "Be7", "Breaks the pin. After e5 the knight goes to d7 and the bishops are traded."),
        ],
    },
    Opening {
        id: "sicilian",
        name: "Sicilian Defense, Najdorf",
        side: Color::Black,
        idea: "Trade your c-pawn for White's d-pawn. You keep two centre pawns and get the half-open c-file for a sharp fight.",
        line: &[
            ("e4", "White takes the centre."),
            ("c5", "Stops an easy d4 without copying White."),
            ("Nf3", "Prepares d4."),
            ("d6", "Controls e5, so your knight on f6 won't be chased away."),
            ("d4", "Opens the centre."),
            ("cxd4", "A side pawn for a centre pawn: a good trade for you."),
            ("Nxd4", "White gets a strong knight."),
            ("Nf6", "Attacks e4 and makes White block the c-pawn."),
            ("Nc3", "Protects e4."),
            ("a6", "The Najdorf move: no white piece comes to b5, and you prepare e5 and b5."),
            ("Be3", "White wants Qd2 and to castle on the queen's side."),
            ("e5", "Chases the knight and takes the centre."),
            ("Nb3", "The knight steps back."),
            ("Be6", "Watches d5, the square White would like to use."),
            ("f3", "Supports e4 and prepares g4."),
            ("Be7", "Prepares to castle."),
            ("Qd2", "White is ready to castle long."),
            ("O-O", "Now both sides attack: you with b5 and Nbd7, White with g4."),
        ],
        what_ifs: &[
            wi(2, "Nc3", "Nc6", "The Closed Sicilian. White plays slowly, so take control of d4 and follow with g6 and Bg7."),
            wi(2, "c3", "Nf6", "White wants d4 with a pawn behind it. Attack e4 at once. After e5 the knight goes to d5."),
            wi(2, "d4", "cxd4", "Take. If White offers a second pawn with c3, you can take it, or play Nf6."),
            wi(4, "Bb5+", "Bd7", "Block with the bishop and trade it. Your position is easy to play."),
            wi(10, "Bg5", "e6", "Against this bishop e5 would weaken d5. e6 is solid, and Be7 breaks the pin."),
        ],
    },
    Opening {
        id: "scandinavian",
        name: "Scandinavian Defense",
        side: Color::Black,
        idea: "Attack e4 on the first move. You get the same simple set-up in almost every game.",
        line: &[
            ("e4", "White takes the centre."),
            ("d5", "Attacks it right away."),
            ("exd5", "White takes, the only try for an advantage."),
            ("Qxd5", "Takes back with the queen."),
            ("Nc3", "Develops with an attack on the queen."),
            ("Qa5", "A safe square, where the queen also pins the knight once d4 is played."),
            ("d4", "White takes the centre."),
            ("Nf6", "Develops and controls d5 and e4."),
            ("Nf3", "White develops."),
            ("c6", "Gives the queen a way back and controls d5."),
            ("Bc4", "White develops the bishop."),
            ("Bf5", "Your bishop comes out before e6."),
            ("Bd2", "Prepares a discovered attack on the queen with a knight move."),
            ("e6", "Solid. If the knight jumps, the queen goes back to c7 or d8. Next come Bb4 or Be7 and Nbd7."),
        ],
        what_ifs: &[
            wi(2, "e5", "Bf5", "White closes the centre. You get a French Defense with the bishop already outside: play e6 and c5."),
            wi(2, "Nc3", "d4", "Push past and attack the knight. It has to move again, and you have more space."),
            wi(4, "Nf3", "Bg4", "Nobody attacks your queen yet, so pin the knight."),
            wi(6, "b4", "Qxb4", "Take the pawn. White gets some time for it, but the queen goes back to d6 safely."),
        ],
    },
    Opening {
        id: "qgd",
        name: "Queen's Gambit Declined",
        side: Color::Black,
        idea: "Hold the centre with d5 and e6, castle quickly, and free your position with c5 later.",
        line: &[
            ("d4", "White takes the centre."),
            ("d5", "Stops e4."),
            ("c4", "Attacks d5."),
            ("e6", "Protects d5. If White takes, you take back with a pawn."),
            ("Nc3", "More pressure on d5."),
            ("Nf6", "Protects d5 again and controls e4."),
            ("Bg5", "Pins your knight."),
            ("Be7", "Breaks the pin and prepares to castle."),
            ("e3", "White opens the way for the bishop."),
            ("O-O", "The king is safe."),
            ("Nf3", "White develops."),
            ("h6", "Asks the bishop to decide, and gives your king some air."),
            ("Bh4", "White keeps the bishop."),
            ("b6", "Solves the problem of the bishop on c8: it goes to b7. Then Nbd7 and c5."),
        ],
        what_ifs: &[
            wi(6, "cxd5", "exd5", "The Exchange Variation. Now your bishop on c8 is free. Play c6, Be7 and castle."),
            wi(2, "Bf4", "c5", "Against the London System, attack d4 early. Qb6 can follow and hit b2."),
            wi(2, "e4", "dxe4", "White offers a pawn. Take it and develop with Nf6. The extra pawn is real."),
            wi(2, "Nf3", "Nf6", "A useful move whatever White does. If c4 comes next, play e6."),
        ],
    },
    Opening {
        id: "kings-indian",
        name: "King's Indian Defense",
        side: Color::Black,
        idea: "Let White take the centre, castle, then strike with e5. When the centre closes, you attack the king with f5.",
        line: &[
            ("d4", "White takes the centre."),
            ("Nf6", "Stops e4 for a moment."),
            ("c4", "White takes more space."),
            ("g6", "Prepares the bishop's long diagonal."),
            ("Nc3", "White wants e4."),
            ("Bg7", "The bishop points at d4 and at White's queen's side."),
            ("e4", "White has the full centre."),
            ("d6", "Stops e5 and prepares your own e5."),
            ("Nf3", "White develops."),
            ("O-O", "First the king, then the fight."),
            ("Be2", "White prepares to castle."),
            ("e5", "The key move. If White takes twice, you win the pawn back on e4."),
            ("O-O", "White castles."),
            ("Nc6", "Adds pressure on d4 and invites d5."),
            ("d5", "White closes the centre."),
            ("Ne7", "The knight goes to g6. Next, move the knight from f6 and play f5 with an attack."),
        ],
        what_ifs: &[
            wi(8, "f3", "O-O", "The Sämisch Variation. Castle, then hit the centre with c5 or e5."),
            wi(8, "f4", "O-O", "Four pawns in the centre look scary but are hard to hold. Castle, and play c5."),
            wi(12, "dxe5", "dxe5", "Take back. If White trades queens and takes e5, Nxe4 wins the pawn back."),
            wi(2, "Bf4", "g6", "Your set-up works against the London System as well: Bg7, d6 and castling."),
        ],
    },
];

/// The move written as `san`, when it is legal.
pub fn parse(pos: &Chess, san: &str) -> Option<Move> {
    san.parse::<San>().ok()?.to_move(pos).ok()
}

impl Opening {
    pub fn moves(&self) -> Vec<Move> {
        let mut pos = Chess::default();
        self.line
            .iter()
            .map_while(|(san, _)| {
                let m = parse(&pos, san)?;
                pos.play_unchecked(m);
                Some(m)
            })
            .collect()
    }

    /// The start, and the position after every move of the main line.
    pub fn positions(&self) -> Vec<Chess> {
        let mut out = vec![Chess::default()];
        for m in self.moves() {
            let mut p = out[out.len() - 1].clone();
            p.play_unchecked(m);
            out.push(p);
        }
        out
    }

    /// Moves of a what-if from the start: the main line up to it, their move and your answer.
    pub fn branch(&self, w: &WhatIf) -> Vec<Move> {
        let mut out: Vec<Move> = self.moves().into_iter().take(w.after).collect();
        let mut pos = self.positions()[w.after].clone();
        for san in [w.theirs, w.answer] {
            let Some(m) = parse(&pos, san) else { break };
            pos.play_unchecked(m);
            out.push(m);
        }
        out
    }
}

/// "3. Bc4" or "3... Bc5" for the move after `ply` half-moves.
pub fn numbered(ply: usize, san: &str) -> String {
    format!("{}{}{san}", ply / 2 + 1, if ply % 2 == 0 { ". " } else { "... " })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mistakes::win_for;

    #[test]
    fn every_move_is_legal_and_explained() {
        let mut ids = std::collections::HashSet::new();
        for o in OPENINGS {
            assert!(ids.insert(o.id));
            assert_eq!(o.moves().len(), o.line.len(), "{}: illegal move after {}", o.id, o.moves().len());
            let mine = |ply: usize| (ply % 2 == 0) == (o.side == Color::White);
            assert!(mine(o.line.len() - 1), "{} ends with your move", o.id);
            assert!(o.line.iter().all(|(_, why)| why.ends_with('.')));
            assert!(o.what_ifs.len() >= 3);
            for w in o.what_ifs {
                assert!(!mine(w.after), "{} {}: the opponent moves there", o.id, w.theirs);
                assert_ne!(o.line[w.after].0, w.theirs, "{}", o.id);
                assert_eq!(o.branch(w).len(), w.after + 2, "{} {} {}", o.id, w.theirs, w.answer);
            }
        }
    }

    /// Slow: Stockfish looks at every move that is taught. cargo test lessons -- --ignored --nocapture
    #[test]
    #[ignore]
    fn taught_moves_are_sound() {
        let bad: Vec<String> = std::thread::scope(|s| {
            let hs: Vec<_> = (0..6)
                .map(|k| {
                    s.spawn(move || {
                        let mut e = crate::engine::Engine::start(1, 64).unwrap();
                        let mut bad = Vec::new();
                        for o in OPENINGS.iter().skip(k).step_by(6) {
                            let mut lines = vec![(o.moves(), 0)];
                            lines.extend(o.what_ifs.iter().map(|w| (o.branch(w), w.after + 1)));
                            for (moves, from) in lines {
                                let mut pos = Chess::default();
                                for (i, m) in moves.iter().enumerate() {
                                    let mut after = pos.clone();
                                    after.play_unchecked(*m);
                                    if i >= from && pos.turn() == o.side {
                                        let mut win = |p: &Chess| {
                                            let l = e.analyse(&crate::review::fen_of(p), p.turn() == Color::White, 18, 1000).unwrap();
                                            win_for(l[0].eval, o.side)
                                        };
                                        let (a, b) = (win(&pos), win(&after));
                                        if a - b > 5.0 || b < 40.0 {
                                            bad.push(format!("{} {}: {a:.0} -> {b:.0}", o.id, numbered(i, &shakmaty::san::SanPlus::from_move(pos.clone(), *m).to_string())));
                                        }
                                    }
                                    pos = after;
                                }
                            }
                        }
                        bad
                    })
                })
                .collect();
            hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
        });
        assert!(bad.is_empty(), "{bad:#?}");
    }
}
