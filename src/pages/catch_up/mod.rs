//! Catching up a missed daily with a streak save, `/catch-up` (see `docs/streak-saves.md`).
//!
//! The oldest day of the player's open gap, played a day or two late: the daily's puzzle of that
//! day, unranked, with the clock on the server and no hints, checks or giving up. The finish
//! spends a save and the day counts for the streak; the daily page offers it.

pub mod state;

use std::time::Duration;

use common::{Board, Puzzle};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::{Meta, Title};
use leptos_router::components::A;

use crate::api::{finish_catch_up, load_catch_up, start_catch_up};
use crate::components::board::{BoardMode, BoardView};
use crate::components::celebration::{Petals, Stamp};
use crate::components::layout::use_localized;
use crate::components::record::SaveMarks;
use crate::components::stamps::announce;
use crate::components::ui::badge::{Badge, BadgeVariant};
use crate::components::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::components::ui::card::Card;
use crate::i18n::{t, t_string, use_i18n};
use crate::lang::{date_long, difficulty_name, weekday_name};
use crate::model::{
    ApiError, WEEKDAY_KANJI, daily_difficulty, daily_number, format_score, weekday,
};
use crate::pages::daily::Stat;
use crate::seo::title_text;
use crate::state::{Auth, Game, Status, error_toast};

use state::{CatchUpState, GAME_KEY, Mode};

/// The browser clock, unix time in ms.
#[expect(
    clippy::cast_possible_truncation,
    reason = "`Date.now()` is a whole number of ms, far inside the i64 range"
)]
fn browser_now() -> i64 {
    js_sys::Date::now() as i64
}

impl CatchUpState {
    /// Asks the server what can be caught up.
    fn load(self) {
        spawn_local(async move {
            match load_catch_up().await {
                Ok(offer) => {
                    if self.offer.try_get_untracked().is_some() {
                        self.show(offer, browser_now());
                    }
                }
                Err(e) => error_toast(e),
            }
        });
    }

    fn start(self) {
        let Some(day) = self.day() else { return };
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        spawn_local(async move {
            let reply = start_catch_up(day).await;
            // `try_set` gives the value back when the page is gone
            if self.busy.try_set(false).is_some() {
                return;
            }
            match reply {
                Ok(offer) => self.show(Some(offer), browser_now()),
                Err(e) => self.refused(e),
            }
        });
    }

    /// Sends the solved board.
    fn finish(self) {
        let Some(day) = self.day() else { return };
        self.busy.set(true);
        self.failed.set(false);
        let bridges = self.game.bridges.get_untracked();
        spawn_local(async move {
            let reply = finish_catch_up(day, bridges).await;
            if self.busy.try_set(false).is_some() {
                return;
            }
            match reply {
                Ok(result) => {
                    announce(&result.stamps);
                    // The best streak and the Streak stamps may have changed
                    #[cfg(feature = "csr")]
                    crate::api::native::games_sync();
                    self.result.set(Some(result));
                }
                Err(e) => {
                    self.failed.set(true);
                    self.refused(e);
                }
            }
        });
    }

    /// A start or finish the server refused: too late is an answer of its own, the rest a toast.
    fn refused(self, error: ServerFnError) {
        if ApiError::from_message(&error.to_string()) == Some(ApiError::CatchUpClosed) {
            self.closed.set(true);
        } else {
            error_toast(error);
        }
    }
}

