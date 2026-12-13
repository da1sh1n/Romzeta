// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! One game's cumulative playtime, ticked once per keepalive pass with the
//! time that really passed. The flush on every write is not bookkeeping — it is
//! the keepalive: a read can be answered from the OS cache forever, but a
//! synced write has to reach the disk.

// ########## PER-GAME PLAYTIME ##########

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::constants::KEEPALIVE_INTERVAL_MS;

pub struct Counter {
    path: PathBuf,
    seconds: u32,
    last: Instant,
    /// Measured time not yet a whole second, carried to the next tick.
    carried: Duration,
}

/// Opens the counter at `path`, picking up wherever a previous session left
/// off. A missing or unparseable file starts at zero rather than failing —
/// the first tick creates it.
pub fn open(path: PathBuf) -> Counter {
    let seconds = fs::read_to_string(&path)
        .ok()
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or(0);
    Counter {
        path,
        seconds,
        last: Instant::now(),
        carried: Duration::ZERO,
    }
}

impl Counter {
    pub fn tick(&mut self) {
        let now = Instant::now();
        // Measured, not assumed: a slow USB sync stretches a pass. Capped, so
        // a PC asleep mid-interval does not count as play.
        let cap = Duration::from_millis(2 * KEEPALIVE_INTERVAL_MS);
        self.carried += now.duration_since(self.last).min(cap);
        self.last = now;
        let whole = self.carried.as_secs();
        self.carried -= Duration::from_secs(whole);
        self.seconds = self.seconds.saturating_add(whole as u32);
        if let Ok(mut file) = fs::File::create(&self.path)
        // open for write, truncating
        {
            let _ = file.write_all(self.seconds.to_string().as_bytes()); // write the new value
            let _ = file.sync_all(); // flush to disk, so a read can see it
        }
    }
}
