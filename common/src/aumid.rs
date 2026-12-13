// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! Sets the process's AppUserModelID so Windows groups the launcher, listener,
//! keeper and installer under one taskbar/Task Manager entry.

// ########## APP USER MODEL ID ##########

/// Call once, before any window or background work starts. Failure is not
/// reported — a process that could not set its AUMID still runs correctly, it
/// just doesn't group with the others.
#[cfg(windows)]
pub fn set() {
    use windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;

    let wide = crate::utf16::wide(crate::constants::AUMID);
    unsafe {
        let _ = SetCurrentProcessExplicitAppUserModelID(wide.as_ptr());
    }
}

#[cfg(not(windows))]
pub fn set() {}