#[component]
pub fn CatchUpPage() -> impl IntoView {
    let i18n = use_i18n();
    let auth = expect_context::<Auth>();
    let game = Game::new(GAME_KEY);
    let page = CatchUpState::new(game);

    // What can be caught up, again when the player changes
    Effect::new(move |_| {
        let user = auth.user.with(|u| u.as_ref().map(|u| u.id));
        if !auth.loaded.get() {
            return;
        }
        untrack(|| {
            page.reset();
            if user.is_some() {
                page.load();
            } else {
                page.show(None, 0);
            }
        });
    });
    // The clock (browser only)
    Effect::new(move |first: Option<()>| {
        if first.is_some() {
            return;
        }
        page.now.set(browser_now());
        if let Ok(handle) = set_interval_with_handle(
            move || {
                page.now.try_set(browser_now());
            },
            Duration::from_millis(100),
        ) {
            on_cleanup(move || handle.clear());
        }
    });
    // The board kept in the browser while it's played, and solved like every game
    Effect::new(move |_| {
        if page.mode() == Mode::Playing {
            game.save();
        }
    });
    Effect::new(move |_| {
        let solved = game
            .board
            .with(|b| game.bridges.with(|br| b.check(br).solved));
        if solved && game.status.get_untracked() == Status::Playing {
            game.status.set(Status::Won);
            crate::audio::play(crate::audio::Sfx::Win);
        }
    });
    Effect::new(move |_| {
        if page.ready_to_finish() {
            untrack(|| page.finish());
        }
    });

    let back = use_localized("/");
    view! {
        <Title text=title_text(move || format!("{} · Hashi", t_string!(i18n, daily.catch_up.meta_title))) />
        <Meta name="robots" content="noindex" />
        <section class="mx-auto flex max-w-7xl flex-col gap-5 px-4 py-6 sm:px-6" data-testid="catch-up-page"
            data-mode=move || format!("{:?}", page.mode())>
            <A href=back exact=true attr:class="w-fit text-sm text-primary hover:underline">
                "← " {t!(i18n, daily.catch_up.today)}
            </A>
            {move || match page.mode() {
                Mode::Loading => view! { <p class="text-muted-foreground">{t!(i18n, common.game.loading)}</p> }.into_any(),
                Mode::Nothing => view! { <Nothing /> }.into_any(),
                _ => view! { <Play page /> }.into_any(),
            }}
        </section>
    }
}

/// No open gap.
#[component]
fn Nothing() -> impl IntoView {
    let i18n = use_i18n();
    let daily = use_localized("/");
    view! {
        <div class="mx-auto flex max-w-xl flex-col items-center gap-4 py-16 text-center" data-testid="catch-up-nothing">
            <Stamp kanji="補" class="size-20 text-5xl" />
            <h1 class="text-2xl font-black">{t!(i18n, daily.catch_up.nothing_title)}</h1>
            <p class="text-muted-foreground">{t!(i18n, daily.catch_up.nothing_text)}</p>
            <A href=daily attr:class="rounded-md bg-primary px-4 py-2 font-medium text-primary-foreground">
                {t!(i18n, daily.catch_up.today)}
            </A>
        </div>
    }
}

/// The day caught up: its weekday, date and number, and that it's an unranked catch-up.
#[component]
fn Header(page: CatchUpState) -> impl IntoView {
    let i18n = use_i18n();
    move || {
        page.day().map(|day| {
            let difficulty = daily_difficulty(day);
            view! {
                <div class="flex items-center gap-3">
                    <span class="hanko grid size-14 shrink-0 rotate-[-4deg] place-items-center rounded-lg font-pixel text-3xl">
                        {WEEKDAY_KANJI[weekday(day)]}
                    </span>
                    <div>
                        <p class="text-xs font-bold uppercase tracking-[0.2em] text-muted-foreground">
                            {move || date_long(i18n.get_locale(), day)}
                        </p>
                        <h1 class="text-2xl font-black sm:text-3xl">
                            {t!(i18n, daily.title, number = daily_number(day))}
                        </h1>
                        <div class="mt-1 flex flex-wrap gap-1.5">
                            <Badge variant=BadgeVariant::Warning attr:data-testid="catch-up-badge">
                                "補 " {t!(i18n, daily.catch_up.badge)}
                            </Badge>
                            <Badge variant=BadgeVariant::Default>
                                {difficulty.kanji()} " " {move || difficulty_name(i18n.get_locale(), difficulty)}
                            </Badge>
                            <Badge variant=BadgeVariant::Muted>
                                {let (w, h) = difficulty.size();
                                format!("{w}×{h}")}
                            </Badge>
                        </div>
                    </div>
                </div>
            }
        })
    }
}

