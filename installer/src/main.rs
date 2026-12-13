// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

// Entry point. Answers `--version` / `--signature` / `--help`, silences the
// "no disk in drive" dialog that enumerating removable drives would raise, then
// opens the wizard window through `shell::run`.
//
// No console window: this is a GUI app.
#![windows_subsystem = "windows"]
#![allow(non_snake_case)] // camelCase functions

// ########## ENTRY POINT ##########

use installer::{app, shell, version};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Before anything else, so Task Manager groups this process under the same
    // "Romzeta" entry as the launcher, listener and keeper.
    common::aumid::set();

    // Before the window, before anything. Same rule as the other two: being
    // asked a question is not a reason to start doing work.
    if version::handled() {
        return Ok(());
    }

    // Enumerating drive letters touches removable drives, and an empty card
    // reader would otherwise pop the modal "There is no disk in the drive" box.
    // Same reasoning as the listener's sweep — see
    // ../../listener/src/trigger/windows.rs.
    #[cfg(windows)]
    unsafe {
        windows_sys::Win32::System::Diagnostics::Debug::SetErrorMode(
            windows_sys::Win32::System::Diagnostics::Debug::SEM_FAILCRITICALERRORS,
        );
    }

    shell::run(app::App::new())?;
    Ok(())
}
