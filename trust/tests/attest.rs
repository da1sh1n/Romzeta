// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! Whether a signature makes a binary safe to run, against generated keys and
//! real signatures.

#![allow(non_snake_case)] // camelCase functions

// ########## ATTESTING A BINARY ##########

mod common;

use std::fs::{self, File, OpenOptions};
use std::io::Write;

use common::{Scratch, checks, runTest, verdict};
use trust::constants::{INSTALLER_ROLE, LAUNCHER_ROLE, MAX_SIGNED_BYTES};
use trust::verify::{FileRefusal, verifyAndHold};
use trust::{Anchor, Attested, Refusal, attest};

const EXE: &[u8] = b"MZ\x90\x00 pretend this is a launcher";

// ========== Fixtures ==========

/// A generated key, split into the pieces the signing and checking sides need.
struct Key {
    secret: minisign::SecretKey,
    public: String,
}

/// Generates a fresh unencrypted keypair and pulls the bare base64 out of the
/// `.pub` text. Returns both halves.
fn aKey() -> Key {
    let pair = minisign::KeyPair::generate_unencrypted_keypair().expect("keypair");
    let boxed = pair.pk.to_box().expect("public key").to_string();
    let public = trust::keyfile::keyLine(&boxed)
        .expect("a key line")
        .to_string();
    Key {
        secret: pair.sk,
        public,
    }
}

/// Signs `EXE` with `key` the way `xtask sign` does, putting `trusted` in the
/// trusted comment. Returns the signed file. The untrusted comment carries
/// different text, so a tamper test shows which of the two it broke.
fn signedBy(key: &Key, trusted: &str) -> Vec<u8> {
    let signature = minisign::sign(
        None,
        &key.secret,
        EXE,
        Some(trusted),
        Some("signature from romzeta"),
    )
    .expect("sign")
    .into_string();
    sigblock::attach(EXE, &signature)
}

/// A one-entry anchor list holding `key`'s public half, as a build's baked-in
/// anchors would look. The lifetime ties the result to `key`, so the borrow
/// cannot outlive the keypair it points into.
fn anchors(key: &Key) -> Vec<Anchor<'_>> {
    vec![Anchor {
        name: "dev",
        base64: &key.public,
    }]
}

/// Names what `attest` decided, for the report.
fn outcome(answer: Result<Attested, Refusal>) -> String {
    match answer {
        Ok(Attested {
            anchor,
            role,
            version,
        }) => format!("{role} {version} by {anchor}"),
        Err(Refusal::Unsigned) => "Unsigned".to_owned(),
        Err(Refusal::Malformed(_)) => "Malformed".to_owned(),
        Err(Refusal::Untrusted) => "Untrusted".to_owned(),
        Err(Refusal::WrongRole { found, .. }) => format!("WrongRole({found})"),
    }
}

// ========== Cases ==========

#[test]
fn a_signed_launcher_is_attested() {
    runTest(|| {
        let key = aKey();
        let signed = signedBy(&key, "romzeta-launcher 0.2.1 2026-07-30");
        verdict(
            outcome(attest(&signed, &anchors(&key), LAUNCHER_ROLE)),
            "romzeta-launcher 0.2.1 by dev",
        )
    });
}

#[test]
fn a_signed_installer_is_not_a_launcher() {
    runTest(|| {
        // The finding this crate exists for. All three binaries are signed with
        // one key, so "signed by us" was never the same question as "is a
        // launcher" — and renaming installer.exe to launcher.exe used to be
        // enough.
        let key = aKey();
        let signed = signedBy(&key, "romzeta-installer 0.4.0 2026-07-30");
        verdict(
            outcome(attest(&signed, &anchors(&key), LAUNCHER_ROLE)),
            format!("WrongRole({INSTALLER_ROLE})"),
        )
    });
}

#[test]
fn an_unsigned_binary_is_refused() {
    runTest(|| {
        let key = aKey();
        verdict(
            outcome(attest(EXE, &anchors(&key), LAUNCHER_ROLE)),
            "Unsigned",
        )
    });
}

#[test]
fn a_block_that_is_not_a_signature_is_malformed() {
    runTest(|| {
        let key = aKey();
        let signed = sigblock::attach(EXE, "not a minisign signature at all\n");
        verdict(
            outcome(attest(&signed, &anchors(&key), LAUNCHER_ROLE)),
            "Malformed",
        )
    });
}

#[test]
fn a_flipped_payload_byte_is_refused() {
    runTest(|| {
        let key = aKey();
        let mut signed = signedBy(&key, "romzeta-launcher 0.2.1 2026-07-30");
        signed[1] ^= 0xff;
        verdict(
            outcome(attest(&signed, &anchors(&key), LAUNCHER_ROLE)),
            "Untrusted",
        )
    });
}

