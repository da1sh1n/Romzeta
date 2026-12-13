// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

// Shared by every build.rs that embeds Windows version info: FileDescription
// (so Task Manager shows more than the bare filename), ProductName, and an
// optional icon. Also where the binaries' DLL search order is set. `include!`d rather than a crate, so these four binaries gain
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

// ========== DLL Search Order ==========

/// Load-time DLL imports come from System32 only, never from the exe's own
/// folder: a launcher runs off a removable drive, where anyone can put a
/// `dwmapi.dll` beside it. MSVC's linker only — the gnu debug launcher loads
/// `WebView2Loader.dll` from beside itself and would stop starting.
fn hardenDllSearch() {
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo::rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    }
}
