// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! Opens a file, confirms it carries a signature block before its bytes ever
//! reach memory, and attests it — the sequence the installer and the listener
//! each used to run by hand.

// ########## READING A SIGNED FILE ##########

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use crate::constants::MAX_SIGNED_BYTES;
use crate::{Anchor, Attested, Refusal, attest};

/// Why a file's signature could not even be checked. A missing signature
/// block is folded into `Signature(Refusal::Unsigned)` rather than a variant
/// of its own — the `hasBlock` precheck below and `attest` agree on what
/// "unsigned" means, so there is only one way to say it.
pub enum FileRefusal {
    /// Nothing at the path asked for.
    Missing,
    /// Opening or reading it failed, carrying the OS's own message.
    Unreadable(String),
    Signature(Refusal),
}

/// Verifies `path` against `anchors`, requiring `role`. The file is opened,
/// read and dropped — for a caller that only wants to know what a file says,
/// not to run it afterward.
pub fn verifyFile(
    path: &Path,
    anchors: &[Anchor<'_>],
    role: &str,
) -> Result<Attested, FileRefusal> {
    let (bytes, _file) = readSigned(path, false)?;
    attest(&bytes, anchors, role).map_err(FileRefusal::Signature)
}

/// The same check, but the file is opened so nothing else can write to or
/// delete it, and the handle is returned alongside the attestation so the
/// caller can go on to run the file it just verified.
///
/// Verifying bytes and then executing a path is two different files if
/// anything can change the disk in between, and that gap is exactly what a
/// stranger's drive can fill.
pub fn verifyAndHold(
    path: &Path,
    anchors: &[Anchor<'_>],
    role: &str,
) -> Result<(Attested, File), FileRefusal> {
    let (bytes, file) = readSigned(path, true)?;
    let attested = attest(&bytes, anchors, role).map_err(FileRefusal::Signature)?;
    Ok((attested, file))
}

/// Opens `path`, confirms it carries a signature block, and reads it whole.
/// `exclusive` asks for the share mode [`openLocked`] applies, so
/// [`verifyAndHold`]'s caller can keep the returned handle alive across
/// running the file it just verified.
fn readSigned(path: &Path, exclusive: bool) -> Result<(Vec<u8>, File), FileRefusal> {
    if !path.is_file() {
        return Err(FileRefusal::Missing);
    }
    let mut file = match exclusive {
        true => openLocked(path),
        false => File::open(path),
    }
    .map_err(|e| FileRefusal::Unreadable(e.to_string()))?;

    // A seek and sixteen bytes, before the file goes anywhere near memory:
    // the thing at this path can be any size at all, and an unsigned one is
    // refused the same way whether or not it was read first.
    if !sigblock::hasBlock(&mut file).map_err(|e| FileRefusal::Unreadable(e.to_string()))? {
        return Err(FileRefusal::Signature(Refusal::Unsigned));
    }
    let size = file
        .metadata()
        .map_err(|e| FileRefusal::Unreadable(e.to_string()))?
        .len();
    if size > MAX_SIGNED_BYTES {
        return Err(FileRefusal::Unreadable(format!(
            "it is {size} bytes, more than the {MAX_SIGNED_BYTES} a signed program may be"
        )));
    }
    file.seek(SeekFrom::Start(0))
        .map_err(|e| FileRefusal::Unreadable(e.to_string()))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|e| FileRefusal::Unreadable(e.to_string()))?;
    Ok((bytes, file))
}

/// Opens `path` so nothing else can write to or delete it while the handle
/// lives. Reads stay allowed — the image loader still needs one to start a
/// process from the same file.
#[cfg(windows)]
fn openLocked(path: &Path) -> std::io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;

    /// `windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ`, spelled
    /// out rather than pulling that crate onto a path this crate otherwise
    /// shares with nothing Windows-specific.
    const FILE_SHARE_READ: u32 = 0x0000_0001;

    std::fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)
}

/// Unix has no share modes — an open handle excludes nothing — so this is a
/// plain open, kept so both builds return the same shape.
#[cfg(not(windows))]
fn openLocked(path: &Path) -> std::io::Result<File> {
    File::open(path)
}
