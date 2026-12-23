# OpenCutRoom desktop

The same editor as the web app, in one window on your own computer. `cutroom`'s server runs inside the app on 127.0.0.1 behind a random access token, so there is no login page. Scarlet's engine, Node, the assistant host, `cutroom-mcp`, a headless browser for captions and graphics, and whisper.cpp ship with the app.

Linux (x86_64) is built as a `.deb` and an AppImage. macOS is built as a `.app` and a dmg, on a Mac.

## Build

```sh
scripts/build_desktop.sh           # the whole build
scripts/build_desktop.sh --stage   # only build and stage the bundled files, for `cargo check` or `tauri dev`
```

The script builds Scarlet's engine from the pinned tag, builds the page and `cutroom-mcp`, stages everything under `src-tauri/resources/` (and `src-tauri/binaries/` on macOS), then runs `tauri build`. The Rust output goes to `CARGO_TARGET_DIR`, by default `.claude/tmp/cargo-target/desktop` in the repo.

Needed on both systems: Rust, Node with npm, cmake, unzip and curl.

- Linux: Docker (the engine is built in `engine/prepare.sh`'s container), ffmpeg, and the [Tauri system libraries](https://v2.tauri.app/start/prerequisites/). A Vulkan SDK (`glslc`) or CUDA toolkit on the build machine adds GPU builds of whisper.cpp.
- macOS: the Xcode command line tools, pnpm, and Node 24 from nodejs.org. A Homebrew Node can't be turned into the engine's single file.

The packages are unsigned (ad hoc on macOS). Signing and notarising are a later step.

## Install and run

```sh
sudo apt install ./OpenCutRoom_*_amd64.deb
```

The `.deb` pulls in ffmpeg, GStreamer and the other libraries it needs, and installs an AppArmor profile that lets the bundled headless browser use its sandbox on Ubuntu 24.04 and later.

The AppImage can't install that profile and uses the system's ffmpeg. On a system that restricts user namespaces, captions and motion graphics fail to render in the AppImage; use the `.deb` there.

The assistant needs a sign-in, an API key or a local model, set in Settings. A Claude sign-in made in the app is kept in the app's data folder, apart from the one in your terminal. Claude Code itself is not bundled: install it, and the app finds it on your `PATH` or in the usual user folders.

## Where things are

| What | Linux | macOS |
| --- | --- | --- |
| Database, projects, renders, assistant home | `~/.local/share/org.opencutroom.desktop/` | `~/Library/Application Support/org.opencutroom.desktop/` |
| Finished films | `~/Videos/OpenCutRoom/` | `~/Movies/OpenCutRoom/` |
| Final Cut handoff folders | `handoff/` under the films folder | the same |

The file browser shows your home folder and removable drives, read-only.

## Settings from the environment

Suite addresses and keys are set in the app's Settings. The variables of the web build also work as first values, for example `CUTROOM_OPENPROCESSOR_URL`, `CUTROOM_HEARTH_URL` and `CUTROOM_TRANSCRIBE_URL`. `CUTROOM_DATA`, `CUTROOM_FILMS_DIR`, `CUTROOM_EXPORTS_DIR` and `CUTROOM_MEDIA_ROOTS` move the folders above. `RUST_LOG` sets the log level; the log goes to standard error.

Quit from the menu (or close the window): the app stops the engine and the assistant host before it exits.

## How it fits together

| File in `src-tauri/src/` | Does |
| --- | --- |
| `main.rs` | finds the bundled files, restarts itself once with the environment its children need |
| `app.rs`, `lifecycle.rs` | the Tauri app; an exit waits for the server to stop |
| `server.rs`, `net.rs` | `cutroom_server::serve` on loopback with a random token |
| `window.rs`, `navigation.rs`, `downloads.rs`, `menu.rs` | the window: only the app's own pages, other links in the system browser, saves into Downloads |
| `settings.rs`, `layout.rs`, `env.rs` | configuration, bundled paths, child environment |

The window loads the server's page like any browser would and gets no Tauri API.

The crate is not a member of the root workspace, so its checks name it: `cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml`, and the same for `clippy` and `fmt`.
