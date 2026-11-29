//! Client state shared by all pages: the current game, the editor, solver settings, toasts, and
//! what this device can do with notifications.

pub mod apns;
mod auth;
mod blocks;
mod browser;
mod editor;
mod errors;
mod game;
mod hanko;
mod move_log;
pub mod notify;
mod rivals;
mod settings;
mod solver;
mod toasts;
pub mod web_push;

use std::time::Duration;

use common::{Puzzle, SolverConfig};
use leptos::prelude::*;

pub use auth::Auth;
pub use blocks::Blocks;
#[cfg(any(feature = "browser", test))]
pub(crate) use browser::remove_item;
pub use browser::{device_id, download, format_time, load, random_seed, store};
pub(crate) use browser::{load_raw, store_raw};
pub use editor::Editor;
pub use errors::{note_error, recent_errors};
pub use game::{DailyGame, Game, Snapshot, Source, Status, step_bridge};
pub use hanko::HankoInbox;
pub use move_log::MoveLog;
pub use rivals::Rivals;
pub use settings::Settings;
pub use solver::{check, check_unique, hint, new_puzzle, new_puzzle_then, reveal, run_solver};
pub use toasts::{Toast, ToastAction, ToastKind, ToastText, Toasts, error_toast, toast};

const GAME_KEY: &str = "hashi.game.v2";
const DAILY_KEY: &str = "hashi.daily.v1";
const EDITOR_KEY: &str = "hashi.editor.v2";
const SOLVER_KEY: &str = "hashi.solver.v2";
const THEME_KEY: &str = "hashi.theme";
const WINTER_KEY: &str = "hashi.winter";
const SOUND_KEY: &str = "hashi.sound";
const MUSIC_KEY: &str = "hashi.music";

