#!/usr/bin/env bash
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
# Copyright (C) 2026 da1sh1n
# This file is part of Romzeta, licensed under the PolyForm Noncommercial
# License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
# <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.
#
# Builds and signs all three Romzeta programs.
#
# One command for the whole thing. It does one job `cargo build` cannot:
# delegate to `xtask release`, which runs the four stages in the one order that
# works — ensure a signing key exists, build, sign, build the installer around
# the signed binaries, sign the installer. See SIGNING.md.
#
# Everything lands in target/release/.
#
#   ./build.sh              build and sign
#   ./build.sh --clean      remove target/ first
#   ./build.sh --no-keygen  fail instead of generating a dev key (for CI)
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")"

clean=0
no_keygen=0
for arg in "$@"; do
    case "$arg" in
        --clean)     clean=1 ;;
        --no-keygen) no_keygen=1 ;;
        -h|--help)   sed -n '2,13p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *)           echo "unknown option: $arg" >&2; exit 2 ;;
    esac
done

step() {
    echo ">> $1"
    shift
    "$@"
}

if [ "$clean" -eq 1 ]; then
    step 'cargo clean' cargo clean
fi

# Everything below here — including the keygen check and the build order —
# lives in xtask/src/release.rs.
release_args=()
[ "$no_keygen" -eq 1 ] && release_args+=(--no-keygen)
step 'building and signing launcher, listener, installer' cargo run -p xtask -- release "${release_args[@]}"

echo
echo "Done. Signed binaries are in target/release/."
