// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the GNU General Public License
// v3.0 or later. Romzeta comes with ABSOLUTELY NO WARRANTY. See the LICENSE file
// or <https://www.gnu.org/licenses/> for details.

//! Draws the wizard frame — header, current screen, footer — and routes to the
//! per-screen functions. Every screen is a function of `&mut App` and an
//! `egui::Ui`; the footer is the only part shared between them.

// ########## THE WIZARD FRAME ##########

mod games;
mod listener;

use common::cartridge as contract;

use crate::app::{App, Mode, Screen};
use crate::catalog::Entry;
use crate::constants::{BAD, BAR_LABEL_WIDTH, GOOD, PROGRESS_BAR_WIDTH, TRUNCATED_PATH_CHARS, WARN};
use crate::payload;
use crate::volume::humanBytes;
use crate::work;

/// Look and feel, applied once before the first frame.
///
/// A shade larger than egui's default. This is a wizard read once by someone who
/// has never seen it, not a tool used daily.
pub fn configure(ctx: &egui::Context) {
    ctx.set_fonts(crate::font::definitions());
    ctx.all_styles_mut(|style| {
        for (_, font) in style.text_styles.iter_mut() {
            font.size *= 1.15;
        }
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    });
}

impl App {
    /// One frame. Called by [`crate::shell`] with the whole window to draw into.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.pollJob(&ctx);
        for draft in &mut self.drafts {
            draft.details.poll();
        }
        for edit in self.edits.iter_mut().flatten() {
            edit.details.poll();
        }

        egui::Panel::top("header").show(ui, |ui| header(self, ui));
        egui::Panel::bottom("footer").show(ui, |ui| footer(self, &ctx, ui));
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add_space(8.0);
                    match self.screen {
                        Screen::Home => home(self, ui),
                        Screen::Volume => volumeScreen(self, ui),
                        Screen::Games => games::screen(self, &ctx, ui),
                        Screen::Review => review(self, ui),
                        Screen::Working => working(self, ui),
                        Screen::Done => done(self, ui),
                        Screen::Listener => listener::screen(self, ui),
                    }
                });
        });
    }
}

fn header(app: &mut App, ui: &mut egui::Ui) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.heading(title(app));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some(volume) = app.volume()
                && !matches!(app.screen, Screen::Home | Screen::Listener)
            {
                ui.label(egui::RichText::new(volume.summary()).weak());
            }
        });
    });
    if let Some(subtitle) = subtitle(app) {
        ui.label(egui::RichText::new(subtitle).weak());
    }
    ui.add_space(6.0);

    // A payload-less build says so before the user picks anything, rather than
    // failing at the moment it would have written a file.
    if let Some(defect) = payload::defect() {
        ui.colored_label(BAD, defect);
        ui.add_space(4.0);
    }
    if let Some(error) = app.error.clone() {
        ui.horizontal_top(|ui| {
            ui.colored_label(BAD, error);
            if ui.small_button("Dismiss").clicked() {
                app.error = None;
            }
        });
        ui.add_space(4.0);
    }
}

fn title(app: &App) -> &'static str {
    match app.screen {
        Screen::Home => "Romzeta",
        Screen::Volume => "Choose the drive",
        Screen::Games => match app.mode {
            Mode::Create => "Add games",
            Mode::Edit => "Edit this cartridge",
        },
        Screen::Review => "Review",
        Screen::Working => "Working",
        Screen::Done => "Done",
        Screen::Listener => "The PC listener",
    }
}

fn subtitle(app: &App) -> Option<&'static str> {
    Some(match app.screen {
        Screen::Home => "Make a game cartridge, or set this PC up to notice one.",
        Screen::Volume => {
            "External drives only. One that is already a cartridge opens for editing instead."
        }
        Screen::Games => "Each game needs an executable and a cover image.",
        Screen::Review => "Nothing has been written yet.",
        Screen::Working => return None,
        Screen::Done => return None,
        Screen::Listener => "It watches for cartridges and starts the one it recognises.",
    })
}

