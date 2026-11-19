//! The offer to catch up a missed daily with a streak save (see `docs/streak-saves.md`), beside
//! today's daily: before the player starts it and after they're done, not while they play.

use leptos::prelude::*;
use leptos_router::components::A;

use crate::components::record::SaveMarks;
use crate::components::ui::card::Card;
use crate::i18n::{t, t_string, use_i18n};
use crate::lang::{localized, weekday_name};
use crate::model::{CATCH_UP_DAYS, CatchUp, weekday};

use super::state::Daily;

/// The card: the missed day, the streak it keeps, the saves held, and the way to the catch-up.
#[component]
pub(super) fn CatchUpOffer(daily: Daily, offer: RwSignal<Option<CatchUp>>) -> impl IntoView {
    let i18n = use_i18n();
    // Not while today's daily is being played: it would only distract
    let shown = move || {
        offer.with(Option::is_some)
            && (!daily.started()
                || daily.finished()
                || daily.info.with(|i| {
                    i.as_ref()
                        .and_then(|i| i.attempt.as_ref())
                        .is_some_and(|a| a.revealed)
                }))
    };
    move || {
        if !shown() {
            return None;
        }
        let c = offer.get()?;
        let today = daily.info.with(|i| i.as_ref().map(|i| i.day));
        // The gap's oldest day closes with today's daily
        let last_chance = today.is_some_and(|today| c.day <= today - CATCH_UP_DAYS);
        let href = move || localized(i18n.get_locale(), "/catch-up");
        let (day, streak, saves) = (c.day, c.streak, c.saves);
        Some(view! {
            <Card class="gap-3 border-primary/40 px-5" attr:data-testid="catch-up-offer">
                <div class="flex items-center gap-3">
                    <span class="hanko grid size-11 shrink-0 rotate-[-6deg] place-items-center rounded-lg font-pixel text-2xl">
                        "補"
                    </span>
                    <div class="min-w-0">
                        <p class="font-pixel text-xs tracking-[0.3em] text-primary">"補習 · hoshū"</p>
                        <h2 class="text-lg font-black leading-tight">
                            {move || t_string!(i18n, daily.catch_up.offer_title, weekday = weekday_name(i18n.get_locale(), weekday(day)))}
                        </h2>
                    </div>
                </div>
                <p class="text-sm leading-relaxed text-muted-foreground">
                    {move || t_string!(i18n, daily.catch_up.offer_text, count = streak)}
                </p>
                {last_chance.then(|| view! {
                    <p class="text-sm font-medium text-primary">{t!(i18n, daily.catch_up.offer_last)}</p>
                })}
                <div class="flex flex-wrap items-center justify-between gap-3">
                    <span class="flex items-center gap-2 text-xs text-muted-foreground">
                        {t!(i18n, daily.catch_up.saves)} <SaveMarks saves class="text-base" />
                    </span>
                    <A
                        href=href
                        attr:class="inline-flex min-h-10 items-center justify-center gap-2 rounded-md bg-primary px-4 text-sm font-bold text-primary-foreground shadow-xs hover:bg-primary/90"
                        attr:data-testid="catch-up-link"
                    >
                        {t!(i18n, daily.catch_up.offer_button)}
                        <span class="font-pixel" aria-hidden="true">"補"</span>
                    </A>
                </div>
            </Card>
        })
    }
}
