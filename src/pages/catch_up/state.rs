//! The catch-up being played: what the server sent, the clock and the finish.

use leptos::prelude::*;

use crate::model::{CatchUp, CatchUpResult};
use crate::state::{Game, Source, Status};

/// The board of the catch-up, kept in the browser apart from today's daily (`hashi.daily.v1`):
/// a catch-up never shows today's ranked board, nor the daily a catch-up's.
pub const GAME_KEY: &str = "hashi.catchup.v1";

/// What the page shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Loading,
    /// No open gap: nothing to catch up (or nobody signed in).
    Nothing,
    /// The day to catch up, before the start.
    Cover,
    Playing,
    /// Finished: the streak kept.
    Done,
    /// The finish came too late: the day can't be caught up any more, no save was spent.
    Closed,
}

impl Mode {
    /// From what the page knows: the offer (`None` while loading), the finish, and whether the
    /// server said the window closed.
    pub fn of(offer: Option<&Option<CatchUp>>, result: bool, closed: bool) -> Self {
        match offer {
            _ if result => Self::Done,
            _ if closed => Self::Closed,
            None => Self::Loading,
            Some(None) => Self::Nothing,
            Some(Some(c)) if c.started_at.is_some() => Self::Playing,
            Some(Some(_)) => Self::Cover,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct CatchUpState {
    pub game: Game,
    /// What the server offers, `None` while loading, `Some(None)` without an open gap.
    pub offer: RwSignal<Option<Option<CatchUp>>>,
    /// Server clock minus browser clock.
    pub skew: RwSignal<i64>,
    /// Browser clock, ticking.
    pub now: RwSignal<i64>,
    /// A request is on its way.
    pub busy: RwSignal<bool>,
    /// The finish failed: it waits for the player's retry.
    pub failed: RwSignal<bool>,
    pub result: RwSignal<Option<CatchUpResult>>,
    /// The server said the day can't be caught up any more.
    pub closed: RwSignal<bool>,
}

impl CatchUpState {
    pub fn new(game: Game) -> Self {
        Self {
            game,
            offer: RwSignal::new(None),
            skew: RwSignal::new(0),
            now: RwSignal::new(0),
            busy: RwSignal::new(false),
            failed: RwSignal::new(false),
            result: RwSignal::new(None),
            closed: RwSignal::new(false),
        }
    }

    pub fn mode(&self) -> Mode {
        let result = self.result.with(Option::is_some);
        let closed = self.closed.get();
        self.offer.with(|o| Mode::of(o.as_ref(), result, closed))
    }

    /// The day being caught up.
    pub fn day(&self) -> Option<i64> {
        self.result.with(|r| r.as_ref().map(|r| r.day)).or_else(|| {
            self.offer
                .with(|o| o.as_ref().and_then(|o| o.as_ref().map(|c| c.day)))
        })
    }

    pub fn server_now(&self) -> i64 {
        self.now.get() + self.skew.get()
    }

    /// The running time, or the final one.
    pub fn elapsed_ms(&self) -> i64 {
        if let Some(time) = self.result.with(|r| r.as_ref().map(|r| r.time_ms)) {
            return time;
        }
        let started = self
            .offer
            .with(|o| o.as_ref().and_then(|o| o.as_ref()?.started_at));
        started.map_or(0, |s| (self.server_now() - s).max(0))
    }

    /// Shows what the server sent, with `browser_now` for its clock. A started catch-up's board
    /// is loaded, with the bridges placed so far if the browser kept them.
    pub fn show(&self, offer: Option<CatchUp>, browser_now: i64) {
        if let Some(c) = &offer {
            self.skew.set(c.server_now - browser_now);
            if let Some(puzzle) = &c.puzzle {
                let game = self.game;
                let loaded = game.status.get_untracked() != Status::Empty
                    && game.board.with_untracked(|b| b.puzzle == *puzzle);
                if !loaded {
                    game.set_puzzle(puzzle.clone(), None, Some(true), Source::Custom);
                    // Solved before a reload: it goes to the server again
                    game.restore_progress(puzzle);
                }
            }
        }
        self.offer.set(Some(offer));
    }

    /// The solved board can go to the server: once, not while something else is on its way,
    /// and after a failed finish only when the player says so.
    pub fn ready_to_finish(&self) -> bool {
        self.game.status.get() == Status::Won
            && self.mode() == Mode::Playing
            && !self.busy.get()
            && !self.failed.get()
    }

    /// Back to the start for the next missed day (a gap of two days).
    pub fn reset(&self) {
        self.result.set(None);
        self.closed.set(false);
        self.failed.set(false);
        self.offer.set(None);
    }
}

#[cfg(test)]
mod tests {
    use common::{Difficulty, Island, Pos, Puzzle};

    use super::*;

    /// Two islands with one bridge between them, the solution is `[1]`.
    fn puzzle() -> Puzzle {
        let island = |x| Island {
            pos: Pos { x, y: 0 },
            required: 1,
        };
        Puzzle::new(3, 1, vec![island(0), island(2)])
    }

    fn offer(started: bool) -> CatchUp {
        CatchUp {
            day: 100,
            difficulty: Difficulty::Easy,
            streak: 12,
            saves: 2,
            missed: vec![100],
            puzzle: started.then(puzzle),
            started_at: started.then_some(1_000),
            server_now: 61_000,
        }
    }

    fn page(test: impl FnOnce(&CatchUpState)) {
        Owner::new().with(|| test(&CatchUpState::new(Game::new("test.catchup"))));
    }

    #[test]
    fn the_mode_follows_the_server() {
        assert_eq!(Mode::of(None, false, false), Mode::Loading);
        assert_eq!(Mode::of(Some(&None), false, false), Mode::Nothing);
        assert_eq!(
            Mode::of(Some(&Some(offer(false))), false, false),
            Mode::Cover
        );
        assert_eq!(
            Mode::of(Some(&Some(offer(true))), false, false),
            Mode::Playing
        );
        assert_eq!(Mode::of(Some(&Some(offer(true))), true, false), Mode::Done);
        assert_eq!(
            Mode::of(Some(&Some(offer(true))), false, true),
            Mode::Closed
        );
    }

    #[test]
    fn a_started_catch_up_loads_its_board_on_the_servers_clock() {
        page(|p| {
            p.show(Some(offer(true)), 60_000);
            assert_eq!(p.mode(), Mode::Playing);
            assert_eq!(p.skew.get_untracked(), 1_000);
            p.now.set(60_000);
            assert_eq!(p.elapsed_ms(), 60_000);
            assert_eq!(p.game.puzzle(), puzzle());
            assert_eq!(p.day(), Some(100));
            // Not solved yet
            assert!(!p.ready_to_finish());
            p.game.cycle(0, 1);
            p.game.status.set(Status::Won);
            assert!(p.ready_to_finish());
            p.busy.set(true);
            assert!(!p.ready_to_finish());
        });
    }

    #[test]
    fn the_cover_shows_no_board_and_nothing_to_catch_up_none() {
        page(|p| {
            p.show(Some(offer(false)), 0);
            assert_eq!(p.mode(), Mode::Cover);
            assert_eq!(p.game.status.get_untracked(), Status::Empty);
            assert_eq!(p.elapsed_ms(), 0);
            p.show(None, 0);
            assert_eq!(p.mode(), Mode::Nothing);
            assert_eq!(p.day(), None);
        });
    }

    #[test]
    fn the_finish_shows_its_time_until_the_next_day() {
        page(|p| {
            p.show(Some(offer(true)), 60_000);
            p.result.set(Some(CatchUpResult {
                day: 100,
                time_ms: 42_000,
                streak: 13,
                saves: 1,
                missed: vec![101],
                stamps: vec![],
            }));
            assert_eq!(p.mode(), Mode::Done);
            assert_eq!(p.elapsed_ms(), 42_000);
            p.reset();
            assert_eq!(p.mode(), Mode::Loading);
        });
    }
}
