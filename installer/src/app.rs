// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! Holds the wizard's state: the current screen, the chosen volume, the games
//! being added or removed, and the running job. `chooseVolume` is where the
//! create-vs-edit routing decision is made.

// ########## WIZARD STATE ##########

use std::fs;
use std::path::{Path, PathBuf};

use common::cartridge as contract;

use crate::autoplay;
use crate::cartridge::{self, Failure, Plan};
use crate::catalog::{self, Entry};
use crate::detect;
use crate::listener;
use crate::progress;
use crate::version;
use crate::volume::{self, Volume};
use crate::work::Job;

pub use crate::game::{Details, Draft, Edit, KeeperState, LauncherState};

#[derive(PartialEq, Eq, Clone, Copy)]
pub enum Screen {
    Home,
    /// Pick the volume; routes to create or edit.
    Volume,
    Games,
    Review,
    /// A job is running. The only screen with no way back.
    Working,
    Done,
    /// Job 2, reachable from Home and independent of the cartridge flow.
    Listener,
}

/// Where "← Back" from `screen` goes, or `None` where there is nowhere to go
/// back to, or nowhere it would be safe to.
pub fn backTarget(app: &App) -> Option<Screen> {
    Some(match app.screen {
        Screen::Home | Screen::Working | Screen::Done => return None,
        Screen::Volume | Screen::Listener => Screen::Home,
        // Both modes go back to the drive picker now. Create used to land on the
        // key screen on its way through.
        Screen::Games => Screen::Volume,
        Screen::Review => Screen::Games,
    })
}

#[derive(PartialEq, Eq, Clone, Copy)]
pub enum Mode {
    Create,
    Edit,
}

/// Whether `root` holds real cartridge data despite failing the launcher
/// signature check — the state a write interrupted before `launcher.exe`, or
/// a drive fault mid-transfer, can leave behind. `App::chooseVolume` repairs
/// this silently instead of proposing Create over folders already there.
fn hasSalvageableCartridge(root: &Path) -> bool {
    let has_games = fs::read_dir(root.join(contract::GAMES_DIR))
        .is_ok_and(|mut entries| entries.next().is_some());
    has_games || catalog::read(root).is_ok_and(|entries| !entries.is_empty())
}

pub struct App {
    pub screen: Screen,
    pub mode: Mode,

    pub volumes: Vec<Volume>,
    pub target: Option<usize>,

    /// What the cartridge should be called — the drive's volume label. Seeded
    /// from the drive's current name when one is picked, so leaving it alone
    /// means leaving the name alone.
    pub name: String,

    /// Edit mode: what is already on the cartridge, and which of it to delete.
    pub existing: Vec<Entry>,
    pub remove: Vec<bool>,
    /// Per-entry changes, `Some` once a row has been opened. Kept the same
    /// length as `existing`.
    pub edits: Vec<Option<Edit>>,

    /// Edit mode: set when the cartridge's launcher failed its signature check
    /// or states a version other than `version::bundled()`. `None` covers "not
    /// a cartridge", "matches" and "carries no readable version" alike. Read
    /// off the signature when the volume was picked, so there is no pending
    /// state and nothing to poll.
    pub stale_launcher: Option<LauncherState>,
    /// The keeper counterpart to `stale_launcher` — also covers a
    /// launcher-carrying cartridge that predates keeper and has none at all.
    pub stale_keeper: Option<KeeperState>,

    pub drafts: Vec<Draft>,
    pub job: Option<Job>,
    pub outcome: Option<Result<Vec<String>, Failure>>,

    /// The folder and the `games/<game_id>/` of every game the last write tried
    /// to copy. What [`App::retry`] tells a game that finished from one that was
    /// interrupted — the catalog is read back, and an id in it is done.
    pub(crate) attempted: Vec<(PathBuf, String)>,
    /// Whether the job that just finished was the cartridge write. Only that one
    /// leaves something to pick up: a listener install has nothing to resume, and
    /// offering to retry it from the Done screen would run a games plan instead.
    pub retryable: bool,

    /// The plan held back while its drive is being woken. `Some` only for the
    /// moment the probe runs — see [`App::start`].
    pub(crate) pending: Option<Plan>,

    /// Shown at the top of whatever screen is up, until dismissed.
    pub error: Option<String>,

    // ── Job 2 ────────────────────────────────────────────────────────────
    pub listener_installs: Vec<listener::Installed>,
    pub listener_start_now: bool,
    /// Whether installing should also stop Windows opening a folder when a
    /// drive arrives. Opt-in because it is a user-wide setting — see
    /// [`crate::autoplay`].
    pub suppress_autoplay: bool,
}

impl Default for App {
    fn default() -> Self {
        App::new()
    }
}

