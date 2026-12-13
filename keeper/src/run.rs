// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! The keepalive loop: watches one pid, keeps the cartridge disk from
//! sleeping while it runs, and clears the shared lease once it's gone.

// ########## GAME KEEPALIVE LOOP ##########

use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use common::cartridge::LOGS_DIR;

use crate::constants::{KEEPALIVE_INTERVAL_MS, LOG_FILE};
use crate::playtime;

pub fn run(base_dir: &Path, pid: u32, playtime_path: Option<PathBuf>) {
    let mut counter = playtime_path.map(playtime::open);
    let log_path = base_dir.join(LOGS_DIR).join(LOG_FILE);

    common::log::appendLine(
        &log_path,
        &format!("keeper started for pid {pid} (keepalive={KEEPALIVE_INTERVAL_MS}ms)"),
    );

    let keepalive_tick = Duration::from_millis(KEEPALIVE_INTERVAL_MS);
    let mut lease_failed = false;
    while common::lease::processExists(pid) {
        // Every pass, not once: the lease's age is how the listener tells a
        // live one from one a killed keeper left behind. Logged once.
        if let Err(error) = common::lease::writeLease(pid)
            && !lease_failed
        {
            lease_failed = true;
            common::log::appendLine(
                &log_path,
                &format!("keeper failed to write global lease for pid {pid}: {error}"),
            );
        }
        keepAlive(base_dir, &mut counter);
        thread::sleep(keepalive_tick);
    }

    if let Err(error) = common::lease::clearLease() {
        common::log::appendLine(
            &log_path,
            &format!("keeper failed to clear global lease: {error}"),
        );
    }
    common::log::appendLine(&log_path, &format!("keeper stopped for pid {pid}"));
}

/// Keepalive: ticks the playtime counter if there is one, else lists the
/// cartridge root (no game identified, or a dev run with no `--playtime`).
fn keepAlive(base_dir: &Path, counter: &mut Option<playtime::Counter>) {
    match counter {
        Some(counter) => counter.tick(),
        None => {
            // Must reach the volume each tick, not just the page cache.
            if let Ok(mut entries) = fs::read_dir(base_dir) {
                let _ = entries.next();
            }
        }
    }
}
