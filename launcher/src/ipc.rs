// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! Parses a message body off the wire into a typed [`Action`]. The page's
//! half of the IPC contract, testable without a window.
//!
//! ```text
//! close             the close button
//! hide              the page's outro finished; a game is up
//! launch:<id>       a cover was chosen
//! mode:<name>       the order control changed; one of `order::MODES`
//! order:<a,b,c>     covers were dragged into a new order in arrange mode
//! ```

// ########## IPC ##########

/// One of the five messages the page can send, with whatever payload it
/// carries. `Unknown` covers anything else — the wire has always let an
/// unrecognized body fall through silently rather than treating it as fatal.
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Close,
    Hide,
    Launch(usize),
    Mode(String),
    /// The raw, un-normalized ids the page sent — the caller still owns
    /// turning this into a full permutation via `order::normalize`.
    Order(Vec<usize>),
    Unknown,
}

/// Parses one IPC message body into the [`Action`] it names.
///
/// Ownership rather than a borrow into `body`: the result outlives the
/// `wry::ipc::Request` it came from, and decoupling the two is what makes
/// this function testable on plain strings.
pub fn handleIpc(body: &str) -> Action {
    match body {
        "close" => return Action::Close,
        "hide" => return Action::Hide,
        _ => {}
    }

    if let Some(mode) = body.strip_prefix("mode:") {
        return Action::Mode(mode.to_string());
    }

    if let Some(list) = body.strip_prefix("order:") {
        let ids = list
            .split(',')
            .filter_map(|id| id.trim().parse::<usize>().ok())
            .collect();
        return Action::Order(ids);
    }

    if let Some(index) = body.strip_prefix("launch:")
        && let Ok(index) = index.parse::<usize>()
    {
        return Action::Launch(index);
    }

    Action::Unknown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsesEachKnownMessage() {
        assert_eq!(handleIpc("close"), Action::Close);
        assert_eq!(handleIpc("hide"), Action::Hide);
        assert_eq!(handleIpc("launch:3"), Action::Launch(3));
        assert_eq!(handleIpc("mode:usage"), Action::Mode("usage".into()));
        assert_eq!(handleIpc("order:2,0,1"), Action::Order(vec![2, 0, 1]));
    }

    #[test]
    fn fallsThroughSilentlyOnAnythingElse() {
        assert_eq!(handleIpc(""), Action::Unknown);
        assert_eq!(handleIpc("launch:not-a-number"), Action::Unknown);
        assert_eq!(handleIpc("whatever"), Action::Unknown);
    }
}
