// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! Writes a plan onto a volume: the label first — nothing else is written yet
//! to protect — then removals, the edits, `config.toml`, `launcher.exe`,
//! `catalog.json` and `keeper.exe`, then every selected game's cover, and one
//! game folder at a time last. The launcher goes on early so a run cut short
//! still reads back as a cartridge to resume rather than an unwritten drive;
//! the game copies go last because they are the heaviest step and the likeliest
//! to fail, so a failure there can never undo or hide work already on the
//! drive. `catalog.json` is rewritten after each game, so a run that stops
//! early leaves a cartridge that is smaller than intended and correct.
//!
//! ```text
//! <volume>/
//!   launcher.exe     <- the app, from the embedded payload
//!   keeper.exe       <- its detached keepalive worker, from the same payload
//!   config.toml      <- look and feel only
//!   catalog.json     <- the game list this plan describes
//!   assets/images/   <- one cover per game
//!   games/           <- the copied game installs
//! ```

// ########## WRITING A CARTRIDGE ##########

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use common::cartridge as contract;

use crate::app::App;
use crate::catalog::{self, Entry};
use crate::constants::FREE_SPACE_SLACK;
use crate::copy;
use crate::game::{Draft, Edit};
use crate::payload;
use crate::progress;
use crate::steam;

/// A game being added, with everything already resolved: which folder, which exe
/// inside it, which cover, and what it will be called on the cartridge.
#[derive(Clone)]
pub struct PlannedGame {
    pub source: PathBuf,
    pub name: String,
    pub game_id: String,
    /// The chosen executable, relative to `source`.
    pub exe_relative: PathBuf,
    pub image: PathBuf,
    /// Measured by the scan, for the progress bar and the space check.
    pub bytes: u64,
    /// Whether the launcher should start Steam before this game.
    pub steam: bool,
    /// The id written into `steam_appid.txt` beside the copied exe. `Some` only
    /// when `steam` is ticked — the file means nothing without the client.
    pub appid: Option<u32>,
}

impl PlannedGame {
    fn entry(&self) -> Entry {
        Entry {
            name: self.name.clone(),
            exe: catalog::exePath(&self.game_id, &self.exe_relative),
            image: catalog::imagePath(&self.game_id, &self.image),
            steam: self.steam,
        }
    }
}

/// A game already on the cartridge that this run changes, with every path
/// resolved. Its folder is not touched — the game_id never moves, so even a
/// rename is a catalog rewrite and nothing else.
///
/// One of these with no cover and no app id is a rename, and still belongs in
/// the plan: it is what says the catalog has to be written.
pub struct EditedGame {
    pub name: String,
    /// Which `games/<game_id>/` this is. The identity that survives a rename, and
    /// what the Review screen tells changed games from untouched ones by.
    pub game_id: String,
    /// What this changes, in the user's words, for the Review screen.
    pub changes: Vec<String>,
    /// A replacement cover: where it comes from, and where it lands.
    pub cover: Option<(PathBuf, PathBuf)>,
    /// The cover the entry used to name, when the replacement lands elsewhere.
    /// Deleted after the catalog is written, or the cartridge keeps two.
    pub stale_cover: Option<PathBuf>,
    /// `steam_appid.txt` to write beside this game's exe, and what to put in it.
    pub appid: Option<(PathBuf, u32)>,
}

/// Everything one run of the installer will do to one volume.
pub struct Plan {
    pub root: PathBuf,
    /// Catalog entries that stay on the cartridge, changes already applied.
    pub keep: Vec<Entry>,
    /// Entries to delete, with their files.
    pub remove: Vec<Entry>,
    pub add: Vec<PlannedGame>,
    /// The subset of `keep` this run has to do something about.
    pub edit: Vec<EditedGame>,
    /// The name to give the drive, when it differs from the one it has now.
    /// `Some("")` clears the label; `None` leaves it alone.
    pub label: Option<String>,
}

