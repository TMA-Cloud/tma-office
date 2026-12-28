//! When the document is saved without being asked. Times are in milliseconds of the page's clock.

/// Without typing or clicking for this long, a save interrupts nothing.
const PAUSE: f64 = 3_000.0;
/// Between two saves: each is a stored file and an entry in the audit log.
const APART: f64 = 30_000.0;
/// Someone who never stops typing is saved this often, at the first short pause.
const AT_LEAST: f64 = 120_000.0;
const SHORT_PAUSE: f64 = 700.0;
/// A document that takes long to write is written less often: at most this part of the time.
const SHARE: f64 = 50.0;

/// How the last save ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Saved,
    /// TMA Cloud couldn't be reached: trying again helps.
    Unreachable,
    /// Trying again won't help, such as a newer version in TMA Cloud.
    Refused,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Autosave {
    pub on: bool,
    last_input: f64,
    /// Since when there have been changes to save.
    changed: Option<f64>,
    last_save: Option<f64>,
    /// How long the last save held up the page.
    took: f64,
    refused: bool,
}

impl Autosave {
    pub fn new(on: bool) -> Self {
        Self { on, ..Self::default() }
    }

    /// Turning it on also tries again what was refused.
    pub fn switch(&mut self, on: bool) {
        self.on = on;
        self.refused &= !on;
    }

    pub fn input(&mut self, now: f64) {
        self.last_input = now;
    }

    pub fn started(&mut self, now: f64, took: f64) {
        self.last_save = Some(now);
        self.took = took;
        self.changed = None;
    }

    /// `took` is what checking the file held up the page for, on top of writing it.
    pub fn ended(&mut self, outcome: Outcome, took: f64) {
        self.took += took;
        self.refused = outcome == Outcome::Refused;
    }

    /// Milliseconds until the next save, `0` for now; `None` while there is nothing to save.
    pub fn due_in(&mut self, now: f64, unsaved: bool) -> Option<f64> {
        if !unsaved {
            self.changed = None;
            return None;
        }
        let changed = *self.changed.get_or_insert(now);
        if !self.on || self.refused {
            return None;
        }
        let paused = (self.last_input + PAUSE).min((changed + AT_LEAST).max(self.last_input + SHORT_PAUSE));
        let apart = self.last_save.map_or(0.0, |last| last + APART.max(self.took * SHARE));
        Some((paused.max(apart) - now).max(0.0))
    }

    /// Whether to save at once because the person leaves the tab.
    pub fn on_leaving(&self, unsaved: bool) -> bool {
        self.on && unsaved && !self.refused
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pause_in_typing_saves() {
        let mut autosave = Autosave::new(true);
        assert_eq!(autosave.due_in(1_000.0, false), None);
        autosave.input(1_000.0);
        assert_eq!(autosave.due_in(1_000.0, true), Some(3_000.0));
        autosave.input(3_500.0);
        assert_eq!(autosave.due_in(4_000.0, true), Some(2_500.0), "typing puts it off");
        assert_eq!(autosave.due_in(6_500.0, true), Some(0.0));
        autosave.started(6_500.0, 40.0);
        autosave.input(8_000.0);
        assert_eq!(autosave.due_in(12_000.0, true), Some(24_500.0), "not again right away");
    }

    #[test]
    fn typing_without_a_pause_is_saved_too() {
        let mut autosave = Autosave::new(true);
        assert_eq!(autosave.due_in(0.0, true), Some(3_000.0));
        autosave.input(200_000.0);
        assert_eq!(autosave.due_in(200_000.0, true), Some(700.0));
    }

    #[test]
    fn slow_saves_are_rarer() {
        let mut autosave = Autosave::new(true);
        autosave.started(0.0, 1_500.0);
        autosave.ended(Outcome::Saved, 500.0);
        assert_eq!(autosave.due_in(50_000.0, true), Some(50_000.0));
    }

    #[test]
    fn a_refusal_waits_for_the_person() {
        let mut autosave = Autosave::new(true);
        autosave.ended(Outcome::Refused, 0.0);
        assert_eq!(autosave.due_in(10_000.0, true), None);
        assert!(!autosave.on_leaving(true));
        autosave.ended(Outcome::Unreachable, 0.0);
        assert_eq!(autosave.due_in(10_000.0, true), Some(0.0), "tried again");
        autosave.ended(Outcome::Refused, 0.0);
        autosave.switch(false);
        assert_eq!(autosave.due_in(10_000.0, true), None);
        autosave.switch(true);
        assert_eq!(autosave.due_in(10_000.0, true), Some(0.0), "the person asked for it again");
    }
}
