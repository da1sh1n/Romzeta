// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! Picking a game's transfer up where it stopped: what the ledger promises a
//! second run may skip, and what it insists on copying again.

#![allow(non_snake_case)] // camelCase functions

// ########## RESUMING A TRANSFER ##########

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use common::{Scratch, checks, runTest};
use installer::app::{App, Draft, Screen};
use installer::cartridge::{self, Plan, PlannedGame};
use installer::constants::FREE_SPACE_SLACK;
use installer::copy;
use installer::detect::{Candidate, Scan};
use installer::payload;
use installer::progress::{self, Progress};
use installer::volume::{Eligibility, Volume};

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
    Progress::prepare(game_dir, source).expect("the ledger must be laid down");
    Progress::open(game_dir).expect("the ledger must open")
}

/// A drive that would pass every gate `App::plan` and `App::chooseVolume`
/// check before touching `root` — external, untouched by a version probe.
fn testVolume(root: PathBuf) -> Volume {
    Volume {
        root,
        label: String::new(),
        fs: "NTFS".into(),
        bus: "USB",
        eligibility: Eligibility::Allowed,
        free_bytes: 0,
        total_bytes: 0,
        is_cartridge: false,
        launcher_version: None,
        keeper_version: None,
    }
}

/// A single-game plan, for exercising the space check in isolation — nothing
/// here reads `source` or `image` off disk, only `bytes` and where the ledger
/// beside `game_id` sits.
fn onePlan(root: &Path, source: &Path, game_id: &str, bytes: u64) -> Plan {
    Plan {
        root: root.to_path_buf(),
        keep: Vec::new(),
        remove: Vec::new(),
        add: vec![PlannedGame {
            source: source.to_path_buf(),
            name: "Game".into(),
            game_id: game_id.into(),
            exe_relative: PathBuf::from("game.exe"),
            image: PathBuf::from("cover.png"),
            bytes,
            steam: false,
            appid: None,
        }],
        edit: Vec::new(),
        label: None,
    }
}

