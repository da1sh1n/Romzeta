// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the GNU General Public License
// v3.0 or later. Romzeta comes with ABSOLUTELY NO WARRANTY. See the LICENSE file
// or <https://www.gnu.org/licenses/> for details.

//! Picking a game's transfer up where it stopped: what the ledger promises a
//! second run may skip, and what it insists on copying again.

#![allow(non_snake_case)] // camelCase functions

// ########## RESUMING A TRANSFER ##########

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use common::{Scratch, checks, runTest};
use installer::constants::UPLOAD_PROGRESS_FILE;
use installer::copy;
use installer::progress::{self, Progress};

/// A game folder small enough to copy in one chunk each, so a cancel lands
/// between two whole files rather than inside one. Same length everywhere: a
/// tampered file has to stay the size the ledger's size check compares against.
const FILES: [(&str, &str); 5] = [
    ("a.txt", "aaa"),
    ("b.txt", "bbb"),
    ("c.txt", "ccc"),
    ("d.txt", "ddd"),
    ("sub/e.txt", "eee"),
];

/// Every file is the same size, so what a pass wrote can be counted in files.
const FILE_BYTES: u64 = 3;

/// What the whole folder measures, for the "a resumed run still fills the bar"
/// check.
const TOTAL_BYTES: u64 = FILE_BYTES * FILES.len() as u64;

/// Bytes standing in for a file's real contents. Same length as any of them, so
/// only the ledger decides whether they survive a second pass.
const TAMPERED: &[u8] = b"ZZZ";

fn seed(source: &Path) {
    fs::create_dir_all(source.join("sub")).expect("could not create the source folder");
    for (name, body) in FILES {
        fs::write(source.join(name), body).expect("could not write a source file");
    }
}

/// A file's ledger line: relative to the folder being copied, `/` separated.
fn line(source: &Path, file: &Path) -> String {
    file.strip_prefix(source)
        .expect("every reported file is inside the source")
        .display()
        .to_string()
        .replace('\\', "/")
}

/// A cancel flag nothing sets, for a pass meant to run to the end. A fresh one
/// each time — the flag the interrupted pass raised stays raised.
fn never() -> AtomicBool {
    AtomicBool::new(false)
}

fn opened(game_dir: &Path, source: &Path) -> Progress {
    Progress::prepare(game_dir, UPLOAD_PROGRESS_FILE, source)
        .expect("the ledger must be laid down");
    Progress::open(game_dir, UPLOAD_PROGRESS_FILE).expect("the ledger must open")
}

/// The heart of it: a copy cut off partway leaves the files it finished alone,
/// and the second pass moves only what is left.
///
/// The two probes are files overwritten with same-length rubbish between the
/// passes. One the ledger names and one it does not, so surviving proves a skip
/// and being restored proves a recopy — neither of which the progress reports
/// can show, since a skipped file is counted exactly like a copied one.
#[test]
fn an_interrupted_copy_resumes_from_its_ledger() {
    runTest(|| {
        let dir = Scratch::new("resume-interrupted");
        let source = dir.join("install");
        let game_dir = dir.join("games").join("game");
        seed(&source);

        // Pass one, stopped as the third file is reached. It is written whole and
        // left uncommitted — the state a drive yanked mid-copy leaves behind.
        let mut ledger = opened(&game_dir, &source);
        let cancel = AtomicBool::new(false);
        let mut reached: Vec<PathBuf> = Vec::new();
        let stopped = copy::directory(
            &source,
            &game_dir,
            &cancel,
            &mut ledger,
            &mut |file, _, _| {
                if !reached.contains(&file.to_path_buf()) {
                    reached.push(file.to_path_buf());
                }
                if reached.len() == 3 {
                    cancel.store(true, Ordering::Relaxed);
                }
            },
        );

        let mut proved = checks();
        proved.expect(
            matches!(stopped, Err(copy::Error::Cancelled)),
            "the first pass is cancelled",
        );
        let (named, committed) = progress::transferred(&game_dir, UPLOAD_PROGRESS_FILE)
            .expect("the ledger must be readable")
            .expect("the ledger must have a header");
        proved.expect(named == source, "the ledger names the folder being copied");
        proved.expect(
            committed.len() == 2
                && reached[..2]
                    .iter()
                    .all(|f| committed.contains(&line(&source, f))),
            "only the two files that finished are committed",
        );
        proved.expect(
            !committed.contains(&line(&source, &reached[2])),
            "the file that was in flight is not committed",
        );

        let skipped = game_dir.join(line(&source, &reached[0]));
        let redone = game_dir.join(line(&source, &reached[2]));
        fs::write(&skipped, TAMPERED).expect("could not tamper with a committed file");
        fs::write(&redone, TAMPERED).expect("could not tamper with the interrupted file");

        // Pass two. `prepare` finds its own header and leaves every entry alone.
        let mut ledger = opened(&game_dir, &source);
        let mut counted = 0u64;
        let mut written = 0u64;
        let finished = copy::directory(
            &source,
            &game_dir,
            &never(),
            &mut ledger,
            &mut |_, bytes, how| {
                counted += bytes;
                if how == copy::Moved::Written {
                    written += bytes;
                }
            },
        );

        proved.expect(finished.is_ok(), "the second pass finishes");
        proved.expect(
            counted == TOTAL_BYTES,
            "the bar counts the whole folder, skipped files included",
        );
        proved.expect(
            written == TOTAL_BYTES - committed.len() as u64 * FILE_BYTES,
            "only the files that were not committed are written again",
        );
        proved.expect(
            fs::read(&skipped).ok().as_deref() == Some(TAMPERED),
            "a committed file is not copied again",
        );
        proved.expect(
            fs::read(&redone).ok().as_deref() != Some(TAMPERED),
            "the file that was in flight is copied again",
        );
        proved.expect(
            FILES.iter().all(|&(name, body)| {
                line(&source, &reached[0]) == name
                    || fs::read(game_dir.join(name)).ok().as_deref() == Some(body.as_bytes())
            }),
            "every other file is on the drive with its own contents",
        );

        // The ledger stays: a third run, in a session that knows nothing about
        // either of these two, must still find the game whole.
        let (_, ended) = progress::transferred(&game_dir, UPLOAD_PROGRESS_FILE)
            .expect("the ledger must be readable")
            .expect("the ledger must have a header");
        proved.expect(
            ended.len() == FILES.len(),
            "a finished copy leaves a ledger naming every file, once each",
        );
        proved.verdict()
    });
}

