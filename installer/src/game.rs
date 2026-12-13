// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! One game's editable fields, and whether they are ready: a game on its way
//! onto a cartridge (`Draft`), one already there (`Edit`), and the fields the
//! two share (`Details`).

// ########## ONE GAME'S FIELDS ##########

use std::path::{Path, PathBuf};

use common::cartridge as contract;
use common::version::Version;

use crate::catalog::{self, Entry};
use crate::detect;
use crate::image;
use crate::steam;
use crate::work::Scanning;

/// Why the games screen would offer to replace `launcher.exe` — see
/// `App::stale_launcher`.
#[derive(Clone, Copy)]
pub enum LauncherState {
    /// It failed the signature check: damaged, unsigned, or signed by a key
    /// this installer does not carry. Replaced only when the user says so.
    Unverified,
    /// Genuine, but states a version other than `version::bundled()`.
    Stale(Version),
}

/// Why the games screen would offer to refresh `keeper.exe` — see
/// `App::stale_keeper`.
#[derive(Clone, Copy)]
pub enum KeeperState {
    /// A cartridge from before keeper existed: a launcher, but no keeper.exe.
    Missing,
    /// A keeper.exe is there, but states a version other than
    /// `version::bundledKeeper()`.
    Stale(Version),
}

/// Everything about a game a person gets to set: its name, which file starts
/// it, whether Steam has to be up first, and its cover.
///
/// The same four either way, so a game being added and a game already on the
/// cartridge share one struct and one set of controls — see
/// [`crate::ui::games::details`]. What differs is only the folder they point at
/// and whether there is already an answer to fall back to.
pub struct Details {
    pub name: String,
    /// Running until the folder walk finishes.
    pub scanning: Option<Scanning>,
    pub scan: Option<detect::Scan>,
    /// Index into `scan.candidates`, or `None` when the exe came from Browse.
    pub selected: Option<usize>,
    /// Set only by the manual override; relative to the game folder.
    pub manual_exe: Option<PathBuf>,
    /// The exe the catalog already names, for a game on the cartridge. `None`
    /// while one is being added — there is nothing to fall back to yet.
    pub exe_fallback: Option<PathBuf>,
    /// A cover from the user's disk. For a game already on the cartridge,
    /// `None` means the one it has stays.
    pub image: Option<PathBuf>,
    /// The 2:3 note, if the chosen cover isn't that shape.
    pub image_warning: Option<String>,
    /// Whether this game's DRM needs the Steam client up before it will run.
    pub steam: bool,
    /// The app id that goes in `steam_appid.txt`. Text rather than a number, so
    /// a half-typed one is not reinterpreted between keystrokes.
    pub appid: String,
    /// Where `appid` was read from, or `None` once it was typed by hand.
    pub appid_found: Option<steam::Found>,
}

impl Details {
    /// Starts the folder walk and fills in what can be known without it.
    fn new(ctx: &egui::Context, folder: &Path, exe_fallback: Option<PathBuf>) -> Details {
        Details {
            name: detect::defaultName(folder),
            scanning: Some(Scanning::start(ctx, folder.to_path_buf())),
            scan: None,
            selected: None,
            manual_exe: None,
            exe_fallback,
            image: None,
            image_warning: None,
            steam: false,
            appid: String::new(),
            appid_found: None,
        }
    }

    /// Picks up the finished scan and decides what the exe field should say.
    pub fn poll(&mut self) {
        let Some(scanning) = &self.scanning else {
            return;
        };
        let Some(scan) = scanning.take() else { return };
        self.scanning = None;
        self.selected = match &self.exe_fallback {
            // A game that already starts something: find that file in the list
            // rather than second-guessing a decision already made.
            Some(current) => scan.candidates.iter().position(|c| c.relative == *current),
            // Only a *clear* winner is preselected. When the top two are too
            // close to call, the field is left empty and the user has to
            // choose — a guess presented as a decision is worse than no guess.
            None => scan
                .clearWinner()
                .and_then(|winner| scan.candidates.iter().position(|c| c == winner)),
        };
        self.scan = Some(scan);
    }

