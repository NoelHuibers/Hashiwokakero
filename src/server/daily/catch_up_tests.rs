//! Catching up a missed daily: only the oldest day of an open gap, never after the solution was
//! shown or a flag, verified like a ranked finish, and the save spent only at a finish that is
//! still in time. See `docs/streak-saves.md`.

use common::{Island, Pos, Puzzle};
use libsql::{Connection, params};

use super::catch_up::{finish, offer, start};
use super::streak::SavesFrom;
use super::*;
use crate::model::{ApiError, MS_PER_DAY, Stamp};
use crate::server::db::TestConn;

async fn db(name: &str) -> TestConn {
    TestConn::new(&format!("catch-up-{name}")).await
}

async fn user(conn: &Connection, name: &str, registered: bool) -> i64 {
    conn.execute(
        "INSERT INTO users (username, name, created_at) VALUES (?1, ?2, 0)",
        params![registered.then_some(name), name],
    )
    .await
    .unwrap();
    conn.last_insert_rowid()
}

async fn ranked(conn: &Connection, user: i64, days: impl IntoIterator<Item = i64>) {
    for day in days {
        conn.execute(
            "INSERT INTO attempts (user_id, day, started_at, finished_at, time_ms) VALUES (?1, ?2, 0, 60000, 60000)",
            params![user, day],
        )
        .await
        .unwrap();
    }
}

/// Two islands with one bridge between them: the solution is `[1]`.
fn pair() -> Puzzle {
    let island = |x| Island {
        pos: Pos { x, y: 0 },
        required: 1,
    };
    Puzzle::new(3, 1, vec![island(0), island(2)])
}

const SOLVED: [u8; 1] = [1];

/// The daily of `day` is [`pair`], instead of a generated one.
async fn daily(conn: &Connection, day: i64) {
    conn.execute(
        "INSERT INTO dailies (day, difficulty, puzzle, solution, created_at) VALUES (?1, 'easy', ?2, '[1]', 0)",
        params![day, serde_json::to_string(&pair()).unwrap()],
    )
    .await
    .unwrap();
}

/// A registered player who played `days` ranked.
async fn player(conn: &Connection, name: &str, days: std::ops::RangeInclusive<i64>) -> i64 {
    let id = user(conn, name, true).await;
    ranked(conn, id, days).await;
    id
}

#[track_caller]
fn error<T: std::fmt::Debug>(result: Result<T, ServerFnError>) -> ApiError {
    let e = result.expect_err("should have failed");
    ApiError::from_message(&e.to_string()).unwrap_or_else(|| panic!("{e}"))
}

/// Now, `hours` into today.
fn at(hours: i64) -> i64 {
    today() * MS_PER_DAY + hours * 3_600_000
}

async fn number(conn: &Connection, sql: &str) -> i64 {
    let mut rows = conn.query(sql, ()).await.unwrap();
    rows.next().await.unwrap().unwrap().get(0).unwrap()
}

