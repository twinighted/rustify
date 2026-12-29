# Windows release build with PGO, for an x86_64 PC with the MSVC toolchain.
#
# What it does
#   1. Builds the player with a profile generator (thin LTO, one codegen unit).
#   2. Starts that build so you can use it for a minute or two: sign in, play and
#      pause a few songs, open Home, search, the queue and mixes, hide it to the
#      tray, show it again and quit normally from the tray menu.
#   3. Merges the profile and rebuilds with it: fat LTO, one codegen unit, stripped.
# Result: target\x86_64-pc-windows-msvc\release\Rustify.exe
# Then package it with scripts\package-windows.ps1 or copy it anywhere.
#
# Run from the repository root in PowerShell 7 (needs an interactive desktop,
# because the profile run is a real session of the player):
#   ./scripts/windows-pgo.ps1
#
# Prerequisites:
#   rustup toolchain install stable-x86_64-pc-windows-msvc
#   rustup component add llvm-tools-preview
#   rustup target add x86_64-pc-windows-msvc
#
# Without a person at the keyboard, pass a script that drives the profile build
# (`-ProfileRun` gets the path of the freshly built Rustify.exe as its argument),
# or let `-NoProfile` build without PGO. A CI runner cannot sign in to Spotify
# by itself, so the release workflow keeps the plain build unless it supplies
# such a script:
#   - name: Install LLVM tools
#     run: rustup component add llvm-tools-preview
#   - name: Build with PGO
#     shell: pwsh
#     run: ./scripts/windows-pgo.ps1 -ProfileRun ./scripts/run-profile-session.ps1
param(
    [string]$ProfileRun,
    [switch]$NoProfile
)

$ErrorActionPreference = "Stop"
Set-Location (Split-Path -Parent $PSScriptRoot)

$target = "x86_64-pc-windows-msvc"
$pgoDir = Join-Path (Get-Location) "target\pgo"
$profdata = Join-Path $pgoDir "rustify.profdata"
$exe = Join-Path (Get-Location) "target\$target\release\Rustify.exe"

if (Test-Path $pgoDir) { Remove-Item -Recurse -Force $pgoDir }
New-Item -ItemType Directory -Force -Path $pgoDir | Out-Null

$oldFlags = $env:RUSTFLAGS
$env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = "1"
$env:CARGO_PROFILE_RELEASE_STRIP = "true"
$env:CARGO_PROFILE_RELEASE_LTO = "thin"

if (-not $NoProfile) {
    Write-Host "1/4 Building the profile build (thin LTO) ..."
    $env:RUSTFLAGS = "-Cprofile-generate=$pgoDir"
    cargo build --locked --release --target $target --bin Rustify
    if ($LASTEXITCODE -ne 0) { throw "profile build failed" }

    Write-Host "2/4 Running the profile build."
    if ($ProfileRun) {
        & $ProfileRun $exe
        if ($LASTEXITCODE -ne 0) { Write-Warning "the profile run failed: $LASTEXITCODE" }
    } elseif (-not [Console]::IsInputRedirected) {
        Write-Host ""
        Write-Host "  Use the player that just started for a minute or two: sign in, play and"
        Write-Host "  pause a few songs, open Home, search, the queue and mixes, hide it to"
        Write-Host "  the tray, show it again, play once more, then quit from the tray menu."
        Write-Host ""
        Start-Process -FilePath $exe -Wait
    } else {
        throw "the profile run needs a person or -ProfileRun <script>; use -NoProfile to build without PGO"
    }
}

$raw = @(Get-ChildItem -Path $pgoDir -Filter "*.profraw" -ErrorAction SilentlyContinue)
if ($raw.Count -eq 0) {
    Write-Warning "no profile data in $pgoDir; the release is built without PGO"
    $env:RUSTFLAGS = $oldFlags
    $env:CARGO_PROFILE_RELEASE_LTO = "fat"
    cargo build --locked --release --target $target --bin Rustify
    if ($LASTEXITCODE -ne 0) { throw "release build failed" }
} else {
    $sysroot = (& rustc --print sysroot).Trim()
    $llvmProfdata = Join-Path $sysroot "lib\rustlib\$target\bin\llvm-profdata.exe"
    if (-not (Test-Path $llvmProfdata)) {
        $cmd = Get-Command llvm-profdata -ErrorAction SilentlyContinue
        if ($cmd) { $llvmProfdata = $cmd.Source } else { throw "llvm-profdata not found; run: rustup component add llvm-tools-preview" }
    }
    Write-Host "3/4 Merging $($raw.Count) profile files ..."
    & $llvmProfdata merge -o $profdata @($raw.FullName)
    if ($LASTEXITCODE -ne 0) { throw "llvm-profdata merge failed" }

    Write-Host "4/4 Building the release with the profile (fat LTO) ..."
    $env:RUSTFLAGS = "-Cprofile-use=$profdata -Cllvm-args=-pgo-warn-missing-function"
    $env:CARGO_PROFILE_RELEASE_LTO = "fat"
    cargo build --locked --release --target $target --bin Rustify
    if ($LASTEXITCODE -ne 0) { throw "PGO release build failed" }
}

$env:RUSTFLAGS = $oldFlags
$size = (Get-Item $exe).Length
Write-Host ("Built {0} ({1:N0} bytes = {2:N1} MiB)" -f $exe, $size, ($size / 1MB))