/// The ledger is a claim about the drive, not the truth about it. A file deleted
/// or truncated since it was committed is copied again rather than trusted.
#[test]
fn a_file_gone_from_the_drive_is_copied_again() {
    runTest(|| {
        let dir = Scratch::new("resume-missing-file");
        let source = dir.join("install");
        let game_dir = dir.join("games").join("game");
        seed(&source);

        let mut ledger = opened(&game_dir, &source);
        copy::directory(&source, &game_dir, &never(), &mut ledger, &mut |_, _, _| {})
            .map_err(|e| e.message())
            .expect("the first pass must finish");

        let gone = game_dir.join("a.txt");
        let short = game_dir.join("sub").join("e.txt");
        fs::remove_file(&gone).expect("could not remove a copied file");
        fs::write(&short, b"e").expect("could not truncate a copied file");

        let mut ledger = opened(&game_dir, &source);
        let finished =
            copy::directory(&source, &game_dir, &never(), &mut ledger, &mut |_, _, _| {});

        let mut proved = checks();
        proved.expect(finished.is_ok(), "the second pass finishes");
        proved.expect(
            fs::read(&gone).ok().as_deref() == Some(b"aaa".as_slice()),
            "a file that vanished is copied again",
        );
        proved.expect(
            fs::read(&short).ok().as_deref() == Some(b"eee".as_slice()),
            "a file left the wrong size is copied again",
        );
        proved.verdict()
    });
}

/// Two games whose ids collide, one of them since renamed. The folder holds an
/// interrupted copy of something else, no catalog entry names it, and none of it
/// can be resumed against this source — so it goes.
#[test]
fn a_ledger_from_another_source_clears_the_folder() {
    runTest(|| {
        let dir = Scratch::new("resume-other-source");
        let first = dir.join("first");
        let second = dir.join("second");
        let game_dir = dir.join("games").join("game");
        seed(&first);
        seed(&second);

        let mut ledger = opened(&game_dir, &first);
        copy::directory(&first, &game_dir, &never(), &mut ledger, &mut |_, _, _| {})
            .map_err(|e| e.message())
            .expect("the first game must copy");

        Progress::prepare(&game_dir, UPLOAD_PROGRESS_FILE, &second)
            .expect("a second source must be accepted");
        let (named, committed) = progress::transferred(&game_dir, UPLOAD_PROGRESS_FILE)
            .expect("the ledger must be readable")
            .expect("the ledger must have a header");

        let mut proved = checks();
        proved.expect(named == second, "the header names the new source");
        proved.expect(committed.is_empty(), "nothing is carried over");
        proved.expect(
            !game_dir.join("a.txt").exists(),
            "the other game's files are cleared out",
        );
        proved.verdict()
    });
}
