# Desktop release checklist

One copy per release, in the release ledger. Tick each line with the machine and the evidence (log path, screenshot, command output). The GitHub release is created last. The rules behind the lines are claude-setup `standards/18-tauri-desktop.md`; how to build is in [`apps/desktop/README.md`](../../apps/desktop/README.md).

App identifier: `org.opencutroom.desktop`. Config: `apps/desktop/src-tauri/tauri.conf.json` with `tauri.linux.conf.json`, `tauri.windows.conf.json` or `tauri.macos.conf.json` on top.

## Before any build

- [ ] Pending list reviewed with the owner: dependency updates, outdated crates and npm packages, open decisions, bug ledger empty.
- [ ] The owner decisions that block a desktop package are recorded (release plan `docs/design/05_release_plan.md` §4): bundled GPL FFmpeg (D1), the Uhm filler model (D3), `scarlet-net` (D11), macOS signing (D9), Windows signing (D10).
- [ ] Version equal in `VERSION`, `Cargo.toml`, `apps/desktop/src-tauri/Cargo.toml`, the `package.json` files and every lock file; changelog section written. The `tauri*.conf.json` files name no version: Tauri takes the crate's.
- [ ] Every builder is on the same commit of a clean tree (the head of the round; the tag once it exists).
- [ ] Downloads are the pinned ones: the build printed no checksum mismatch (Scarlet's `fetch-chrome.mjs` and `fetch-ffmpeg.mjs` pin SHA-256).
- [ ] Full test suite green on Linux, a real Windows machine and a real Mac.

## Linux (deb, AppImage)

- [ ] Built by `scripts/build_desktop.sh` on the oldest supported distribution, or the glibc floor it prints is written in the notes.
- [ ] `dpkg -I` shows the `Depends` of `tauri.linux.conf.json` (media: `gstreamer1.0-libav`, `gstreamer1.0-plugins-good`).
- [ ] The script's comparison of the AppImage's programs with the staged ones passed.
- [ ] The deb and the AppImage, unpacked, hold no model weights ([Releasing](../../docs-site/docs/developer-guide/releasing.md#no-model-weights)).
- [ ] Installed with `apt install ./<deb>` on a clean machine; the app starts from the menu, not a terminal; a video plays; captions render; the log appears under `~/.local/share/org.opencutroom.desktop/logs/`.
- [ ] AppImage starts on a second distribution.
- [ ] Quit leaves no process of the app (`ps`); the same after killing the app's process.
- [ ] Removing the deb unloads the AppArmor profile of the bundled browser.

## Windows (NSIS)

- [ ] Built on a real Windows machine (not cross-compiled) by `scripts\build_desktop.ps1` in PowerShell 5.1.
- [ ] Signed (`Get-AuthenticodeSignature` says `Valid` for the installer and the installed program), or the release notes explain the SmartScreen warning and Smart App Control.
- [ ] Installed from a browser download on a machine that never ran the app; WebView2 present or installed by the setup; the app starts from the Start menu; a video plays; the log appears under `%LOCALAPPDATA%\org.opencutroom.desktop\logs\`.
- [ ] A media folder on a network share works, and a path over 260 characters.
- [ ] Quit from the app, then Task Manager shows no app or sidecar process. Ending the app process in Task Manager also ends its sidecars.
- [ ] A second start brings the running window forward.
- [ ] Installing over the previous release keeps settings and projects (from the second release on); uninstall with the app running leaves no process.
- [ ] GPU: note which speech-to-text and speaker detection programs really ran and on which adapter (hybrid laptop: the discrete card).

## macOS (app, dmg)

- [ ] Built by `scripts/build_desktop.sh` from a terminal at the Mac with `APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD` and `APPLE_TEAM_ID` set; its signing and notary preflight passed. Without them: the notes say the dmg is for testing only.
- [ ] `codesign --verify --deep --strict` and `xcrun stapler validate` pass for the `.app` and the `.dmg`; `spctl` accepts both (the script runs these and stops on a failure).
- [ ] Every sidecar (`bundle.externalBin` in `tauri.macos.conf.json`) is signed with the hardened runtime.
- [ ] DMG downloaded with a browser on a Mac that never ran the app: opens with no warning.
- [ ] Runs on macOS 13.5, the `minimumSystemVersion` it declares.
- [ ] A second start brings the running app forward.
- [ ] Quit leaves no sidecar process (`ps`); the log is in `~/Library/Logs/org.opencutroom.desktop/`.
- [ ] Final Cut handoff round trip from the desktop app: **Create folder** on the export page, open the timeline file in Final Cut Pro, the cut and its media come in with nothing missing (release plan `docs/design/00_plan.md` §7, phase 5).

## After the builds

- [ ] All packages collected in one folder, this version only, no stray files, with their `SHA256SUMS-<os>-<arch>.txt`; every list verifies.
- [ ] Each package driven by a person on its OS; findings in the ledger.
- [ ] GitHub release created with every package and checksum list at once (it publishes immediately).
- [ ] Build caches cleaned on every builder; free disk reported.
