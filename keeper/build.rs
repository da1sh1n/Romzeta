// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the GNU General Public License
// v3.0 or later. Romzeta comes with ABSOLUTELY NO WARRANTY. See the LICENSE file
// or <https://www.gnu.org/licenses/> for details.

#![allow(non_snake_case)] // camelCase functions

// ########## EMBEDDING VERSION INFO ##########

include!("../build_support/embed_resources.rs");

fn main() {
    embedResources("Romzeta Keeper", None);
}