/// The one set of actions in the program. Every screen's way forward is here.
fn footer(app: &mut App, ctx: &egui::Context, ui: &mut egui::Ui) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if let Some(back) = back_target(app)
            && ui.button("← Back").clicked()
        {
            app.error = None;
            app.screen = back;
        }

        ui.with_layout(
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| match app.screen {
                Screen::Volume => {
                    if ui.button("Rescan drives").clicked() {
                        app.refreshVolumes();
                    }
                }
                Screen::Games => match app.plan() {
                    Ok(plan) if plan.isEmpty() => {
                        ui.add_enabled(false, egui::Button::new("Review"));
                        ui.label(egui::RichText::new("Nothing to do yet.").weak());
                    }
                    Ok(_) => {
                        if ui.button("Review").clicked() {
                            app.screen = Screen::Review;
                        }
                    }
                    Err(problem) => {
                        ui.add_enabled(false, egui::Button::new("Review"));
                        ui.colored_label(WARN, problem);
                    }
                },
                Screen::Review => {
                    let plan = app.plan();
                    let blocked = plan.is_err() || payload::defect().is_some();
                    if ui
                        .add_enabled(!blocked, egui::Button::new("Write the cartridge"))
                        .clicked()
                        && let Ok(plan) = plan
                    {
                        app.start(ctx, plan);
                    }
                }
                Screen::Working => {
                    let Some(job) = &app.job else { return };
                    if job.cancellable {
                        let cancelling = job.cancelling();
                        if ui
                            .add_enabled(!cancelling, egui::Button::new("Cancel"))
                            .clicked()
                        {
                            job.requestCancel();
                        }
                        if cancelling {
                            ui.label(egui::RichText::new("Stopping…").weak());
                        }
                    }
                }
                Screen::Done => {
                    if ui.button("Finish").clicked() {
                        app.reset();
                    }
                    // Left of Finish, which stays where it always is. Only after a
                    // write: it rebuilds the games plan, which is not what a
                    // failed listener install wants.
                    if app.retryable
                        && matches!(app.outcome, Some(Err(_)))
                        && ui.button("Try again").clicked()
                    {
                        app.retry();
                    }
                }
                Screen::Home | Screen::Listener => {}
            },
        );
    });
    ui.add_space(6.0);
}

fn back_target(app: &App) -> Option<Screen> {
    Some(match app.screen {
        // Nowhere to go back to, or nowhere it would be safe to.
        Screen::Home | Screen::Working | Screen::Done => return None,
        Screen::Volume | Screen::Listener => Screen::Home,
        // Both modes go back to the drive picker now. Create used to land on the
        // key screen on its way through.
        Screen::Games => Screen::Volume,
        Screen::Review => Screen::Games,
    })
}

// ── Screens ──────────────────────────────────────────────────────────────

