// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! Turns a user action into a `work::Job`, and reads the finished job back
//! into `App`'s state.

// ########## RUNNING A JOB ##########

use std::path::PathBuf;

use common::cartridge::{KEEPER_NAME, LAUNCHER_NAME};

use crate::app::{App, Screen};
use crate::cartridge::{self, Failure, Plan};
use crate::copy;
use crate::listener;
use crate::payload;
use crate::wake;
use crate::work::Job;

impl App {
    /// Wakes the drive, and starts the write only if it answers.
    ///
    /// Two stages rather than one check inside `cartridge::apply`, because a
    /// drive that does not answer must not land on the Done screen: Done's only
    /// way out is Finish, which resets the wizard and throws away a game list
    /// that took minutes to assemble.
    pub fn start(&mut self, ctx: &egui::Context, plan: Plan) {
        let root = plan.root.clone();
        self.error = None;
        self.pending = Some(plan);
        self.job = Some(
            Job::spawn(ctx, "Waking the cartridge", move |_cancel, report| {
                wake::probe(&root, report)
                    .map(|()| Vec::new())
                    .map_err(Failure::from)
            })
            .uncancellable(),
        );
        self.screen = Screen::Working;
    }

    fn startWrite(&mut self, ctx: &egui::Context, plan: Plan) {
        self.retryable = true;
        self.attempted = plan
            .add
            .iter()
            .map(|game| (game.source.clone(), game.game_id.clone()))
            .collect();
        let games = plan.add.len();
        let removed = plan.remove.len();
        let changed = plan.edit.len();
        let renamed = plan.label.clone();
        self.job = Some(Job::spawn(
            ctx,
            "Writing the cartridge",
            move |cancel, report| {
                cartridge::apply(&plan, cancel, report).map(|()| {
                    let mut done = Vec::new();
                    // The rename is reported first: it's the first thing `apply`
                    // writes now, and a name the user typed is the one outcome
                    // they would not want to find out about only by looking at
                    // the drive.
                    match &renamed {
                        Some(name) if name.is_empty() => {
                            done.push("Cleared the drive's name".into())
                        }
                        Some(name) => done.push(format!("Named the drive {name}")),
                        None => {}
                    }
                    if games > 0 {
                        done.push(format!("Copied {games} game(s) onto the cartridge"));
                    }
                    if removed > 0 {
                        done.push(format!("Removed {removed} game(s)"));
                    }
                    if changed > 0 {
                        done.push(format!("Updated {changed} game(s) already there"));
                    }
                    done.push("Wrote launcher.exe, keeper.exe and catalog.json".into());
                    done.push("Plug it into a PC running the listener to try it".into());
                    done
                })
            },
        ));
        self.screen = Screen::Working;
    }

    pub fn installListener(&mut self, ctx: &egui::Context) {
        let start_now = self.listener_start_now;
        let suppress_autoplay = self.suppress_autoplay;
        self.startListenerJob(ctx, "Installing the listener", move |_report| {
            listener::install(start_now, suppress_autoplay)
        });
    }

    /// Removes the listener at `dir` — which is the one in
    /// `listener::installDir()`, or a folder an earlier build used.
    pub fn uninstallListener(&mut self, ctx: &egui::Context, dir: PathBuf) {
        self.startListenerJob(ctx, "Removing the listener", move |_report| {
            listener::uninstall(&dir)
        });
    }

    /// These short jobs are over in well under a second but still go
    /// through the worker, so the one Working/Done pair of screens reports every
    /// outcome in the program the same way.
    fn startListenerJob<F>(&mut self, ctx: &egui::Context, title: &str, task: F)
    where
        F: FnOnce(&mut dyn FnMut(cartridge::Progress)) -> Result<Vec<String>, String>
            + Send
            + 'static,
    {
        self.retryable = false;
        self.job = Some(
            Job::spawn(ctx, title, move |_cancel, report| {
                report(cartridge::Progress {
                    done: 0,
                    moved: 0,
                    total: 1,
                    label: "Working…".into(),
                    game: None,
                });
                task(report).map_err(Failure::from)
            })
            .uncancellable(),
        );
        self.screen = Screen::Working;
    }

    /// Rewrites just `launcher.exe` on the current cartridge, independent of
    /// the games plan. `cartridge::apply` also refreshes it, but only as part
    /// of a plan that changes something else — an empty plan cannot reach
    /// Review (`Plan::isEmpty`), so this is the only route for a cartridge
    /// whose games and name are already correct.
    pub fn updateLauncher(&mut self, ctx: &egui::Context) {
        self.updateCartridgeFile(
            ctx,
            "Updating the launcher",
            LAUNCHER_NAME,
            payload::launcher,
        );
    }

    /// Rewrites just `keeper.exe` on the current cartridge — the keeper
    /// counterpart to [`Self::updateLauncher`], for the same reason: an empty
    /// plan cannot reach Review, so a cartridge whose games are already
    /// correct still needs a route to a fresh keeper.
    pub fn updateKeeper(&mut self, ctx: &egui::Context) {
        self.updateCartridgeFile(ctx, "Updating the keeper", KEEPER_NAME, payload::keeper);
    }

    /// Unpacks one embedded program and writes it to the current cartridge's
    /// root as `name`.
    fn updateCartridgeFile(
        &mut self,
        ctx: &egui::Context,
        title: &'static str,
        name: &'static str,
        unpack: fn() -> Result<Vec<u8>, String>,
    ) {
        let Some(root) = self.volume().map(|v| v.root.clone()) else {
            return;
        };
        self.startListenerJob(ctx, title, move |report| {
            // The same gate as a full write, for the same reason: this one goes
            // straight at the drive. A failure here can land on Done, though —
            // there is no game list to lose.
            wake::probe(&root, report)?;
            let bytes = unpack()?;
            copy::bytes(&root.join(name), &bytes).map_err(|e| e.message())?;
            Ok(vec![format!("Updated {name}")])
        });
    }

    /// Moves a finished job on: the wake-up into the write it was gating,
    /// anything else onto the Done screen.
    pub fn pollJob(&mut self, ctx: &egui::Context) {
        let Some(job) = &mut self.job else { return };
        job.poll();
        let Some(job) = self.job.take_if(|job| job.finished()) else {
            return;
        };
        let outcome = job.outcome;

        if let Some(plan) = self.pending.take() {
            match outcome {
                Some(Ok(_)) => self.startWrite(ctx, plan),
                // Back to Review, not Done. The drafts were never touched and
                // `plan()` rebuilds from them, so plugging the drive back in
                // and pressing Write again is the whole recovery.
                problem => {
                    self.error = Some(match problem {
                        Some(Err(Failure::Cancelled)) => "Cancelled.".into(),
                        Some(Err(Failure::Message(reason))) => reason,
                        None | Some(Ok(_)) => "The cartridge could not be woken.".into(),
                    });
                    self.screen = Screen::Review;
                }
            }
            return;
        }

        self.outcome = outcome;
        self.screen = Screen::Done;
        // Not `self.refreshVolumes()`: a job that just failed on the drive it
        // was writing to must not re-query every drive, including that one,
        // right here — a drive mid-hardware-fault can block that query for a
        // long time, and this runs on the UI thread. The next scan happens
        // when the user deliberately asks for one (`ui/mod.rs`'s "Make or
        // edit a cartridge" and "Rescan drives").
        self.refreshListeners();
    }
}