impl Plan {
    /// The catalog this plan results in — kept games first, in their existing
    /// order, then the new ones.
    pub fn entries(&self) -> Vec<Entry> {
        let mut entries = self.keep.clone();
        entries.extend(self.add.iter().map(PlannedGame::entry));
        entries
    }

    /// Bytes the copy has to move. Cover images are rounding error next to game
    /// folders and are not counted.
    ///
    /// Counts a resumed game's whole size, skipped files included: this is what
    /// the progress bar's `total` is measured against in `apply`, and `apply`
    /// reports every skipped file's bytes into `done` right alongside a written
    /// one's — the two have to agree, or a resume would never reach 100%. See
    /// [`Self::bytesRemaining`] for the number that actually answers "how much
    /// is there left to move".
    pub fn bytesToCopy(&self) -> u64 {
        self.add.iter().map(|g| g.bytes).sum()
    }

    /// Bytes the copy still has to *move* — a resumed game's size minus what its
    /// ledger already committed to the drive. What the space check has to ask,
    /// since a resume that only needs its last few hundred megabytes must not be
    /// refused for want of room for the whole folder over again.
    fn bytesRemaining(&self) -> u64 {
        self.add
            .iter()
            .map(|g| {
                let dir = self.root.join(contract::GAMES_DIR).join(&g.game_id);
                g.bytes.saturating_sub(progress::transferredBytes(&dir))
            })
            .sum()
    }

    /// What the volume must have free. Space that removals will release is
    /// *not* subtracted: removals happen first, so if the estimate is tight the
    /// copy simply proceeds with the room they freed, and if this passes without
    /// them the answer was never in doubt.
    pub fn requiredBytes(&self) -> u64 {
        // The size the launcher and keeper unpack to, not the size they are
        // carried at — what lands on the drive is the whole exe, for both.
        self.bytesRemaining() + payload::LAUNCHER_BYTES + payload::KEEPER_BYTES + FREE_SPACE_SLACK
    }

    /// True when this plan would change nothing.
    ///
    /// A rename counts — the drive's, and a game's. Both are things a plan can
    /// do without adding or removing anything, and leaving them out here would
    /// let the footer refuse a plan whose whole point was the new name.
    pub fn isEmpty(&self) -> bool {
        self.add.is_empty()
            && self.remove.is_empty()
            && self.edit.is_empty()
            && self.label.is_none()
    }
}

// ========== Assembling a Plan ==========

impl App {
    /// Catalog entries that survive this edit, with any changes applied.
    ///
    /// Built in catalog order rather than by appending the changed ones, so a
    /// rename cannot reshuffle the cartridge's game list.
    pub fn keptEntries(&self) -> Vec<Entry> {
        self.existing
            .iter()
            .enumerate()
            .filter(|(index, _)| !self.remove.get(*index).copied().unwrap_or(false))
            .map(|(index, entry)| match self.edits.get(index) {
                Some(Some(edit)) => edit.entry(),
                _ => entry.clone(),
            })
            .collect()
    }

    /// The open edits that would actually change something, with their index.
    fn liveEdits(&self) -> impl Iterator<Item = &Edit> {
        self.edits
            .iter()
            .enumerate()
            .filter(|(index, _)| !self.remove.get(*index).copied().unwrap_or(false))
            .filter_map(|(_, edit)| edit.as_ref())
            .filter(|edit| edit.changed())
    }

    pub fn removedEntries(&self) -> Vec<Entry> {
        self.existing
            .iter()
            .zip(self.remove.iter().chain(std::iter::repeat(&false)))
            .filter(|(_, remove)| **remove)
            .map(|(entry, _)| entry.clone())
            .collect()
    }