    pub fn scanning(&self) -> bool {
        self.scanning.is_some()
    }

    /// The executable, relative to the game folder.
    pub fn exeRelative(&self) -> Option<PathBuf> {
        if let Some(manual) = &self.manual_exe {
            return Some(manual.clone());
        }
        if let Some(scan) = &self.scan
            && let Some(candidate) = self.selected.and_then(|n| scan.candidates.get(n))
        {
            return Some(candidate.relative.clone());
        }
        self.exe_fallback.clone()
    }

    /// Accepts a hand-picked exe, which must be inside the game folder — the
    /// copy only moves that folder, so an exe from anywhere else would be a
    /// catalog entry pointing at a file that never shipped.
    pub fn setManualExe(&mut self, folder: &Path, chosen: &Path) -> Result<(), String> {
        let relative = chosen
            .strip_prefix(folder)
            .map_err(|_| format!("Pick an executable inside {}.", folder.display()))?;
        self.manual_exe = Some(relative.to_path_buf());
        self.selected = None;
        Ok(())
    }

    pub fn setImage(&mut self, chosen: PathBuf) {
        self.image_warning = image::ratioWarning(&chosen);
        self.image = Some(chosen);
    }

    /// The app id as a number, or `None` while the field is empty or not one.
    pub fn appidValue(&self) -> Option<u32> {
        steam::parse(&self.appid)
    }

    /// Fills the app id from disk, leaving anything already in the field alone.
    ///
    /// Called on a click rather than every frame — it is only a couple of file
    /// reads, but they are file reads.
    pub fn detectAppid(&mut self, folder: &Path) {
        if !self.appid.trim().is_empty() {
            return;
        }
        if let Some((appid, found)) = steam::detect(folder, self.exeRelative().as_deref()) {
            self.appid = appid.to_string();
            self.appid_found = Some(found);
        }
    }

    /// What still has to be filled in, in one sentence, or `None` when ready.
    ///
    /// `cover_required` is false for a game already on the cartridge: it has a
    /// cover, and leaving the picker alone keeps it.
    pub fn blocker(&self, cover_required: bool) -> Option<String> {
        if self.scanning() {
            return Some("still being read".into());
        }
        if self.name.trim().is_empty() {
            return Some("needs a name".into());
        }
        if self.exeRelative().is_none() {
            return Some(match self.scan.as_ref().map(|s| s.candidates.is_empty()) {
                Some(true) => "no executable was found — pick one".into(),
                _ => "needs an executable".into(),
            });
        }
        // With the box ticked and no id, the copy would put no steam_appid.txt
        // on the cartridge and the game would fail its handshake there — so the
        // id is a blocker exactly like the exe, not a warning.
        if self.steam && self.appidValue().is_none() {
            return Some(match self.appid.trim().is_empty() {
                true => "needs a Steam app id".into(),
                false => "has a Steam app id that isn't a number".into(),
            });
        }
        if cover_required && self.image.is_none() {
            return Some("needs a cover image".into());
        }
        None
    }
}

/// One game on its way onto the cartridge.
pub struct Draft {
    pub source: PathBuf,
    pub details: Details,
    /// Set only when this draft continues a `games/<id>/` folder an earlier,
    /// interrupted run already started — see [`crate::progress::orphans`]. Its
    /// ledger is what lets the copy skip the files that folder already holds,
    /// but only if the folder keeps the same id: `plan()` reuses it verbatim
    /// instead of minting a fresh one from the name.
    pub resume_id: Option<String>,
    /// A cover already on the cartridge for a resumed draft — see
    /// [`crate::progress::Orphan::cover`]. `None` for an ordinary new draft, and
    /// also for a resumed one the interrupted run never got as far as covering.
    pub resume_cover: Option<PathBuf>,
}

impl Draft {
    pub fn new(ctx: &egui::Context, source: PathBuf) -> Draft {
        Draft {
            details: Details::new(ctx, &source, None),
            source,
            resume_id: None,
            resume_cover: None,
        }
    }