/// A run of 29 days, yesterday missed, caught up: the streak goes on at 30, a save is spent,
/// the Streak 30 stamp comes with it, and the profiles show it at once.
#[tokio::test]
async fn a_catch_up_keeps_the_streak_and_spends_a_save() {
    let conn = db("keeps").await;
    let today = today();
    let _saves = SavesFrom::set(Some(today - 60));
    let aiko = player(&conn, "aiko", today - 30..=today - 2).await;
    daily(&conn, today - 1).await;

    // The stamps the ranked days earned, already announced
    sync_stamps(&conn, aiko, true).await.unwrap();
    // Before: the gap is open, the profile cached
    let before = stats(&conn, aiko).await.unwrap();
    assert_eq!(
        (before.current_streak, before.best_streak, before.saves),
        (29, 29, 2)
    );
    let cached = stats::cached_profile_of(&conn, aiko)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(cached.stats.current_streak, 29);

    let offered = offer(&conn, aiko, at(9)).await.unwrap().unwrap();
    assert_eq!(
        (offered.day, offered.streak, offered.saves),
        (today - 1, 29, 2)
    );
    assert_eq!(offered.missed, [today - 1]);
    // Not started: no puzzle yet
    assert_eq!((offered.puzzle, offered.started_at), (None, None));

    let started = start(&conn, aiko, today - 1, at(9)).await.unwrap();
    assert_eq!(started.puzzle, Some(pair()));
    assert_eq!(started.started_at, Some(at(9)));
    // Starting again keeps the clock
    let again = start(&conn, aiko, today - 1, at(10)).await.unwrap();
    assert_eq!(again.started_at, Some(at(9)));
    let offered = offer(&conn, aiko, at(10)).await.unwrap().unwrap();
    assert_eq!(
        (offered.puzzle, offered.started_at),
        (Some(pair()), Some(at(9)))
    );
    // Starting costs nothing
    assert_eq!(stats(&conn, aiko).await.unwrap().saves, 2);

    // Not solved: refused, nothing counts
    assert_eq!(
        error(finish(&conn, aiko, today - 1, vec![0], at(11)).await),
        ApiError::NotSolved
    );
    assert_eq!(
        error(finish(&conn, aiko, today - 1, vec![1, 1], at(11)).await),
        ApiError::WrongPuzzle
    );

    let done = finish(&conn, aiko, today - 1, SOLVED.to_vec(), at(11))
        .await
        .unwrap();
    assert_eq!(done.day, today - 1);
    assert_eq!(done.time_ms, 2 * 3_600_000);
    assert_eq!((done.streak, done.saves), (30, 1));
    assert_eq!(done.missed, Vec::<i64>::new());
    assert_eq!(done.stamps, [Stamp::Streak30]);

    let after = stats(&conn, aiko).await.unwrap();
    assert_eq!(
        (
            after.current_streak,
            after.best_streak,
            after.saves,
            after.solved
        ),
        (30, 30, 1, 29)
    );
    let day = after.recent.iter().find(|d| d.day == today - 1).unwrap();
    assert_eq!(
        (day.time_ms, day.rank, day.caught_up),
        (Some(2 * 3_600_000), None, true)
    );
    // The stamp is stored, not only announced
    let (book, new) = sync_stamps(&conn, aiko, true).await.unwrap();
    assert_eq!(new, Vec::<Stamp>::new());
    assert!(
        book.iter()
            .any(|p| p.stamp == Stamp::Streak30 && p.earned_at.is_some())
    );
    // The cached profile was renewed
    let cached = stats::cached_profile_of(&conn, aiko)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(cached.stats.current_streak, 30);

    // A finish sent again (a lost answer) answers the same and spends nothing more
    let resent = finish(&conn, aiko, today - 1, SOLVED.to_vec(), at(12))
        .await
        .unwrap();
    assert_eq!(
        (resent.time_ms, resent.streak, resent.saves),
        (2 * 3_600_000, 30, 1)
    );
    assert_eq!(resent.stamps, Vec::<Stamp>::new());
    // Nothing left to catch up
    assert_eq!(offer(&conn, aiko, at(12)).await.unwrap(), None);
    // Nothing ranked about it
    assert_eq!(
        number(
            &conn,
            &format!("SELECT COUNT(*) FROM attempts WHERE day = {}", today - 1)
        )
        .await,
        0
    );
}

/// Only the oldest day of the open gap: not the newer one, not today, not a day outside it.
#[tokio::test]
async fn only_the_oldest_missed_day_can_be_caught_up() {
    let conn = db("oldest").await;
    let today = today();
    let _saves = SavesFrom::set(Some(today - 60));
    // Two weeks: two saves, then two days missed
    let ben = player(&conn, "ben", today - 16..=today - 3).await;
    for day in [today - 2, today - 1] {
        daily(&conn, day).await;
    }
    let offered = offer(&conn, ben, at(9)).await.unwrap().unwrap();
    assert_eq!(offered.day, today - 2);
    assert_eq!(offered.missed, [today - 2, today - 1]);
    for day in [today - 1, today, today - 3, today - 5] {
        assert_eq!(
            error(start(&conn, ben, day, at(9)).await),
            ApiError::CatchUpClosed,
            "{}",
            day - today
        );
    }
    assert_eq!(
        number(&conn, "SELECT COUNT(*) FROM catch_ups").await,
        0,
        "a refused start writes nothing"
    );
    // A finish without a start
    assert_eq!(
        error(finish(&conn, ben, today - 2, SOLVED.to_vec(), at(9)).await),
        ApiError::NotStarted
    );

    start(&conn, ben, today - 2, at(9)).await.unwrap();
    let done = finish(&conn, ben, today - 2, SOLVED.to_vec(), at(10))
        .await
        .unwrap();
    // The second day is next, with the save left
    assert_eq!((done.streak, done.saves), (15, 1));
    assert_eq!(done.missed, [today - 1]);
    assert_eq!(
        offer(&conn, ben, at(10)).await.unwrap().unwrap().day,
        today - 1
    );
    start(&conn, ben, today - 1, at(10)).await.unwrap();
    let done = finish(&conn, ben, today - 1, SOLVED.to_vec(), at(11))
        .await
        .unwrap();
    assert_eq!((done.streak, done.saves, done.missed.len()), (16, 0, 0));
}