impl App {
    pub fn new() -> App {
        App {
            screen: Screen::Home,
            mode: Mode::Create,
            // Not `volume::list()`: the Home screen shows no volumes, and
            // querying every drive here would block a dying one before there
            // is even a window to show. The first scan happens when the user
            // presses "Make or edit a cartridge" (`ui/mod.rs::home`).
            volumes: Vec::new(),
            target: None,
            name: String::new(),
            existing: Vec::new(),
            remove: Vec::new(),
            edits: Vec::new(),
            stale_launcher: None,
            stale_keeper: None,
            drafts: Vec::new(),
            job: None,
            outcome: None,
            attempted: Vec::new(),
            retryable: false,
            pending: None,
            error: None,
            listener_installs: listener::find(),
            listener_start_now: true,
            // Ticked unless it has already been done, so the common case is one
            // less decision and a PC that is already set up is not offered a
            // change that would do nothing.
            suppress_autoplay: !autoplay::suppressed(),
        }
    }

    pub fn refreshVolumes(&mut self) {
        let previous = self.volume().map(|v| v.root.clone());
        self.volumes = volume::list();
        self.target = previous.and_then(|root| self.volumes.iter().position(|v| v.root == root));
    }

    pub fn refreshListeners(&mut self) {
        self.listener_installs = listener::find();
    }

    pub fn volume(&self) -> Option<&Volume> {
        self.target.and_then(|i| self.volumes.get(i))
    }

    /// Changes the screen. The one way `ui` may — every other `self.screen`
    /// write belongs to `App`'s own state transitions.
    pub fn goto(&mut self, screen: Screen) {
        self.screen = screen;
    }

    /// Picks `volume` and routes to edit or create, the only place that
    /// decision is made. Everything it needs is already known from the drive
    /// listing except one thing that isn't: whether `games/` holds a folder an
    /// earlier, interrupted run started and never got to name in the catalog.
    /// `ctx` is only for the folder scan that resuming one of those kicks off,
    /// the same as [`Self::addGame`]'s.
    pub fn chooseVolume(&mut self, ctx: &egui::Context, index: usize) {
        self.target = Some(index);
        self.drafts.clear();
        self.error = None;
        self.stale_launcher = None;
        self.stale_keeper = None;

        let Some(volume) = self.volumes.get(index) else {
            return;
        };

        // The picker doesn't offer a refused drive, so reaching here means the
        // list went stale under a click — a drive unplugged and its letter
        // reused, most plausibly. Checked again rather than trusted, because the
        // thing on the other side of this is a multi-gigabyte write.
        if !volume.allowed() {
            self.error = Some(format!(
                "{} cannot be used: {}",
                volume.root.display(),
                volume.eligibility.reason()
            ));
            self.target = None;
            return;
        }
        let root = volume.root.clone();
        // Seeded from the drive rather than left blank: an empty field would
        // read as "this cartridge has no name" and clear a label the user never
        // meant to touch.
        self.name = volume.label.clone();

        // A drive can fail the launcher signature check and still hold real
        // games and a catalog — a run interrupted before it reached
        // `launcher.exe`, or one cut off by a drive fault, both leave exactly
        // this behind. Treated as a cartridge rather than offering Create over
        // folders that are already there; its launcher is offered for
        // replacement, never replaced on a click (it may be signed by a key
        // this build does not know).
        let repairable = !volume.is_cartridge && hasSalvageableCartridge(&root);

        if volume.is_cartridge || repairable {
            self.mode = Mode::Edit;
            match catalog::read(&root) {
                Ok(entries) => {
                    self.remove = vec![false; entries.len()];
                    self.edits = entries.iter().map(|_| None).collect();
                    let taken = cartridge::takenGameIds(&entries);
                    self.existing = entries;

                    // `games/` can hold a folder no catalog entry names: an
                    // earlier run copying it was cut short before the game
                    // was whole enough to write in. Offered back as a draft,
                    // ledger and all, so it resumes instead of sitting there
                    // unreachable and unexplained.
                    let mut unresolved = Vec::new();
                    for orphan in progress::orphans(&root, &taken) {
                        match orphan.source {
                            Some(source) => self.drafts.push(Draft::resuming(
                                ctx,
                                source,
                                orphan.game_id,
                                orphan.cover,
                            )),
                            None => unresolved.push(orphan.game_id),
                        }
                    }
                    if !unresolved.is_empty() {
                        let names = unresolved
                            .iter()
                            .map(|id| format!("games/{id}"))
                            .collect::<Vec<_>>()
                            .join(", ");
                        self.error = Some(format!(
                            "{names} was left unfinished by an earlier run, and the folder it \
                             was copying from can no longer be found. Add that folder again by \
                             hand to finish it, or delete the folder to give up on it."
                        ));
                    }
                    // Its signature already told us this when the drive was
                    // listed, so there is nothing to start and nothing to wait
                    // for. Any position differing counts — not just the major,
                    // which is all the listener cares about at runtime. This is
                    // "does the cartridge have the newest launcher this
                    // installer knows how to write", not "will these two
                    // programs still talk to each other".
                    self.stale_launcher = match (
                        repairable,
                        volume
                            .launcher_version
                            .as_deref()
                            .and_then(common::version::parse),
                        version::bundled(),
                    ) {
                        (true, _, _) => Some(LauncherState::Unverified),
                        (false, Some(theirs), Some(ours)) if theirs != ours => {
                            Some(LauncherState::Stale(theirs))
                        }
                        _ => None,
                    };
                    // Same question for the keeper, plus one launcher_version
                    // doesn't have to ask: a launcher-carrying cartridge can
                    // simply predate keeper and have no file to attest at all.
                    // Only offered when this build actually carries one —
                    // `bundledKeeper()` is `None` under the payload-optional
                    // escape hatch, and there is nothing to install then.
                    self.stale_keeper = version::bundledKeeper().and_then(|ours| {
                        match volume
                            .keeper_version
                            .as_deref()
                            .and_then(common::version::parse)
                        {
                            Some(theirs) if theirs != ours => Some(KeeperState::Stale(theirs)),
                            Some(_) => None,
                            None => Some(KeeperState::Missing),
                        }
                    });
                }
                Err(e) => {
                    // Refusing here is the point: writing a new catalog over one
                    // we couldn't parse would silently drop games that are on
                    // the cartridge right now.
                    self.error = Some(format!("{e}\n\nFix or delete that file and try again."));
                    self.target = None;
                    return;
                }
            }
            self.screen = Screen::Games;
        } else {
            self.mode = Mode::Create;
            self.existing.clear();
            self.remove.clear();
            self.edits.clear();
            // Straight to the games screen. Creating a cartridge used to stop
            // here to choose a key; there is nothing left to ask.
            self.screen = Screen::Games;
        }
    }