    /// Builds the plan, or says what is stopping it.
    pub fn plan(&self) -> Result<Plan, String> {
        let volume = self.volume().ok_or("No volume is selected.")?;

        // The last gate before anything is written, and the reason it is here
        // rather than only in the picker: `plan()` is what the Review screen
        // shows and what the Write button consumes, so a selection that became
        // invalid while the user was adding games — an external drive unplugged,
        // its letter picked up by something internal — cannot get past it.
        if !volume.allowed() {
            return Err(format!(
                "{} cannot be used: {}",
                volume.root.display(),
                volume.eligibility.reason()
            ));
        }
        let keep = self.keptEntries();
        let mut taken: HashSet<String> = takenGameIds(&keep);
        // Every folder already in games/, catalogued or not: one put there by
        // hand has no ledger, and `Progress::prepare` would clear it.
        if let Ok(folders) = fs::read_dir(volume.root.join(contract::GAMES_DIR)) {
            taken.extend(
                folders
                    .flatten()
                    .map(|folder| folder.file_name().to_string_lossy().to_string()),
            );
        }
        // Reserved before any fresh slug is minted: a resuming draft's folder
        // is fixed by its ledger, and a new game landing in it by coincidence
        // would mix the two games' files together.
        for draft in &self.drafts {
            if let Some(id) = &draft.resume_id {
                taken.insert(id.clone());
            }
        }
        // One pass: a draft's blocker is checked and what it guarantees is
        // used in the same breath, rather than a second loop trusting this
        // one to have already run.
        let mut add = Vec::with_capacity(self.drafts.len());
        for draft in &self.drafts {
            add.push(plannedGame(draft, &mut taken)?);
            if !crate::volume::holdsFile(&volume.fs, draft.largestFile()) {
                return Err(format!(
                    "{} has a file over 4 GiB, which a {} drive cannot hold. Use an exFAT or \
                     NTFS drive.",
                    draft.details.name.trim(),
                    volume.fs
                ));
            }
        }

        // A game on its way off the cartridge is exempt: whatever its row says,
        // nothing is going to be written from it.
        for (index, edit) in self.edits.iter().enumerate() {
            let Some(edit) = edit else { continue };
            if self.remove.get(index).copied().unwrap_or(false) {
                continue;
            }
            if let Some(blocker) = edit.blocker() {
                return Err(format!("{} {blocker}.", edit.original.name));
            }
        }

        // Checked here, where every other blocker is, so a name the drive can't
        // take stops the Review button rather than the last step of a copy that
        // has already run for minutes.
        let name = self.name.trim();
        crate::volume::validateLabel(name, &volume.fs)?;

        Ok(Plan {
            root: volume.root.clone(),
            keep,
            remove: self.removedEntries(),
            add,
            edit: self.editedGames(&volume.root),
            label: (name != volume.label).then(|| name.to_string()),
        })
    }

    /// The file-level work each changed game needs, with every path already
    /// resolved — `apply` should not have to work any of it out again.
    ///
    /// A rename produces one of these with nothing in it. That is the point:
    /// its presence is what tells the plan the catalog has to be rewritten, and
    /// what puts the game on the Review screen.
    fn editedGames(&self, root: &Path) -> Vec<EditedGame> {
        self.liveEdits()
            .map(|edit| {
                let entry = edit.entry();
                let mut changes = Vec::new();
                if entry.name != edit.original.name {
                    changes.push(format!("renamed to {}", entry.name));
                }
                if entry.exe != edit.original.exe {
                    changes.push(format!("starts {}", entry.exe));
                }
                if entry.steam != edit.original.steam {
                    changes.push(match entry.steam {
                        true => "needs Steam".into(),
                        false => "no longer needs Steam".into(),
                    });
                }

                // The cover goes wherever its new extension says, which is not
                // always where the old one sat — an older cartridge spells the
                // folder `images/`, and a jpg replacing a png moves it too.
                let cover = edit.details.image.as_ref().map(|source| {
                    changes.push("new cover".into());
                    (
                        source.clone(),
                        root.join(catalog::imagePath(&edit.game_id, source)),
                    )
                });
                let stale_cover = cover.as_ref().and_then(|(_, destination)| {
                    contract::imageFile(root, &edit.original.image).filter(|old| old != destination)
                });

                let appid = edit.appidRewrite().map(|appid| {
                    if !changes.iter().any(|c| c.starts_with("needs Steam")) {
                        changes.push(format!("Steam app id {appid}"));
                    }
                    let relative = edit
                        .details
                        .exeRelative()
                        .unwrap_or_else(|| PathBuf::from(&entry.exe));
                    (steam::appidFileIn(&edit.dir, &relative), appid)
                });

                EditedGame {
                    name: entry.name,
                    game_id: edit.game_id.clone(),
                    changes,
                    cover,
                    stale_cover,
                    appid,
                }
            })
            .collect()
    }

