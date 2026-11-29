//! Settings: solver configuration, difficulty, theme, the winter look, sound and music.

use common::{Difficulty, SolverConfig};
use leptos::prelude::*;

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub solver: RwSignal<SolverConfig>,
    pub difficulty: RwSignal<Difficulty>,
    pub dark: RwSignal<bool>,
    /// The winter look (`winter` on `<html>`, see style/tailwind.css), on unless turned off. It
    /// only shows in its season.
    pub winter: RwSignal<bool>,
    /// Whether it is the winter look's season on this device (`winter_season`), known once the
    /// page runs in the browser. Outside of it the settings have no switch for the look.
    pub winter_season: RwSignal<bool>,
    /// Sound effects, on unless turned off.
    pub sound: RwSignal<bool>,
    /// Background music, off unless turned on.
    pub music: RwSignal<bool>,
}

impl Settings {
    pub fn new() -> Self {
        Self {
            solver: RwSignal::new(SolverConfig::default()),
            difficulty: RwSignal::new(Difficulty::Medium),
            dark: RwSignal::new(false),
            winter: RwSignal::new(true),
            winter_season: RwSignal::new(false),
            sound: RwSignal::new(true),
            music: RwSignal::new(false),
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self::new()
    }
}

/// The season of the winter look: from the first of December to the sixth of January, by the
/// calendar of whoever looks (`month` from 1 to 12). `THEME_SCRIPT` in app.rs has the same rule
/// for the first paint, e2e/tests/winter.spec.ts holds the two against each other.
pub(super) const fn winter_season(month: u32, day: u32) -> bool {
    month == 12 || (month == 1 && day <= 6)
}

#[cfg(test)]
mod tests {
    use super::winter_season;

    #[test]
    fn winter_is_december_to_the_sixth_of_january() {
        for (month, day, winter) in [
            (11, 30, false),
            (12, 1, true),
            (12, 24, true),
            (12, 31, true),
            (1, 1, true),
            (1, 6, true),
            (1, 7, false),
            (2, 1, false),
            (7, 15, false),
        ] {
            assert_eq!(winter_season(month, day), winter, "{day}.{month}.");
        }
    }
}