    /// A draft that continues `game_id`'s folder rather than starting a new
    /// one — see [`Self::resume_id`]. `cover` is whatever the interrupted run
    /// already wrote for it, if anything.
    pub fn resuming(
        ctx: &egui::Context,
        source: PathBuf,
        game_id: String,
        cover: Option<PathBuf>,
    ) -> Draft {
        Draft {
            resume_id: Some(game_id),
            resume_cover: cover,
            ..Draft::new(ctx, source)
        }
    }

    /// A cover is only asked for when this draft doesn't already have one on
    /// the cartridge — see [`Self::resume_cover`].
    pub fn blocker(&self) -> Option<String> {
        self.details.blocker(self.resume_cover.is_none())
    }

    pub fn bytes(&self) -> u64 {
        self.details
            .scan
            .as_ref()
            .map(|s| s.total_bytes)
            .unwrap_or(0)
    }

    pub fn largestFile(&self) -> u64 {
        self.details
            .scan
            .as_ref()
            .map(|s| s.largest_file)
            .unwrap_or(0)
    }
}

/// One game already on the cartridge, opened for changes.
///
/// Its files are where they are. The game_id never moves — `name` and
/// `games/<game_id>/` are linked only at add time, and nothing afterwards reads
/// the name to find the files — so even a rename is a catalog rewrite and
/// nothing else. See `../TODO.md`.
pub struct Edit {
    /// The catalog row as the drive holds it now.
    pub original: Entry,
    /// `<root>/games/<game_id>`, where its files already are.
    pub dir: PathBuf,
    pub game_id: String,
    /// Whether the row is expanded. Changes outlive being collapsed, so this is
    /// only what is drawn.
    pub open: bool,
    /// The id found beside the exe when the row was opened, so the file is only
    /// rewritten when something actually differs.
    pub appid_original: String,
    pub details: Details,
}

impl Edit {
    /// Opens `entry` for editing, or `None` if its catalog paths don't name a
    /// folder on this cartridge — the same containment check removal makes.
    pub fn start(ctx: &egui::Context, root: &Path, entry: &Entry) -> Option<Edit> {
        let dir = contract::gameDir(root, &entry.exe)?;
        let game_id = contract::slugOf(&entry.exe)?;
        let mut details = Details::new(ctx, &dir, Some(contract::exeRelative(&entry.exe)?));
        details.name = entry.name.clone();
        details.steam = entry.steam;
        // Reads the steam_appid.txt already beside the exe, if there is one.
        details.detectAppid(&dir);

        Some(Edit {
            appid_original: details.appid.clone(),
            original: entry.clone(),
            dir,
            game_id,
            open: true,
            details,
        })
    }

    /// The catalog row this edit produces.
    pub fn entry(&self) -> Entry {
        Entry {
            name: self.details.name.trim().to_string(),
            exe: self
                .details
                .exeRelative()
                .map(|relative| catalog::exePath(&self.game_id, &relative))
                .unwrap_or_else(|| self.original.exe.clone()),
            image: match &self.details.image {
                Some(source) => catalog::imagePath(&self.game_id, source),
                None => self.original.image.clone(),
            },
            steam: self.details.steam,
        }
    }

    /// Whether `steam_appid.txt` has to be written again: the box was just
    /// ticked, the id changed, or the exe moved to a different folder.
    pub fn appidRewrite(&self) -> Option<u32> {
        let appid = self.details.appidValue()?;
        let moved = self.entry().exe != self.original.exe;
        let changed = self.details.appid.trim() != self.appid_original.trim();
        (self.details.steam && (!self.original.steam || changed || moved)).then_some(appid)
    }

    /// True when this edit would change anything on the cartridge.
    ///
    /// A replacement cover counts even when it lands on the same path — the
    /// entry is identical, and the file is not.
    pub fn changed(&self) -> bool {
        self.entry() != self.original
            || self.details.image.is_some()
            || self.appidRewrite().is_some()
    }

    pub fn blocker(&self) -> Option<String> {
        self.details.blocker(false)
    }
}
