# Builds the Windows desktop app: an NSIS installer (x64), collected in apps\desktop\dist. The same steps as
# build_desktop.sh. The installer's checksum goes beside it (SHA256SUMS-windows-x86_64.txt); nothing is published.
#   powershell -ExecutionPolicy Bypass -File scripts\build_desktop.ps1              the whole build
#   ... build_desktop.ps1 -Stage         only build and stage the bundled files (then `cargo check` or `tauri dev`)
#   ... build_desktop.ps1 -SpeakerGpu    also build the DirectML speaker runtime (slow; needs cmake)
#   ... build_desktop.ps1 -AllowDirty    build although tracked files have uncommitted changes
#   ... build_desktop.ps1 -SignCommand '<program> <arguments> %1'    sign with your own command
#
# Without -SignCommand (or CUTROOM_WINDOWS_SIGN_COMMAND) nothing is signed. The command is handed to Tauri as
# bundle.windows.signCommand (https://v2.tauri.app/distribute/sign/windows/): %1 stands for the file to sign, and the
# string is split at spaces, so no part of it can contain one. Keep secrets out of it: let the program read them from
# the environment.
#
# Needs: Rust (x86_64-pc-windows-msvc), Visual Studio's "Desktop development with C++" workload, Node 24 with npm, git
# and cmake (https://v2.tauri.app/start/prerequisites/). With the Vulkan SDK installed (VULKAN_SDK set), whisper.cpp
# also gets a GPU build. SCARLET_REPO may name a local Scarlet clone; otherwise the pinned source is downloaded.
# The Rust build folder is CARGO_TARGET_DIR (default .claude\tmp\cargo-target\desktop); CARGO_BUILD_JOBS defaults to 4.
#
# Written for Windows PowerShell 5.1 (claude-setup standards/18-tauri-desktop.md, "Windows build scripts"): UTF-8 with
# a byte order mark, ASCII only, no '&&', and every native program judged by its exit code.
[CmdletBinding()]
param(
    [switch]$Stage,
    [switch]$SpeakerGpu,
    [switch]$AllowDirty,
    [string]$SignCommand
)

Set-StrictMode -Version 3
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$repo = Split-Path -Parent $PSScriptRoot
$app = "$repo\apps\desktop\src-tauri"
$engine = "$repo\engine"
$scarlet = "$engine\.scarlet"
$scarletBin = "$scarlet\apps\desktop\src-tauri\binaries"
$scarletScripts = "$scarlet\apps\desktop\scripts"
$resources = "$app\resources"
$sidecars = "$app\binaries"
$tauriCli = '@tauri-apps/cli@2.13.1'
$triple = 'x86_64-pc-windows-msvc'
if (-not $env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = "$repo\.claude\tmp\cargo-target\desktop" }
$jobs = '4'
if ($env:CARGO_BUILD_JOBS) { $jobs = $env:CARGO_BUILD_JOBS }

function Write-Step([string]$Name) { Write-Host "== $Name" }

# PowerShell does not stop on a failing program by itself. Native programs write progress to stderr, which some hosts
# (SSH) turn into a terminating error under 'Stop', so the preference is relaxed around the call.
function Invoke-Native([string]$Program, [string[]]$Arguments) {
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        & $Program @Arguments
        $code = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previous
    }
    if ($code -ne 0) { throw "$Program $($Arguments -join ' ') failed with exit code ${code}" }
}

function Invoke-In([string]$Folder, [string]$Program, [string[]]$Arguments) {
    Push-Location -LiteralPath $Folder
    try { Invoke-Native $Program $Arguments } finally { Pop-Location }
}

function Test-Filled([string]$Path) {
    (Test-Path -LiteralPath $Path -PathType Leaf) -and ((Get-Item -LiteralPath $Path).Length -gt 0)
}

function Assert-Filled([string]$Path) {
    if (-not (Test-Filled $Path)) { throw "missing or empty: $Path" }
}