/// The board before the start: the day's size in the fog, what a catch-up is, and Start.
#[component]
fn Cover(page: CatchUpState) -> impl IntoView {
    let i18n = use_i18n();
    let board = Signal::derive(move || {
        let (w, h) = daily_difficulty(page.day().unwrap_or_default()).size();
        Board::new(Puzzle::empty(w, h))
    });
    let weekday_text = move || {
        page.day()
            .map_or_default(|day| weekday_name(i18n.get_locale(), weekday(day)))
    };
    view! {
        <div class="grid place-items-center" data-testid="catch-up-cover">
            <div class="col-start-1 row-start-1 w-full opacity-50 blur-[3px]" aria-hidden="true">
                <BoardView
                    board=board
                    bridges=Signal::derive(move || board.with(Board::empty_bridges))
                    mode=BoardMode::View
                    framed=true
                />
            </div>
            <div class="relative col-start-1 row-start-1 grid w-full place-items-center p-4 sm:p-8">
                <Card class="w-full max-w-sm gap-4 border-border/80 bg-card/90 px-5 py-5 shadow-2xl backdrop-blur-md sm:gap-5 sm:px-6 sm:py-6">
                    <div class="flex items-center gap-3">
                        <span class="hanko grid size-11 shrink-0 rotate-[-6deg] place-items-center rounded-lg font-pixel text-2xl">
                            "補"
                        </span>
                        <div class="min-w-0">
                            <p class="font-pixel text-xs tracking-[0.3em] text-primary">"補習 · hoshū"</p>
                            <h2 class="text-xl font-black leading-tight sm:text-2xl">
                                {move || t_string!(i18n, daily.catch_up.cover_title, weekday = weekday_text())}
                            </h2>
                        </div>
                    </div>
                    <p class="text-sm leading-relaxed text-muted-foreground">{t!(i18n, daily.catch_up.cover_lead)}</p>
                    <p class="text-xs text-muted-foreground">{t!(i18n, daily.catch_up.no_help)}</p>
                    <Button
                        size=ButtonSize::Lg
                        class="h-12 w-full text-base font-bold shadow-lg shadow-primary/25"
                        attr:disabled=move || page.busy.get()
                        attr:data-testid="catch-up-start"
                        on:click=move |_| page.start()
                    >
                        {move || if page.busy.get() {
                            t_string!(i18n, daily.cover.preparing).to_string()
                        } else {
                            format!("{} 始め", t_string!(i18n, daily.cover.start))
                        }}
                        <svg viewBox="0 0 24 24" class="size-4 rtl:-scale-x-100" fill="currentColor" aria-hidden="true">
                            <path d="M8 5v14l11-7z" />
                        </svg>
                    </Button>
                </Card>
            </div>
        </div>
    }
}

/// The page with a day to catch up: the cover or the board, and the cards beside it.
#[component]
fn Play(page: CatchUpState) -> impl IntoView {
    let i18n = use_i18n();
    let game = page.game;
    let mode = Memo::new(move |_| page.mode());
    let playing = Signal::derive(move || {
        mode.get() == Mode::Playing && game.status.get() == Status::Playing && !page.busy.get()
    });
    let board = move || {
        if mode.get() == Mode::Cover || game.status.get() == Status::Empty {
            view! { <Cover page /> }.into_any()
        } else {
            view! {
                <div class="relative">
                    <BoardView
                        board=game.board
                        bridges=game.bridges
                        mode=BoardMode::Play
                        on_cycle=Callback::new(move |(edge, delta)| game.cycle(edge, delta))
                        wrong=game.wrong
                        hint=game.hint
                        framed=true
                    />
                    <Show when=move || mode.get() == Mode::Done>
                        <Petals />
                    </Show>
                </div>
            }
            .into_any()
        }
    };
    view! {
        <div class="grid grid-cols-1 gap-6 lg:grid-cols-[minmax(0,1fr)_380px]">
            <div class="flex min-w-0 flex-col gap-4">
                <div class="flex min-h-16 flex-wrap items-end justify-between gap-3">
                    <Header page />
                    <div class="flex gap-2">
                        <Stat
                            label=Signal::derive(move || t_string!(i18n, common.game.time).to_string())
                            jp="時間"
                            value=Signal::derive(move || {
                                if mode.get() == Mode::Cover { "–".into() } else { format_score(page.elapsed_ms()) }
                            })
                        />
                        <Stat label=Signal::derive(move || t_string!(i18n, common.game.moves).to_string()) jp="手" value=Signal::derive(move || game.moves.get().to_string()) />
                    </div>
                </div>
                {board}
                <Show when=move || mode.get() == Mode::Playing>
                    <Show when=move || page.failed.get()>
                        <div role="status" class="flex flex-wrap items-center gap-3 rounded-lg border border-warning/40 bg-warning-light px-3 py-2 text-sm text-warning-dark">
                            <span>{t!(i18n, daily.submit_failed)}</span>
                            <Button variant=ButtonVariant::Outline attr:disabled=move || page.busy.get() on:click=move |_| page.finish()>
                                {t!(i18n, daily.submit_again)}
                            </Button>
                        </div>
                    </Show>
                    <div class="grid grid-cols-3 gap-2 sm:flex sm:flex-wrap">
                        <Button
                            variant=ButtonVariant::Outline
                            attr:disabled=move || !playing.get() || game.undo_stack.with(Vec::is_empty)
                            on:click=move |_| game.undo()
                        >
                            "↶ " {t!(i18n, common.game.undo)}
                        </Button>
                        <Button
                            variant=ButtonVariant::Outline
                            attr:disabled=move || !playing.get() || game.redo_stack.with(Vec::is_empty)
                            on:click=move |_| game.redo()
                        >
                            {t!(i18n, common.game.redo)} " ↷"
                        </Button>
                        <Button variant=ButtonVariant::Ghost attr:disabled=move || !playing.get() on:click=move |_| game.restart()>
                            {t!(i18n, common.game.clear)}
                        </Button>
                    </div>
                </Show>
            </div>
            <aside class="flex min-w-0 flex-col gap-4">
                {move || match mode.get() {
                    Mode::Done => view! { <DoneCard page /> }.into_any(),
                    Mode::Closed => view! { <ClosedCard /> }.into_any(),
                    _ => view! { <AboutCard page /> }.into_any(),
                }}
            </aside>
        </div>
    }
}