#[test]
fn a_stranger_key_is_refused() {
    runTest(|| {
        let ours = aKey();
        let theirs = aKey();
        // Signed correctly, with a role that would otherwise be exactly right.
        let signed = signedBy(&theirs, "romzeta-launcher 0.2.1 2026-07-30");
        verdict(
            outcome(attest(&signed, &anchors(&ours), LAUNCHER_ROLE)),
            "Untrusted",
        )
    });
}

#[test]
fn the_trusted_comment_cannot_be_edited_after_signing() {
    runTest(|| {
        // The property everything above rests on. minisign signs the comment
        // with a second signature over `signature ‖ comment`, so rewriting the
        // version (or the role) in a signed file has to invalidate it. If this
        // test ever fails, reading the comment is reading attacker-controlled
        // text and `attest` is worthless.
        let key = aKey();
        let signed = signedBy(&key, "romzeta-launcher 0.2.1 2026-07-30");

        // Edit the comment inside the signature block and put the file back
        // together, leaving the payload and both base64 signatures untouched.
        // Same length, so nothing shifts.
        let (payload, signature) = sigblock::split(&signed);
        let signature = signature.expect("the fixture is signed");
        let edited = signature.replace("romzeta-launcher 0.2.1", "romzeta-launcher 9.9.9");
        let tampered = sigblock::attach(payload, &edited);

        let mut proved = checks();
        proved.expect(
            edited != signature,
            "the fixture's comment was there to edit",
        );
        proved.expect(
            attest(&signed, &anchors(&key), LAUNCHER_ROLE).is_ok(),
            "the untampered file attests",
        );
        proved.expect(
            outcome(attest(&tampered, &anchors(&key), LAUNCHER_ROLE)) == "Untrusted",
            "the edited one does not",
        );
        proved.verdict()
    });
}

#[test]
fn the_role_is_not_consulted_before_the_signature() {
    runTest(|| {
        // Order matters: a stranger's binary claiming to be a launcher must come
        // back `Untrusted` and never `WrongRole`, because the second answer would
        // mean the comment had been read and believed on an unverified file.
        let ours = aKey();
        let theirs = aKey();
        let signed = signedBy(&theirs, "romzeta-installer 0.4.0 2026-07-30");
        verdict(
            outcome(attest(&signed, &anchors(&ours), LAUNCHER_ROLE)),
            "Untrusted",
        )
    });
}

#[test]
fn no_anchors_means_nothing_is_trusted() {
    runTest(|| {
        // A build that lost its keys must refuse everything rather than accept
        // anything. Both build scripts make this a build error; this makes sure
        // the runtime answer is the safe one regardless.
        let key = aKey();
        let signed = signedBy(&key, "romzeta-launcher 0.2.1 2026-07-30");
        verdict(outcome(attest(&signed, &[], LAUNCHER_ROLE)), "Untrusted")
    });
}

// ========== From A File ==========

/// The path the listener takes: open, hold, read, attest.
#[test]
fn a_signed_launcher_on_disk_is_attested_and_held() {
    runTest(|| {
        let key = aKey();
        let dir = Scratch::new("attest-file");
        let path = dir.join("launcher.exe");
        fs::write(&path, signedBy(&key, "romzeta-launcher 0.2.1 2026-07-30"))
            .expect("could not write the signed stand-in");

        let answer =
            verifyAndHold(&path, &anchors(&key), LAUNCHER_ROLE).map(|(attested, _)| attested);
        let found = match answer {
            Ok(attested) => outcome(Ok(attested)),
            Err(FileRefusal::Signature(refusal)) => outcome(Err(refusal)),
            Err(FileRefusal::Missing) => "Missing".to_owned(),
            Err(FileRefusal::Unreadable(e)) => format!("Unreadable({e})"),
        };
        verdict(found, "romzeta-launcher 0.2.1 by dev")
    });
}

/// A signature block on the end of a file too big to read is refused unread.
#[test]
fn an_oversized_file_is_refused_before_it_is_read() {
    runTest(|| {
        let key = aKey();
        let dir = Scratch::new("attest-oversized");
        let path = dir.join("launcher.exe");
        let signed = signedBy(&key, "romzeta-launcher 0.2.1 2026-07-30");
        let block = &signed[EXE.len()..];

        // Sparse up to the cap, then the real block, so the footer is valid.
        let file = File::create(&path).expect("could not create the oversized stand-in");
        file.set_len(MAX_SIGNED_BYTES + 1)
            .expect("could not size the stand-in");
        drop(file);
        OpenOptions::new()
            .append(true)
            .open(&path)
            .and_then(|mut file| file.write_all(block))
            .expect("could not append the block");

        let mut proved = checks();
        proved.expect(
            matches!(
                verifyAndHold(&path, &anchors(&key), LAUNCHER_ROLE),
                Err(FileRefusal::Unreadable(_))
            ),
            "a file past MAX_SIGNED_BYTES is refused as unreadable",
        );
        proved.verdict()
    });
}
