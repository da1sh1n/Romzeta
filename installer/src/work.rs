// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! The worker thread, and how the UI hears from it. Every slow operation runs
//! here: walking a game folder, waking and writing a cartridge, listener jobs.
//!
//! egui repaints only when something asks it to, so every message is followed
//! by a `request_repaint` — otherwise the progress bar advances only when the
//! mouse moves.

// ########## THE WORKER THREAD ##########

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use crate::cartridge::{Failure, Progress};
use crate::constants::{ETA_MIN_FRACTION, ETA_SMOOTHING, ETA_WARMUP};
use crate::detect;

enum Update {
    Progress(Progress),
    Done(Result<Vec<String>, Failure>),
}

/// `remaining` in words — a countdown clock invites checking it against a
/// stopwatch, and disk speed doesn't hold steady enough to survive that.
pub fn etaText(remaining: Duration) -> String {
    let total_minutes = remaining.as_secs() / 60;
    if total_minutes < 1 {
        return "less than a minute left".into();
    }
    let hours = total_minutes / 60;
    let minutes = total_minutes % 60;
    match (hours, minutes) {
        (0, m) => format!("about {m} min left"),
        (h, 0) => format!("about {h} hr left"),
        (h, m) => format!("about {h} hr {m} min left"),
    }
}

/// A running background operation, polled once per frame.
pub struct Job {
    updates: Receiver<Update>,
    cancel: Arc<AtomicBool>,
    /// Headline: "Writing the cartridge".
    pub title: String,
    /// The current step, changing several times a second during a copy.
    pub label: String,
    /// 0..=1, or `None` before the first progress arrives.
    pub fraction: Option<f32>,
    /// `Some` once it has finished, whether it worked or not.
    pub outcome: Option<Result<Vec<String>, Failure>>,
    /// Whether a Cancel button is worth offering. False for the jobs that are
    /// over in a moment — a cancel that can only land after the work is done is
    /// a button that lies.
    pub cancellable: bool,
    /// When the run first wrote a byte. `None` until then, so neither a removal
    /// stage nor a resumed transfer's walk through files it can skip is mistaken
    /// for time the drive spent copying.
    first_progress: Option<Instant>,
    /// The previous smoothed estimate in seconds, carried across frames for
    /// the exponential moving average behind `eta`.
    eta_average_secs: Option<f64>,
    /// Remaining time for the whole run, once there is enough history to
    /// trust it — see `ETA_WARMUP` and `ETA_MIN_FRACTION`.
    pub eta: Option<Duration>,
    /// The current game's plain name. `None` for a stage with no per-game
    /// work.
    pub game_label: Option<String>,
    /// 0..=1 for the current game's own bytes. `None` alongside `game_label`.
    pub game_fraction: Option<f32>,
    /// The file currently being copied, relative to the game's folder.
    pub file_label: Option<String>,
}

impl Job {
    /// Starts `task` on its own thread.
    ///
    /// The task is handed a cancel flag to check and a reporter to call; both
    /// are the only channels it has to the UI, which is what keeps every
    /// long-running operation in this program shaped the same way.
    pub fn spawn<F>(ctx: &egui::Context, title: impl Into<String>, task: F) -> Job
    where
        F: FnOnce(&AtomicBool, &mut dyn FnMut(Progress)) -> Result<Vec<String>, Failure>
            + Send
            + 'static,
    {
        let (sender, updates) = channel();
        let cancel = Arc::new(AtomicBool::new(false));

        let flag = cancel.clone();
        let ctx = ctx.clone();
        let progress_sender = sender.clone();
        thread::spawn(move || {
            let mut report = |progress| {
                let _ = progress_sender.send(Update::Progress(progress));
                ctx.request_repaint();
            };
            let result = task(&flag, &mut report);
            let _ = sender.send(Update::Done(result));
            ctx.request_repaint();
        });

        Job {
            updates,
            cancel,
            title: title.into(),
            label: "Starting…".into(),
            fraction: None,
            outcome: None,
            cancellable: true,
            first_progress: None,
            eta_average_secs: None,
            eta: None,
            game_label: None,
            game_fraction: None,
            file_label: None,
        }
    }

    pub fn uncancellable(mut self) -> Job {
        self.cancellable = false;
        self
    }