/// Creates all state and wires up persistence, the timer and win detection.
pub fn provide_state() {
    // Play's game, the only one that pauses
    let game = Game::pausable(GAME_KEY);
    let daily = Game::new(DAILY_KEY);
    let editor = Editor::new();
    let settings = Settings::new();
    let auth = Auth {
        user: RwSignal::new(None),
        loaded: RwSignal::new(false),
    };
    provide_context(game);
    provide_context(DailyGame(daily));
    provide_context(auth);
    let rivals = Rivals::new();
    provide_context(rivals);
    let blocks = Blocks::new();
    provide_context(blocks);
    let hanko = HankoInbox::new();
    provide_context(hanko);
    provide_context(editor);
    provide_context(settings);
    let toasts = Toasts::new();
    provide_context(toasts);

    // Everything below only runs in the browser
    Effect::new(move |first: Option<()>| {
        if first.is_some() {
            return;
        }
        if let Some(puzzle) = load::<Puzzle>(EDITOR_KEY).filter(|p| p.validate().is_ok()) {
            editor.puzzle.set(puzzle);
        }
        if let Some(config) = load::<SolverConfig>(SOLVER_KEY) {
            settings.solver.set(config.normalized());
        }
        settings.dark.set(
            document()
                .document_element()
                .is_some_and(|el| el.class_list().contains("dark")),
        );
        // The page's script went by the same two, see `settings::winter_season`
        settings.winter_season.set(winter_season_now());
        settings
            .winter
            .set(load_raw(WINTER_KEY).as_deref() != Some("off"));
        if let Some(sound) = load::<bool>(SOUND_KEY) {
            settings.sound.set(sound);
        }
        if let Some(music) = load::<bool>(MUSIC_KEY) {
            settings.music.set(music);
        }
        // Browsers allow audio only after a gesture
        let unlock = window_event_listener(leptos::ev::pointerdown, |_| crate::audio::unlock());
        let unlock_keys = window_event_listener(leptos::ev::keydown, |_| crate::audio::unlock());
        // The app's offline notice, again once the network is back
        #[cfg(feature = "csr")]
        let online = window_event_listener(leptos::ev::online, move |_| toasts.back_online());
        on_cleanup(move || {
            unlock.remove();
            unlock_keys.remove();
            #[cfg(feature = "csr")]
            online.remove();
        });
        auth.refresh();
    });

    // The rivals, blocks and unread hanko of whoever is signed in, again when that changes
    Effect::new(move |prev: Option<Option<i64>>| {
        let user = auth.user.with(|u| u.as_ref().map(|u| u.id));
        if prev.is_some_and(|p| p != user) || (prev.is_none() && user.is_some()) {
            rivals.load(user.is_some());
            blocks.load(user.is_some());
            hanko.load(user.is_some());
        }
        user
    });

    // Sound settings, saved like the theme
    Effect::new(move |prev: Option<()>| {
        let sound = settings.sound.get();
        crate::audio::set_sound(sound);
        if prev.is_some() {
            store(SOUND_KEY, &sound);
        }
    });
    Effect::new(move |prev: Option<()>| {
        let music = settings.music.get();
        crate::audio::set_music(music);
        if prev.is_some() {
            store(MUSIC_KEY, &music);
            if music {
                crate::audio::unlock();
            }
        }
    });

    Effect::new(move |_| game.save());
    Effect::new(move |_| daily.save());
    Effect::new(move |_| store(EDITOR_KEY, &editor.puzzle.get()));
    Effect::new(move |_| store(SOLVER_KEY, &settings.solver.get()));
    Effect::new(move |prev: Option<bool>| {
        let dark = settings.dark.get();
        // The app's page draws behind the system bars, their icons follow its theme
        #[cfg(feature = "csr")]
        crate::api::native::system_bars(dark);
        if prev.is_some() {
            if let Some(el) = document().document_element() {
                let _ = if dark {
                    el.class_list().add_1("dark")
                } else {
                    el.class_list().remove_1("dark")
                };
            }
            store_raw(THEME_KEY, if dark { "dark" } else { "light" });
        }
        dark
    });

    Effect::new(move |prev: Option<bool>| {
        let winter = settings.winter.get();
        if prev.is_some() {
            if let Some(el) = document().document_element() {
                let _ = if winter && settings.winter_season.get_untracked() {
                    el.class_list().add_1("winter")
                } else {
                    el.class_list().remove_1("winter")
                };
            }
            store_raw(WINTER_KEY, if winter { "on" } else { "off" });
        }
        winter
    });

    // Win detection
    for g in [game, daily] {
        Effect::new(move |_| {
            let solved = g.board.with(|b| g.bridges.with(|br| b.check(br).solved));
            if solved && g.status.get_untracked() == Status::Playing {
                g.status.set(Status::Won);
                crate::audio::play(crate::audio::Sfx::Win);
            }
        });
        // Hints and checks sound the same everywhere
        Effect::new(move |_| {
            if g.hint.get().is_some() {
                crate::audio::play(crate::audio::Sfx::Hint);
            }
        });
        Effect::new(move |_| {
            if g.wrong.with(|w| !w.is_empty()) {
                crate::audio::play(crate::audio::Sfx::Wrong);
            }
        });
    }

    // Timer, stopped while the tab is hidden or the game paused (`Game::tick`)
    Effect::new(move |first: Option<()>| {
        if first.is_some() {
            return;
        }
        set_interval(
            move || {
                let visible = document().visibility_state() == web_sys::VisibilityState::Visible;
                game.tick(visible);
            },
            Duration::from_secs(1),
        );
    });
}

/// The daily this device saved (`DAILY_KEY`): its puzzle, its day (`Source::Daily`) and how far
/// it got. For the app's daily lock, see `api::compute`.
#[cfg(feature = "csr")]
pub fn saved_daily() -> Option<(Puzzle, Source, Status)> {
    game::saved(DAILY_KEY)
}

/// Whether today is in the winter look's season on this device's calendar.
fn winter_season_now() -> bool {
    let today = js_sys::Date::new_0();
    settings::winter_season(today.get_month() + 1, today.get_date())
}