    /// Free space, minus what the plan needs — negative when it won't fit.
    pub fn spaceShortfall(&self, plan: &Plan) -> Option<u64> {
        let free = self.volume()?.free_bytes;
        let needed = plan.requiredBytes();
        (needed > free).then(|| needed - free)
    }
}

/// Builds one draft's [`PlannedGame`] — checking its blocker and using what
/// that check guarantees in the same breath, so nothing between the two can
/// go stale. Mints a fresh slug for a draft that isn't resuming one already
/// reserved in `taken`.
fn plannedGame(draft: &Draft, taken: &mut HashSet<String>) -> Result<PlannedGame, String> {
    if let Some(blocker) = draft.blocker() {
        return Err(format!("{} {blocker}.", draft.details.name));
    }
    // `blocker()` already guarantees both of these; asked for again rather
    // than trusted, so nothing here depends on that check having run.
    let exe_relative = draft
        .details
        .exeRelative()
        .ok_or_else(|| format!("{} needs an executable.", draft.details.name))?;
    // Falls back to a cover an interrupted run already wrote to the cartridge
    // — see `Draft::resume_cover` — before asking the user to pick one again.
    let image = draft
        .details
        .image
        .clone()
        .or_else(|| draft.resume_cover.clone())
        .ok_or_else(|| format!("{} needs a cover image.", draft.details.name))?;

    Ok(PlannedGame {
        game_id: draft
            .resume_id
            .clone()
            .unwrap_or_else(|| contract::uniqueSlug(&draft.details.name, taken)),
        source: draft.source.clone(),
        name: draft.details.name.trim().to_string(),
        exe_relative,
        image,
        bytes: draft.bytes(),
        steam: draft.details.steam,
        // Gated on the tick: an id left behind by a box the user then
        // unticked must not put a file on the cartridge.
        appid: draft
            .details
            .steam
            .then(|| draft.details.appidValue())
            .flatten(),
    })
}

/// What stopped [`apply`], and every other job this program runs — a
/// cartridge write is the only one that can be cancelled, but every job
/// shares this one outcome type so `ui::done` never compares a message
/// string.
pub enum Failure {
    /// The user pressed Cancel. Not a failure to explain — the caller already
    /// knows and says so itself.
    Cancelled,
    /// Something else went wrong, already turned into what to tell the user.
    Message(String),
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Failure::Message(message)
    }
}

impl From<copy::Error> for Failure {
    fn from(error: copy::Error) -> Self {
        match error {
            copy::Error::Cancelled => Failure::Cancelled,
            other => Failure::Message(other.message()),
        }
    }
}

/// How far along `apply` is, for the progress bar.
pub struct Progress {
    pub done: u64,
    /// Of `done`, the bytes this run actually wrote. A resumed transfer counts a
    /// skipped file in `done` — the bar has to fill either way — and not here,
    /// which is what keeps the estimated time left honest about the drive's real
    /// speed. See `crate::work::Job::estimateEta`.
    pub moved: u64,
    pub total: u64,
    /// What is happening right now, in the user's words.
    pub label: String,
    /// `None` for stages with no per-game work: removals, the catalog write,
    /// the payload write, the drive rename, the wake probes.
    pub game: Option<GameProgress>,
}

