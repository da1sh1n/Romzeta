// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the GNU General Public License
// v3.0 or later. Romzeta comes with ABSOLUTELY NO WARRANTY. See the LICENSE file
// or <https://www.gnu.org/licenses/> for details.

//! Writes a plan onto a volume: removals first, then the edits, then one game
//! folder and cover at a time, `config.toml`, `launcher.exe`, `keeper.exe`, and
//! the drive's label last. `catalog.json` is rewritten after each game, so a run
//! that stops early leaves a cartridge that is smaller than intended and correct.
//!
//! ```text
//! <volume>/
//!   launcher.exe     <- the app, from the embedded payload
//!   keeper.exe       <- its detached keepalive worker, from the same payload
//!   config.toml      <- look and feel only
//!   catalog.json     <- the game list this plan describes
//!   images/          <- one cover per game
//!   games/           <- the copied game installs
//! ```

// ########## WRITING A CARTRIDGE ##########

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use common::cartridge as contract;

use crate::catalog::{self, Entry};
use crate::constants::{FREE_SPACE_SLACK, UPLOAD_PROGRESS_FILE};
use crate::copy;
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
    pub exeRelative: PathBuf,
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
            exe: catalog::exePath(&self.game_id, &self.exeRelative),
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
    pub fn bytesToCopy(&self) -> u64 {
        self.add.iter().map(|g| g.bytes).sum()
    }

    /// What the volume must have free. Space that removals will release is
    /// *not* subtracted: removals happen first, so if the estimate is tight the
    /// copy simply proceeds with the room they freed, and if this passes without
    /// them the answer was never in doubt.
    pub fn requiredBytes(&self) -> u64 {
        // The size the launcher and keeper unpack to, not the size they are
        // carried at — what lands on the drive is the whole exe, for both.
        self.bytesToCopy() + payload::LAUNCHER_BYTES + payload::KEEPER_BYTES + FREE_SPACE_SLACK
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
/// The order is the safety property: removals, edits, `catalog.json`, then each
/// game — its files, its cover, and `catalog.json` again, now naming it — then
/// `launcher.exe` and the drive's name. Every stage leaves a catalog that
/// describes files the cartridge actually has, so an interrupted run is a
/// smaller cartridge rather than a broken one.
///
/// Nothing is rolled back. A game cut short keeps its folder and the ledger
/// beside it ([`crate::progress`]), which is what lets the next run carry on
/// from the file it stopped at instead of copying the game again.
///
/// `Ok(Some(warning))` is the one thing that can go wrong without the cartridge
/// being wrong: everything landed and only the rename failed.
pub fn apply(
    plan: &Plan,
    cancel: &AtomicBool,
    report: &mut dyn FnMut(Progress),
) -> Result<Option<String>, String> {
    if let Some(defect) = payload::defect() {
        return Err(defect);
    }
    let root = &plan.root;
    let total = plan.bytesToCopy().max(1);
    let mut done = 0u64;
    let mut moved = 0u64;

    for dir in [contract::GAMES_DIR, contract::IMAGES_DIR] {
        fs::create_dir_all(root.join(dir))
            .map_err(|e| format!("{}/ could not be created: {e}", dir))?;
    }

    // Removals first, so an edit that swaps one game for another has the space
    // for the new one before any copying starts.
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
                return Err(unwind(&created, e.message()));
            }
        }
        // Four bytes of a file the game's own DRM reads, written into a folder
        // that is already on the drive.
        if let Some((file, appid)) = &game.appid
            && let Err(e) = copy::bytes(file, appid.to_string().as_bytes())
        {
            return Err(unwind(&created, e.message()));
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

    for game in &plan.add {
        let destination = root.join(contract::GAMES_DIR).join(&game.game_id);
        let game_total = game.bytes.max(1);
        let mut game_done = 0u64;

        // The folder and its ledger before any bytes move, so an interrupted
        // copy has somewhere to record what it finished.
        progress::Progress::prepare(&destination, UPLOAD_PROGRESS_FILE, &game.source)?;
        let mut ledger = progress::Progress::open(&destination, UPLOAD_PROGRESS_FILE)?;

        // Not pushed onto `created` — a cut-short copy keeps its folder and
        // ledger for the next run to resume; only the appid file and the cover
        // below, which aren't resumable, are undone if a later step fails.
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
        .map_err(|e| unwind(&created, e.message()))?;

        // The one file this program adds to a game folder rather than copying
        // into it. Bare digits: no newline and no BOM, which is what
        // steam_api.dll's reader and every wrapper around it agree on.
        if let Some(appid) = game.appid {
            let file = steam::appidFileIn(&destination, &game.exeRelative);
            if let Err(e) = copy::bytes(&file, appid.to_string().as_bytes()) {
                return Err(unwind(&created, e.message()));
            }
        }

        let cover = root.join(catalog::imagePath(&game.game_id, &game.image));
        created.push(cover.clone());
        if let Err(e) = copy::single(&game.image, &cover, cancel) {
            return Err(unwind(&created, e.message()));
        }

        // The game is whole, so the catalog may name it. One write per game
        // rather than one at the end: a run that stops after this point leaves a
        // cartridge the launcher can read, and a run that stops before it leaves
        // a folder no entry names — which is what the next run resumes.
        written.push(game.entry());
        writeCatalog(root, &written)?;
    }

    // config.toml is look and feel, and it belongs to whoever owns the
    // cartridge: seeded when absent, never overwritten. The same rule the
    // launcher applies to it on a real cartridge (../../launcher/src/content.rs).
    let config = root.join(contract::CONFIG_FILE);
    if !config.exists()
        && let Err(e) = copy::bytes(&config, crate::constants::LAUNCHER_CONFIG)
    {
        return Err(unwind(&created, e.message()));
    }

    // The launcher *is* refreshed, unlike the config: it is program, not
    // preference, and an edit pass is the natural moment for a cartridge to pick
    // up a newer one. Refreshing it also re-establishes identity — the signature
    // rides inside these bytes — so an old cartridge edited by a new installer
    // comes away trusted by whatever listener that installer ships with.
    let launcher = match payload::launcher() {
        Ok(bytes) => bytes,
        Err(problem) => return Err(unwind(&created, problem)),
    };
    if let Err(e) = copy::bytes(&root.join(contract::LAUNCHER_NAME), &launcher) {
        return Err(unwind(&created, e.message()));
    }

    // The keeper travels with the launcher: refreshed on the same schedule, so
    // a cartridge edited by a new installer always has the two in step.
    let keeper = match payload::keeper() {
        Ok(bytes) => bytes,
        Err(problem) => return Err(unwind(&created, problem)),
    };
    if let Err(e) = copy::bytes(&root.join(contract::KEEPER_NAME), &keeper) {
        return Err(unwind(&created, e.message()));
    }

    // The name comes after even the launcher, so a cancelled or failed run never
    // reaches it: the drive keeps the name it had, and the retry that resumes the
    // copy applies the new one when it gets this far.
    let Some(label) = &plan.label else {
        return Ok(None);
    };
    report(Progress {
        done: total,
        moved,
        total,
        label: "Naming the cartridge".into(),
        game: None,
    });
    Ok(crate::volume::setLabel(root, label)
        .err()
        .map(|e| format!("The drive could not be renamed: {e}. Everything else was written.")))
}

/// Writes `catalog.json`, naming the file in the error: this happens several
/// times in one run and "catalog.json" is what tells the user which step it was.
fn writeCatalog(root: &Path, entries: &[Entry]) -> Result<(), String> {
    catalog::write(root, entries).map_err(|e| format!("catalog.json: {e}"))
}

/// Deletes what's in `created` and returns the message to show. Only ever
/// handed covers, edits and the tail payload writes — never a game folder; see
/// `apply`'s own doc comment for why those are left for the next run instead.
///
/// Failures during the cleanup are swallowed — the original problem is the one
/// worth reporting, and a second error about it would only bury it.
fn unwind(created: &[PathBuf], reason: String) -> String {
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
    crate::detect::takenGameIds(entries)
}
