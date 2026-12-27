# OpenCutRoom desktop

The same editor as the web app, in one window on your own computer. `cutroom`'s server runs inside the app on 127.0.0.1 behind a random access token, so there is no login page. Scarlet's engine, Node, the assistant host, `cutroom-mcp`, a headless browser for captions and graphics, and whisper.cpp ship with the app.

| System | Packages | Built on |
| --- | --- | --- |
| Linux x86_64 | `.deb`, AppImage | Linux |
| Windows x64 | NSIS installer | Windows |
| macOS, Apple Silicon or Intel | `.app`, dmg | a Mac of the same kind |

## Build

Linux and macOS:

```sh
scripts/build_desktop.sh                # the whole build
scripts/build_desktop.sh --stage        # only build and stage the bundled files, for `cargo check` or `tauri dev`
```

Windows, in PowerShell 5.1 or later:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\build_desktop.ps1
powershell -ExecutionPolicy Bypass -File scripts\build_desktop.ps1 -Stage
```

Both scripts build Scarlet's engine from the pinned tag, build the page and `cutroom-mcp`, stage everything under `src-tauri/resources/` and `src-tauri/binaries/`, run this crate's tests, then run `tauri build`. The packages are collected in `apps/desktop/dist/`; nothing is published. A build with uncommitted changes needs `--allow-dirty` (`-AllowDirty`). The Rust output goes to `CARGO_TARGET_DIR`, by default `.claude/tmp/cargo-target/desktop` in the repo.

Linux packages need the glibc of the machine that built them, or newer: build on the oldest system you ship to. The script prints the version they need.

Needed on every system: Rust, Node with npm and cmake, plus:

- Linux: unzip, curl, Docker (the engine is built in `engine/prepare.sh`'s container), ffmpeg, and the [Tauri system libraries](https://v2.tauri.app/start/prerequisites/). A Vulkan SDK (`glslc`) or CUDA toolkit on the build machine adds GPU builds of whisper.cpp.
- Windows: the Visual Studio "Desktop development with C++" workload, git and Node 24. The Vulkan SDK adds a GPU build of whisper.cpp; `-SpeakerGpu` adds a DirectML build of speaker detection.
- macOS: unzip, curl, the Xcode command line tools and Node 24 from nodejs.org. A Homebrew Node can't be turned into the engine's single file.

## Signing

Nothing is signed unless the builder supplies the means. The release notes say what was done for a release.

| System | As the scripts build it | What a user sees with a downloaded copy |
| --- | --- | --- |
| Linux | not signed, no signing step | no warning; check the [checksum](#checksums) |
| Windows | not signed, unless a sign command is given | a SmartScreen warning ("More info", "Run anyway"); Smart App Control on Windows 11 can block it |
| macOS | signed ad hoc, unless the Apple variables are set | macOS blocks it: for testing only |

Windows: `build_desktop.ps1 -SignCommand '<program> <arguments> %1'`, or the same string in `CUTROOM_WINDOWS_SIGN_COMMAND`, is handed to Tauri as [`bundle.windows.signCommand`](https://v2.tauri.app/distribute/sign/windows/) for that build only. `%1` stands for the file to sign. Tauri splits the string at spaces, so no part of it can contain one: put a program from `Program Files` on your `PATH` and name it alone. Let the program read its secrets from the environment. The script prints the installer's signature status; check that it says `Valid`.

macOS, set when `build_desktop.sh` runs:

| Variable | Effect |
| --- | --- |
| `APPLE_SIGNING_IDENTITY` | a "Developer ID Application" identity to sign the app and everything in it with |
| `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID` | with the identity, notarise the app and the dmg |

Without all four, the script says the dmg is not notarised: macOS blocks a downloaded copy, so hand it out for testing only. Before the long build the script signs a throwaway program and, with all four set, asks Apple for your notary history, and stops if either fails. A notarised build is then checked with `codesign`, `stapler` and `spctl`, app and dmg. Sign from a terminal at the Mac; over SSH the login keychain is locked (`errSecInternalComponent`). `Entitlements.plist` lets Node and the engine compile JavaScript and use loopback under the hardened runtime. `ChromeEntitlements.plist` is for the headless browser.

## Checksums

Each build writes `SHA256SUMS-<os>-<arch>.txt` beside its packages in `apps/desktop/dist/`: `linux-x86_64`, `windows-x86_64`, `macos-aarch64` or `macos-x86_64`. Publish the lists with the packages. To check a download, keep it and its list in one folder:

```sh
sha256sum -c --ignore-missing SHA256SUMS-linux-x86_64.txt    # Linux
shasum -a 256 -c SHA256SUMS-macos-aarch64.txt                # macOS
```

```powershell
Get-FileHash .\OpenCutRoom_*-setup.exe -Algorithm SHA256      # compare with SHA256SUMS-windows-x86_64.txt
```

A matching checksum shows the file is the one the list names, whole. It is not a signature: it says nothing about who made it.

The per-system checks before a release are in [`docs/release/desktop_checklist.md`](../../docs/release/desktop_checklist.md).

## Install and run

Linux:

```sh
sudo apt install ./OpenCutRoom_*_amd64.deb
```

The `.deb` pulls in ffmpeg, GStreamer and the other libraries it needs, and installs an AppArmor profile that lets the bundled headless browser use its sandbox on Ubuntu 24.04 and later. The AppImage can't install that profile and uses the system's ffmpeg. On a system that restricts user namespaces, captions and motion graphics fail to render in the AppImage; use the `.deb` there.

Windows: run the installer. It installs for the current user and downloads Microsoft's WebView2 runtime if the computer lacks it. ffmpeg is included.

macOS 13.5 or later: open the dmg and drag the app to Applications. With an ad hoc signature, macOS blocks the first start until you allow the app under System Settings, Privacy & Security.

The assistant needs a sign-in, an API key or a local model, set in Settings. Claude is the one your terminal uses (`~/.claude`, or your own `CLAUDE_CONFIG_DIR`): signed in there, you are signed in here, and signing out in the app signs out the terminal too. (0.1.1 kept a sign-in of its own in `claude/` in the data folder; that folder is no longer used and can be deleted.) Claude Code itself is not bundled: install it, and the app finds it on your `PATH` or in the usual user folders.

## Where things are

| What | Linux | Windows | macOS |
| --- | --- | --- | --- |
| Database, projects, renders, assistant home | `~/.local/share/org.opencutroom.desktop/` | `%APPDATA%\org.opencutroom.desktop\` | `~/Library/Application Support/org.opencutroom.desktop/` |
| Logs (one file a day, seven kept) | `logs/` in the data folder | `%LOCALAPPDATA%\org.opencutroom.desktop\logs\` | `~/Library/Logs/org.opencutroom.desktop/` |
| Finished films | `~/Videos/OpenCutRoom/` | `%USERPROFILE%\Videos\OpenCutRoom\` | `~/Movies/OpenCutRoom/` |

Final Cut handoff folders go in `handoff` under the data folder.

On Linux and macOS only you can open the data folder (mode 0700): it holds the keys of your services. The app sets this at each start.

The file browser shows your Videos (macOS: Movies), Pictures, Desktop and Downloads folders, read-only, not your whole home folder. To change that, choose "Edit media folders" in the menu, edit the list (one folder a line, for example an external drive) and start the app again.

## Settings from the environment

Suite addresses and keys are set in the app's Settings. The variables of the web build also work as first values, for example `CUTROOM_OPENPROCESSOR_URL`, `CUTROOM_HEARTH_URL` and `CUTROOM_TRANSCRIBE_URL`. `CUTROOM_DATA`, `CUTROOM_FILMS_DIR`, `CUTROOM_EXPORTS_DIR` and `CUTROOM_MEDIA_ROOTS` move the folders above. `RUST_LOG` sets the log level.

Quit from the menu (or close the window): the app stops the engine and the assistant host before it exits. They also end with it if it crashes: on Windows through a job object, on Linux and macOS through a small watcher on the app's process group (not when the app is started from a terminal, where Ctrl+C reaches them anyway).

## How it fits together

| File in `src-tauri/src/` | Does |
| --- | --- |
| `main.rs` | finds the bundled files, restarts itself once with the environment its children need, passes transcription calls to `cutroom` |
| `platform.rs` | everything that differs between Linux, macOS and Windows |
| `app.rs`, `lifecycle.rs` | the Tauri app; an exit waits for the server to stop |
| `server.rs`, `net.rs` | `cutroom_server::serve` on loopback with a random token |
| `window.rs`, `navigation.rs`, `downloads.rs`, `menu.rs` | the window: only the app's own pages, other links in the system browser, saves into Downloads |
| `settings.rs`, `layout.rs`, `env.rs`, `logging.rs` | configuration and media folders, bundled paths, child environment, log files and panics |

The window loads the server's page like any browser would and gets no Tauri API.

The crate is not a member of the root workspace, so its checks name it: `cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml`, and the same for `clippy` and `fmt`.
