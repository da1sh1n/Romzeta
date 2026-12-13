// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! An append-only record of the files a transfer has finished, one per game
//! folder on the cartridge. A run cut short by the drive dropping off the bus
//! resumes from it instead of copying the game again from nothing.
//!
//! The file a line names is synced to the drive before that line is appended,
//! so the ledger can never claim a file that isn't really there. The line
//! itself is not synced on every append — only `prepare`'s header is — so a
//! crash can still drop a line whose file already landed whole; the failure
//! is a safe one, since a resume then simply copies that file again.
//!
//! It stays in the folder after the copy finishes. The resume is then a property
//! of the cartridge and not of the wizard's session: the installer can be closed,
//! the catalog can be rebuilt from nothing, and the same folder added again still
//! copies not one byte it already holds.

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use common::cartridge::{GAMES_DIR, IMAGES_DIR, LEGACY_IMAGES_DIR};

use crate::constants::{LEDGER_SEPARATOR, UPLOAD_PROGRESS_FILE};

// ########## RESUMING A TRANSFER ##########

/// The ledger's path on a cartridge. One place, so `transferred` and `open`
/// cannot drift apart.
fn ledgerPath(game_dir: &Path) -> PathBuf {
    game_dir.join(UPLOAD_PROGRESS_FILE)
}

/// A file's path relative to the game's root, with `/` as the separator so the
/// string does not depend on which platform wrote it.
///
/// Every ledger line is built here. Two runs spelling the same file differently
/// would recopy a game that is already whole.
fn ledgerLine(base: &Path, file: &Path) -> Result<String, String> {
    let relative = file
        .strip_prefix(base)
        .map_err(|_| format!("{} is not inside {}", file.display(), base.display()))?;
    // Not `to_string_lossy`: two different names can flatten onto one string,
    // and the file that lost the collision would be skipped having never moved.
    relative
        .to_str()
        .map(|line| line.replace('\\', "/"))
        .ok_or_else(|| format!("{} is not a valid UTF-8 path", relative.display()))
}

/// The source folder a previous run was copying, and the files it committed.
/// `None` when there is no ledger — a game nothing was interrupted on is the
/// ordinary case, not a failure — and equally when its header never finished
/// landing, which cannot be trusted to name a source.
pub fn transferred(game_dir: &Path) -> Result<Option<(PathBuf, HashSet<String>)>, String> {
    let path = ledgerPath(game_dir);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("Failed to read {}: {}", path.display(), e)),
    };
    // The header is the source path and the separator line. Both have to be
    // terminated, or the run died partway through writing them.
    let Some((source, body)) = text.split_once(&format!("\n{LEDGER_SEPARATOR}\n")) else {
        return Ok(None);
    };
    if source.is_empty() || source.contains('\n') {
        return Ok(None);
    }
    let committed = match body.rfind('\n') {
        Some(end) => &body[..=end],
        None => "",
    };
    Ok(Some((
        PathBuf::from(source),
        committed
            .lines()
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect(),
    )))
}

/// Bytes the ledger's committed files already occupy on the drive — what a
/// resumed copy of this game does not have to move again. `0` for a game that
/// has never started, which is the ordinary case and leaves a fresh add's
/// space estimate untouched.
pub fn transferredBytes(game_dir: &Path) -> u64 {
    let Ok(Some((_, committed))) = transferred(game_dir) else {
        return 0;
    };
    committed
        .iter()
        .filter_map(|line| fs::metadata(game_dir.join(line)).ok())
        .map(|meta| meta.len())
        .sum()
}

/// A `games/<id>/` folder with a ledger the catalog does not name — a copy an
/// earlier run started and never finished. `App::chooseVolume` uses this to
/// offer resuming it instead of leaving it to rot on the drive.
pub struct Orphan {
    pub game_id: String,
    /// The folder the interrupted copy was reading from, when it can still be
    /// found there. `None` means the ledger names a source that has since
    /// moved or vanished — nothing to resume from without the user relinking.
    pub source: Option<PathBuf>,
    /// The cover already on the cartridge for this game, if the run got far
    /// enough to write one before the folder copy itself was interrupted —
    /// covers go on before any game folder (see `cartridge::apply`), so a
    /// resumed draft points its cover picker here instead of asking the user
    /// to choose one again.
    pub cover: Option<PathBuf>,
}

/// Every `games/` subfolder not already named by the catalog, with whatever its
/// ledger remembers about where it came from. `taken` is every game_id the
/// catalog already accounts for, so a game that finished copying (and so has a
/// stale ledger beside it) is not reported as unfinished.
pub fn orphans(root: &Path, taken: &HashSet<String>) -> Vec<Orphan> {
    let Ok(entries) = fs::read_dir(root.join(GAMES_DIR)) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|entry| {
            let game_id = entry.file_name().to_string_lossy().to_string();
            if taken.contains(&game_id) {
                return None;
            }
            let (source, _) = transferred(&entry.path()).ok().flatten()?;
            let source = source.is_dir().then_some(source);
            let cover = existingCover(root, &game_id);
            Some(Orphan {
                game_id,
                source,
                cover,
            })
        })
        .collect()
}

