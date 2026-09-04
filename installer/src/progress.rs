// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the GNU General Public License
// v3.0 or later. Romzeta comes with ABSOLUTELY NO WARRANTY. See the LICENSE file
// or <https://www.gnu.org/licenses/> for details.

//! An append-only record of the files a transfer has finished, one per game
//! folder on the cartridge. A run cut short by the drive dropping off the bus
//! resumes from it instead of copying the game again from nothing.
//!
//! A line counts as committed only once its newline is on the drive, and the
//! file it names is synced before that line is appended — a ledger more durable
//! than its data would have a resume skip a broken file.
//!
//! It stays in the folder after the copy finishes. The resume is then a property
//! of the cartridge and not of the wizard's session: the installer can be closed,
//! the catalog can be rebuilt from nothing, and the same folder added again still
//! copies not one byte it already holds.

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::constants::LEDGER_SEPARATOR;

// ########## RESUMING A TRANSFER ##########

/// The ledger's path on a cartridge. One place, so `transferred` and `open`
/// cannot drift apart.
fn ledgerPath(game_dir: &Path, ledger: &str) -> PathBuf {
    game_dir.join(ledger)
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
pub fn transferred(
    game_dir: &Path,
    ledger: &str,
) -> Result<Option<(PathBuf, HashSet<String>)>, String> {
    let path = ledgerPath(game_dir, ledger);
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
    pub fn prepare(game_dir: &Path, ledger: &str, source: &Path) -> Result<(), String> {
        // Not `display()`, which would happily write a mangled path that a
        // resume then reads back as a different folder.
        let named = source
            .to_str()
            .ok_or_else(|| format!("{} is not a valid UTF-8 path", source.display()))?;

        // Not `path.exists()`: a ledger whose header was torn mid-write is
        // present but unusable, and leaving it would fail every later `open`.
        match transferred(game_dir, ledger)? {
            Some((previous, _)) if previous == Path::new(named) => return Ok(()),
            // The folder holds a copy of a *different* source: two games whose
            // ids collide, one of them since renamed. None of it can be resumed
            // against this source, and this run is going to write that folder
            // either way, so it goes rather than being copied over.
            Some(_) => fs::remove_dir_all(game_dir)
                .map_err(|e| format!("Failed to clear {}: {}", game_dir.display(), e))?,
            None => {}
        }
        fs::create_dir_all(game_dir)
            .map_err(|e| format!("Failed to create {}: {}", game_dir.display(), e))?;

        let path = ledgerPath(game_dir, ledger);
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
    pub fn open(game_dir: &Path, ledger: &str) -> Result<Progress, String> {
        let path = ledgerPath(game_dir, ledger);
        // Not `.create(true)`: the header has to be there already, or the ledger
        // would say a game was started that never was.
        let handle = OpenOptions::new()
            .append(true)
            .open(&path)
            .map_err(|e| format!("Failed to open {}: {}", path.display(), e))?;
        let Some((source, transferred)) = transferred(game_dir, ledger)? else {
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
        Ok(there.len() == here.len())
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