/// Beside the board while it's played: the streak at stake and the saves held.
#[component]
fn AboutCard(page: CatchUpState) -> impl IntoView {
    let i18n = use_i18n();
    let offer = Memo::new(move |_| page.offer.get().flatten());
    move || {
        offer.get().map(|c| {
            let streak = c.streak;
            view! {
                <Card class="gap-3 px-5" attr:data-testid="catch-up-about">
                    <p class="text-sm leading-relaxed text-muted-foreground">
                        {move || t_string!(i18n, daily.catch_up.offer_text, count = streak)}
                    </p>
                    <span class="flex items-center gap-2 text-xs text-muted-foreground">
                        {t!(i18n, daily.catch_up.saves)} <SaveMarks saves=c.saves class="text-base" />
                    </span>
                </Card>
            }
        })
    }
}

/// The finish: the day counts, the streak goes on.
#[component]
fn DoneCard(page: CatchUpState) -> impl IntoView {
    let i18n = use_i18n();
    let daily = use_localized("/");
    move || {
        page.result.get().map(|r| {
            let (day, streak) = (r.day, r.streak);
            let next = r.missed.first().copied();
            view! {
                <Card class="items-center gap-3 overflow-hidden px-6 text-center" attr:data-testid="catch-up-done">
                    <Stamp kanji="補" class="size-20 text-5xl" />
                    <h2 class="text-2xl font-black">"見事！ " {t!(i18n, daily.catch_up.done_title)}</h2>
                    <p class="font-pixel text-3xl tabular-nums">{format_score(r.time_ms)}</p>
                    <p class="text-sm text-muted-foreground">
                        {move || t_string!(i18n, daily.catch_up.done_text, weekday = weekday_name(i18n.get_locale(), weekday(day)), count = streak)}
                    </p>
                    <span class="flex items-center gap-2 text-xs text-muted-foreground">
                        {t!(i18n, daily.catch_up.saves_left)} <SaveMarks saves=r.saves class="text-base" />
                    </span>
                    <div class="flex w-full flex-col gap-2">
                        {next.map(|next| view! {
                            <Button variant=ButtonVariant::Outline attr:data-testid="catch-up-next" on:click=move |_| { page.reset(); page.load(); }>
                                {move || t_string!(i18n, daily.catch_up.next, weekday = weekday_name(i18n.get_locale(), weekday(next)))}
                            </Button>
                        })}
                        <A href=daily attr:class="inline-flex min-h-10 items-center justify-center rounded-md bg-primary px-4 text-sm font-bold text-primary-foreground">
                            {t!(i18n, daily.catch_up.today)}
                        </A>
                    </div>
                </Card>
            }
        })
    }
}

/// Too late: the day can't be caught up any more, nothing was spent.
#[component]
fn ClosedCard() -> impl IntoView {
    let i18n = use_i18n();
    let daily = use_localized("/");
    view! {
        <Card class="items-center gap-3 px-6 text-center" attr:data-testid="catch-up-closed">
            <span class="hanko grid size-16 rotate-[-6deg] place-items-center rounded-lg font-pixel text-4xl">"遅"</span>
            <h2 class="text-xl font-black">{t!(i18n, daily.catch_up.closed_title)}</h2>
            <p class="text-sm text-muted-foreground">{t!(i18n, common.errors.catch_up_closed)}</p>
            <A href=daily attr:class="inline-flex min-h-10 items-center justify-center rounded-md bg-primary px-4 text-sm font-bold text-primary-foreground">
                {t!(i18n, daily.catch_up.today)}
            </A>
        </Card>
    }
}
