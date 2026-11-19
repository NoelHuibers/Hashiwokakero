//! Catching up a missed daily with a streak save, see `docs/streak-saves.md`.
//!
//! Only the oldest day of the player's open gap, unranked, solved a day or two late. The
//! solution is checked here as a ranked one is, the save is spent at the finish.

use common::Board;
use leptos::prelude::ServerFnError;
use libsql::{Connection, TransactionBehavior, params};

use super::attempt::check_bridges;
use super::stamps::sync;
use super::streak::{days_of, saves_from};
use super::{get_or_create, stats};
use crate::model::{ApiError, CatchUp, CatchUpResult, StreakState, daily_difficulty, day_of};
use crate::server::db::db_err;
use crate::server::now_ms;

/// The player's streak on `today`.
async fn state(conn: &Connection, user: i64, today: i64) -> Result<StreakState, ServerFnError> {
    let saves_from = saves_from();
    Ok(days_of(conn, user, saves_from)
        .await?
        .state(today, saves_from))
}

/// `(started_at, finished_at, time_ms)` of the player's catch-up of `day`.
async fn row(
    conn: &Connection,
    user: i64,
    day: i64,
) -> Result<Option<(i64, Option<i64>, Option<i64>)>, ServerFnError> {
    let mut rows = conn
        .query(
            "SELECT started_at, finished_at, time_ms FROM catch_ups WHERE user_id = ?1 AND day = ?2",
            params![user, day],
        )
        .await
        .map_err(db_err)?;
    match rows.next().await.map_err(db_err)? {
        Some(row) => Ok(Some((
            row.get(0).map_err(db_err)?,
            row.get(1).map_err(db_err)?,
            row.get(2).map_err(db_err)?,
        ))),
        None => Ok(None),
    }
}

/// The day of `state` that can be caught up now, if it is `day`.
fn check_day(state: &StreakState, day: i64) -> Result<(), ServerFnError> {
    if state.missed.first() == Some(&day) {
        Ok(())
    } else {
        Err(ApiError::CatchUpClosed.into())
    }
}

/// What the player can catch up at `now`: the oldest day of their open gap, with its puzzle once
/// started. `None` without an open gap.
pub async fn offer(
    conn: &Connection,
    user: i64,
    now: i64,
) -> Result<Option<CatchUp>, ServerFnError> {
    let state = state(conn, user, day_of(now)).await?;
    let Some(&day) = state.missed.first() else {
        return Ok(None);
    };
    let started_at = row(conn, user, day)
        .await?
        .filter(|r| r.1.is_none())
        .map(|r| r.0);
    let puzzle = match started_at {
        Some(_) => Some(get_or_create(conn, day).await?.puzzle),
        None => None,
    };
    Ok(Some(CatchUp {
        day,
        difficulty: daily_difficulty(day),
        streak: state.current,
        saves: state.saves,
        missed: state.missed,
        puzzle,
        started_at,
        server_now: now_ms(),
    }))
}

/// Starts the clock of a catch-up of `day` (once: another start keeps it running) and returns
/// the puzzle. Costs nothing: the save is spent at the finish.
pub async fn start(
    conn: &Connection,
    user: i64,
    day: i64,
    now: i64,
) -> Result<CatchUp, ServerFnError> {
    let state = state(conn, user, day_of(now)).await?;
    check_day(&state, day)?;
    let puzzle = get_or_create(conn, day).await?.puzzle;
    conn.execute(
        "INSERT OR IGNORE INTO catch_ups (user_id, day, started_at) VALUES (?1, ?2, ?3)",
        params![user, day, now],
    )
    .await
    .map_err(db_err)?;
    let started_at = row(conn, user, day)
        .await?
        .ok_or_else(|| ApiError::Internal.fail())?
        .0;
    Ok(CatchUp {
        day,
        difficulty: daily_difficulty(day),
        streak: state.current,
        saves: state.saves,
        missed: state.missed,
        puzzle: Some(puzzle),
        started_at: Some(started_at),
        server_now: now_ms(),
    })
}

/// Verifies the solved board of a catch-up and counts the day, spending a save.
///
/// The window is checked again: if the day can't be caught up any more at `now` (it's no longer
/// the oldest of an open gap), nothing is written and the answer is
/// [`ApiError::CatchUpClosed`]. A finish sent again answers as the first did. Like a ranked
/// finish it renews the cached profiles and the player's stamps (the streak ones).
pub async fn finish(
    conn: &Connection,
    user: i64,
    day: i64,
    bridges: Vec<u8>,
    now: i64,
) -> Result<CatchUpResult, ServerFnError> {
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .await
        .map_err(db_err)?;
    let (started_at, finished_at, time_ms) = row(&tx, user, day)
        .await?
        .ok_or_else(|| ApiError::NotStarted.fail())?;
    let time_ms = if finished_at.is_some() {
        // Sent again after a lost answer
        time_ms.ok_or_else(|| ApiError::Internal.fail())?
    } else {
        check_day(&state(&tx, user, day_of(now)).await?, day)?;
        let daily = get_or_create(&tx, day).await?;
        let board = Board::new(daily.puzzle);
        check_bridges(&board, &bridges)?;
        if !board.check(&bridges).solved {
            return Err(ApiError::NotSolved.into());
        }
        let time_ms = now
            .checked_sub(started_at)
            .filter(|&ms| ms >= 0)
            .ok_or_else(|| ApiError::NotStarted.fail())?;
        tx.execute(
            "UPDATE catch_ups SET finished_at = ?3, time_ms = ?4
             WHERE user_id = ?1 AND day = ?2 AND finished_at IS NULL",
            params![user, day, now, time_ms],
        )
        .await
        .map_err(db_err)?;
        time_ms
    };
    tx.commit().await.map_err(db_err)?;
    stats::invalidate();
    let stamps = sync(conn, user, true).await?.1;
    let state = state(conn, user, day_of(now)).await?;
    Ok(CatchUpResult {
        day,
        time_ms,
        streak: state.current,
        saves: state.saves,
        missed: state.missed,
        stamps,
    })
}
