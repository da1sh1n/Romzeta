// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! Turns a stored id list into a usable cover order: `normalize` repairs a
//! partial, duplicated or out-of-range list into a full permutation, and
//! `promote` moves one id to the front.

// ########## COVER ORDER ##########

use crate::constants::MODES;

/// A stored id list turned into a complete permutation of `0..count`.
///
/// Anything out of range, or repeated, is dropped; then every id the list never
/// mentioned is appended in catalog order. So a list written when the cartridge
/// held three games still works after a fourth is added (the newcomer lands at
/// the end), and an empty list yields plain catalog order.
pub fn normalize(stored: &[usize], count: usize) -> Vec<usize> {
    let mut seen = vec![false; count];
    let mut order = Vec::with_capacity(count);

    for &id in stored {
        // The bounds check and the duplicate check in one: an out-of-range id
        // has no slot to have been seen in.
        if seen.get(id) == Some(&false) {
            seen[id] = true;
            order.push(id);
        }
    }
    order.extend((0..count).filter(|&id| !seen[id]));
    order
}

/// `id` moved to the front, with everything else keeping its relative place.
///
/// The whole of "last opened first": the game that just started goes first, and
/// the row is otherwise as the player last saw it. An `id` outside `0..count`
/// changes nothing but is still normalized, so a bad stored list is repaired by
/// the same call that would have promoted into it.
pub fn promote(stored: &[usize], count: usize, id: usize) -> Vec<usize> {
    let mut order = normalize(stored, count);
    if let Some(at) = order.iter().position(|&other| other == id) {
        order.remove(at);
        order.insert(0, id);
    }
    order
}

/// Whether `name` is one of [`MODES`]. Used both when reading the config and
/// when the page asks to change it — an unknown mode is left at the default
/// rather than stored and puzzled over on the next run.
pub fn isMode(name: &str) -> bool {
    MODES.contains(&name)
}
