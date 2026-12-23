//! Where the bundled programs and files are. Linux keeps every program in the resource folder, as Scarlet's `.deb`
//! does, so nothing generic lands in `/usr/bin`; macOS has them beside the app's program, where Tauri signs them.

use std::path::{Path, PathBuf};

/// The two systems the app is built for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    /// Linux (deb, AppImage).
    Linux,
    /// macOS (.app, dmg).
    Mac,
}

/// The bundled files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    /// Folder of the bundled programs.
    pub bin_dir: PathBuf,
    /// Scarlet's engine as one program.
    pub engine: PathBuf,
    /// Node, for the assistant host and `cutroom-mcp`.
    pub node: PathBuf,
    /// The `cutroom` command, for `transcribe`.
    pub cutroom: PathBuf,
    /// The built Svelte page.
    pub page: PathBuf,
    /// The parts of the Scarlet tree used at run time: assistant host, stock skills, sample.
    pub scarlet: PathBuf,
    /// `cutroom-mcp`'s bundled entry.
    pub mcp: PathBuf,
    /// Our skills.
    pub skills: PathBuf,
    /// Scarlet's sample project.
    pub sample: PathBuf,
    /// The headless browser that renders captions and motion graphics.
    pub chrome: PathBuf,
}

impl Layout {
    /// The layout for a program in `exe_dir` whose resources are in `resources`.
    #[must_use]
    pub fn new(exe_dir: &Path, resources: &Path, os: Os) -> Self {
        let (bin_dir, browser) = match os {
            Os::Linux => (resources.join("bin"), "chrome-headless-shell"),
            // Signing treats a folder named after its program as a bundle of its own, hence the other name.
            Os::Mac => (exe_dir.to_path_buf(), "browser"),
        };
        let scarlet = resources.join("scarlet");
        Self {
            engine: bin_dir.join("scarlet-engine"),
            node: bin_dir.join("cutroom-node"),
            cutroom: bin_dir.join("cutroom"),
            page: resources.join("page"),
            mcp: resources.join("mcp/dist/index.js"),
            skills: resources.join("skills"),
            sample: scarlet.join("samples/first-project"),
            chrome: resources.join(browser).join("chrome-headless-shell"),
            scarlet,
            bin_dir,
        }
    }

    /// Files the app cannot start without that are absent or empty (a placeholder from a build without sidecars).
    #[must_use]
    pub fn missing(&self) -> Vec<PathBuf> {
        [
            self.engine.clone(),
            self.node.clone(),
            self.mcp.clone(),
            self.page.join("index.html"),
            self.scarlet.join("apps/agent/dist/cli.js"),
        ]
        .into_iter()
        .filter(|path| !path.metadata().is_ok_and(|m| m.is_file() && m.len() > 0))
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_keeps_programs_in_the_resources_and_mac_beside_the_app() {
        let linux = Layout::new(Path::new("/usr/bin"), Path::new("/usr/lib/OpenCutRoom"), Os::Linux);
        assert_eq!(linux.engine, Path::new("/usr/lib/OpenCutRoom/bin/scarlet-engine"));
        assert_eq!(linux.node, Path::new("/usr/lib/OpenCutRoom/bin/cutroom-node"));
        assert_eq!(linux.chrome, Path::new("/usr/lib/OpenCutRoom/chrome-headless-shell/chrome-headless-shell"));
        assert_eq!(linux.mcp, Path::new("/usr/lib/OpenCutRoom/mcp/dist/index.js"));
        assert_eq!(linux.sample, Path::new("/usr/lib/OpenCutRoom/scarlet/samples/first-project"));
        let mac = Layout::new(Path::new("/A.app/Contents/MacOS"), Path::new("/A.app/Contents/Resources"), Os::Mac);
        assert_eq!(mac.engine, Path::new("/A.app/Contents/MacOS/scarlet-engine"));
        assert_eq!(mac.cutroom, Path::new("/A.app/Contents/MacOS/cutroom"));
        assert_eq!(mac.chrome, Path::new("/A.app/Contents/Resources/browser/chrome-headless-shell"));
        assert_eq!(mac.page, Path::new("/A.app/Contents/Resources/page"));
    }

    #[test]
    fn placeholders_and_absent_files_count_as_missing() {
        let root = std::env::temp_dir().join(format!("opencutroom-layout-{}", std::process::id()));
        let layout = Layout::new(&root, &root, Os::Linux);
        let required = [&layout.engine, &layout.node, &layout.mcp, &layout.page.join("index.html")];
        assert_eq!(layout.missing().len(), required.len() + 1);
        for file in required.iter().copied().chain([&layout.scarlet.join("apps/agent/dist/cli.js")]) {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, b"x").unwrap();
        }
        assert!(layout.missing().is_empty(), "{:?}", layout.missing());
        std::fs::write(&layout.engine, b"").unwrap();
        assert_eq!(layout.missing(), vec![layout.engine.clone()]);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
