//! Property-based random legal-game playouts for every variant
//! (issue #2). Each case plays a full game from the initial
//! position, choosing uniformly among legal moves (with a
//! repetition-avoidance tie-break so king endgames terminate),
//! and asserts the rules invariants after every ply:
//!
//! - piece counts never increase, for either side;
//! - a capture removes exactly the jumped pieces: the opponent
//!   loses `captured` pieces, the mover loses none, and no other
//!   opponent piece moves or changes value;
//! - piece values stay valid and, in the diagonal variants,
//!   pieces stay on dark squares;
//! - the playout terminates in a win by capture or by block.

extern crate std;

use super::*;
use proptest::prelude::*;
use std::collections::HashMap;
use std::vec::Vec;

const VARIANTS: [Variant; 8] = [
    Variant::English,
    Variant::International,
    Variant::Brazilian,
    Variant::Russian,
    Variant::Pool,
    Variant::Italian,
    Variant::Spanish,
    Variant::Turkish,
];

/// First mover per variant tradition (mirrors `accept_match`):
/// dark in English and Pool, light in the other six.
fn first_mover(variant: Variant) -> Side {
    match variant {
        Variant::English | Variant::Pool => Side::Dark,
        _ => Side::Light,
    }
}

/// Small deterministic PRNG (xorshift64*) so a proptest seed fully
/// determines a playout and failures shrink/replay by seed.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// Collect every complete capture chain from `pos` whose metric
/// satisfies the variant's majority rule against `best`.
#[allow(clippy::too_many_arguments)]
fn collect_captures(
    r: &Rules,
    state: &State,
    side: Side,
    pos: usize,
    piece: u8,
    path: &mut Vec<u32>,
    metric: Metric,
    best: Metric,
    out: &mut Vec<Vec<u32>>,
) {
    let mut steps = Vec::new();
    for_each_capture(r, state, side, pos, piece, &mut |step| steps.push(step));
    if steps.is_empty() {
        if metric.count > 0 && metric.satisfies(best, r.majority) {
            out.push(path.clone());
        }
        return;
    }
    for step in steps {
        let captured_piece = state.board[step.captured];
        let mut next_metric = metric;
        next_metric.count += 1;
        if is_king(captured_piece) {
            next_metric.kings += 1;
            if next_metric.first_king_at == u32::MAX {
                next_metric.first_king_at = metric.count;
            }
        }
        let (next, next_piece, ends) = apply_capture_step(r, state, side, pos, piece, step);
        path.push(step.landing as u32);
        if ends {
            if next_metric.satisfies(best, r.majority) {
                out.push(path.clone());
            }
        } else {
            collect_captures(
                r,
                &next,
                side,
                step.landing,
                next_piece,
                path,
                next_metric,
                best,
                out,
            );
        }
        path.pop();
    }
}

/// Every legal move for `side`: complete majority-satisfying
/// capture chains when a capture exists, otherwise quiet moves.
fn legal_moves(board: &[u8], variant: Variant, side: Side) -> Vec<Vec<u32>> {
    let r = rules(variant);
    let state = State::new(board);
    let mut out = Vec::new();
    if let Some(best) = best_capture(&r, &state, side) {
        for pos in 0..board.len() {
            let piece = state.board[pos];
            if !side.owns(piece) {
                continue;
            }
            let metric = Metric {
                count: 0,
                mover_king: is_king(piece),
                kings: 0,
                first_king_at: u32::MAX,
            };
            collect_captures(
                &r,
                &state,
                side,
                pos,
                piece,
                &mut std::vec![pos as u32],
                metric,
                best,
                &mut out,
            );
        }
    } else {
        for from in 0..board.len() {
            let piece = state.board[from];
            if !side.owns(piece) {
                continue;
            }
            for to in 0..board.len() {
                if is_quiet_move(&r, &state, side, from, to, piece) {
                    out.push(std::vec![from as u32, to as u32]);
                }
            }
        }
    }
    out
}

fn assert_board_sane(board: &[u8], variant: Variant) {
    let r = rules(variant);
    for (sq, piece) in board.iter().enumerate() {
        assert!(
            matches!(
                *piece,
                EMPTY | LIGHT_MAN | LIGHT_KING | DARK_MAN | DARK_KING
            ),
            "{variant:?}: invalid piece value {piece} on square {sq}"
        );
        if *piece != EMPTY && !r.turkish {
            assert_eq!(
                (row_of(&r, sq) + col_of(&r, sq)) % 2,
                1,
                "{variant:?}: piece on a light square {sq}"
            );
        }
    }
}

