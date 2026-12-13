<#
.SYNOPSIS
    Builds and signs all three Romzeta programs.

.DESCRIPTION
    One command for the whole thing. It does one job `cargo build` cannot:
    delegate to `xtask release`, which runs the four stages in the one order
    that works — ensure a signing key exists, build, sign, build the installer
    around the signed binaries, sign the installer. See SIGNING.md.

    Everything lands in target/release/.

.PARAMETER Clean
    Remove target/ before building.

.PARAMETER NoKeygen
    Fail rather than generating a dev key. For CI, where a key appearing out of
    nowhere should be an error.

.EXAMPLE
    .\build.ps1
.EXAMPLE
    .\build.ps1 -Clean
.NOTES
    SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
    Copyright (C) 2026 da1sh1n
    Part of Romzeta, licensed under the PolyForm Noncommercial License 1.0.0.
    No warranty. See the LICENSE file.
#>
[CmdletBinding()]
param(
    [switch]$Clean,
    [switch]$NoKeygen
)

$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

function Invoke-Step {
    param([string]$Description, [scriptblock]$Command)
    Write-Host ">> $Description" -ForegroundColor Cyan
    & $Command
    if ($LASTEXITCODE -ne 0) {
        throw "$Description failed (exit $LASTEXITCODE)"
    }
}

if ($Clean) {
    Invoke-Step 'cargo clean' { cargo clean }
}

# Cargo never removes a stale artifact, and target/ has no upper bound. Two
# things are true of the pile, and only one of them is provable from here.
#
# Provable: a different rustc rehashes every unit in the tree, so the moment the
# compiler changes, everything already in target/ is dead — and the rebuild that
# makes cleaning look expensive was going to happen on this run anyway. Clean.
#
# Not provable: size. A large target/ is just as likely to be one honest cold
# build as it is to be junk, and cargo exposes no way to tell them apart. Say so
# and leave it alone; deleting a good build to reclaim disk is the user's call.
$TARGET_SIZE_WARN_BYTES = 3GB
$RUSTC_STAMP_PATH = 'target/.rustc-version'

$rustc_version = (rustc -V | Out-String).Trim()
if ($rustc_version -and (Test-Path $RUSTC_STAMP_PATH)) {
    $stamped_version = (Get-Content $RUSTC_STAMP_PATH -Raw).Trim()
    if ($stamped_version -ne $rustc_version) {
        Write-Host "Toolchain changed since the last build — everything in target/ is stale." -ForegroundColor Yellow
        Write-Host "  was: $stamped_version" -ForegroundColor DarkGray
        Write-Host "  now: $rustc_version" -ForegroundColor DarkGray
        Invoke-Step 'cargo clean' { cargo clean }
    }
}

# Everything below here — including the keygen check and the build order —
# lives in xtask/src/release.rs.
$releaseArgs = @()
if ($NoKeygen) { $releaseArgs += '--no-keygen' }
Invoke-Step 'building and signing launcher, listener, installer' { cargo run -p xtask -- release @releaseArgs }

Write-Host ''
Write-Host 'Done. Signed binaries are in target/release/:' -ForegroundColor Green
Get-ChildItem 'target/release' -Filter '*.exe' |
    Where-Object { $_.BaseName -in @('launcher', 'listener', 'installer') } |
    ForEach-Object { Write-Host ('  {0,-14} {1,10:N0} bytes' -f $_.Name, $_.Length) }

# Written last, so a build that failed leaves the old stamp and gets one more
# chance to clean. It lives inside target/ on purpose: cargo clean takes it too.
Set-Content -Path $RUSTC_STAMP_PATH -Value $rustc_version

$target_bytes = (Get-ChildItem 'target' -Recurse -Force -File -ErrorAction SilentlyContinue |
    Measure-Object -Property Length -Sum).Sum
if ($target_bytes -gt $TARGET_SIZE_WARN_BYTES) {
    Write-Host ''
    Write-Host ('target/ is {0:N1} GB. If that is more than this build needs, reclaim it with: cargo clean' -f
        ($target_bytes / 1GB)) -ForegroundColor Yellow
}