# Remove-Item in 5.1 can follow the junctions pnpm makes and delete what they point at; rmdir does not.
function Remove-Tree([string]$Path) {
    if (Test-Path -LiteralPath $Path) { Invoke-Native 'cmd.exe' @('/d', '/c', 'rmdir', '/s', '/q', $Path) }
}

function New-Folder([string]$Path) { New-Item -ItemType Directory -Force -Path $Path | Out-Null }

# A copy of a folder to a destination that must not exist yet, so it is not nested inside an older one.
function Copy-Folder([string]$From, [string]$To) {
    if (Test-Path -LiteralPath $To) { throw "already there: $To" }
    Copy-Item -LiteralPath $From -Destination $To -Recurse
}

# `npm ci` unless node_modules was made from this package-lock.json; the lock's hash is kept inside node_modules.
function Update-NodeModules([string]$Folder) {
    $hash = (Get-FileHash -LiteralPath "$Folder\package-lock.json" -Algorithm SHA256).Hash
    $stamp = "$Folder\node_modules\.lock-sha256"
    if ((Test-Path -LiteralPath $stamp) -and ([IO.File]::ReadAllText($stamp).Trim() -eq $hash)) { return }
    Invoke-In $Folder 'npm.cmd' @('ci')
    [IO.File]::WriteAllText($stamp, "$hash`n")
}

