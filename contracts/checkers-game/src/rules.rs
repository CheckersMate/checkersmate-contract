//! Pure checkers rules: no Env, no allocation. Boards are fixed
//! 100-byte arrays (64 squares used by 8x8 variants, 100 by
//! International). Square values: 0 empty, 1 light man, 2 light
//! king, 3 dark man, 4 dark king. Light sits on the near rows and
//! moves toward row 0; dark sits on the far rows and moves toward
//! the last row.
//!
//! A submitted path is validated by simulating it and, where the
//! variant has a majority-capture rule, comparing it against the
//! best capture sequence found by depth-first search. Captured
//! pieces stay on the board (marked, blocking, impossible to jump
//! twice) until the chain ends, except in Turkish where they are
//! removed at once.

use crate::types::Variant;

pub const EMPTY: u8 = 0;
pub const LIGHT_MAN: u8 = 1;
pub const LIGHT_KING: u8 = 2;
pub const DARK_MAN: u8 = 3;
pub const DARK_KING: u8 = 4;

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum Side {
    Light,
    Dark,
}

impl Side {
    pub fn other(self) -> Side {
        match self {
            Side::Light => Side::Dark,
            Side::Dark => Side::Light,
        }
    }

    pub fn owns(self, piece: u8) -> bool {
        match self {
            Side::Light => piece == LIGHT_MAN || piece == LIGHT_KING,
            Side::Dark => piece == DARK_MAN || piece == DARK_KING,
        }
    }

    fn man(self) -> u8 {
        match self {
            Side::Light => LIGHT_MAN,
            Side::Dark => DARK_MAN,
        }
    }

    fn king(self) -> u8 {
        match self {
            Side::Light => LIGHT_KING,
            Side::Dark => DARK_KING,
        }
    }

    /// Row direction men move and (in forward-only variants) capture.
    fn forward(self) -> i32 {
        match self {
            Side::Light => -1,
            Side::Dark => 1,
        }
    }

    fn back_rank(self, n: i32) -> i32 {
        match self {
            Side::Light => 0,
            Side::Dark => n - 1,
        }
    }
}

fn is_king(piece: u8) -> bool {
    piece == LIGHT_KING || piece == DARK_KING
}

#[derive(Copy, Clone, Eq, PartialEq)]
enum Majority {
    /// Any maximal capture route is allowed.
    Any,
    /// Must capture the most pieces.
    Most,
    /// Most pieces, ties broken by most kings captured.
    MostThenKings,
    /// Most pieces, then king mover, then most kings, then the
    /// line that meets a king first.
    Italian,
}

#[derive(Copy, Clone, Eq, PartialEq)]
enum Crowning {
    /// Crowned on the back rank and the move ends at once.
    EndsMove,
    /// Keeps capturing as a man; crowned only if the move ends on
    /// the back rank.
    ContinueAsMan,
    /// Crowned at once and keeps capturing as a king.
    CrownAndContinue,
}

#[derive(Copy, Clone)]
struct Rules {
    n: i32,
    turkish: bool,
    man_captures_all_directions: bool,
    flying_kings: bool,
    majority: Majority,
    crowning: Crowning,
    remove_captured_at_once: bool,
}

fn rules(variant: Variant) -> Rules {
    match variant {
        Variant::English => Rules {
            n: 8,
            turkish: false,
            man_captures_all_directions: false,
            flying_kings: false,
            majority: Majority::Any,
            crowning: Crowning::EndsMove,
            remove_captured_at_once: false,
        },
        Variant::International => Rules {
            n: 10,
            turkish: false,
            man_captures_all_directions: true,
            flying_kings: true,
            majority: Majority::Most,
            crowning: Crowning::ContinueAsMan,
            remove_captured_at_once: false,
        },
        Variant::Brazilian => Rules {
            n: 8,
            turkish: false,
            man_captures_all_directions: true,
            flying_kings: true,
            majority: Majority::Most,
            crowning: Crowning::ContinueAsMan,
            remove_captured_at_once: false,
        },
        Variant::Russian => Rules {
            n: 8,
            turkish: false,
            man_captures_all_directions: true,
            flying_kings: true,
            majority: Majority::Any,
            crowning: Crowning::CrownAndContinue,
            remove_captured_at_once: false,
        },
        Variant::Pool => Rules {
            n: 8,
            turkish: false,
            man_captures_all_directions: true,
            flying_kings: true,
            majority: Majority::Any,
            crowning: Crowning::ContinueAsMan,
            remove_captured_at_once: false,
        },
        Variant::Italian => Rules {
            n: 8,
            turkish: false,
            man_captures_all_directions: false,
            flying_kings: false,
            majority: Majority::Italian,
            crowning: Crowning::EndsMove,
            remove_captured_at_once: false,
        },
        Variant::Spanish => Rules {
            n: 8,
            turkish: false,
            man_captures_all_directions: false,
            flying_kings: true,
            majority: Majority::MostThenKings,
            crowning: Crowning::EndsMove,
            remove_captured_at_once: false,
        },
        Variant::Turkish => Rules {
            n: 8,
            turkish: true,
            man_captures_all_directions: false,
            flying_kings: true,
            majority: Majority::Most,
            crowning: Crowning::CrownAndContinue,
            remove_captured_at_once: true,
        },
    }
}

pub fn board_len(variant: Variant) -> usize {
    let n = rules(variant).n as usize;
    n * n
}

