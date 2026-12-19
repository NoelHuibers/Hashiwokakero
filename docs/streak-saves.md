# Streak saves

A missed daily doesn't have to end a streak. Players earn **saves** by playing, and a save
lets them **catch up** a daily they missed: they solve it a day or two late, unranked, and it
counts for the streak.

## Rules

- **Earning.** Every 7th day in a row earns a save, at most 2 held at once. Days from
  [`SAVES_FROM`](#rollout) on count, which is the launch day, so players start with the saves
  their history earned them.
- **Missing a day.** The streak stays open while the days missed since the last counted day
  are no more than the saves held and all lie within the last 2 days. Today is never missed
  before it ends.
- **Catching up.** The daily page offers the oldest missed day: "You missed Tuesday: catch up
  (1 of 2 saves)". The player solves that day's daily. When they finish, one save is spent and
  the day counts: **+1** to the streak, as any solved day.
- **Too late.** Once a gap is longer than the saves held, or its oldest day is more than 2
  days back, the streak breaks. Unspent saves stay.

Details:

- **Oldest first.** Only the oldest missed day of the open gap can be caught up, so a save is
  never spent on a day after a gap that can't be filled.
- **Spent at the finish.** Starting a catch-up and leaving costs nothing. The finish is
  checked again: if the window closed meanwhile it doesn't count and no save is spent.
- **No catch-up after "show solution" or a flag.** A day with a revealed or flagged run can't
  be caught up (otherwise "show solution, then catch up" gets around the rule). A day started
  and not finished can.
- **Unranked, private.** A catch-up has no rank, medal, monthly points, banzuke place, rival
  head-to-head, race or public replay. The player sees their own time.
- **Streaks only.** Caught-up days count for the current and best streak, the Streak 7/30/100
  stamps, the hall of fame streaks and the `best_streak` leaderboard on Google Play and Game
  Center. Everything else (solved count, other stamps, times, averages) stays ranked-only.
- **Earning includes caught-up days.** A caught-up day is a day of the streak, so it can be
  the 7th of a run and earn the next save.
- **Copying.** Yesterday's replays are public, so a catch-up could be copied. With at most one
  save a week and nothing ranked at stake, that's accepted.

## How it's computed

Saves aren't stored. They follow from the counted days, walked in day order, by one pure
function in `model/calendar.rs` (it replaces `streaks()`):

```
streak_state(ranked, caught_up, today, saves_from) -> StreakState {
    current, best,   // as today
    saves,           // held now, 0..=2
    missed,          // the open gap that can still be caught up, oldest first, else empty
}
```

- `ranked`: days with a ranked finish (as today: finished, not revealed, not flagged);
  `caught_up`: days of finished catch-ups, only those from `saves_from` on count (none with
  `None`). A day is in at most one of them; if it is in both anyway, it counts once, as ranked.
  The function also takes the days with a revealed or flagged run, which can't be caught up.
- Walking the days: a day right after the previous counted day extends the run, any other
  starts a new one. On days from `saves_from` on, every 7th day of the run (counted from
  `saves_from` or the run's start, whichever is later) earns a save up to 2; a caught-up day
  spends one where it lies (first, then it can earn one as the 7th day). Saves carry over when
  a run ends. The days after an open gap are a run of their own until the gap is caught up.
- The open gap: the latest run of missed days before today. It stays open if all its days
  lie in `today - 2 ..= today - 1`, none of them has a revealed or flagged run, and it isn't
  longer than the saves held. Its days are `missed`, and the current streak is the run before
  it plus the counted days after it (a gap that isn't open breaks the run, as now). `best` only
  counts runs without a gap, so it's exact (the stamps and the hall of fame need that); while a
  gap is open, `current` can be up to 2 more than `best`.
- Every reader goes through this function: `UserStats` (record tiles, profile), rivals,
  stamps, games leaderboards, the catch-up checks and the last call. The hall of fame ranks
  everyone in one SQL query: it takes the union of ranked and caught-up days, so its best
  streaks are exact; its current streak doesn't know about saves, an open gap breaks it there
  (for at most 2 days, and it only breaks ties). Rivals start from the same query and then take
  `streak_state`'s streaks, as the profiles show them. The last call looks at the players whose
  last counted day is at most 3 days back, and walks the history only of those without
  yesterday.

## Storage

Catch-ups have their own table instead of a column on `attempts`: some 66 queries read
`attempts` and decide what's ranked with `revealed = 0 AND flag IS NULL`, and any that missed
a new column would leak late solves into rankings.

```sql
CREATE TABLE IF NOT EXISTS catch_ups (
    user_id     INTEGER NOT NULL,
    day         INTEGER NOT NULL,   -- the daily caught up
    started_at  INTEGER NOT NULL,
    finished_at INTEGER,            -- NULL while playing
    time_ms     INTEGER,
    PRIMARY KEY (user_id, day)
);
```

Account deletion deletes the player's rows, guest merging moves them like `attempts`, guest
cleanup removes them with the guest. When merging, a ranked finish of the day (the account's,
or the guest's that moves over) wins over a catch-up of it, and of two catch-ups of a day the
account's stays. The privacy page lists them with the daily results. A finish invalidates the
player's cached profile.

A catch-up's time is the player's own: `UserStats::recent` has it for the player, the public
profile only shows that the day was caught up.

## Shown

- **Calendar and recent results:** a caught-up day shows its time without a rank and a 補
  ("make up") stamp (`DayResult::caught_up`).
- **Streak tile:** the saves held as small marks (●○), with a tooltip.
- **Daily page:** with an open gap, the catch-up offer above or after today's daily.
- **Last call** ([notifications](notifications.md)): goes to players whose streak is open,
  not only to those who solved yesterday, when today's daily isn't done or the open gap closes
  at the end of today. With an open gap the text says so: "Catch up Tuesday to keep your
  12-day streak".

## Rollout

`SAVES_FROM: Option<i64>` in `model/calendar.rs`. `None` behaves exactly as before (no saves,
no gap stays open). The first PR adds everything behind `None`; the second, which makes catch-ups
playable, sets it (see below for the day).

1. **Core:** `streak_state` with tests, `catch_ups` table, deletion/merge/cleanup, every
   reader switched over (stats, rivals, stamps, games leaderboards, hall of fame, last call
   eligibility). No visible change.
2. **Catch-up:** server functions to start and finish a catch-up (checks above, solution
   verified on the server), daily page offer and unranked play, 補 on the calendar, saves on
   the streak tile, last call text, all languages, e2e. Sets `SAVES_FROM`.

`SAVES_FROM` is `Some(LAUNCH_DAY)`, 2026-10-17. Step 2 shipped on 2026-12-19, and instead of
everyone starting at 0, the whole history earns saves under the same rules: a player with 14
days in a row at any point starts with 2, with 7 to 13 with 1. No catch-up existed before the
release, so best streaks, stamps and ranks don't change; what can change at the release is that
a player who missed one of the last two dailies and holds saves sees that gap open, with the
catch-up offer, instead of a broken streak. The server can
override it with `HASHI_SAVES_FROM` (a day number, or `off`): the browser tests' servers run
with `off`, their seeded days are relative to today and a fixed day would give the seeded
players saves and open gaps as the days go by; the catch-up spec starts its own with saves
from a month back. The unit tests have no saves unless they set them (`SavesFrom::set`).

## How step 2 plays it

Decisions where the rules above leave room:

- **Its own page.** The catch-up is played at `/catch-up`, linked from the offer card on the
  daily page. The card sits in the daily page's side column: at the top before today's daily
  is started, under the result card once it's done, hidden while today's daily is played (on
  phones the column comes after the board). The page shows the missed day's header (its
  weekday stamp, date, number) with a "補 Catch-up · unranked" badge. Its board is kept in the
  browser under `hashi.catchup.v1`, apart from today's (`hashi.daily.v1`), so neither ever
  shows the other's bridges; a reload restores it by the puzzle, like the daily.
- **No help.** No hints, checks or giving up in a catch-up: `catch_ups` has no columns for
  them, and the time is the player's own anyway. Leaving costs nothing; another start keeps
  the clock of the first.
- **Verified, nothing more.** The finish checks the board like a ranked submit
  (`check_bridges`, `Board::check`), with no move log, flag, rank, rank clock or replay. The
  time is the server's receipt of the finish minus the start. A finish sent again after it
  counted (a lost answer) answers the same and spends nothing.
- **One error for every closed door.** Not the oldest day of an open gap, a revealed or flagged
  run, no save, or a window that closed: `E:catch_up_closed`, "This daily can't be caught up
  any more. No save was spent." At the finish the page shows it as its own card ("Too late to
  catch up") instead of a toast.
- **Two missed days.** The finish card offers the second one right away.
- **Best streak.** The record tiles show `max(current, best)` as the best streak. The hall of
  fame's current streak never exceeds its best (an open gap breaks it there), and the rivals
  board shows no best.
- **Saves are public.** The marks show on the streak tile wherever it is: the own account and
  the public profile (unlike a catch-up's time). The "This week" tile counts ranked days only,
  like the solved count.
- **Last call.** With an open gap it names the gap's oldest day and the current streak. Once
  today's daily is done it still comes if that day closes tonight (`today - 2`), and a device
  doesn't get it any more once the day is caught up. A gap of yesterday alone stays open until
  tomorrow, so with today's daily done there is no last call for it.
- **Words.** "Save" is a joker in German, French and Dutch, a comodín, jolly or coringa in
  Spanish, Italian and Portuguese, a lifeline (koło ratunkowe) in Polish, an insurance
  (страховка) in Russian and Ukrainian, a 补签卡/補簽卡 (make-up card) in Chinese, a 보호권 in
  Korean, 救済 in Japanese. Inflected languages (Polish, Russian, Ukrainian, Turkish) name the
  weekday after a colon, so it never needs a case ending.
