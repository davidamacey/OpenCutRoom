//! Where the bundled programs and files are.

use std::path::{Path, PathBuf};

use crate::platform::Os;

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
    /// The files the app cannot start without.
    required: Vec<PathBuf>,
}

impl Layout {
    /// The layout for a program in `exe_dir` whose resources are in `resources`.
    #[must_use]
    pub fn new(exe_dir: &Path, resources: &Path, os: Os) -> Self {
        let bin_dir = if os.programs_beside_app() { exe_dir.to_path_buf() } else { resources.join("bin") };
        let page = resources.join("page");
        let scarlet = resources.join("scarlet");
        let mcp = resources.join("mcp").join("dist").join("index.js");
        let chrome = resources.join(os.browser_folder()).join(os.program("chrome-headless-shell"));
        let required = os
            .programs()
            .iter()
            .map(|name| bin_dir.join(os.program(name)))
            .chain([
                chrome.clone(),
                mcp.clone(),
                // The helper the MCP server writes the assistant's files through.
                mcp.with_file_name(os.program("scarlet-artifacts")),
                page.join("index.html"),
                scarlet.join("apps").join("agent").join("dist").join("cli.js"),
            ])
            .collect();
        Self {
            engine: bin_dir.join(os.program("scarlet-engine")),
            node: bin_dir.join(os.program("cutroom-node")),
            cutroom: bin_dir.join(os.program("cutroom")),
            skills: resources.join("skills"),
            sample: scarlet.join("samples").join("first-project"),
            page,
            mcp,
            chrome,
            scarlet,
            bin_dir,
            required,
        }
    }

    /// Required files that are absent or empty (a placeholder from a build without them).
    #[must_use]
    pub fn missing(&self) -> Vec<PathBuf> {
        self.required
            .iter()
            .filter(|path| !path.metadata().is_ok_and(|m| m.is_file() && m.len() > 0))
            .cloned()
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
    fn windows_keeps_exe_programs_and_resources_in_the_install_folder() {
        let dir = Path::new("app");
        let windows = Layout::new(dir, dir, Os::Windows);
        assert_eq!(windows.engine, dir.join("scarlet-engine.exe"));
        assert_eq!(windows.node, dir.join("cutroom-node.exe"));
        assert_eq!(windows.cutroom, dir.join("cutroom.exe"));
        assert_eq!(windows.chrome, dir.join("chrome-headless-shell").join("chrome-headless-shell.exe"));
        assert_eq!(windows.page, dir.join("page"));
    }

    #[test]
    fn placeholders_and_absent_files_count_as_missing() {
        for os in [Os::Linux, Os::Mac, Os::Windows] {
            let root = std::env::temp_dir().join(format!("opencutroom-layout-{os:?}-{}", std::process::id()));
            let layout = Layout::new(&root.join("app"), &root, os);
            let programs: Vec<PathBuf> =
                os.programs().iter().map(|name| layout.bin_dir.join(os.program(name))).collect();
            let files = [
                layout.chrome.clone(),
                layout.mcp.clone(),
                root.join("mcp").join("dist").join(os.program("scarlet-artifacts")),
                layout.page.join("index.html"),
                layout.scarlet.join("apps").join("agent").join("dist").join("cli.js"),
            ];
            let all: Vec<&PathBuf> = programs.iter().chain(&files).collect();
            assert_eq!(layout.missing().len(), all.len(), "{os:?} {:?}", layout.missing());
            for file in &all {
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                std::fs::write(file, b"x").unwrap();
            }
            assert!(layout.missing().is_empty(), "{:?}", layout.missing());
            std::fs::write(&layout.engine, b"").unwrap();
            assert_eq!(layout.missing(), vec![layout.engine.clone()]);
            std::fs::remove_dir_all(&root).unwrap();
        }
    }
}
