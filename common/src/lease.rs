// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! Shared active-game lease helpers for keeper/listener coordination.

// ########## ACTIVE GAME LEASE ##########

use std::fs;
use std::io;
use std::path::PathBuf;
use std::time::Duration;

use crate::constants::{LEASE_FILE, LEASE_MAX_AGE_MS};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lease {
    pub pid: u32,
}

fn leasePath() -> PathBuf {
    baseDir().join(LEASE_FILE)
}

pub fn writeLease(pid: u32) -> io::Result<()> {
    let path = leasePath();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, format!("pid={pid}\n"))
}

/// The lease, or `None` when there is none or it went stale — see
/// [`LEASE_MAX_AGE_MS`].
pub fn readLease() -> Option<Lease> {
    let path = leasePath();
    let age = fs::metadata(&path).ok()?.modified().ok()?.elapsed().ok()?;
    if age > Duration::from_millis(LEASE_MAX_AGE_MS) {
        return None;
    }
    let text = fs::read_to_string(path).ok()?;
    let mut pid = None;

    for line in text.lines() {
        if let Some(value) = line.strip_prefix("pid=") {
            pid = value.trim().parse::<u32>().ok();
        }
    }

    Some(Lease { pid: pid? })
}

pub fn clearLease() -> io::Result<()> {
    let path = leasePath();
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

#[cfg(windows)]
pub fn processExists(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject};

    const SYNCHRONIZE: u32 = 0x0010_0000;

    unsafe {
        let handle = OpenProcess(SYNCHRONIZE, 0, pid);
        if handle.is_null() {
            return false;
        }
        let wait = WaitForSingleObject(handle, 0);
        CloseHandle(handle);
        wait == WAIT_TIMEOUT
    }
}

#[cfg(not(windows))]
pub fn processExists(pid: u32) -> bool {
    PathBuf::from(format!("/proc/{pid}")).exists()
}

fn baseDir() -> PathBuf {
    crate::paths::romzetaDataDir().unwrap_or_else(|| std::env::temp_dir().join("Romzeta"))
}
