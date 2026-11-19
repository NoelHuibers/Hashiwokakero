//! A player's daily record, on the account page and on their profile: stat tiles and the
//! calendar of the last weeks.

use leptos::prelude::*;

use crate::i18n::{t, t_string, td_string, use_i18n};
use crate::lang::date_short;
use crate::model::{MAX_SAVES, UserStats, date_string, format_score};

#[component]
fn StatTile(label: String, jp: &'static str, value: String) -> impl IntoView {
    view! {
        <div class="flex flex-col items-center rounded-lg border bg-background px-2 py-3">
            <span class="font-pixel text-2xl tabular-nums leading-tight">{value}</span>
            <span class="text-center text-[10px] font-bold uppercase leading-tight tracking-wider text-muted-foreground">
                {label}
            </span>
            <span class="font-pixel text-[10px] leading-tight text-primary/80">{jp}</span>
        </div>
    }
}

/// The streak saves held, as marks: `●` for each one held, `○` for each one that could still be
/// earned (see `docs/streak-saves.md`).
pub fn save_marks(saves: i64) -> String {
    let held = usize::try_from(saves.clamp(0, MAX_SAVES)).unwrap_or_default();
    let max = usize::try_from(MAX_SAVES).unwrap_or_default();
    format!("{}{}", "●".repeat(held), "○".repeat(max - held))
}

/// The saves held, with what they are in a tooltip (and for screen readers).
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Leptos components take their props by value"
)]
pub fn SaveMarks(saves: i64, #[prop(optional, into)] class: String) -> impl IntoView {
    let i18n = use_i18n();
    let text = move || t_string!(i18n, account.stats.saves, count = saves, max = MAX_SAVES);
    view! {
        <span
            class=format!("font-pixel tracking-[0.2em] text-primary {class}")
            role="img"
            aria-label=text
            data-tooltip=text
            data-testid="save-marks"
        >
            {save_marks(saves)}
        </span>
    }
}

/// The last weeks as a grid of pixel squares, gold for top 3 finishes, a 補 stamp for a day
/// caught up later.
#[component]
fn Calendar(stats: UserStats) -> impl IntoView {
    let i18n = use_i18n();
    let locale = i18n.get_locale_untracked();
    view! {
        <div class="grid grid-cols-7 gap-1.5">
            {stats
                .recent
                .into_iter()
                .map(|d| {
                    let date = date_short(locale, d.day);
                    if d.caught_up {
                        // The player's own time, without a rank; others only see the day caught up
                        let time = d.time_ms.map_or_default(|t| format!(" · {}", format_score(t)));
                        let title = format!("{date}{time} · {}", td_string!(locale, account.caught_up));
                        return view! {
                            <div
                                class="hanko-ink grid aspect-square place-items-center rounded-[3px] font-pixel text-[10px] leading-none"
                                data-tooltip=title
                                data-date=date_string(d.day)
                                data-caught-up=""
                            >
                                "補"
                            </div>
                        }
                            .into_any();
                    }
                    let (class, title) = match (d.time_ms, d.rank) {
                        (Some(t), r) => {
                            let rank = r
                                .map_or_default(|rank| format!(" · {}", td_string!(locale, account.calendar_rank, rank)));
                            (
                                if r.is_some_and(|r| r <= 3) { "bg-[var(--px-gold)]" } else { "bg-[var(--px-grass)]" },
                                format!("{date} · {}{rank}", format_score(t)),
                            )
                        }
                        _ => ("bg-muted", format!("{date} · {}", td_string!(locale, account.not_solved))),
                    };
                    view! {
                        <div
                            class=format!("aspect-square rounded-[3px] border border-black/5 {class}")
                            data-tooltip=title
                            data-date=date_string(d.day)
                        ></div>
                    }
                        .into_any()
                })
                .collect_view()}
        </div>
    }
}

/// The stat tiles, then the calendar. Two blocks, laid out by the parent.
#[component]
pub fn Record(stats: UserStats) -> impl IntoView {
    let i18n = use_i18n();
    let s = stats;
    // Ranked days only, like the solved count
    let week = s
        .recent
        .iter()
        .rev()
        .take(7)
        .filter(|d| !d.caught_up && d.time_ms.is_some())
        .count();
    // While a missed day can still be caught up, the streak runs on past the best one, which only
    // counts runs without a gap (`model::streak_state`)
    let best = s.best_streak.max(s.current_streak);
    let saves = s.saves;
    view! {
        <div class="grid grid-cols-3 gap-2">
            <StatTile label=t_string!(i18n, account.stats.solved).to_string() jp="解" value=s.solved.to_string() />
            <div class="flex flex-col items-center rounded-lg border bg-background px-2 py-3" data-testid="streak-tile">
                <span class="font-pixel text-2xl tabular-nums leading-tight">{s.current_streak.to_string()}</span>
                <span class="text-center text-[10px] font-bold uppercase leading-tight tracking-wider text-muted-foreground">
                    {t_string!(i18n, account.stats.streak).to_string()}
                </span>
                <span class="flex items-center gap-1.5 font-pixel text-[10px] leading-tight text-primary/80">
                    "連続" <SaveMarks saves />
                </span>
            </div>
            <StatTile label=t_string!(i18n, account.stats.best).to_string() jp="最長" value=best.to_string() />
            <StatTile
                label=t_string!(i18n, account.stats.fastest).to_string()
                jp="最速"
                value=s.best_time_ms.map_or_else(|| "–".into(), format_score)
            />
            <StatTile
                label=t_string!(i18n, account.stats.average).to_string()
                jp="平均"
                value=s.average_time_ms.map_or_else(|| "–".into(), format_score)
            />
            <StatTile label=t_string!(i18n, account.stats.week).to_string() jp="週" value=week.to_string() />
            <StatTile
                label=t_string!(i18n, account.stats.month).to_string()
                jp="月"
                value=s.month_rank.map_or_else(|| "–".into(), |r| format!("#{r}"))
            />
            <StatTile label=t_string!(i18n, account.stats.points).to_string() jp="点" value=s.month_points.to_string() />
            <StatTile
                label=t_string!(i18n, account.stats.medals).to_string()
                jp="金銀銅"
                value=format!("{}·{}·{}", s.gold, s.silver, s.bronze)
            />
        </div>
        <div class="flex flex-col gap-2">
            <p class="text-xs font-bold uppercase tracking-[0.16em] text-muted-foreground">
                {t!(i18n, account.last_weeks)}
            </p>
            <Calendar stats=s />
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_marks_show_the_saves_held_of_the_most() {
        assert_eq!(save_marks(0), "○○");
        assert_eq!(save_marks(1), "●○");
        assert_eq!(save_marks(2), "●●");
        assert_eq!(save_marks(5), "●●");
        assert_eq!(save_marks(-1), "○○");
    }
}
