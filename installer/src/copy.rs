// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! Copies files and directories in chunks, reporting bytes copied and checking
//! a cancel flag between chunks.

// ########## THE CANCELLABLE COPY ##########

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::constants::CHUNK_BYTES;
use crate::progress::Progress;

pub enum Error {
    /// The user pressed cancel. Not a failure — the caller stops and says so.
    Cancelled,
    Io {
        path: PathBuf,
        source: io::Error,
    },
    /// The resume ledger could not be read or written. Carries its own message:
    /// it already names the path it is about.
    Ledger(String),
}

impl Error {
    fn at(path: &Path, source: io::Error) -> Self {
        Error::Io {
            path: path.to_path_buf(),
            source,
        }
    }

    pub fn message(&self) -> String {
        match self {
            Error::Cancelled => "cancelled".into(),
            Error::Io { path, source } => format!("{}: {source}", path.display()),
            Error::Ledger(problem) => problem.clone(),
        }
    }
}

/// Where a file's bytes came from. Both fill the progress bar — a resumed
/// transfer has to end up at the same place a fresh one does — but only bytes
/// actually written say anything about how fast the drive is, and the estimate
/// of the time left is built on nothing else.
#[derive(PartialEq, Eq, Clone, Copy)]
pub enum Moved {
    /// Copied just now.
    Written,
    /// Already on the drive from an earlier run, and left alone.
    Skipped,
}

/// Copies `src` into `dst`, creating it, calling `progress` with the file being
/// worked on, the bytes finished since the last call, and whether they were
/// written or were already there.
///
/// Checks `cancel` between chunks and between files, so a cancel is honoured
/// within roughly one chunk of the moment it is pressed.
///
/// `ledger` is what makes an interrupted copy resumable: files it already holds
/// are skipped, and every file this run finishes is committed to it. It has to
/// be the one `Progress::prepare` opened for `src` — it spells its own lines
/// against the folder its header names.
pub fn directory(
    src: &Path,
    dst: &Path,
    cancel: &AtomicBool,
    ledger: &mut Progress,
    progress: &mut dyn FnMut(&Path, u64, Moved),
) -> Result<(), Error> {
    if cancel.load(Ordering::Relaxed) {
        return Err(Error::Cancelled);
    }
    fs::create_dir_all(dst).map_err(|e| Error::at(dst, e))?;

    let entries = fs::read_dir(src).map_err(|e| Error::at(src, e))?;
    for entry in entries {
        // Here rather than only inside the chunk loop: a resumed transfer can
        // pass thousands of files without copying a byte of any of them, and a
        // cancel has to land during that too.
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let entry = entry.map_err(|e| Error::at(src, e))?;
        let kind = entry.file_type().map_err(|e| Error::at(&entry.path(), e))?;
        let from = entry.path();
        let to = dst.join(entry.file_name());

        // Not followed, matching the scan that measured the folder: following a
        // link would copy bytes the size estimate never counted, and a loop
        // would never finish.
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            directory(&from, &to, cancel, ledger, progress)?;
        } else if ledger.alreadyDone(&from, &to).map_err(Error::Ledger)? {
            // Counted, not moved. The bar has to reach the same place whether a
            // file was copied this run or the last one, or a resumed transfer
            // would look like it finished early.
            let bytes = entry.metadata().map_err(|e| Error::at(&from, e))?.len();
            progress(&from, bytes, Moved::Skipped);
        } else {
            file(&from, &to, cancel, progress)?;
            ledger.addFile(&from).map_err(Error::Ledger)?;
        }
    }
    Ok(())
}

fn file(
    src: &Path,
    dst: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(&Path, u64, Moved),
) -> Result<(), Error> {
    let mut source = File::open(src).map_err(|e| Error::at(src, e))?;
    let mut target = File::create(dst).map_err(|e| Error::at(dst, e))?;
    let mut buffer = vec![0u8; CHUNK_BYTES];

    loop {
        if cancel.load(Ordering::Relaxed) {
            // The half-written file is left where it is, uncommitted: the next
            // run truncates it and copies it again. Deleting it here would buy
            // nothing that `File::create` does not already do.
            return Err(Error::Cancelled);
        }
        let read = source.read(&mut buffer).map_err(|e| Error::at(src, e))?;
        if read == 0 {
            break;
        }
        target
            .write_all(&buffer[..read])
            .map_err(|e| Error::at(dst, e))?;
        progress(src, read as u64, Moved::Written);
    }
    // Explicit, so a full disk surfaces here as an error on this file rather
    // than silently at drop time.
    target.flush().map_err(|e| Error::at(dst, e))?;
    // The bytes are on the drive before the ledger line that says so is written.
    // A ledger ahead of its data is a resume that skips a file the cache lost
    // when the drive was pulled. `sync_data`, not `sync_all`: the contents and
    // the length are what a resume reads back, and the cheaper call guarantees
    // both.
    target.sync_data().map_err(|e| Error::at(dst, e))?;
    Ok(())
}

/// Writes one embedded payload file. Same error shape as the rest of the copy,
/// so a failure to write `launcher.exe` reads like any other.
pub fn bytes(dst: &Path, contents: &[u8]) -> Result<(), Error> {
    common::paths::replaceFile(dst, contents).map_err(|e| Error::at(dst, e))
}

/// Copies a single file (a cover image). Reports no progress.
pub fn single(src: &Path, dst: &Path, cancel: &AtomicBool) -> Result<(), Error> {
    // The cover already on the cartridge, picked again: `File::create` would
    // empty it before a byte of it was read.
    if let (Ok(from), Ok(to)) = (fs::canonicalize(src), fs::canonicalize(dst))
        && from == to
    {
        return Ok(());
    }
    file(src, dst, cancel, &mut |_, _, _| {})
}
