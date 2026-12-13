// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

// Entry point. Parses `--pid <n> --base <dir> [--playtime <file>]` and runs
// the keepalive loop against them. The whole binary is that one mode — the
// launcher spawns it detached, once, right after a game starts.

#![windows_subsystem = "windows"]
#![allow(non_snake_case)] // camelCase functions

mod constants;
mod playtime;
mod run;

#[cfg(windows)]
mod window;

// ########## ENTRY POINT ##########

fn main() {
    // First: the keeper runs from the cartridge, beside files anyone can drop.
    #[cfg(windows)]
    common::win32::systemDllsOnly();
    common::aumid::set();

    let Some(args) = common::cartridge::parseKeeperArgs(std::env::args_os().skip(1)) else {
        return;
    };

    // Windows only: a hidden window, purely so Task Manager and the taskbar
    // have something to hang the AUMID identity.
    #[cfg(windows)]
    window::runBehindHiddenWindow(args.base_dir, args.pid, args.playtime_path);
}