/// A draft that reports "ready" without waiting on the background folder scan
/// `Draft::new`/`Draft::resuming` start — a finished scan is substituted
/// directly, the same way `tests/edit.rs` builds an `Edit` around one.
fn readyDraft(
    ctx: &egui::Context,
    source: PathBuf,
    name: &str,
    resume: Option<(String, Option<PathBuf>)>,
    image: Option<PathBuf>,
) -> Draft {
    let mut draft = match resume {
        Some((id, cover)) => Draft::resuming(ctx, source, id, cover),
        None => Draft::new(ctx, source),
    };
    draft.details.scanning = None;
    draft.details.scan = Some(Scan {
        candidates: vec![Candidate {
            relative: PathBuf::from("game.exe"),
            bytes: 100,
            score: 0,
        }],
        total_bytes: 100,
        file_count: 1,
        largest_file: 0,
    });
    draft.details.selected = Some(0);
    draft.details.name = name.to_string();
    draft.details.image = image;
    draft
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
        let (named, committed) = progress::transferred(&game_dir)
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
        let (_, ended) = progress::transferred(&game_dir)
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

/// What `chooseVolume` uses to offer a cut-short copy back: every `games/`
/// folder with a ledger and no catalog entry, split into the ones whose source
/// can still be found and the ones that need a person to relink them.
#[test]
fn orphans_report_the_folders_a_catalog_does_not_name() {
    use std::collections::HashSet;

    runTest(|| {
        let dir = Scratch::new("resume-orphans");
        let root = dir.join("cartridge");
        let games = root.join("games");

        // A folder mid-copy, source still on disk: the case that should come
        // back ready to resume.
        let resumable_source = dir.join("resumable-source");
        seed(&resumable_source);
        opened(&games.join("resumable"), &resumable_source);

        // A folder mid-copy whose source has since moved or vanished: nothing
        // to resume from without a person pointing at it again.
        let vanished_source = dir.join("vanished-source");
        seed(&vanished_source);
        opened(&games.join("vanished"), &vanished_source);
        fs::remove_dir_all(&vanished_source).expect("could not remove the vanished source");

        // A folder the catalog already names: finished, not unfinished, even
        // though its ledger is still sitting right there beside it.
        let done_source = dir.join("done-source");
        seed(&done_source);
        opened(&games.join("done"), &done_source);

        // A folder with no ledger at all — never started by this program, or
        // finished and cleaned up. Neither is an orphan.
        fs::create_dir_all(games.join("bare")).expect("could not create a ledger-less folder");

        let mut taken = HashSet::new();
        taken.insert("done".to_string());
        let mut found = progress::orphans(&root, &taken);
        found.sort_by(|a, b| a.game_id.cmp(&b.game_id));

        let mut proved = checks();
        proved.expect(
            found.len() == 2,
            "only the two unresolved folders are reported",
        );
        proved.expect(
            found
                .iter()
                .find(|o| o.game_id == "resumable")
                .is_some_and(|o| o.source.as_deref() == Some(resumable_source.as_path())),
            "the folder whose source still exists names it",
        );
        proved.expect(
            found
                .iter()
                .find(|o| o.game_id == "vanished")
                .is_some_and(|o| o.source.is_none()),
            "the folder whose source is gone reports no source to resume from",
        );
        proved.expect(
            !found.iter().any(|o| o.game_id == "done"),
            "a folder the catalog already names is not an orphan",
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

        Progress::prepare(&game_dir, &second).expect("a second source must be accepted");
        let (named, committed) = progress::transferred(&game_dir)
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

/// A folder can sit in `games/` with no ledger at all — debris from before the
/// ledger existed, or one put there by hand. `prepare` must not copy into it
/// as though it were empty: with nothing to resume from, it goes exactly like
/// a ledger naming a different source does.
#[test]
fn a_ledger_less_folder_is_cleared_before_it_is_reused() {
    runTest(|| {
        let dir = Scratch::new("resume-bare-folder");
        let game_dir = dir.join("games").join("game");
        let stray = game_dir.join("mystery.dat");
        fs::create_dir_all(&game_dir).expect("could not create the ledger-less folder");
        fs::write(&stray, b"leftover").expect("could not write a stray file");

        let source = dir.join("install");
        seed(&source);

        Progress::prepare(&game_dir, &source).expect("prepare must accept a folder with no ledger");
        let (named, committed) = progress::transferred(&game_dir)
            .expect("the ledger must be readable")
            .expect("the ledger must have a header");

        let mut proved = checks();
        proved.expect(
            named == source,
            "the new header names the source about to be copied",
        );
        proved.expect(
            committed.is_empty(),
            "nothing from the ledger-less folder is carried over",
        );
        proved.expect(
            !stray.exists(),
            "the stray file left by no ledger is cleared out rather than copied around",
        );
        proved.verdict()
    });
}

/// A cover an interrupted run wrote before older cartridges moved theirs under
/// `assets/` must still be found — `contract::imageFile` accepts both, and so
/// must the orphan lookup that offers this folder back as a resumable draft.
#[test]
fn an_orphans_cover_is_found_in_the_legacy_images_folder_too() {
    runTest(|| {
        use std::collections::HashSet;

        let dir = Scratch::new("resume-legacy-cover");
        let root = dir.join("cartridge");
        let source = dir.join("install");
        seed(&source);
        opened(&root.join("games").join("old"), &source);

        let legacy = root.join(::common::cartridge::LEGACY_IMAGES_DIR);
        fs::create_dir_all(&legacy).expect("could not create the legacy images folder");
        let cover = legacy.join("old.png");
        fs::write(&cover, b"cover").expect("could not write a legacy cover");

        let found = progress::orphans(&root, &HashSet::new());

        let mut proved = checks();
        proved.expect(found.len() == 1, "the folder is reported");
        proved.expect(
            found[0].cover.as_deref() == Some(cover.as_path()),
            "the cover already sitting in the legacy images folder is found",
        );
        proved.verdict()
    });
}

/// The space check has to ask the ledger, not the folder's full size — a game
/// already whole on the drive needs no room of its own to be written "again".
#[test]
fn a_fully_resumed_game_needs_no_space_of_its_own() {
    runTest(|| {
        let dir = Scratch::new("resume-space-full");
        let root = dir.join("cartridge");
        let source = dir.join("install");
        let game_dir = root.join("games").join("game");
        seed(&source);

        let mut ledger = opened(&game_dir, &source);
        copy::directory(&source, &game_dir, &never(), &mut ledger, &mut |_, _, _| {})
            .map_err(|e| e.message())
            .expect("the game must copy in full");

        let plan = onePlan(&root, &source, "game", TOTAL_BYTES);

        let mut proved = checks();
        proved.expect(
            plan.bytesToCopy() == TOTAL_BYTES,
            "the progress bar's total still counts the whole folder — it has to \
             agree with `apply`, which reports a skipped file's bytes too",
        );
        proved.expect(
            plan.requiredBytes()
                == payload::LAUNCHER_BYTES + payload::KEEPER_BYTES + FREE_SPACE_SLACK,
            "a game already whole on the drive asks the space check for nothing beyond the payload",
        );
        proved.verdict()
    });
}

/// The partial case: only the bytes the ledger has not yet committed count
/// against the space check, whatever the whole folder measures.
#[test]
fn a_partly_resumed_game_only_asks_for_what_is_left() {
    runTest(|| {
        let dir = Scratch::new("resume-space-partial");
        let root = dir.join("cartridge");
        let source = dir.join("install");
        let game_dir = root.join("games").join("game");
        seed(&source);

        let mut ledger = opened(&game_dir, &source);
        let cancel = AtomicBool::new(false);
        let mut reached: Vec<PathBuf> = Vec::new();
        let _ = copy::directory(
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
        let (_, committed) = progress::transferred(&game_dir)
            .expect("the ledger must be readable")
            .expect("the ledger must have a header");

        let plan = onePlan(&root, &source, "game", TOTAL_BYTES);
        let remaining = TOTAL_BYTES - committed.len() as u64 * FILE_BYTES;

        let mut proved = checks();
        proved.expect(
            plan.requiredBytes()
                == remaining + payload::LAUNCHER_BYTES + payload::KEEPER_BYTES + FREE_SPACE_SLACK,
            "the space check subtracts only what the ledger already committed",
        );
        proved.verdict()
    });
}

/// `Draft::resuming` carries the ledger's id and whatever cover the
/// interrupted run already wrote — and a cover already on the cartridge is
/// what lets the same draft's blocker stop demanding one be chosen again.
#[test]
fn draft_resuming_keeps_its_ledger_id_and_cover() {
    runTest(|| {
        let ctx = egui::Context::default();
        let dir = Scratch::new("resume-draft-resuming");
        let source = dir.join("install");
        seed(&source);
        let cover = dir.join("cover.png");
        fs::write(&cover, b"cover").expect("could not write a cover stand-in");

        let mut draft = readyDraft(
            &ctx,
            source.clone(),
            "Game",
            Some(("game".into(), Some(cover.clone()))),
            None,
        );

        let mut proved = checks();
        proved.expect(draft.source == source, "the source is the one handed in");
        proved.expect(
            draft.resume_id.as_deref() == Some("game"),
            "the ledger's own id is carried, not a freshly minted one",
        );
        proved.expect(
            draft.resume_cover.as_deref() == Some(cover.as_path()),
            "the cover the interrupted run already wrote is carried too",
        );
        proved.expect(
            draft.blocker().is_none(),
            "a resumed draft with its cover already on the cartridge needs nothing else",
        );

        draft.resume_cover = None;
        proved.expect(
            draft.blocker().as_deref() == Some("needs a cover image"),
            "a resumed draft the interrupted run never got as far as covering still needs one",
        );
        proved.verdict()
    });
}

/// `plan()` reserves a resuming draft's id before minting fresh slugs for the
/// rest, so a new game sharing its name cannot be handed the same folder.
#[test]
fn plan_reserves_a_resumed_drafts_id_before_minting_a_fresh_one() {
    runTest(|| {
        let ctx = egui::Context::default();
        let dir = Scratch::new("resume-plan-reservation");
        let root = dir.join("cartridge");
        let resumed_source = dir.join("resumed-install");
        let fresh_source = dir.join("fresh-install");
        seed(&resumed_source);
        seed(&fresh_source);
        let cover = dir.join("cover.png");
        fs::write(&cover, b"cover").expect("could not write a cover stand-in");

        let mut app = App::new();
        app.volumes = vec![testVolume(root.clone())];
        app.target = Some(0);
        app.name = "CARTRIDGE".into();
        app.drafts = vec![
            readyDraft(
                &ctx,
                resumed_source.clone(),
                "Game Id",
                Some(("game_id".into(), Some(cover.clone()))),
                None,
            ),
            readyDraft(
                &ctx,
                fresh_source.clone(),
                "Game Id",
                None,
                Some(cover.clone()),
            ),
        ];

        let plan = app
            .plan()
            .expect("both drafts are ready, the plan must build");

        let mut proved = checks();
        proved.expect(plan.add.len() == 2, "both drafts are planned");
        proved.expect(
            plan.add[0].game_id == "game_id" && plan.add[0].source == resumed_source,
            "the resumed draft keeps the id its ledger already owns",
        );
        proved.expect(
            plan.add[1].game_id == "game_id_2" && plan.add[1].source == fresh_source,
            "a fresh draft sharing that name is minted a different slug rather than colliding",
        );
        proved.verdict()
    });
}

/// `chooseVolume` offers a `games/` folder no catalog entry names back as a
/// draft that resumes it, ledger and all, rather than leaving it to sit there
/// unreachable.
#[test]
fn choosing_a_cartridge_offers_its_unfinished_game_back() {
    runTest(|| {
        let ctx = egui::Context::default();
        let dir = Scratch::new("resume-choose-volume");
        let root = dir.join("cartridge");
        let source = dir.join("install");
        seed(&source);
        opened(&root.join("games").join("half"), &source);

        let mut app = App::new();
        let mut volume = testVolume(root.clone());
        volume.is_cartridge = true;
        app.volumes = vec![volume];

        app.chooseVolume(&ctx, 0);

        let mut proved = checks();
        proved.expect(app.error.is_none(), "a resumable orphan raises no error");
        proved.expect(
            app.screen == Screen::Games,
            "routes straight to the games screen",
        );
        proved.expect(
            app.drafts
                .iter()
                .any(|d| d.resume_id.as_deref() == Some("half") && d.source == source),
            "the unfinished folder is offered back as a draft continuing its own source",
        );
        proved.verdict()
    });
}

/// A folder in games/ that no catalog entry or ledger names — put there by
/// hand — is never handed to a new game, where `Progress::prepare` would clear it.
#[test]
fn plan_never_reuses_a_folder_already_in_games() {
    runTest(|| {
        let ctx = egui::Context::default();
        let dir = Scratch::new("resume-hand-copied");
        let root = dir.join("cartridge");
        let by_hand = root.join("games").join("game_id").join("save.dat");
        fs::create_dir_all(by_hand.parent().expect("a parent"))
            .expect("could not create the hand-copied folder");
        fs::write(&by_hand, b"precious").expect("could not write the hand-copied file");
        let source = dir.join("install");
        seed(&source);
        let cover = dir.join("cover.png");
        fs::write(&cover, b"cover").expect("could not write a cover stand-in");

        let mut app = App::new();
        app.volumes = vec![testVolume(root.clone())];
        app.target = Some(0);
        app.name = "CARTRIDGE".into();
        app.drafts = vec![readyDraft(&ctx, source, "Game Id", None, Some(cover))];

        let plan = app.plan().expect("the draft is ready, the plan must build");
        let mut proved = checks();
        proved.expect(
            plan.add[0].game_id == "game_id_2",
            "the new game gets a folder of its own",
        );
        proved.expect(by_hand.is_file(), "the hand-copied file is untouched");
        proved.verdict()
    });
}

/// A failure on a later game undoes only what the catalog does not name yet:
/// the cover of a game already written in stays.
#[test]
fn a_failed_game_keeps_the_covers_of_games_already_written() {
    runTest(|| {
        let dir = Scratch::new("resume-unwind-covers");
        let root = dir.join("cartridge");
        let first_source = dir.join("first");
        seed(&first_source);
        let first_cover = dir.join("first.png");
        let second_cover = dir.join("second.png");
        fs::write(&first_cover, b"first").expect("could not write a cover stand-in");
        fs::write(&second_cover, b"second").expect("could not write a cover stand-in");

        let game = |source: PathBuf, game_id: &str, image: PathBuf| PlannedGame {
            source,
            name: game_id.into(),
            game_id: game_id.into(),
            exe_relative: PathBuf::from("a.txt"),
            image,
            bytes: TOTAL_BYTES,
            steam: false,
            appid: None,
        };
        let plan = Plan {
            root: root.clone(),
            keep: Vec::new(),
            remove: Vec::new(),
            // The second game's folder does not exist, so its copy fails.
            add: vec![
                game(first_source, "first", first_cover.clone()),
                game(dir.join("missing"), "second", second_cover.clone()),
            ],
            edit: Vec::new(),
            label: None,
        };

        let outcome = cartridge::apply(&plan, &never(), &mut |_| {});
        let written = root.join(installer::catalog::imagePath("first", &first_cover));
        let unwound = root.join(installer::catalog::imagePath("second", &second_cover));

        let mut proved = checks();
        proved.expect(outcome.is_err(), "the second game fails");
        proved.expect(written.is_file(), "the first game's cover is still there");
        proved.expect(!unwound.exists(), "the failed game's cover is undone");
        proved.verdict()
    });
}
