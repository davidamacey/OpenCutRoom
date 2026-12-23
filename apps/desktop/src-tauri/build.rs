//! Tauri's build step. It refuses to run when a bundled file is missing, so absent sidecars and resources get
//! placeholders: the code can then be checked without building Scarlet. `scripts/build_desktop.sh` (Windows:
//! `build_desktop.ps1`) puts the real files there and verifies them before packaging; at start the app rejects an empty
//! one. Which of these a system needs is in its `tauri.<system>.conf.json`.

use std::fs;
use std::io;
use std::path::Path;

const RESOURCES: [&str; 7] = ["bin", "page", "scarlet", "mcp", "skills", "licenses", "chrome-headless-shell"];
/// Folders the engine looks for beside itself, where the programs are Tauri sidecars.
const RUNTIMES: [&str; 2] = ["bin/uhm-runtime", "bin/speaker-runtime"];
/// The GPU builds only Windows has; empty when they were not built.
const WINDOWS_RUNTIMES: [&str; 2] = ["bin/whisper-gpu", "bin/speaker-gpu"];
const SIDECARS: [&str; 8] =
    ["scarlet-engine", "scarlet-net", "scarlet-frames", "cutroom-node", "cutroom", "ffmpeg", "ffprobe", "whisper-cli"];

fn placeholder_folder(folder: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    if fs::read_dir(folder)?.next().is_none() {
        fs::write(folder.join("PLACEHOLDER.txt"), "The build script fills this folder.\n")?;
    }
    Ok(())
}

fn placeholders() -> io::Result<()> {
    let target = std::env::var("TARGET").unwrap_or_default();
    let system = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let resources = Path::new("resources");
    for name in RESOURCES {
        placeholder_folder(&resources.join(name))?;
    }
    // Linux keeps every program in the resources (`resources/bin`).
    if system != "macos" && system != "windows" {
        return Ok(());
    }
    let windows = system == "windows";
    for name in RUNTIMES.iter().chain(WINDOWS_RUNTIMES.iter().filter(|_| windows)) {
        placeholder_folder(&resources.join(name))?;
    }
    let suffix = if windows { ".exe" } else { "" };
    fs::create_dir_all("binaries")?;
    for name in SIDECARS {
        let sidecar = Path::new("binaries").join(format!("{name}-{target}{suffix}"));
        if !sidecar.exists() {
            fs::write(sidecar, b"")?;
        }
    }
    Ok(())
}

fn main() {
    if let Err(error) = placeholders() {
        println!("cargo:warning=could not write placeholders: {error}");
    }
    let system = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let abi = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if system == "windows" && abi == "msvc" {
        windows_with_manifest_everywhere();
    } else {
        tauri_build::build();
    }
}

/// wry needs Common Controls v6, which an application manifest selects, and `tauri_build` embeds one in the app only:
/// every test program then fails to start with `0xc0000139`. So the linker embeds it in all of them instead.
fn windows_with_manifest_everywhere() {
    let folder = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
    let manifest = Path::new(&folder).join("windows-app.manifest");
    println!("cargo:rerun-if-changed={}", manifest.display());
    println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg=/MANIFESTINPUT:{}", manifest.display());
    let windows = tauri_build::WindowsAttributes::new_without_app_manifest();
    if let Err(error) = tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows)) {
        println!("cargo:warning=tauri-build failed: {error:#}");
        std::process::exit(1);
    }
}
