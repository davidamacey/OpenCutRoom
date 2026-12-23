//! Tauri's build step. It refuses to run when a bundled file is missing, so absent sidecars and resources get
//! placeholders: the code can then be checked without building Scarlet. `scripts/build_desktop.sh` puts the real files
//! there and verifies them before packaging; at start the app rejects an empty one.

use std::fs;
use std::io;
use std::path::Path;

const RESOURCES: [&str; 7] = ["bin", "page", "scarlet", "mcp", "skills", "licenses", "chrome-headless-shell"];
const MAC_RUNTIMES: [&str; 2] = ["bin/uhm-runtime", "bin/speaker-runtime"];
const MAC_SIDECARS: [&str; 6] = ["scarlet-engine", "cutroom-node", "cutroom", "ffmpeg", "ffprobe", "whisper-cli"];

fn placeholder_folder(folder: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    if fs::read_dir(folder)?.next().is_none() {
        fs::write(folder.join("PLACEHOLDER.txt"), "scripts/build_desktop.sh fills this folder.\n")?;
    }
    Ok(())
}

fn placeholders() -> io::Result<()> {
    let target = std::env::var("TARGET").unwrap_or_default();
    let resources = Path::new("resources");
    for name in RESOURCES {
        placeholder_folder(&resources.join(name))?;
    }
    if target.ends_with("-apple-darwin") {
        for name in MAC_RUNTIMES {
            placeholder_folder(&resources.join(name))?;
        }
        fs::create_dir_all("binaries")?;
        for name in MAC_SIDECARS {
            let sidecar = Path::new("binaries").join(format!("{name}-{target}"));
            if !sidecar.exists() {
                fs::write(sidecar, b"")?;
            }
        }
    }
    Ok(())
}

fn main() {
    if let Err(error) = placeholders() {
        println!("cargo:warning=could not write placeholders: {error}");
    }
    tauri_build::build();
}
