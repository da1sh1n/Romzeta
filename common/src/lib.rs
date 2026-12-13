// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! Crate root. Declares the shared modules: the crate's constants, the
//! AppUserModelID call, the cartridge layout, `catalog.json` parsing, log
//! writing, the cross-process game lease, the user data folder, UTC time, the
//! `x.y.z` version type, the registry wrapper, Win32 UTF-16 conversion, and
//! shared Win32 window/tray plumbing.

#![allow(non_snake_case)] // camelCase functions

// ########## SHARED PIECES ##########

pub mod aumid;
pub mod cartridge;
#[cfg(feature = "catalog")]
pub mod catalog;
pub mod constants;
pub mod lease;
pub mod log;
pub mod paths;
pub mod time;
pub mod version;

// Only the Windows builds ever call a `…W` entry point, and on Linux these
// modules would be dead code the compiler warns about.
#[cfg(windows)]
pub mod reg;
#[cfg(windows)]
pub mod utf16;
#[cfg(windows)]
pub mod win32;