    pub fn addGame(&mut self, ctx: &egui::Context, folder: PathBuf) {
        if self.drafts.iter().any(|d| d.source == folder) {
            self.error = Some(format!(
                "{} is already in this list.",
                folder.file_name().unwrap_or_default().to_string_lossy()
            ));
            return;
        }
        // The other half of the duplicate rule: a folder whose name matches a
        // game already on the cartridge is refused rather than renamed or
        // merged. Renaming produces two entries the user can't tell apart;
        // overwriting destroys an install that may be many gigabytes and may be
        // the only copy. Refusing costs one click — remove the old one first.
        let game_id = contract::slug(&detect::defaultName(&folder));
        if cartridge::takenGameIds(&self.keptEntries()).contains(&game_id) {
            self.error = Some(format!(
                "This cartridge already has a game in games/{game_id}. \
                 Remove it below first, or rename the folder you are adding."
            ));
            return;
        }
        self.drafts.push(Draft::new(ctx, folder));
    }

    /// Rebuilds the plan against the drive as it now stands, after a write that
    /// failed or was cancelled. The way back from Done that isn't Finish.
    ///
    /// The games that finished are in the catalog and leave the list. The one
    /// that was interrupted stays, and the ledger inside its folder is what makes
    /// the next attempt resume it rather than copy it again — see
    /// [`crate::progress`].
    pub fn retry(&mut self) {
        self.error = None;
        let not_connected = "That drive is no longer connected. Plug it back in and start again.";
        let Some(root) = self.volume().map(|v| v.root.clone()) else {
            self.error = Some(not_connected.into());
            return;
        };
        // Not `self.volumes` — `pollJob` no longer refreshes it after a failed
        // job (see `jobs::pollJob`), so it can still list a drive that just
        // dropped off the bus. A direct, lightweight check instead, the same
        // one `wake::probe` trusts before every write.
        if fs::metadata(&root).is_err() {
            self.error = Some(not_connected.into());
            return;
        }
        // Read, not assumed: the write may have got as far as every game, some of
        // them, or none.
        let entries = match catalog::read(&root) {
            Ok(entries) => entries,
            Err(e) => {
                self.error = Some(format!("{e}\n\nFix or delete that file and try again."));
                return;
            }
        };

        // A draft whose folder is named in the catalog was copied whole. Matched
        // on the id this run gave it rather than on its name: two games are
        // allowed to share a name, and an id may have been suffixed to avoid a
        // collision.
        let on_cartridge = cartridge::takenGameIds(&entries);
        let attempted = std::mem::take(&mut self.attempted);
        self.drafts.retain(|draft| {
            !attempted
                .iter()
                .any(|(source, id)| *source == draft.source && on_cartridge.contains(id))
        });

        // Games on the drive have to be visible, and in create mode the games
        // screen doesn't draw them. A drive with a catalog and games on it is
        // being edited from here on, whichever way this run started.
        if !entries.is_empty() {
            self.mode = Mode::Edit;
        }
        self.remove = vec![false; entries.len()];
        // Dropped rather than replayed: the edits this run made are in the
        // catalog just read, so keeping them open would offer to make them again.
        self.edits = entries.iter().map(|_| None).collect();
        self.existing = entries;
        self.outcome = None;
        self.screen = match self.plan() {
            Ok(plan) if !plan.isEmpty() => Screen::Review,
            // Nothing left to do, or something about the drive now stands in the
            // way. Both are the games screen's to explain.
            _ => Screen::Games,
        };
    }

    /// Back to the start, keeping nothing but the volume list.
    pub fn reset(&mut self) {
        *self = App::new();
    }
}