/// Play one full random legal game, asserting invariants per ply.
/// Returns (plies, total captured, winner).
fn playout(variant: Variant, seed: u64) -> (u32, u32, Side) {
    let mut board = [EMPTY; 100];
    let len = initial_board(variant, &mut board);
    let mut board: Vec<u8> = board[..len].to_vec();
    let mut side = first_mover(variant);
    let mut rng = Rng(seed | 1);
    let mut seen: HashMap<(Vec<u8>, bool), u32> = HashMap::new();
    let mut plies = 0u32;
    let mut total_captured = 0u32;

    loop {
        let moves = legal_moves(&board, variant, side);
        if moves.is_empty() {
            // Side to move has no legal move: the other side won,
            // by capture (no pieces) or by block.
            let winner = side.other();
            assert!(
                has_won(&board, variant, winner),
                "{variant:?}: {side:?} cannot move but {winner:?} has not won"
            );
            assert!(
                piece_count(&board, side) == 0 || !has_legal_move(&board, variant, side),
                "{variant:?}: terminal position is neither capture nor block"
            );
            return (plies, total_captured, winner);
        }
        assert!(
            plies < 4_000,
            "{variant:?} seed {seed}: playout did not terminate in 4000 plies"
        );

        // Prefer moves that do not repeat a position for the third
        // time; this keeps random king endgames terminating while
        // staying uniform among the remaining legal moves.
        let fresh: Vec<&Vec<u32>> = moves
            .iter()
            .filter(|path| {
                let applied = apply_move(&board, variant, side, path).expect("legal move");
                let key = (applied.board[..len].to_vec(), side.other() == Side::Dark);
                seen.get(&key).copied().unwrap_or(0) < 2
            })
            .collect();
        let pool: Vec<&Vec<u32>> = if fresh.is_empty() {
            moves.iter().collect()
        } else {
            fresh
        };
        let path = pool[rng.below(pool.len())].clone();

        let before_light = piece_count(&board, Side::Light);
        let before_dark = piece_count(&board, Side::Dark);
        let applied = apply_move(&board, variant, side, &path).unwrap_or_else(|e| {
            panic!("{variant:?}: generated legal move {path:?} rejected: {e:?}")
        });
        let next: Vec<u8> = applied.board[..len].to_vec();

        // Piece counts never increase; the mover keeps every piece
        // and the opponent loses exactly the captured count.
        let after_light = piece_count(&next, Side::Light);
        let after_dark = piece_count(&next, Side::Dark);
        assert!(after_light <= before_light, "{variant:?}: light count rose");
        assert!(after_dark <= before_dark, "{variant:?}: dark count rose");
        let (mover_before, mover_after, opp_before, opp_after) = match side {
            Side::Light => (before_light, after_light, before_dark, after_dark),
            Side::Dark => (before_dark, after_dark, before_light, after_light),
        };
        assert_eq!(
            mover_after, mover_before,
            "{variant:?}: mover lost a piece on {path:?}"
        );
        assert_eq!(
            opp_before - opp_after,
            applied.captured,
            "{variant:?}: opponent lost {} pieces but captured={} on {path:?}",
            opp_before - opp_after,
            applied.captured
        );

        // Exactly the jumped pieces are removed: every opponent
        // piece that survives is on the same square with the same
        // value, and the number removed equals `captured`. (In
        // Turkish the mover may later land on a square a captured
        // piece vacated, since removal there is immediate.)
        let mut removed = 0u32;
        for sq in 0..len {
            if side.other().owns(board[sq]) && next[sq] != board[sq] {
                assert!(
                    !side.other().owns(next[sq]),
                    "{variant:?}: opponent piece on {sq} changed value instead of being removed"
                );
                removed += 1;
            }
        }
        assert_eq!(
            removed, applied.captured,
            "{variant:?}: removed {removed} opponent pieces, captured={}",
            applied.captured
        );

        // The moving piece ends on the last path square.
        let dest = *path.last().unwrap() as usize;
        assert!(
            side.owns(next[dest]),
            "{variant:?}: mover not on destination {dest} after {path:?}"
        );
        assert_board_sane(&next, variant);

        total_captured += applied.captured;
        plies += 1;
        board = next;
        side = side.other();
        *seen.entry((board.clone(), side == Side::Dark)).or_insert(0) += 1;
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// 64 random playouts per variant (512 games per run), each
    /// asserting the invariants above on every ply and ending in
    /// a win by capture or by block.
    #[test]
    fn random_legal_playouts_hold_invariants(seed in any::<u64>()) {
        for variant in VARIANTS {
            let (plies, _captured, _winner) = playout(variant, seed);
            prop_assert!(plies > 0, "{variant:?}: empty playout");
        }
    }
}

/// Deterministic smoke playouts (fixed seeds) so a plain
/// `cargo test` always exercises every variant even if proptest
/// case generation changes.
#[test]
fn seeded_playouts_terminate_for_every_variant() {
    for variant in VARIANTS {
        for seed in [1u64, 42, 0xC0FFEE, 0xDEAD_BEEF] {
            let (plies, _, _) = playout(variant, seed);
            assert!(plies > 0, "{variant:?} seed {seed}: empty playout");
        }
    }
}