# The pinned Scarlet source with our patches, as engine/prepare.sh --fetch makes it.
function Get-Scarlet {
    $pin = @{}
    foreach ($line in Get-Content -LiteralPath "$engine\scarlet.pin") {
        if ($line -match '^(tag|commit)=(.+)$') { $pin[$Matches[1]] = $Matches[2].Trim() }
    }
    # Line endings as in the source: a checkout with core.autocrlf would otherwise make the patches fail.
    $patches = @()
    if (Test-Path -LiteralPath "$engine\patches") {
        $patches = @(Get-ChildItem -LiteralPath "$engine\patches" -Filter '*.patch' | Sort-Object Name)
    }
    $utf8 = New-Object System.Text.UTF8Encoding($false)
    $texts = @()
    foreach ($patch in $patches) {
        $texts += [IO.File]::ReadAllText($patch.FullName, $utf8).Replace("`r`n", "`n")
    }
    $hash = [Security.Cryptography.SHA256]::Create().ComputeHash($utf8.GetBytes(($texts -join '')))
    $digest = [BitConverter]::ToString($hash).Replace('-', '').ToLowerInvariant().Substring(0, 16)
    $stamp = "$($pin['tag']) $($pin['commit']) $digest"
    $stampFile = "$scarlet\.pinned"
    if ((Test-Path -LiteralPath $stampFile) -and ([IO.File]::ReadAllText($stampFile).Trim() -eq $stamp)) { return }

    Remove-Tree $scarlet
    New-Folder $scarlet
    $work = Join-Path ([IO.Path]::GetTempPath()) ("cutroom-scarlet-" + [Guid]::NewGuid().ToString('N'))
    New-Folder $work
    $tar = "$env:SystemRoot\System32\tar.exe"
    try {
        if ($env:SCARLET_REPO) {
            $found = & git -C $env:SCARLET_REPO rev-parse "$($pin['tag'])^{commit}"
            if ($LASTEXITCODE -ne 0 -or $found -ne $pin['commit']) {
                throw "tag $($pin['tag']) is '$found' in SCARLET_REPO, pinned $($pin['commit'])"
            }
            Invoke-Native 'git' @('-c', 'core.autocrlf=false', '-c', 'core.eol=lf', '-C', $env:SCARLET_REPO,
                'archive', '--format=tar', '-o', "$work\scarlet.tar", $pin['tag'])
            Invoke-Native $tar @('-xf', "$work\scarlet.tar", '-C', $scarlet)
        } else {
            [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
            Invoke-WebRequest -UseBasicParsing -TimeoutSec 300 -OutFile "$work\scarlet.tar.gz" `
                -Uri "https://github.com/Forward-Future/scarlet/archive/$($pin['commit']).tar.gz"
            Invoke-Native $tar @('-xzf', "$work\scarlet.tar.gz", '-C', $scarlet, '--strip-components=1')
        }
        # Without this ceiling git finds this repository around the ignored folder, skips every patch and reports
        # success.
        $ceiling = $env:GIT_CEILING_DIRECTORIES
        $env:GIT_CEILING_DIRECTORIES = $engine
        try {
            for ($i = 0; $i -lt $texts.Count; $i++) {
                $file = "$work\$($patches[$i].Name)"
                [IO.File]::WriteAllText($file, $texts[$i], $utf8)
                Invoke-In $scarlet 'git' @('-c', 'core.autocrlf=false', 'apply', '-p1', '--check', $file)
                Invoke-In $scarlet 'git' @('-c', 'core.autocrlf=false', 'apply', '-p1', $file)
            }
        } finally {
            $env:GIT_CEILING_DIRECTORIES = $ceiling
        }
        [IO.File]::WriteAllText($stampFile, "$stamp`n", $utf8)
    } finally {
        Remove-Item -LiteralPath $work -Recurse -Force
    }
}

# A program Tauri puts beside the app: binaries\<name>-<target>.exe.
function Add-Sidecar([string]$From, [string]$Name) {
    Assert-Filled $From
    Copy-Item -LiteralPath $From -Destination "$sidecars\$Name-$triple.exe"
}

foreach ($tool in @('node.exe', 'npm.cmd', 'npx.cmd', 'cargo.exe', 'rustc.exe', 'git.exe', 'cmake.exe')) {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) { throw "$tool is not installed" }
}
$hostTriple = (& rustc.exe -vV | Where-Object { $_ -like 'host:*' }) -replace '^host:\s*', ''
if ($hostTriple -ne $triple) { throw "build on Windows x64 with the MSVC toolchain, not $hostTriple" }
$nodeVersion = & node.exe --version
if ($nodeVersion -notlike 'v24.*') { throw "the engine is built with Node 24, not $nodeVersion" }
$version = (Get-Content -LiteralPath "$repo\VERSION" -Raw).Trim()
if (-not (@(Get-Content -LiteralPath "$app\Cargo.toml") -contains "version = `"$version`"")) {
    throw "apps\desktop\src-tauri\Cargo.toml is not at VERSION $version"
}
$dirty = @(& git.exe -C $repo status --porcelain --untracked-files=no)
if ($LASTEXITCODE -ne 0) { throw 'git status failed' }
if (-not $Stage -and -not $AllowDirty -and $dirty.Count -gt 0) {
    throw 'tracked files have uncommitted changes; commit them or pass -AllowDirty'
}

if (-not $SignCommand) { $SignCommand = $env:CUTROOM_WINDOWS_SIGN_COMMAND }
if ($SignCommand -and -not $SignCommand.Contains('%1')) {
    throw 'the sign command needs %1 where the file to sign goes'
}

Write-Step 'Scarlet engine, assistant host and MCP packages'
Get-Scarlet
# The pnpm version Scarlet's lock file is written for.
$pnpm = (Get-Content -LiteralPath "$scarlet\package.json" -Raw | ConvertFrom-Json).packageManager.Split('+')[0]
Invoke-In $scarlet 'npx.cmd' @('--yes', $pnpm, 'install', '--frozen-lockfile')
Invoke-In $scarlet 'npx.cmd' @('--yes', $pnpm, '--filter', '@scarlet/server...', '--filter', '@scarlet/agent...',
    '--filter', '@scarlet/mcp...', 'build')
# build-sea.mjs adds .exe only to its default name.
Invoke-In $scarlet 'node.exe' @('apps/server/scripts/build-sea.mjs', '--out', 'build/scarlet-engine.exe')
Assert-Filled "$scarlet\build\scarlet-engine.exe"

Write-Step 'frontend and cutroom-mcp'
Update-NodeModules "$repo\frontend"
Update-NodeModules "$repo\cutroom-mcp"
Invoke-In "$repo\frontend" 'npm.cmd' @('run', 'build')

Write-Step 'stage resources'
Remove-Tree $resources
Remove-Tree $sidecars
foreach ($folder in @("$resources\bin", "$resources\licenses", "$resources\scarlet\samples", $sidecars)) {
    New-Folder $folder
}
Copy-Folder "$repo\frontend\build" "$resources\page"
Invoke-Native 'node.exe' @("$repo\apps\desktop\scripts\bundle-node.mjs", $resources)
Copy-Folder "$scarlet\skills" "$resources\scarlet\skills"
Copy-Folder "$scarlet\samples\first-project" "$resources\scarlet\samples\first-project"
Copy-Folder "$repo\skills" "$resources\skills"
# The engine looks for these two beside itself.
Copy-Folder "$scarlet\build\uhm-runtime" "$resources\bin\uhm-runtime"
Copy-Folder "$scarlet\build\speaker-runtime" "$resources\bin\speaker-runtime"
New-Folder "$resources\bin\whisper-gpu"
New-Folder "$resources\bin\speaker-gpu"

Write-Step 'engine, Node and the cutroom command'
Add-Sidecar "$scarlet\build\scarlet-engine.exe" 'scarlet-engine'
# The real program, also where `node` is a version manager's shim.
$node = & node.exe -p 'process.execPath'
Add-Sidecar $node 'cutroom-node'
# The C runtime linked in, so the program needs no Visual C++ redistributable; Tauri does the same for the app.
# https://doc.rust-lang.org/reference/linkage.html#static-and-dynamic-c-runtimes
$rustFlags = $env:RUSTFLAGS
$env:RUSTFLAGS = '-C target-feature=+crt-static'
try {
    Invoke-In $repo 'cargo.exe' @('build', '--release', '--locked', '-p', 'cutroom-server', '-j', $jobs)
} finally {
    $env:RUSTFLAGS = $rustFlags
}
Add-Sidecar "$env:CARGO_TARGET_DIR\release\cutroom.exe" 'cutroom'

Write-Step 'scarlet-net (the engine writes the assistant''s files through it) and the frame renderer'
# Fetches its own pinned Go toolchain.
Invoke-Native 'node.exe' @("$scarletScripts\build-net.mjs", '--target', $triple)
Add-Sidecar "$scarletBin\scarlet-net-$triple.exe" 'scarlet-net'
Copy-Item -LiteralPath "$scarletBin\scarlet-net-notices.txt" -Destination "$resources\licenses\scarlet-net.txt"
Invoke-Native 'node.exe' @("$scarlet\packages\render\native\windows\build.mjs", "$scarlet\build\scarlet-frames.exe",
    '--arch', 'x64')
Add-Sidecar "$scarlet\build\scarlet-frames.exe" 'scarlet-frames'

Write-Step 'headless browser and ffmpeg (Scarlet''s pinned fetch scripts)'
Invoke-Native 'node.exe' @("$scarletScripts\fetch-chrome.mjs", '--target', $triple)
Copy-Folder "$scarletBin\chrome-headless-shell" "$resources\chrome-headless-shell"
Invoke-Native 'node.exe' @("$scarletScripts\fetch-ffmpeg.mjs", '--target', $triple)
Add-Sidecar "$scarletBin\ffmpeg-$triple.exe" 'ffmpeg'
Add-Sidecar "$scarletBin\ffprobe-$triple.exe" 'ffprobe'

Write-Step 'whisper.cpp (transcription when the OpenTranscribe engine is not used)'
Invoke-Native 'node.exe' @("$scarletScripts\build-whisper.mjs")
Add-Sidecar "$scarletBin\whisper-cli-$triple.exe" 'whisper-cli'
# Built when the Vulkan SDK is installed; the engine tries it first.
if (Test-Filled "$scarletBin\whisper-gpu\whisper-cli.exe") {
    Copy-Item -Path "$scarletBin\whisper-gpu\*" -Destination "$resources\bin\whisper-gpu" -Recurse
} else {
    Write-Host 'no GPU whisper.cpp (install the Vulkan SDK for one)'
}
if ($SpeakerGpu) {
    Invoke-Native 'node.exe' @("$scarletScripts\build-speaker-gpu.mjs")
    Copy-Item -Path "$scarletBin\speaker-gpu\*" -Destination "$resources\bin\speaker-gpu" -Recurse
}

Write-Step 'licences: LICENSE, NOTICE and the notices of everything the package carries, checked against deny.toml'
# The same script as on Linux and macOS, run by Git for Windows' bash (git is required above), with forward slashes.
$bash = Join-Path (Split-Path -Parent (Split-Path -Parent (Get-Command git.exe).Source)) 'bin\bash.exe'
if (-not (Test-Path -LiteralPath $bash)) { throw "no bash.exe beside git.exe (expected $bash)" }
Invoke-Native $bash @("$repo\scripts\licenses\third_party.sh".Replace('\', '/'), 'desktop',
    "$resources\licenses".Replace('\', '/'), $triple, "$sidecars\cutroom-node-$triple.exe".Replace('\', '/'))

foreach ($file in @('page\index.html', 'mcp\dist\index.js', 'mcp\dist\scarlet-artifacts.exe',
        'scarlet\apps\agent\dist\cli.js', 'chrome-headless-shell\chrome-headless-shell.exe', 'licenses\LICENSE',
        'licenses\NOTICE', 'licenses\index.json')) {
    Assert-Filled "$resources\$file"
}
if ($Stage) {
    Write-Host "staged in $resources and $sidecars"
    exit 0
}

Write-Step 'desktop crate tests'
Invoke-In $repo 'cargo.exe' @('test', '--locked', '--manifest-path', "$app\Cargo.toml", '-j', $jobs)

# A GPU runtime that was not built is left out of the package, so no placeholder file ships. A --config file is a JSON
# merge patch: null removes the entry.
$absent = @{}
if (-not (Test-Filled "$resources\bin\whisper-gpu\whisper-cli.exe")) { $absent['resources/bin/whisper-gpu'] = $null }
if (-not (Test-Filled "$resources\bin\speaker-gpu\DirectML.dll")) { $absent['resources/bin/speaker-gpu'] = $null }
$override = "$app\resources\tauri.override.json"
$bundlePatch = @{ resources = $absent }
if ($SignCommand) { $bundlePatch['windows'] = @{ signCommand = $SignCommand } }
$patch = @{ bundle = $bundlePatch } | ConvertTo-Json -Depth 5
[IO.File]::WriteAllText($override, $patch, (New-Object System.Text.UTF8Encoding($false)))

Write-Step 'Tauri bundle'
try {
    Invoke-In "$repo\apps\desktop" 'npx.cmd' @('--yes', $tauriCli, 'build', '--config', $override, '--', '--locked',
        '-j', $jobs)
} finally {
    # The sign command does not stay on disk.
    Remove-Item -LiteralPath $override -Force
}

# target\ keeps older installers: only this version's goes into a fresh folder.
$dist = "$repo\apps\desktop\dist"
Remove-Tree $dist
New-Folder $dist
$installers = @(Get-ChildItem -Path "$env:CARGO_TARGET_DIR\release\bundle\nsis" -Filter "*$version*-setup.exe")
if ($installers.Count -eq 0) { throw "no v$version installer under $env:CARGO_TARGET_DIR\release\bundle\nsis" }
foreach ($installer in $installers) {
    Copy-Item -LiteralPath $installer.FullName -Destination $dist
    $signature = (Get-AuthenticodeSignature -LiteralPath $installer.FullName).Status
    Write-Host "$dist\$($installer.Name)  $([math]::Round($installer.Length / 1MB)) MB  signature: ${signature}"
}
# The lines sha256sum writes ("<hash>  <name>", LF), so `sha256sum -c` reads them too.
$sums = @(Get-ChildItem -LiteralPath $dist -File | Sort-Object Name | ForEach-Object {
        "$((Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant())  $($_.Name)"
    })
[IO.File]::WriteAllText("$dist\SHA256SUMS-windows-x86_64.txt", (($sums -join "`n") + "`n"),
    (New-Object System.Text.UTF8Encoding($false)))