/// A day with the solution shown or a flagged run can't be caught up, nor one without a save.
#[tokio::test]
async fn no_catch_up_after_the_solution_a_flag_or_without_a_save() {
    let conn = db("blocked").await;
    let today = today();
    let _saves = SavesFrom::set(Some(today - 60));
    let revealed = player(&conn, "revealed", today - 8..=today - 2).await;
    let flagged = player(&conn, "flagged", today - 8..=today - 2).await;
    // Six days: no save yet
    let no_save = player(&conn, "nosave", today - 7..=today - 2).await;
    daily(&conn, today - 1).await;
    conn.execute(
        "INSERT INTO attempts (user_id, day, started_at, revealed) VALUES (?1, ?2, 0, 1)",
        params![revealed, today - 1],
    )
    .await
    .unwrap();
    conn.execute(
        "INSERT INTO attempts (user_id, day, started_at, finished_at, time_ms, flag) VALUES (?1, ?2, 0, 1, 1, 'review')",
        params![flagged, today - 1],
    )
    .await
    .unwrap();
    for player in [revealed, flagged, no_save] {
        assert_eq!(offer(&conn, player, at(9)).await.unwrap(), None);
        assert_eq!(
            error(start(&conn, player, today - 1, at(9)).await),
            ApiError::CatchUpClosed
        );
    }
    // A day started and not finished can be caught up
    let started = player(&conn, "started", today - 8..=today - 2).await;
    conn.execute(
        "INSERT INTO attempts (user_id, day, started_at) VALUES (?1, ?2, 0)",
        params![started, today - 1],
    )
    .await
    .unwrap();
    assert_eq!(
        offer(&conn, started, at(9)).await.unwrap().unwrap().day,
        today - 1
    );
}

/// The window closes between the start and the finish: the finish doesn't count, no save is
/// spent, and the answer says so. The same if the solution of the day was shown meanwhile.
#[tokio::test]
async fn a_finish_after_the_window_closed_counts_nothing() {
    let conn = db("closed").await;
    let today = today();
    let _saves = SavesFrom::set(Some(today - 60));
    let late = player(&conn, "late", today - 8..=today - 2).await;
    let shown = player(&conn, "shown", today - 8..=today - 2).await;
    daily(&conn, today - 1).await;
    for player in [late, shown] {
        start(&conn, player, today - 1, at(9)).await.unwrap();
    }
    // Two days later the gap (yesterday) lies three days back
    assert_eq!(
        error(
            finish(
                &conn,
                late,
                today - 1,
                SOLVED.to_vec(),
                at(9) + 2 * MS_PER_DAY
            )
            .await
        ),
        ApiError::CatchUpClosed
    );
    // Its ranked run of the day, still open, gave up
    conn.execute(
        "INSERT INTO attempts (user_id, day, started_at, revealed) VALUES (?1, ?2, 0, 1)",
        params![shown, today - 1],
    )
    .await
    .unwrap();
    assert_eq!(
        error(finish(&conn, shown, today - 1, SOLVED.to_vec(), at(10)).await),
        ApiError::CatchUpClosed
    );
    assert_eq!(
        number(
            &conn,
            "SELECT COUNT(*) FROM catch_ups WHERE finished_at IS NOT NULL"
        )
        .await,
        0
    );
    let s = stats(&conn, late).await.unwrap();
    assert_eq!((s.current_streak, s.saves), (7, 1));
}

/// A guest has streaks and saves like anyone, and catches up the same way.
#[tokio::test]
async fn a_guest_catches_up_too() {
    let conn = db("guest").await;
    let today = today();
    let _saves = SavesFrom::set(Some(today - 60));
    let guest = user(&conn, "Brave Heron 42", false).await;
    ranked(&conn, guest, today - 8..=today - 2).await;
    daily(&conn, today - 1).await;
    assert_eq!(
        offer(&conn, guest, at(9)).await.unwrap().unwrap().day,
        today - 1
    );
    start(&conn, guest, today - 1, at(9)).await.unwrap();
    let done = finish(&conn, guest, today - 1, SOLVED.to_vec(), at(9) + 75_000)
        .await
        .unwrap();
    assert_eq!((done.time_ms, done.streak, done.saves), (75_000, 8, 0));
    let s = profile(&conn, guest).await.unwrap().unwrap().stats;
    assert_eq!(s.current_streak, 8);
}

/// While saves are off there is nothing to catch up.
#[tokio::test]
async fn without_saves_there_is_nothing_to_catch_up() {
    let conn = db("off").await;
    let today = today();
    let _saves = SavesFrom::set(None);
    let aiko = player(&conn, "aiko", today - 30..=today - 2).await;
    daily(&conn, today - 1).await;
    assert_eq!(offer(&conn, aiko, at(9)).await.unwrap(), None);
    assert_eq!(
        error(start(&conn, aiko, today - 1, at(9)).await),
        ApiError::CatchUpClosed
    );
}