    /// Drains whatever the worker has sent since the last frame.
    pub fn poll(&mut self) {
        loop {
            match self.updates.try_recv() {
                Ok(Update::Progress(progress)) => {
                    self.fraction =
                        Some((progress.done as f64 / progress.total.max(1) as f64) as f32);
                    self.eta = self.estimateEta(progress.done, progress.moved, progress.total);
                    self.label = progress.label;
                    match progress.game {
                        Some(game) => {
                            self.game_fraction =
                                Some((game.done as f64 / game.total.max(1) as f64) as f32);
                            self.game_label = Some(game.name);
                            self.file_label = Some(game.file);
                        }
                        None => {
                            self.game_fraction = None;
                            self.game_label = None;
                            self.file_label = None;
                        }
                    }
                }
                Ok(Update::Done(result)) => self.outcome = Some(result),
                // Disconnected without a result means the worker panicked. Say
                // so rather than showing a progress bar that never moves again.
                Err(TryRecvError::Disconnected) if self.outcome.is_none() => {
                    self.outcome = Some(Err(Failure::Message(
                        "The installer's worker stopped unexpectedly.".into(),
                    )));
                    return;
                }
                Err(_) => return,
            }
        }
    }

    /// Bytes-based remaining time for the whole run, held back until it means
    /// something and smoothed against USB jitter.
    ///
    /// The rate comes from `moved` and the work from `total - done`, which are
    /// two different things on a resumed transfer: a file the ledger let it skip
    /// is work no longer to be done, and it took no time to not copy it. Feeding
    /// skipped bytes into the rate would read fifty gigabytes off a drive that
    /// has written nothing and promise the whole run in a second.
    fn estimateEta(&mut self, done: u64, moved: u64, total: u64) -> Option<Duration> {
        if moved == 0 || total == 0 {
            return None;
        }
        let first = *self.first_progress.get_or_insert_with(Instant::now);
        let elapsed = first.elapsed();
        let remaining = total.saturating_sub(done);
        // This run's own workload, not the plan's: what it has written plus what
        // is left. A resume of the last gigabyte of sixty must be allowed to show
        // an estimate, and it would never reach a fraction of the sixty.
        let workload = moved + remaining;
        if elapsed < ETA_WARMUP || (moved as f64 / workload as f64) < ETA_MIN_FRACTION {
            return None;
        }
        let raw_secs = elapsed.as_secs_f64() * remaining as f64 / moved as f64;
        let smoothed = match self.eta_average_secs {
            Some(previous) => ETA_SMOOTHING * raw_secs + (1.0 - ETA_SMOOTHING) * previous,
            None => raw_secs,
        };
        self.eta_average_secs = Some(smoothed);
        Some(Duration::from_secs_f64(smoothed.max(0.0)))
    }

    pub fn requestCancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn cancelling(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    pub fn finished(&self) -> bool {
        self.outcome.is_some()
    }
}

/// Walks one game folder in the background — see [`detect::scan`].
///
/// Returned as a bare receiver rather than a [`Job`]: a scan has no progress
/// worth showing and no result but its own, and several run at once when the
/// user adds several folders in a row.
pub struct Scanning {
    result: Receiver<detect::Scan>,
    cancel: Arc<AtomicBool>,
}

impl Scanning {
    pub fn start(ctx: &egui::Context, folder: PathBuf) -> Scanning {
        let (sender, result) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let _ = sender.send(detect::scan(&folder, &flag));
            ctx.request_repaint();
        });
        Scanning { result, cancel }
    }

    /// The finished scan, once there is one.
    pub fn take(&self) -> Option<detect::Scan> {
        self.result.try_recv().ok()
    }
}

impl Drop for Scanning {
    /// Removing a game while its folder is still being walked must not leave a
    /// thread grinding through a 100 GB install for nothing.
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

// `LauncherProbe` was here: a background thread that ran a cartridge's own
// `launcher.exe --version` and reported what it printed. It is gone, and not
// because it was slow. The version it went looking for is inside the signature
// the file already carries, so the thread existed to execute an arbitrary binary
// off a stranger's USB stick in order to learn something the installer could
// simply read. See `../src/volume.rs::attestedLauncher`.
