// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! Runs the release sequence: build launcher, listener and keeper, sign them,
//! build the installer around the signed launcher and listener, sign it, then
//! verify all four.

// ########## THE RELEASE SEQUENCE ##########

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::constants::SHIPPED_CRATES;
use crate::{keys, manifest, sign};

/// Runs all four stages against the workspace at `root`, then verifies what it
/// just signed. Fails at the first stage that does, leaving nothing half-signed
/// beyond that point.
///
/// `no_keygen` is the CI escape hatch: a listener with no trust anchor cannot
/// compile at all, so a fresh clone would otherwise get a dev key generated for
/// it silently. Checked first — earlier and cheaper than failing deep inside
/// `listener/build.rs`.
pub fn run(root: &Path, no_keygen: bool) -> Result<(), String> {
    if keys::anchors(root).is_empty() {
        if no_keygen {
            return Err("no trust anchor in keys/ and --no-keygen was given. Run \
                 `cargo run -p xtask -- keygen` first."
                .to_string());
        }
        println!("No signing key yet — generating a dev key (once per machine).");
        keys::keygen(root, false)?;
    }

    // Before anything is built: a set of programs that disagree about their own
    // compatibility generation is not a release, and finding that out after two
    // link steps helps nobody.
    let project_version = manifest::check(root)?;
    let (_, crates) = manifest::read(root)?;
    let version = |name: &str| manifest::versionOf(&crates, name);

    // Loaded before the first build: an encrypted key prompts, and a prompt
    // twenty minutes into a link step is a prompt nobody is sitting there for.
    let key = keys::secretKey(root)?;
    let release = root.join("target").join("release");

    println!("== building launcher, listener and keeper");
    cargo(
        root,
        &[
            "build",
            "--release",
            "-p",
            "launcher",
            "-p",
            "listener",
            "-p",
            "keeper",
        ],
    )?;

    println!("== signing them");
    let launcher = release.join(exe("launcher"));
    let listener = release.join(exe("listener"));
    let keeper = release.join(exe("keeper"));
    sign::sign(
        &launcher,
        &key,
        &trust::comment::build(trust::constants::LAUNCHER_ROLE, &version("launcher")),
    )?;
    sign::sign(
        &listener,
        &key,
        &trust::comment::build(trust::constants::LISTENER_ROLE, &version("listener")),
    )?;
    sign::sign(
        &keeper,
        &key,
        &trust::comment::build(trust::constants::KEEPER_ROLE, &version("keeper")),
    )?;

    // Deliberately after signing, and deliberately a separate cargo invocation:
    // in one `--workspace` build cargo is free to run the installer's build
    // script while launcher.exe is still linking, since no dependency edge
    // orders them.
    println!("== building the installer around them");
    cargo(root, &["build", "--release", "-p", "installer"])?;

    println!("== signing the installer");
    let installer = release.join(exe("installer"));
    sign::sign(
        &installer,
        &key,
        &trust::comment::build(trust::constants::INSTALLER_ROLE, &version("installer")),
    )?;

    println!();
    println!("project version {project_version} — these four are compatible with each other:");
    // The anchors the release builds above actually baked in.
    let skip_dev = trust::keyfile::excludesDev(true, &root.join("keys"));
    let anchors: Vec<_> = keys::anchors(root)
        .into_iter()
        .filter(|anchor| !(skip_dev && anchor.name == "dev"))
        .collect();
    for &name in SHIPPED_CRATES {
        let path = release.join(exe(name));
        // Verifying what we just signed is not ceremony. It is the only thing
        // that proves the secret key in use actually corresponds to a public key
        // baked into the listener we just built — if it does not, every cartridge
        // from this release would be refused, and this is where we find out.
        let role = sign::roleForPath(&path)?;
        let verified = sign::verify(&path, &anchors, role)?;
        println!(
            "  {}  [{}]  {}",
            path.display(),
            verified.anchor,
            verified.comment
        );
    }

    if anchors.iter().all(|a| a.name != "dev") {
        println!();
        println!("Signed with the release key. Ship it.");
    } else {
        println!();
        println!(
            "Note: there is no keys/romzeta.pub here, so these were built to trust the dev key. \
             That is expected for local builds and must not be true of anything you publish."
        );
    }
    Ok(())
}

/// Runs cargo with `args` in `root`, inheriting stdio so its progress and
/// errors reach the terminal unchanged. Fails if cargo cannot be started or
/// exits non-zero.
fn cargo(root: &Path, args: &[&str]) -> Result<(), String> {
    // `CARGO` is set when we were started by cargo, which is the only supported
    // way in; the fallback is for someone running the binary directly.
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let status = Command::new(&cargo)
        .args(args)
        .current_dir(root)
        .status()
        .map_err(|e| format!("could not run cargo: {e}"))?;

    if status.success() {
        Ok(())
    } else {
        Err(format!("`cargo {}` failed", args.join(" ")))
    }
}

/// `stem` as a binary filename for the host platform — `.exe` on Windows, bare
/// everywhere else.
fn exe(stem: &str) -> PathBuf {
    // `cfg!` is a runtime bool the optimiser folds away, so both arms have to
    // type-check on both platforms — unlike `#[cfg]`, which deletes one.
    PathBuf::from(if cfg!(windows) {
        format!("{stem}.exe")
    } else {
        stem.to_string()
    })
}