/// Starting position for a variant, written into `out`; returns the
/// number of squares used (64 or 100).
pub fn initial_board(variant: Variant, out: &mut [u8; 100]) -> usize {
    let r = rules(variant);
    let n = r.n as usize;
    *out = [EMPTY; 100];
    if r.turkish {
        // All 64 squares are used; each side fills its second and
        // third rows, leaving the back rank empty for crowning.
        for col in 0..8 {
            out[8 + col] = DARK_MAN;
            out[16 + col] = DARK_MAN;
            out[40 + col] = LIGHT_MAN;
            out[48 + col] = LIGHT_MAN;
        }
    } else {
        let rows = if n == 10 { 4 } else { 3 };
        for row in 0..n {
            for col in 0..n {
                if (row + col) % 2 == 1 {
                    if row < rows {
                        out[row * n + col] = DARK_MAN;
                    } else if row >= n - rows {
                        out[row * n + col] = LIGHT_MAN;
                    }
                }
            }
        }
    }
    n * n
}

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum MoveError {
    Invalid,
    CaptureRequired,
}

pub struct AppliedMove {
    pub board: [u8; 100],
    /// Pieces captured by the move; asserted in rules tests.
    #[allow(dead_code)]
    pub captured: u32,
}

/// Board plus the set of pieces captured so far in a chain. Captured
/// pieces remain in `board` (blocking) unless the variant removes
/// them at once; either way they are marked so they cannot be
/// jumped twice.
#[derive(Clone)]
struct State {
    board: [u8; 100],
    captured: [bool; 100],
}

impl State {
    fn new(board: &[u8]) -> State {
        let mut state = State {
            board: [EMPTY; 100],
            captured: [false; 100],
        };
        state.board[..board.len()].copy_from_slice(board);
        state
    }
}

fn row_of(r: &Rules, sq: usize) -> i32 {
    sq as i32 / r.n
}

fn col_of(r: &Rules, sq: usize) -> i32 {
    sq as i32 % r.n
}

fn in_bounds(r: &Rules, row: i32, col: i32) -> bool {
    row >= 0 && row < r.n && col >= 0 && col < r.n
}

fn square(r: &Rules, row: i32, col: i32) -> usize {
    (row * r.n + col) as usize
}

/// Movement directions for a piece. Diagonal variants use the four
/// diagonals; Turkish uses the four orthogonal directions. Men in
/// forward-only variants capture forward (Turkish men also sideways,
/// never backward).
fn directions(r: &Rules, side: Side, piece: u8, capture: bool) -> [(i32, i32); 4] {
    let f = side.forward();
    if r.turkish {
        if is_king(piece) || !capture {
            // Quiet man moves are forward and sideways; the caller
            // filters the backward direction for men.
            [(f, 0), (0, -1), (0, 1), (-f, 0)]
        } else {
            [(f, 0), (0, -1), (0, 1), (0, 0)]
        }
    } else if is_king(piece) || r.man_captures_all_directions || !capture {
        [(f, -1), (f, 1), (-f, -1), (-f, 1)]
    } else {
        [(f, -1), (f, 1), (0, 0), (0, 0)]
    }
}

#[derive(Copy, Clone)]
struct CaptureStep {
    landing: usize,
    captured: usize,
}

/// Every capture jump available to `piece` standing on `pos`.
/// Calls `f` once per (landing, captured) pair; flying kings get
/// one call per empty landing square beyond the captured piece.
fn for_each_capture(
    r: &Rules,
    state: &State,
    side: Side,
    pos: usize,
    piece: u8,
    f: &mut dyn FnMut(CaptureStep),
) {
    let row = row_of(r, pos);
    let col = col_of(r, pos);
    let flying = is_king(piece) && r.flying_kings;
    for (dr, dc) in directions(r, side, piece, true) {
        if dr == 0 && dc == 0 {
            continue;
        }
        if !flying {
            let mid_row = row + dr;
            let mid_col = col + dc;
            let land_row = row + 2 * dr;
            let land_col = col + 2 * dc;
            if !in_bounds(r, land_row, land_col) {
                continue;
            }
            let mid = square(r, mid_row, mid_col);
            let landing = square(r, land_row, land_col);
            if side.other().owns(state.board[mid])
                && !state.captured[mid]
                && state.board[landing] == EMPTY
            {
                f(CaptureStep {
                    landing,
                    captured: mid,
                });
            }
        } else {
            // Slide until the first piece; if it is an uncaptured
            // opponent, every empty square beyond it is a landing.
            let mut step = 1;
            loop {
                let cr = row + dr * step;
                let cc = col + dc * step;
                if !in_bounds(r, cr, cc) {
                    break;
                }
                let sq = square(r, cr, cc);
                let occupant = state.board[sq];
                if occupant == EMPTY {
                    step += 1;
                    continue;
                }
                if side.other().owns(occupant) && !state.captured[sq] {
                    let mut land_step = step + 1;
                    loop {
                        let lr = row + dr * land_step;
                        let lc = col + dc * land_step;
                        if !in_bounds(r, lr, lc) {
                            break;
                        }
                        let landing = square(r, lr, lc);
                        if state.board[landing] != EMPTY {
                            break;
                        }
                        f(CaptureStep {
                            landing,
                            captured: sq,
                        });
                        land_step += 1;
                    }
                }
                break;
            }
        }
    }
}

fn has_capture_from(r: &Rules, state: &State, side: Side, pos: usize, piece: u8) -> bool {
    let mut found = false;
    for_each_capture(r, state, side, pos, piece, &mut |_| found = true);
    found
}