fn home(app: &mut App, ui: &mut egui::Ui) {
    ui.label(
        "A cartridge is an ordinary drive with a marker file on it. Plug one into a PC \
         running the listener and its games come up on their own.",
    );
    ui.add_space(16.0);

    ui.horizontal(|ui| {
        if ui
            .add_sized([260.0, 40.0], egui::Button::new("Make or edit a cartridge"))
            .clicked()
        {
            app.refreshVolumes();
            app.screen = Screen::Volume;
        }
        ui.label("Write the launcher, your games and their covers onto a drive.");
    });
    ui.add_space(8.0);

    ui.horizontal(|ui| {
        if ui
            .add_sized([260.0, 40.0], egui::Button::new("Set up this PC"))
            .clicked()
        {
            app.refreshListeners();
            app.screen = Screen::Listener;
        }
        ui.vertical(|ui| {
            ui.label("Install the listener, so plugging a cartridge in starts it.");
            match app.listener_installs.len() {
                0 => ui.colored_label(WARN, "Not installed on this PC yet."),
                _ => ui.colored_label(
                    GOOD,
                    format!(
                        "Installed: {}",
                        app.listener_installs
                            .iter()
                            .map(|i| i.dir.display().to_string())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                ),
            };
        });
    });
}

/// The drive picker. Every row shown can be picked — `volume::list()` has
/// already dropped the drive Windows is on and every internal disk. A line
/// under the list says once why a drive might be missing.
fn volumeScreen(app: &mut App, ui: &mut egui::Ui) {
    if app.volumes.is_empty() {
        ui.colored_label(
            WARN,
            "No external drive found. Plug in a USB stick or drive, then press Rescan drives.",
        );
    }
    ui.label(
        egui::RichText::new(
            "A cartridge has to be something you can unplug and carry, so internal drives \
             and the drive Windows is on are not listed.",
        )
        .weak(),
    );
    ui.add_space(12.0);

    let mut chosen = None;
    for (index, volume) in app.volumes.iter().enumerate() {
        ui.horizontal(|ui| {
            let button = egui::Button::new(volume.root.display().to_string());
            if ui.add_sized([120.0, 28.0], button).clicked() {
                chosen = Some(index);
            }
            ui.vertical(|ui| {
                ui.label(volume.summary());
                if volume.is_cartridge {
                    ui.colored_label(GOOD, "Already a cartridge — opens for editing.");
                } else {
                    ui.label(egui::RichText::new(format!("{} drive.", volume.bus)).weak());
                }
            });
        });
        ui.add_space(4.0);
    }
    if let Some(index) = chosen {
        app.chooseVolume(index);
    }
}

fn review(app: &mut App, ui: &mut egui::Ui) {
    let plan = match app.plan() {
        Ok(plan) => plan,
        Err(problem) => {
            ui.colored_label(BAD, problem);
            return;
        }
    };

    ui.label(egui::RichText::new("On this drive").strong());
    ui.label(app.volume().map(|v| v.summary()).unwrap_or_default());
    ui.add_space(10.0);

    if let Some(new_name) = &plan.label {
        let was = app.volume().map(|v| v.label.as_str()).unwrap_or_default();
        ui.label(egui::RichText::new("Rename").strong());
        ui.label(format!("  {} → {}", quoted(was), quoted(new_name)));
        ui.add_space(10.0);
    }

    if !plan.remove.is_empty() {
        ui.label(egui::RichText::new("Remove").strong());
        for entry in &plan.remove {
            ui.label(format!("  − {} ({})", entry.name, entry.exe));
        }
        ui.add_space(10.0);
    }

    if !plan.add.is_empty() {
        ui.label(egui::RichText::new("Copy on").strong());
        for game in &plan.add {
            ui.label(format!(
                "  + {} — {} → games/{}/",
                game.name,
                humanBytes(game.bytes),
                game.game_id
            ));
        }
        ui.add_space(10.0);
    }

    if !plan.edit.is_empty() {
        ui.label(egui::RichText::new("Change").strong());
        for game in &plan.edit {
            ui.label(format!("  ~ {} — {}", game.name, game.changes.join(", ")));
        }
        ui.label(egui::RichText::new("  no game folder is copied again for these").weak());
        ui.add_space(10.0);
    }

    // Everything staying, minus the ones the section above already accounted
    // for — a game cannot be both changed and untouched. Matched on the game_id,
    // not the name: the name is what may just have been edited, and two games
    // are allowed to share one.
    let changed: Vec<&str> = plan.edit.iter().map(|game| game.game_id.as_str()).collect();
    let untouched: Vec<&Entry> = plan
        .keep
        .iter()
        .filter(|entry| {
            !contract::slugOf(&entry.exe).is_some_and(|slug| changed.contains(&slug.as_str()))
        })
        .collect();
    if !untouched.is_empty() {
        ui.label(egui::RichText::new("Already there, untouched").strong());
        for entry in untouched {
            ui.label(format!("  · {}", entry.name));
        }
        ui.add_space(10.0);
    }

    ui.label(egui::RichText::new("Also written").strong());
    ui.label("  launcher.exe, catalog.json");
    ui.label(
        egui::RichText::new(
            "  the launcher carries the signature that makes this a cartridge — \
             there is nothing else to write and nothing to pair",
        )
        .weak(),
    );
    ui.add_space(12.0);

    // The free-space check is a precheck, not a guarantee — see
    // crate::constants::FREE_SPACE_SLACK. A mid-copy failure is still handled, and
    // rolls the cartridge back.
    let free = app.volume().map(|v| v.free_bytes).unwrap_or(0);
    ui.label(format!(
        "{} to copy, {} free on the drive.",
        humanBytes(plan.bytesToCopy()),
        humanBytes(free)
    ));
    match app.spaceShortfall(&plan) {
        Some(short) => ui.colored_label(
            BAD,
            format!(
                "That is {} short, counting {} of headroom. Remove a game or use a bigger drive.",
                humanBytes(short),
                humanBytes(crate::constants::FREE_SPACE_SLACK)
            ),
        ),
        None => ui.colored_label(GOOD, "It fits."),
    };
}

/// A drive name for the rename line — quoted, so trailing spaces are visible,
/// and named rather than shown as `""` when there isn't one.
fn quoted(name: &str) -> String {
    if name.is_empty() {
        "no name".into()
    } else {
        format!("\"{name}\"")
    }
}

fn working(app: &mut App, ui: &mut egui::Ui) {
    let Some(job) = &app.job else { return };
    ui.label(egui::RichText::new(&job.title).strong());
    ui.add_space(8.0);

    // Fixed regardless of what's shown on the right, so neither bar shifts
    // width the moment an ETA or a game name appears.
    let bar_width = (ui.available_width() - BAR_LABEL_WIDTH).clamp(0.0, PROGRESS_BAR_WIDTH);

    ui.horizontal(|ui| {
        let bar = match job.fraction {
            Some(fraction) => egui::ProgressBar::new(fraction),
            None => egui::ProgressBar::new(0.0).animate(true),
        };
        ui.add(bar.desired_width(bar_width));
        if let Some(eta) = job.eta {
            ui.label(work::etaText(eta));
        }
    });

    match job.game_fraction {
        Some(fraction) => {
            // No add_space above: the two bars sit directly on top of each
            // other, one for the whole run and one for the game inside it.
            ui.horizontal(|ui| {
                ui.add(egui::ProgressBar::new(fraction).desired_width(bar_width));
                if let Some(name) = &job.game_label {
                    ui.label(name);
                }
            });
            if let Some(file) = &job.file_label {
                ui.add(
                    egui::Label::new(egui::RichText::new(truncateFileLabel(file)).weak())
                        .truncate(),
                );
            }
        }
        None => {
            ui.add_space(8.0);
            ui.label(egui::RichText::new(&job.label).weak());
        }
    }

    if job.cancellable {
        ui.add_space(12.0);
        ui.label(
            egui::RichText::new(
                "Cancelling stops after the file being copied. The games that finished stay \
                 on the cartridge, and the one interrupted resumes from that file next time.",
            )
            .weak(),
        );
    }
}

/// Keeps a long copy path on one line by dropping leading directories, not
/// the filename — the piece a person actually recognises.
fn truncateFileLabel(path: &str) -> String {
    let chars: Vec<char> = path.chars().collect();
    if chars.len() <= TRUNCATED_PATH_CHARS {
        return path.to_string();
    }
    let start = chars.len() - (TRUNCATED_PATH_CHARS - 1);
    format!("…{}", chars[start..].iter().collect::<String>())
}

fn done(app: &mut App, ui: &mut egui::Ui) {
    match &app.outcome {
        Some(Ok(lines)) => {
            ui.colored_label(GOOD, egui::RichText::new("Finished.").strong());
            ui.add_space(8.0);
            for line in lines {
                ui.label(format!("• {line}"));
            }
        }
        Some(Err(problem)) if problem == "cancelled" => {
            ui.colored_label(WARN, egui::RichText::new("Cancelled.").strong());
            ui.add_space(8.0);
            ui.label(
                "The games that finished are on the cartridge and its catalog lists them. \
                 The one that was interrupted is not listed, and nothing else was touched.",
            );
            if app.retryable {
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(
                        "Try again carries on from the file it stopped at, rather than \
                         copying that game from the start.",
                    )
                    .weak(),
                );
            }
        }
        Some(Err(problem)) => {
            ui.colored_label(BAD, egui::RichText::new("It didn't work.").strong());
            ui.add_space(8.0);
            ui.label(problem);
            if app.retryable {
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(
                        "Whatever finished copying is on the cartridge and listed in its \
                         catalog. Try again picks the rest up from where it stopped.",
                    )
                    .weak(),
                );
            }
        }
        None => {
            ui.label("Nothing to report.");
        }
    }
}
