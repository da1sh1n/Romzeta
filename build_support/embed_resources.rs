// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the GNU General Public License
// v3.0 or later. Romzeta comes with ABSOLUTELY NO WARRANTY. See the LICENSE file
// or <https://www.gnu.org/licenses/> for details.

// Shared by every build.rs that embeds Windows version info: FileDescription
// (so Task Manager shows more than the bare filename), ProductName, and an
// optional icon. `include!`d rather than a crate, so these four binaries gain
// no shared build-dependency edge.

// ========== Embedding Version Info ==========

#[cfg(windows)]
fn embedResources(description: &str, icon: Option<&str>) {
    let mut res = winres::WindowsResource::new();
    if let Some(icon) = icon {
        res.set_icon(icon);
    }
    res.set("FileDescription", description);
    res.set("ProductName", "Romzeta");
    let message = match icon {
        Some(icon) => format!("could not compile the Windows resources: check {icon}"),
        None => "compile Windows resources (version info)".to_string(),
    };
    res.compile().expect(&message);
}

#[cfg(not(windows))]
fn embedResources(_description: &str, _icon: Option<&str>) {}
