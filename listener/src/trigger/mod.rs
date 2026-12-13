// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! Selects the platform trigger at compile time. Both halves export `run`.

// ########## PLATFORM TRIGGERS ##########

// Exactly one of these two is compiled, and both export `run`, so the rest of
// the crate calls `trigger::run` without knowing which platform it is on.
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::run;

#[cfg(not(windows))]
mod linux;
#[cfg(not(windows))]
pub use linux::run;