/// How far along the current game's own copy is, alongside the run-wide
/// `Progress` it rides inside.
pub struct GameProgress {
    pub name: String,
    pub done: u64,
    pub total: u64,
    /// The file being copied, relative to the game's folder.
    pub file: String,
}

/// Applies `plan` to its volume, reporting progress and honouring a cancel.
///
/// The order is the safety property: the label first (nothing else is written
/// yet to protect), then the edits, `catalog.json`, the removals it no longer
/// names, `config.toml`, `launcher.exe`, `keeper.exe`, every selected game's
/// cover, and the games themselves last — the heaviest step and the likeliest
/// to fail, so a failure there can never undo or hide work already on the drive.
///
/// A game cut short keeps its folder and the ledger beside it
/// ([`crate::progress`]), which is what lets the next run carry on from the
/// file it stopped at instead of copying the game again.
pub fn apply(
    plan: &Plan,
    cancel: &AtomicBool,
    report: &mut dyn FnMut(Progress),
) -> Result<(), Failure> {
    if let Some(defect) = payload::defect() {
        return Err(defect.into());
    }
    let root = &plan.root;
    let total = plan.bytesToCopy().max(1);
    let mut done = 0u64;
    let mut moved = 0u64;

    // First: nothing else is written yet, so a rename either costs nothing but
    // itself, or never has to be undone by a later step's failure.
    if let Some(label) = &plan.label {
        report(Progress {
            done,
            moved,
            total,
            label: "Naming the cartridge".into(),
            game: None,
        });
        crate::volume::setLabel(root, label)
            .map_err(|e| format!("The drive could not be renamed: {e}"))?;
    }

    for dir in [contract::GAMES_DIR, contract::IMAGES_DIR] {
        fs::create_dir_all(root.join(dir))
            .map_err(|e| format!("{}/ could not be created: {e}", dir))?;
    }

    // Non-resumable artifacts this run created, newest last: covers and edits,
    // never a game folder. A game cut short keeps its folder and the ledger
    // beside it — see `apply`'s own doc comment — so only the things that
    // can't be resumed are undone on a later failure.
    let mut created: Vec<PathBuf> = Vec::new();

    // Edits move at most one cover each and never touch a game folder, so they
    // sit before the copying and before the catalog that will name their result.
    for game in &plan.edit {
        report(Progress {
            done,
            moved,
            total,
            label: format!("Updating {}", game.name),
            game: None,
        });
        if let Some((source, destination)) = &game.cover {
            // A cover landing somewhere the catalog does not name yet is this
            // run's to undo. One replacing a file in place is not undoable, and
            // is cover art — the trade is worth naming, not worth avoiding.
            if !destination.exists() {
                created.push(destination.clone());
            }
            if let Err(e) = copy::single(source, destination, cancel) {
                return Err(unwind(&created, e.into()));
            }
        }
        // Four bytes of a file the game's own DRM reads, written into a folder
        // that is already on the drive.
        if let Some((file, appid)) = &game.appid
            && let Err(e) = copy::bytes(file, appid.to_string().as_bytes())
        {
            return Err(unwind(&created, e.into()));
        }
    }

    report(Progress {
        done,
        moved,
        total,
        label: "Writing the cartridge".into(),
        game: None,
    });

    // The catalog as the cartridge now stands: the removals gone, the edits
    // applied, and not one of the new games in it yet. Every game copied below
    // appends itself to this list and writes it again.
    let mut written = plan.keep.clone();
    writeCatalog(root, &written)?;
    // The catalog names the edits' covers now; a later failure must not undo them.
    created.clear();

    // Only once the catalog has stopped naming them: a run cut short here leaves
    // files no entry points at, never entries pointing at nothing. Still before
    // any copy, so the space they free is there for the new games.
    for entry in &plan.remove {
        report(Progress {
            done,
            moved,
            total,
            label: format!("Removing {}", entry.name),
            game: None,
        });
        removeEntry(root, entry)?;
    }

    // Only now, with the catalog naming the new file: a cover deleted before
    // this point is one an entry still points at. Failures are swallowed for
    // the same reason removal swallows them — a leftover cover is harmless.
    for stale in plan
        .edit
        .iter()
        .filter_map(|game| game.stale_cover.as_ref())
    {
        let _ = fs::remove_file(stale);
    }

    // Before any game, not after: `launcher.exe` is what a drive being *listed*
    // uses to decide it's a cartridge (`crate::volume::list`). A first-time
    // write cut short after this point still comes back as one to edit and
    // resume, instead of looking unwritten and inviting a second Create run
    // over the same game folders. Shared with `App::chooseVolume`'s silent
    // repair of a drive already broken that way — see `writeLauncherFiles`.
    if let Err(e) = writeLauncherFiles(root) {
        return Err(unwind(&created, e.into()));
    }

    // Every new game's cover, before any folder copy starts: a cover is tiny
    // next to a game and belongs with the other foundational writes, not
    // interleaved with the heaviest, likeliest-to-fail step below. Undoing one
    // on a later failure in this same loop only ever removes covers this loop
    // itself just wrote — none of them are named by the catalog yet.
    for game in &plan.add {
        report(Progress {
            done,
            moved,
            total,
            label: format!("Copying cover for {}", game.name),
            game: None,
        });
        let cover = root.join(catalog::imagePath(&game.game_id, &game.image));
        // Equal only for a resumed draft pointed at a cover the interrupted
        // run already wrote (`Draft::resume_cover`): nothing to copy, and
        // copying a file onto itself would truncate it via `File::create`
        // before the read side ever saw its bytes.
        if cover != game.image {
            created.push(cover.clone());
            if let Err(e) = copy::single(&game.image, &cover, cancel) {
                return Err(unwind(&created, e.into()));
            }
        }
    }

    for game in &plan.add {
        let destination = root.join(contract::GAMES_DIR).join(&game.game_id);
        let game_total = game.bytes.max(1);
        let mut game_done = 0u64;

        // The folder and its ledger before any bytes move, so an interrupted
        // copy has somewhere to record what it finished.
        progress::Progress::prepare(&destination, &game.source)?;
        let mut ledger = progress::Progress::open(&destination)?;

        // Not pushed onto `created` — a cut-short copy keeps its folder and
        // ledger for the next run to resume. The appid file below isn't
        // resumable either, but a later failure leaves it as harmless debris
        // in a folder the ledger still knows how to finish.
        copy::directory(
            &game.source,
            &destination,
            cancel,
            &mut ledger,
            &mut |file, bytes, how| {
                done += bytes;
                game_done += bytes;
                if how == copy::Moved::Written {
                    moved += bytes;
                }
                report(Progress {
                    done,
                    moved,
                    total,
                    label: format!("Copying {}", game.name),
                    game: Some(GameProgress {
                        name: game.name.clone(),
                        done: game_done,
                        total: game_total,
                        file: file
                            .strip_prefix(&game.source)
                            .unwrap_or(file)
                            .display()
                            .to_string(),
                    }),
                });
            },
        )
        .map_err(|e| unwind(&created, e.into()))?;

        // The one file this program adds to a game folder rather than copying
        // into it. Bare digits: no newline and no BOM, which is what
        // steam_api.dll's reader and every wrapper around it agree on.
        if let Some(appid) = game.appid {
            let file = steam::appidFileIn(&destination, &game.exe_relative);
            if let Err(e) = copy::bytes(&file, appid.to_string().as_bytes()) {
                return Err(unwind(&created, e.into()));
            }
        }

        // The game is whole, so the catalog may name it. One write per game
        // rather than one at the end: a run that stops after this point leaves a
        // cartridge the launcher can read, and a run that stops before it leaves
        // a folder no entry names — which is what the next run resumes.
        written.push(game.entry());
        writeCatalog(root, &written)?;
        // Named by the catalog now, so no longer this run's to undo.
        let cover = root.join(catalog::imagePath(&game.game_id, &game.image));
        created.retain(|path| *path != cover);
    }

    Ok(())
}