/// Apply one capture jump to a cloned state. Returns the new state
/// and the piece value after any mid-chain crowning, plus whether
/// the chain must end here (crowning ends the move).
fn apply_capture_step(
    r: &Rules,
    state: &State,
    side: Side,
    pos: usize,
    piece: u8,
    step: CaptureStep,
) -> (State, u8, bool) {
    let mut next = state.clone();
    next.board[pos] = EMPTY;
    next.captured[step.captured] = true;
    if r.remove_captured_at_once {
        next.board[step.captured] = EMPTY;
    }
    let mut piece = piece;
    let mut ends = false;
    if piece == side.man() && row_of(r, step.landing) == side.back_rank(r.n) {
        match r.crowning {
            Crowning::EndsMove => {
                piece = side.king();
                ends = true;
            }
            Crowning::CrownAndContinue => piece = side.king(),
            Crowning::ContinueAsMan => {}
        }
    }
    next.board[step.landing] = piece;
    (next, piece, ends)
}

/// Quality of a complete capture sequence, for majority rules.
#[derive(Copy, Clone, Eq, PartialEq)]
struct Metric {
    count: u32,
    mover_king: bool,
    kings: u32,
    first_king_at: u32,
}

impl Metric {
    fn better_than(self, other: Metric, majority: Majority) -> bool {
        match majority {
            Majority::Any => false,
            Majority::Most => self.count > other.count,
            Majority::MostThenKings => (self.count, self.kings) > (other.count, other.kings),
            Majority::Italian => {
                (self.count, self.mover_king, self.kings)
                    > (other.count, other.mover_king, other.kings)
                    || ((self.count, self.mover_king, self.kings)
                        == (other.count, other.mover_king, other.kings)
                        && self.first_king_at < other.first_king_at)
            }
        }
    }

    fn satisfies(self, best: Metric, majority: Majority) -> bool {
        match majority {
            Majority::Any => true,
            Majority::Most => self.count == best.count,
            Majority::MostThenKings => self.count == best.count && self.kings == best.kings,
            Majority::Italian => {
                self.count == best.count
                    && self.mover_king == best.mover_king
                    && self.kings == best.kings
                    && self.first_king_at == best.first_king_at
            }
        }
    }
}

/// Best complete capture sequence starting with `piece` on `pos`,
/// given what has already been captured in this chain. `None` when
/// no capture is available from `pos`.
fn best_capture_from(
    r: &Rules,
    state: &State,
    side: Side,
    pos: usize,
    piece: u8,
    acc: Metric,
) -> Option<Metric> {
    let mut best: Option<Metric> = None;
    let mut steps = [CaptureStep {
        landing: 0,
        captured: 0,
    }; 64];
    let mut step_count = 0usize;
    for_each_capture(r, state, side, pos, piece, &mut |step| {
        if step_count < steps.len() {
            steps[step_count] = step;
            step_count += 1;
        }
    });
    for step in steps.iter().take(step_count) {
        let captured_piece = state.board[step.captured];
        let mut metric = acc;
        metric.count += 1;
        if is_king(captured_piece) {
            metric.kings += 1;
            if metric.first_king_at == u32::MAX {
                metric.first_king_at = acc.count;
            }
        }
        let (next, next_piece, ends) = apply_capture_step(r, state, side, pos, piece, *step);
        let complete = if ends {
            metric
        } else {
            match best_capture_from(r, &next, side, step.landing, next_piece, metric) {
                Some(deeper) => deeper,
                None => metric,
            }
        };
        best = Some(match best {
            None => complete,
            Some(current) => {
                if complete.better_than(current, r.majority) {
                    complete
                } else {
                    current
                }
            }
        });
    }
    best
}

/// Best capture sequence available to `side` anywhere on the board.
fn best_capture(r: &Rules, state: &State, side: Side) -> Option<Metric> {
    let mut best: Option<Metric> = None;
    for pos in 0..(r.n * r.n) as usize {
        let piece = state.board[pos];
        if !side.owns(piece) {
            continue;
        }
        let acc = Metric {
            count: 0,
            mover_king: is_king(piece),
            kings: 0,
            first_king_at: u32::MAX,
        };
        if let Some(metric) = best_capture_from(r, state, side, pos, piece, acc) {
            best = Some(match best {
                None => metric,
                Some(current) => {
                    if metric.better_than(current, r.majority) {
                        metric
                    } else {
                        current
                    }
                }
            });
        }
    }
    best
}

/// Is `from -> to` a legal quiet (non-capturing) move for `piece`?
fn is_quiet_move(r: &Rules, state: &State, side: Side, from: usize, to: usize, piece: u8) -> bool {
    if state.board[to] != EMPTY {
        return false;
    }
    let dr = row_of(r, to) - row_of(r, from);
    let dc = col_of(r, to) - col_of(r, from);
    if dr == 0 && dc == 0 {
        return false;
    }
    let flying = is_king(piece) && r.flying_kings;
    if r.turkish {
        if dr != 0 && dc != 0 {
            return false;
        }
        if !is_king(piece) {
            // Men move forward and sideways, never backward, one square.
            return dr.abs() + dc.abs() == 1 && dr != -side.forward();
        }
        if !flying {
            return dr.abs() + dc.abs() == 1;
        }
    } else {
        if dr.abs() != dc.abs() {
            return false;
        }
        if !is_king(piece) {
            return dr == side.forward() && dc.abs() == 1;
        }
        if !flying {
            return dr.abs() == 1;
        }
    }
    // Flying king: every square between must be empty.
    let step_r = dr.signum();
    let step_c = dc.signum();
    let mut row = row_of(r, from) + step_r;
    let mut col = col_of(r, from) + step_c;
    while row != row_of(r, to) || col != col_of(r, to) {
        if state.board[square(r, row, col)] != EMPTY {
            return false;
        }
        row += step_r;
        col += step_c;
    }
    true
}

