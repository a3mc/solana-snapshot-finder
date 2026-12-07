//! `Bars`: `Progress` drawing one indicatif bar per phase on stderr.

use std::sync::{Mutex, PoisonError};

use indicatif::{ProgressBar, ProgressDrawTarget, ProgressStyle};
use solana_snapshot_finder_core::{Event, Phase, Progress};

/// Draws bars when `visible`; otherwise ignores events.
#[derive(Debug)]
pub struct Bars {
    visible: bool,
    current: Mutex<Option<ProgressBar>>,
}

impl Bars {
    pub const fn new(visible: bool) -> Self {
        Self {
            visible,
            current: Mutex::new(None),
        }
    }

    /// Removes the bar of an unfinished phase.
    pub fn clear(&self) {
        let bar = self.lock().take();
        if let Some(bar) = bar {
            bar.finish_and_clear();
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<ProgressBar>> {
        self.current.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

const fn style(phase: Phase) -> (&'static str, &'static str) {
    match phase {
        Phase::Discover => (
            "discover",
            "{prefix:9} {bar:28.cyan/dim} {pos}/{len} {elapsed}",
        ),
        Phase::SpeedTest => (
            "speed",
            "{prefix:9} {bar:28.cyan/dim} {pos}/{len} {elapsed}",
        ),
        Phase::DownloadFull => (
            "full",
            "{prefix:9} {bar:28.cyan/dim} {bytes}/{total_bytes} {bytes_per_sec} eta {eta}",
        ),
        _ => (
            "incr",
            "{prefix:9} {bar:28.cyan/dim} {bytes}/{total_bytes} {bytes_per_sec} eta {eta}",
        ),
    }
}

impl Progress for Bars {
    fn event(&self, event: Event) {
        if !self.visible {
            return;
        }
        let mut current = self.lock();
        match event {
            Event::PhaseStarted(phase) => {
                let (prefix, template) = style(phase);
                let bar = ProgressBar::with_draw_target(None, ProgressDrawTarget::stderr());
                if let Ok(style) = ProgressStyle::with_template(template) {
                    bar.set_style(style.progress_chars("━╸━"));
                }
                bar.set_prefix(format!(" {prefix}"));
                if let Some(old) = current.replace(bar) {
                    old.finish_and_clear();
                }
            }
            Event::ItemsDone { done, total } | Event::BytesDone { done, total } => {
                if let Some(bar) = current.as_ref() {
                    bar.set_length(total);
                    bar.set_position(done);
                }
            }
            Event::PhaseFinished(_) => {
                if let Some(bar) = current.take() {
                    bar.finish_and_clear();
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_and_bytes_set_position_and_length() {
        let bars = Bars::new(true);
        bars.event(Event::PhaseStarted(Phase::Discover));
        bars.event(Event::ItemsDone { done: 3, total: 10 });
        let state = bars.lock().as_ref().map(|b| (b.position(), b.length()));
        assert_eq!(state, Some((3, Some(10))));
        bars.event(Event::PhaseStarted(Phase::DownloadFull));
        bars.event(Event::BytesDone {
            done: 500,
            total: 2000,
        });
        let state = bars.lock().as_ref().map(|b| (b.position(), b.length()));
        assert_eq!(state, Some((500, Some(2000))));
    }
}