/// Writes `config.toml` (only when absent — see the comment where this used
/// to inline that check), `launcher.exe` and `keeper.exe` onto `root`.
///
/// Shared by [`apply`] and `App::chooseVolume`'s silent repair of a drive that
/// has real games and a catalog but failed the launcher signature check — the
/// state an interrupted write of an older installer, or the freeze fixed
/// alongside this reorder, could leave behind.
pub fn writeLauncherFiles(root: &Path) -> Result<(), String> {
    // config.toml is look and feel, and it belongs to whoever owns the
    // cartridge: seeded when absent, never overwritten. The same rule the
    // launcher applies to it on a real cartridge (../../launcher/src/content.rs).
    let config = root.join(contract::CONFIG_FILE);
    if !config.exists() {
        copy::bytes(&config, crate::constants::LAUNCHER_CONFIG).map_err(|e| e.message())?;
    }
    let launcher = payload::launcher()?;
    copy::bytes(&root.join(contract::LAUNCHER_NAME), &launcher).map_err(|e| e.message())?;
    // The keeper travels with the launcher: refreshed on the same schedule, so
    // a cartridge edited by a new installer always has the two in step.
    let keeper = payload::keeper()?;
    copy::bytes(&root.join(contract::KEEPER_NAME), &keeper).map_err(|e| e.message())?;
    Ok(())
}