fn any_quiet_move(r: &Rules, state: &State, side: Side) -> bool {
    for from in 0..(r.n * r.n) as usize {
        let piece = state.board[from];
        if !side.owns(piece) {
            continue;
        }
        for to in 0..(r.n * r.n) as usize {
            if is_quiet_move(r, state, side, from, to, piece) {
                return true;
            }
        }
    }
    false
}

/// Validate `path` as a move for `side` and return the resulting
/// board. Captures are mandatory; a capture chain must be completed
/// and, where the variant requires it, must be a majority capture.
pub fn apply_move(
    board: &[u8],
    variant: Variant,
    side: Side,
    path: &[u32],
) -> Result<AppliedMove, MoveError> {
    let r = rules(variant);
    let len = (r.n * r.n) as usize;
    if board.len() != len || path.len() < 2 {
        return Err(MoveError::Invalid);
    }
    let mut squares = [0usize; 32];
    if path.len() > squares.len() {
        return Err(MoveError::Invalid);
    }
    for (i, sq) in path.iter().enumerate() {
        if *sq as usize >= len {
            return Err(MoveError::Invalid);
        }
        squares[i] = *sq as usize;
    }
    let path = &squares[..path.len()];
    let state = State::new(board);
    let start = path[0];
    let piece = state.board[start];
    if !side.owns(piece) {
        return Err(MoveError::Invalid);
    }
    let best = best_capture(&r, &state, side);

    // Quiet move: exactly one step to an empty square.
    if path.len() == 2 && is_quiet_move(&r, &state, side, start, path[1], piece) {
        if best.is_some() {
            return Err(MoveError::CaptureRequired);
        }
        let mut next = state.board;
        next[start] = EMPTY;
        next[path[1]] = crowned_if_back_rank(&r, side, piece, path[1]);
        return Ok(AppliedMove {
            board: next,
            captured: 0,
        });
    }

    // Anything else must be a capture chain. A single-step first
    // move that is not a capture, while a capture exists, is a
    // mandatory-capture violation rather than a malformed path.
    let first_dr = (row_of(&r, path[1]) - row_of(&r, start)).abs();
    let first_dc = (col_of(&r, path[1]) - col_of(&r, start)).abs();
    if best.is_some() && first_dr <= 1 && first_dc <= 1 {
        return Err(MoveError::CaptureRequired);
    }
    if best.is_none() {
        return Err(MoveError::Invalid);
    }

    let mut state = state;
    let mut pos = start;
    let mut piece = piece;
    let mut metric = Metric {
        count: 0,
        mover_king: is_king(piece),
        kings: 0,
        first_king_at: u32::MAX,
    };
    let mut ended_by_crowning = false;
    for (i, landing) in path.iter().skip(1).enumerate() {
        let mut found: Option<CaptureStep> = None;
        for_each_capture(&r, &state, side, pos, piece, &mut |step| {
            if step.landing == *landing {
                found = Some(step);
            }
        });
        let step = found.ok_or(MoveError::Invalid)?;
        let captured_piece = state.board[step.captured];
        if is_king(captured_piece) {
            metric.kings += 1;
            if metric.first_king_at == u32::MAX {
                metric.first_king_at = metric.count;
            }
        }
        metric.count += 1;
        let (next, next_piece, ends) = apply_capture_step(&r, &state, side, pos, piece, step);
        state = next;
        piece = next_piece;
        pos = *landing;
        if ends {
            if i != path.len() - 2 {
                // Crowned mid-chain in a variant where crowning
                // ends the move: the path must stop here.
                return Err(MoveError::Invalid);
            }
            ended_by_crowning = true;
        }
    }

    // The chain must be complete: no capture may remain available.
    if !ended_by_crowning && has_capture_from(&r, &state, side, pos, piece) {
        return Err(MoveError::Invalid);
    }
    if let Some(best) = best {
        if !metric.satisfies(best, r.majority) {
            return Err(MoveError::Invalid);
        }
    }

    // Remove captured pieces and crown a man that ended its move on
    // the back rank (ContinueAsMan variants).
    let mut next = state.board;
    for sq in 0..len {
        if state.captured[sq] {
            next[sq] = EMPTY;
        }
    }
    next[pos] = crowned_if_back_rank(&r, side, piece, pos);
    Ok(AppliedMove {
        board: next,
        captured: metric.count,
    })
}

fn crowned_if_back_rank(r: &Rules, side: Side, piece: u8, pos: usize) -> u8 {
    if piece == side.man() && row_of(r, pos) == side.back_rank(r.n) {
        side.king()
    } else {
        piece
    }
}

/// True when `side` has any legal move (capture or quiet) on this
/// board. Used for win-by-block detection.
pub fn has_legal_move(board: &[u8], variant: Variant, side: Side) -> bool {
    let r = rules(variant);
    if board.len() != (r.n * r.n) as usize {
        return false;
    }
    let state = State::new(board);
    best_capture(&r, &state, side).is_some() || any_quiet_move(&r, &state, side)
}

pub fn piece_count(board: &[u8], side: Side) -> u32 {
    board.iter().filter(|piece| side.owns(**piece)).count() as u32
}