/// Whatever file already sits in [`IMAGES_DIR`] or [`LEGACY_IMAGES_DIR`] for
/// `game_id`, regardless of its extension — the one place [`orphans`] looks
/// for a cover a cut-short run already wrote. Both folders, on the same terms
/// as `contract::imageFile`: which one a cover landed in is a property of the
/// cartridge it was written to, not of this code.
fn existingCover(root: &Path, game_id: &str) -> Option<PathBuf> {
    [IMAGES_DIR, LEGACY_IMAGES_DIR].into_iter().find_map(|dir| {
        fs::read_dir(root.join(dir))
            .ok()?
            .flatten()
            .map(|entry| entry.path())
            .find(|path| path.file_stem().and_then(|s| s.to_str()) == Some(game_id))
    })
}

// ========== One Game's Ledger ==========

pub struct Progress {
    handle: File,
    transferred: HashSet<String>,
    path: PathBuf,
    /// The folder being copied, as the header names it. Every line is spelled
    /// against this, so a caller cannot pass a base the ledger disagrees with.
    source: PathBuf,
}

impl Progress {
    /// Lays down the game's folder and its ledger header before any bytes move,
    /// so a cartridge unplugged early still says which games were meant to be on
    /// it and that not one of them finished.
    ///
    /// A ledger whose header names this same source is left exactly as it is —
    /// its entries are the resume, whether the run that wrote them was cut short
    /// or ran to the end.
    pub fn prepare(game_dir: &Path, source: &Path) -> Result<(), String> {
        // Not `display()`, which would happily write a mangled path that a
        // resume then reads back as a different folder.
        let named = source
            .to_str()
            .ok_or_else(|| format!("{} is not a valid UTF-8 path", source.display()))?;

        // Not `path.exists()`: a ledger whose header was torn mid-write is
        // present but unusable, and leaving it would fail every later `open`.
        match transferred(game_dir)? {
            Some((previous, _)) if previous == Path::new(named) => return Ok(()),
            // The folder holds a copy of a *different* source: two games whose
            // ids collide, one of them since renamed. None of it can be resumed
            // against this source, and this run is going to write that folder
            // either way, so it goes rather than being copied over.
            Some(_) => fs::remove_dir_all(game_dir)
                .map_err(|e| format!("Failed to clear {}: {}", game_dir.display(), e))?,
            // A folder can exist here with no ledger at all: debris from before
            // this ledger existed, or one put there by hand. Indistinguishable
            // from the case above — there is nothing to resume from it either —
            // so it is cleared the same way, rather than this run's files
            // landing in among whatever is already there.
            None if game_dir.exists() => fs::remove_dir_all(game_dir)
                .map_err(|e| format!("Failed to clear {}: {}", game_dir.display(), e))?,
            None => {}
        }
        fs::create_dir_all(game_dir)
            .map_err(|e| format!("Failed to create {}: {}", game_dir.display(), e))?;

        let path = ledgerPath(game_dir);
        let mut handle = File::create(&path)
            .map_err(|e| format!("Failed to create {}: {}", path.display(), e))?;
        writeln!(handle, "{}\n{}", named, LEDGER_SEPARATOR)
            .map_err(|e| format!("Failed to write {}: {}", path.display(), e))?;
        // On the drive before the first file's line is. Entries under a header
        // that never landed are entries a resume throws away.
        handle
            .sync_all()
            .map_err(|e| format!("Failed to write {}: {}", path.display(), e))
    }

    /// Opens the ledger `prepare` left, ready to be appended to.
    pub fn open(game_dir: &Path) -> Result<Progress, String> {
        let path = ledgerPath(game_dir);
        // Not `.create(true)`: the header has to be there already, or the ledger
        // would say a game was started that never was.
        let handle = OpenOptions::new()
            .append(true)
            .open(&path)
            .map_err(|e| format!("Failed to open {}: {}", path.display(), e))?;
        let Some((source, transferred)) = transferred(game_dir)? else {
            return Err(format!("{} has no readable header", path.display()));
        };
        Ok(Progress {
            handle,
            transferred,
            path,
            source,
        })
    }

    /// Whether `file` can be skipped: a previous run committed it, and what sits
    /// on the drive is still the same size as what would be copied.
    ///
    /// The size is asked of the drive rather than taken on trust. A file deleted
    /// or truncated since — by someone tidying the folder, or by the filesystem
    /// check that follows a drive being yanked — is copied again.
    pub fn alreadyDone(&self, file: &Path, destination: &Path) -> Result<bool, String> {
        if !self.transferred.contains(&ledgerLine(&self.source, file)?) {
            return Ok(false);
        }
        let (Ok(there), Ok(here)) = (fs::metadata(destination), fs::metadata(file)) else {
            return Ok(false);
        };
        // Size alone misses a source edited in place since the copy. The copy
        // is newer than the source it was made from; an edited source is not.
        let copied_after_edit = match (there.modified(), here.modified()) {
            (Ok(copied), Ok(edited)) => copied >= edited,
            _ => false,
        };
        Ok(there.len() == here.len() && copied_after_edit)
    }

    /// Commits `file`: the copy of it on the drive is whole and synced, and a
    /// resume may skip it.
    pub fn addFile(&mut self, file: &Path) -> Result<(), String> {
        let line = ledgerLine(&self.source, file)?;
        if self.transferred.insert(line.clone()) {
            writeln!(self.handle, "{line}")
                .map_err(|e| format!("Failed to write {}: {}", self.path.display(), e))?;
        }
        Ok(())
    }
}