/// Writes `catalog.json`, naming the file in the error: this happens several
/// times in one run and "catalog.json" is what tells the user which step it was.
fn writeCatalog(root: &Path, entries: &[Entry]) -> Result<(), String> {
    common::catalog::write(root, entries).map_err(|e| format!("catalog.json: {e}"))
}

/// Deletes what's in `created` and returns the message to show. Only ever
/// handed covers, edits and the tail payload writes — never a game folder; see
/// `apply`'s own doc comment for why those are left for the next run instead.
///
/// Failures during the cleanup are swallowed — the original problem is the one
/// worth reporting, and a second error about it would only bury it.
fn unwind(created: &[PathBuf], reason: Failure) -> Failure {
    for path in created.iter().rev() {
        if path.is_dir() {
            let _ = fs::remove_dir_all(path);
        } else {
            let _ = fs::remove_file(path);
        }
    }
    reason
}

/// Deletes one catalog entry's files. Paths that don't resolve to somewhere
/// inside the cartridge are skipped rather than followed — see
/// `contract::gameDir`.
fn removeEntry(root: &Path, entry: &Entry) -> Result<(), String> {
    if let Some(dir) = contract::gameDir(root, &entry.exe)
        && dir.is_dir()
    {
        fs::remove_dir_all(&dir)
            .map_err(|e| format!("{} could not be removed: {e}", dir.display()))?;
    }
    if let Some(cover) = contract::imageFile(root, &entry.image)
        && cover.is_file()
    {
        let _ = fs::remove_file(cover); // a leftover cover is harmless
    }
    Ok(())
}

/// Game ids already in use on the cartridge, so a new game can't be given a
/// folder name that would land on top of an existing one.
pub fn takenGameIds(entries: &[Entry]) -> HashSet<String> {
    entries
        .iter()
        .filter_map(|e| {
            Path::new(&e.exe)
                .components()
                .nth(1)
                .map(|c| c.as_os_str().to_string_lossy().to_string())
        })
        .collect()
}