/// `side` has won when the opponent has no pieces left or no legal
/// move. Checked after every move for the player who just moved.
pub fn has_won(board: &[u8], variant: Variant, side: Side) -> bool {
    piece_count(board, side.other()) == 0 || !has_legal_move(board, variant, side.other())
}

#[cfg(test)]
mod property_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn sq(row: usize, col: usize) -> u32 {
        (row * 8 + col) as u32
    }

    fn sq10(row: usize, col: usize) -> u32 {
        (row * 10 + col) as u32
    }

    /// Board from (row, col, piece) triples on an 8x8 board.
    fn board8(pieces: &[(usize, usize, u8)]) -> [u8; 64] {
        let mut board = [EMPTY; 64];
        for (row, col, piece) in pieces {
            board[row * 8 + col] = *piece;
        }
        board
    }

    fn board10(pieces: &[(usize, usize, u8)]) -> [u8; 100] {
        let mut board = [EMPTY; 100];
        for (row, col, piece) in pieces {
            board[row * 10 + col] = *piece;
        }
        board
    }

    fn ok(board: &[u8], variant: Variant, side: Side, path: &[u32]) -> AppliedMove {
        match apply_move(board, variant, side, path) {
            Ok(applied) => applied,
            Err(e) => panic!("expected legal move {path:?}, got {e:?}"),
        }
    }

    fn err(board: &[u8], variant: Variant, side: Side, path: &[u32]) -> MoveError {
        match apply_move(board, variant, side, path) {
            Ok(_) => panic!("expected illegal move {path:?}"),
            Err(e) => e,
        }
    }

    #[test]
    fn initial_boards_have_the_right_piece_counts() {
        for variant in [
            Variant::English,
            Variant::Brazilian,
            Variant::Russian,
            Variant::Pool,
            Variant::Italian,
            Variant::Spanish,
        ] {
            let mut board = [0u8; 100];
            let len = initial_board(variant, &mut board);
            assert_eq!(len, 64);
            assert_eq!(board.iter().filter(|p| **p == LIGHT_MAN).count(), 12);
            assert_eq!(board.iter().filter(|p| **p == DARK_MAN).count(), 12);
        }
        let mut board = [0u8; 100];
        assert_eq!(initial_board(Variant::International, &mut board), 100);
        assert_eq!(board.iter().filter(|p| **p == LIGHT_MAN).count(), 20);
        assert_eq!(board.iter().filter(|p| **p == DARK_MAN).count(), 20);
        let mut board = [0u8; 100];
        assert_eq!(initial_board(Variant::Turkish, &mut board), 64);
        assert_eq!(board.iter().filter(|p| **p == LIGHT_MAN).count(), 16);
        assert_eq!(board.iter().filter(|p| **p == DARK_MAN).count(), 16);
    }

    #[test]
    fn english_man_moves_and_captures_forward_only() {
        let board = board8(&[(5, 2, LIGHT_MAN), (0, 7, DARK_MAN)]);
        ok(&board, Variant::English, Side::Light, &[sq(5, 2), sq(4, 1)]);
        assert_eq!(
            err(&board, Variant::English, Side::Light, &[sq(5, 2), sq(6, 1)]),
            MoveError::Invalid
        );
        // Forward capture.
        let board = board8(&[(5, 2, LIGHT_MAN), (4, 3, DARK_MAN)]);
        let applied = ok(&board, Variant::English, Side::Light, &[sq(5, 2), sq(3, 4)]);
        assert_eq!(applied.captured, 1);
        assert_eq!(applied.board[sq(4, 3) as usize], EMPTY);
        // Backward capture is illegal in English.
        let board = board8(&[(3, 4, LIGHT_MAN), (4, 3, DARK_MAN)]);
        assert_eq!(
            err(&board, Variant::English, Side::Light, &[sq(3, 4), sq(5, 2)]),
            MoveError::Invalid
        );
    }

    #[test]
    fn english_mandatory_capture_and_multi_jump() {
        let board = board8(&[(5, 2, LIGHT_MAN), (4, 3, DARK_MAN), (6, 5, LIGHT_MAN)]);
        assert_eq!(
            err(&board, Variant::English, Side::Light, &[sq(6, 5), sq(5, 4)]),
            MoveError::CaptureRequired
        );
        // Double jump must be completed.
        let board = board8(&[(6, 1, LIGHT_MAN), (5, 2, DARK_MAN), (3, 4, DARK_MAN)]);
        let applied = ok(
            &board,
            Variant::English,
            Side::Light,
            &[sq(6, 1), sq(4, 3), sq(2, 5)],
        );
        assert_eq!(applied.captured, 2);
        assert_eq!(
            err(&board, Variant::English, Side::Light, &[sq(6, 1), sq(4, 3)]),
            MoveError::Invalid
        );
    }

    #[test]
    fn english_short_king_and_crowning_ends_move() {
        let board = board8(&[(4, 3, LIGHT_KING), (0, 7, DARK_MAN)]);
        ok(&board, Variant::English, Side::Light, &[sq(4, 3), sq(5, 4)]);
        assert_eq!(
            err(&board, Variant::English, Side::Light, &[sq(4, 3), sq(6, 5)]),
            MoveError::Invalid
        );
        // King captures backward.
        let board = board8(&[(4, 3, LIGHT_KING), (5, 4, DARK_MAN)]);
        ok(&board, Variant::English, Side::Light, &[sq(4, 3), sq(6, 5)]);
        // Crowning ends the move even with a king capture available.
        let board = board8(&[(2, 1, LIGHT_MAN), (1, 2, DARK_MAN), (1, 4, DARK_MAN)]);
        let applied = ok(&board, Variant::English, Side::Light, &[sq(2, 1), sq(0, 3)]);
        assert_eq!(applied.board[sq(0, 3) as usize], LIGHT_KING);
        assert_eq!(
            err(
                &board,
                Variant::English,
                Side::Light,
                &[sq(2, 1), sq(0, 3), sq(2, 5)]
            ),
            MoveError::Invalid
        );
    }

    #[test]
    fn english_any_capture_route_is_allowed() {
        // A double capture exists on the left; taking the single
        // capture on the right is still legal in English.
        let board = board8(&[
            (6, 1, LIGHT_MAN),
            (5, 2, DARK_MAN),
            (3, 2, DARK_MAN),
            (6, 7, LIGHT_MAN),
            (5, 6, DARK_MAN),
        ]);
        ok(&board, Variant::English, Side::Light, &[sq(6, 7), sq(4, 5)]);
        // The same position in Brazilian requires the double.
        assert_eq!(
            err(
                &board,
                Variant::Brazilian,
                Side::Light,
                &[sq(6, 7), sq(4, 5)]
            ),
            MoveError::Invalid
        );
        ok(
            &board,
            Variant::Brazilian,
            Side::Light,
            &[sq(6, 1), sq(4, 3), sq(2, 1)],
        );
    }

    #[test]
    fn international_backward_capture_flying_king_majority() {
        // Men capture backward.
        let board = board10(&[(5, 4, LIGHT_MAN), (6, 5, DARK_MAN)]);
        ok(
            &board,
            Variant::International,
            Side::Light,
            &[sq10(5, 4), sq10(7, 6)],
        );
        // Flying king captures from distance, choice of landing.
        let board = board10(&[(8, 1, LIGHT_KING), (5, 4, DARK_MAN)]);
        ok(
            &board,
            Variant::International,
            Side::Light,
            &[sq10(8, 1), sq10(4, 5)],
        );
        ok(
            &board,
            Variant::International,
            Side::Light,
            &[sq10(8, 1), sq10(2, 7)],
        );
        // Majority: the double capture must be taken over the single.
        let board = board10(&[
            (8, 1, LIGHT_MAN),
            (7, 2, DARK_MAN),
            (5, 4, DARK_MAN),
            (8, 9, LIGHT_MAN),
            (7, 8, DARK_MAN),
        ]);
        assert_eq!(
            err(
                &board,
                Variant::International,
                Side::Light,
                &[sq10(8, 9), sq10(6, 7)]
            ),
            MoveError::Invalid
        );
        let applied = ok(
            &board,
            Variant::International,
            Side::Light,
            &[sq10(8, 1), sq10(6, 3), sq10(4, 5)],
        );
        assert_eq!(applied.captured, 2);
    }

    #[test]
    fn international_crowning_continues_as_man() {
        // Reaches the back rank mid-chain, keeps capturing as a man,
        // and is not crowned because the move ends off the back rank.
        let board = board10(&[(2, 3, LIGHT_MAN), (1, 4, DARK_MAN), (1, 6, DARK_MAN)]);
        let applied = ok(
            &board,
            Variant::International,
            Side::Light,
            &[sq10(2, 3), sq10(0, 5), sq10(2, 7)],
        );
        assert_eq!(applied.board[sq10(2, 7) as usize], LIGHT_MAN);
        assert_eq!(
            err(
                &board,
                Variant::International,
                Side::Light,
                &[sq10(2, 3), sq10(0, 5)]
            ),
            MoveError::Invalid
        );
        // Ending the move on the back rank crowns.
        let board = board10(&[(2, 1, LIGHT_MAN), (1, 2, DARK_MAN)]);
        let applied = ok(
            &board,
            Variant::International,
            Side::Light,
            &[sq10(2, 1), sq10(0, 3)],
        );
        assert_eq!(applied.board[sq10(0, 3) as usize], LIGHT_KING);
    }

    #[test]
    fn russian_crowns_mid_chain_and_continues_as_king() {
        let board = board8(&[(2, 1, LIGHT_MAN), (1, 2, DARK_MAN), (2, 5, DARK_MAN)]);
        let applied = ok(
            &board,
            Variant::Russian,
            Side::Light,
            &[sq(2, 1), sq(0, 3), sq(3, 6)],
        );
        assert_eq!(applied.captured, 2);
        assert_eq!(applied.board[sq(3, 6) as usize], LIGHT_KING);
        assert_eq!(
            err(&board, Variant::Russian, Side::Light, &[sq(2, 1), sq(0, 3)]),
            MoveError::Invalid
        );
        // Men capture backward; any route is allowed.
        let board = board8(&[(3, 4, LIGHT_MAN), (4, 3, DARK_MAN)]);
        ok(&board, Variant::Russian, Side::Light, &[sq(3, 4), sq(5, 2)]);
    }

    #[test]
    fn pool_continues_as_man_any_route() {
        let board = board8(&[(2, 3, LIGHT_MAN), (1, 4, DARK_MAN), (1, 6, DARK_MAN)]);
        let applied = ok(
            &board,
            Variant::Pool,
            Side::Light,
            &[sq(2, 3), sq(0, 5), sq(2, 7)],
        );
        assert_eq!(applied.board[sq(2, 7) as usize], LIGHT_MAN);
        // Men capture backward in Pool.
        let board = board8(&[(3, 4, LIGHT_MAN), (4, 3, DARK_MAN)]);
        ok(&board, Variant::Pool, Side::Light, &[sq(3, 4), sq(5, 2)]);
    }

    #[test]
    fn italian_strict_capture_priority() {
        // Most pieces first: the man's double beats the king's single.
        let board = board8(&[
            (6, 1, LIGHT_MAN),
            (5, 2, DARK_MAN),
            (3, 2, DARK_MAN),
            (6, 7, LIGHT_KING),
            (5, 6, DARK_MAN),
        ]);
        assert_eq!(
            err(&board, Variant::Italian, Side::Light, &[sq(6, 7), sq(4, 5)]),
            MoveError::Invalid
        );
        ok(
            &board,
            Variant::Italian,
            Side::Light,
            &[sq(6, 1), sq(4, 3), sq(2, 1)],
        );
        // Equal counts: the capture must be made by the king.
        let board = board8(&[
            (6, 1, LIGHT_MAN),
            (5, 2, DARK_MAN),
            (6, 7, LIGHT_KING),
            (5, 6, DARK_MAN),
        ]);
        assert_eq!(
            err(&board, Variant::Italian, Side::Light, &[sq(6, 1), sq(4, 3)]),
            MoveError::Invalid
        );
        ok(&board, Variant::Italian, Side::Light, &[sq(6, 7), sq(4, 5)]);
        // Equal counts and movers: most kings captured wins.
        let board = board8(&[
            (6, 1, LIGHT_MAN),
            (5, 2, DARK_KING),
            (6, 7, LIGHT_MAN),
            (5, 6, DARK_MAN),
        ]);
        assert_eq!(
            err(&board, Variant::Italian, Side::Light, &[sq(6, 7), sq(4, 5)]),
            MoveError::Invalid
        );
        ok(&board, Variant::Italian, Side::Light, &[sq(6, 1), sq(4, 3)]);
        // Still tied: the line meeting a king first wins. Left takes
        // man then king; right takes king then man.
        let board = board8(&[
            (6, 3, LIGHT_MAN),
            (5, 2, DARK_MAN),
            (3, 2, DARK_KING),
            (5, 4, DARK_KING),
            (3, 6, DARK_MAN),
        ]);
        assert_eq!(
            err(
                &board,
                Variant::Italian,
                Side::Light,
                &[sq(6, 3), sq(4, 1), sq(2, 3)]
            ),
            MoveError::Invalid
        );
        ok(
            &board,
            Variant::Italian,
            Side::Light,
            &[sq(6, 3), sq(4, 5), sq(2, 7)],
        );
        // Men capture forward only in Italian.
        let board = board8(&[(3, 4, LIGHT_MAN), (4, 3, DARK_MAN)]);
        assert_eq!(
            err(&board, Variant::Italian, Side::Light, &[sq(3, 4), sq(5, 2)]),
            MoveError::Invalid
        );
    }

    #[test]
    fn spanish_flying_king_majority_most_kings() {
        // Flying king, long capture.
        let board = board8(&[(7, 0, LIGHT_KING), (4, 3, DARK_MAN)]);
        ok(&board, Variant::Spanish, Side::Light, &[sq(7, 0), sq(2, 5)]);
        // Men capture forward only.
        let board = board8(&[(3, 4, LIGHT_MAN), (4, 3, DARK_MAN)]);
        assert_eq!(
            err(&board, Variant::Spanish, Side::Light, &[sq(3, 4), sq(5, 2)]),
            MoveError::Invalid
        );
        // Majority with most-kings tie-break.
        let board = board8(&[
            (6, 1, LIGHT_MAN),
            (5, 2, DARK_KING),
            (6, 7, LIGHT_MAN),
            (5, 6, DARK_MAN),
        ]);
        assert_eq!(
            err(&board, Variant::Spanish, Side::Light, &[sq(6, 7), sq(4, 5)]),
            MoveError::Invalid
        );
        ok(&board, Variant::Spanish, Side::Light, &[sq(6, 1), sq(4, 3)]);
        // Crowning ends the move.
        let board = board8(&[(2, 1, LIGHT_MAN), (1, 2, DARK_MAN), (1, 4, DARK_MAN)]);
        let applied = ok(&board, Variant::Spanish, Side::Light, &[sq(2, 1), sq(0, 3)]);
        assert_eq!(applied.board[sq(0, 3) as usize], LIGHT_KING);
    }

    #[test]
    fn turkish_orthogonal_movement_and_capture() {
        let board = board8(&[(5, 3, LIGHT_MAN), (0, 0, DARK_MAN)]);
        ok(&board, Variant::Turkish, Side::Light, &[sq(5, 3), sq(4, 3)]);
        ok(&board, Variant::Turkish, Side::Light, &[sq(5, 3), sq(5, 2)]);
        assert_eq!(
            err(&board, Variant::Turkish, Side::Light, &[sq(5, 3), sq(6, 3)]),
            MoveError::Invalid
        );
        assert_eq!(
            err(&board, Variant::Turkish, Side::Light, &[sq(5, 3), sq(4, 2)]),
            MoveError::Invalid
        );
        // Sideways capture; backward capture is illegal.
        let board = board8(&[(5, 3, LIGHT_MAN), (5, 4, DARK_MAN)]);
        ok(&board, Variant::Turkish, Side::Light, &[sq(5, 3), sq(5, 5)]);
        let board = board8(&[(3, 3, LIGHT_MAN), (4, 3, DARK_MAN)]);
        assert_eq!(
            err(&board, Variant::Turkish, Side::Light, &[sq(3, 3), sq(5, 3)]),
            MoveError::Invalid
        );
        // King slides like a rook.
        let board = board8(&[(4, 4, LIGHT_KING), (0, 0, DARK_MAN)]);
        ok(&board, Variant::Turkish, Side::Light, &[sq(4, 4), sq(4, 7)]);
        ok(&board, Variant::Turkish, Side::Light, &[sq(4, 4), sq(0, 4)]);
        assert_eq!(
            err(&board, Variant::Turkish, Side::Light, &[sq(4, 4), sq(2, 6)]),
            MoveError::Invalid
        );
    }

    #[test]
    fn turkish_majority_immediate_removal_and_crowning() {
        // Majority: double capture must be taken over the single.
        let board = board8(&[
            (6, 1, LIGHT_MAN),
            (5, 1, DARK_MAN),
            (4, 2, DARK_MAN),
            (6, 6, LIGHT_MAN),
            (5, 6, DARK_MAN),
        ]);
        assert_eq!(
            err(&board, Variant::Turkish, Side::Light, &[sq(6, 6), sq(4, 6)]),
            MoveError::Invalid
        );
        ok(
            &board,
            Variant::Turkish,
            Side::Light,
            &[sq(6, 1), sq(4, 1), sq(4, 3)],
        );
        // Captured pieces are removed at once: the final rook jump
        // passes through the square of the first captured piece.
        let board = board8(&[
            (4, 0, LIGHT_KING),
            (4, 2, DARK_MAN),
            (2, 3, DARK_MAN),
            (1, 1, DARK_MAN),
            (3, 0, DARK_MAN),
            (4, 5, DARK_MAN),
        ]);
        let applied = ok(
            &board,
            Variant::Turkish,
            Side::Light,
            &[sq(4, 0), sq(4, 3), sq(1, 3), sq(1, 0), sq(4, 0), sq(4, 6)],
        );
        assert_eq!(applied.captured, 5);
        // Crowned mid-chain and keeps capturing as a rook king.
        let board = board8(&[(2, 3, LIGHT_MAN), (1, 3, DARK_MAN), (0, 6, DARK_MAN)]);
        let applied = ok(
            &board,
            Variant::Turkish,
            Side::Light,
            &[sq(2, 3), sq(0, 3), sq(0, 7)],
        );
        assert_eq!(applied.board[sq(0, 7) as usize], LIGHT_KING);
        assert_eq!(
            err(&board, Variant::Turkish, Side::Light, &[sq(2, 3), sq(0, 3)]),
            MoveError::Invalid
        );
    }

    #[test]
    fn illegal_paths_are_rejected() {
        let board = board8(&[(5, 2, LIGHT_MAN), (4, 3, DARK_MAN)]);
        // Empty start square, opponent's piece, off-board, too short.
        assert_eq!(
            err(&board, Variant::English, Side::Light, &[sq(4, 1), sq(3, 2)]),
            MoveError::Invalid
        );
        assert_eq!(
            err(&board, Variant::English, Side::Light, &[sq(4, 3), sq(5, 2)]),
            MoveError::Invalid
        );
        assert_eq!(
            err(&board, Variant::English, Side::Light, &[sq(5, 2), 64]),
            MoveError::Invalid
        );
        assert_eq!(
            err(&board, Variant::English, Side::Light, &[sq(5, 2)]),
            MoveError::Invalid
        );
        // Landing on an occupied square.
        let board = board8(&[(5, 2, LIGHT_MAN), (4, 3, DARK_MAN), (3, 4, DARK_MAN)]);
        assert_eq!(
            err(&board, Variant::English, Side::Light, &[sq(5, 2), sq(3, 4)]),
            MoveError::Invalid
        );
    }
    #[test]
    fn win_by_capture() {
        // Dark has no pieces left.
        let board = board8(&[(4, 3, LIGHT_MAN)]);
        assert!(has_won(&board, Variant::English, Side::Light));
        assert!(!has_won(&board, Variant::English, Side::Dark));
        assert_eq!(piece_count(&board, Side::Dark), 0);
    }

    #[test]
    fn win_by_block() {
        // Dark man on the last rank edge: forward squares are off
        // the board or occupied by light pieces it cannot jump
        // because the landing squares are taken.
        let board = board8(&[
            (6, 1, DARK_MAN),
            (7, 0, LIGHT_MAN),
            (7, 2, LIGHT_MAN),
            (0, 7, LIGHT_KING),
        ]);
        assert!(!has_legal_move(&board, Variant::English, Side::Dark));
        assert!(has_won(&board, Variant::English, Side::Light));
        // Light still has moves, so dark has not won.
        assert!(has_legal_move(&board, Variant::English, Side::Light));
        assert!(!has_won(&board, Variant::English, Side::Dark));
    }

    #[test]
    fn no_win_while_opponent_can_move() {
        let mut board = [0u8; 100];
        let len = initial_board(Variant::English, &mut board);
        assert!(!has_won(&board[..len], Variant::English, Side::Light));
        assert!(!has_won(&board[..len], Variant::English, Side::Dark));
        let len = initial_board(Variant::Turkish, &mut board);
        assert!(!has_won(&board[..len], Variant::Turkish, Side::Light));
        assert!(!has_won(&board[..len], Variant::Turkish, Side::Dark));
    }
}
