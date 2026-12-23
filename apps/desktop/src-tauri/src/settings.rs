//! The values the desktop app gives `cutroom`'s configuration, in place of the container's environment.
//!
//! Three layers, first match wins: what the app decides (bundled files, the access token), then the user's own
//! environment (suite addresses and keys, another data folder), then desktop defaults.

use std::path::{Path, PathBuf};

use crate::layout::{Layout, Os};

/// The user's folders the app works with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folders {
    /// Database, engine library, assistant home.
    pub data: PathBuf,
    /// Finished films.
    pub films: PathBuf,
    /// Folders the file browser may show.
    pub media: Vec<PathBuf>,
}

impl Folders {
    /// Desktop defaults. `env` supplies `CUTROOM_DATA` when the user set it; `exists` drops absent media folders.
    #[must_use]
    pub fn new(
        os: Os,
        home: &Path,
        data: &Path,
        videos: &Path,
        env: impl Fn(&str) -> Option<String>,
        exists: impl Fn(&Path) -> bool,
    ) -> Self {
        let removable: &[&str] = match os {
            Os::Linux => &["/media", "/mnt"],
            Os::Mac => &["/Volumes"],
        };
        Self {
            data: env("CUTROOM_DATA").map_or_else(|| data.to_path_buf(), PathBuf::from),
            films: videos.join("OpenCutRoom"),
            media: std::iter::once(home.to_path_buf())
                .chain(removable.iter().map(PathBuf::from))
                .filter(|folder| exists(folder))
                .collect(),
        }
    }
}

/// The value of configuration variable `key`, or `None`.
#[must_use]
pub fn value(
    key: &str,
    layout: &Layout,
    folders: &Folders,
    token: &str,
    env: impl Fn(&str) -> Option<String>,
) -> Option<String> {
    let path = |p: &Path| Some(p.to_string_lossy().into_owned());
    match key {
        "CUTROOM_ACCESS_TOKEN" => Some(token.to_owned()),
        // The token replaces the password; an exported web password must not apply here.
        "CUTROOM_PASSWORD" => Some(String::new()),
        "CUTROOM_DATA" => path(&folders.data),
        "CUTROOM_STATIC" => path(&layout.page),
        "CUTROOM_SCARLET" => path(&layout.scarlet),
        "CUTROOM_NODE" => path(&layout.node),
        "CUTROOM_ENGINE_BIN" => path(&layout.engine),
        "CUTROOM_MCP" => path(&layout.mcp),
        "CUTROOM_SKILLS" => path(&layout.skills),
        "SCARLET_SAMPLE_DIR" => path(&layout.sample),
        // Never the home of a Scarlet installed beside us.
        "SCARLET_HOME" => path(&folders.data.join("agent")),
        _ => env(key).or_else(|| match key {
            "CUTROOM_ENGINE_PORT" => Some("0".to_owned()),
            "CUTROOM_MEDIA_ROOTS" => {
                Some(folders.media.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join(","))
            }
            "CUTROOM_FILMS_DIR" => path(&folders.films),
            "CUTROOM_EXPORTS_DIR" => path(&folders.films.join("handoff")),
            _ => None,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> Layout {
        Layout::new(Path::new("/usr/bin"), Path::new("/res"), Os::Linux)
    }

    fn folders(env: impl Fn(&str) -> Option<String>) -> Folders {
        Folders::new(Os::Linux, Path::new("/h"), Path::new("/h/data"), Path::new("/h/Videos"), env, |p| {
            p != Path::new("/mnt")
        })
    }

    #[test]
    fn folders_keep_films_out_of_photo_folders_and_skip_absent_media() {
        let f = folders(|_| None);
        assert_eq!(f.data, Path::new("/h/data"));
        assert_eq!(f.films, Path::new("/h/Videos/OpenCutRoom"));
        assert_eq!(f.media, vec![PathBuf::from("/h"), PathBuf::from("/media")]);
        assert_eq!(folders(|k| (k == "CUTROOM_DATA").then(|| "/big/disk".into())).data, Path::new("/big/disk"));
    }

    #[test]
    fn the_apps_own_values_beat_the_environment_and_defaults_do_not() {
        let env = |k: &str| match k {
            "CUTROOM_PASSWORD" => Some("short".to_owned()),
            "CUTROOM_STATIC" | "SCARLET_HOME" => Some("/elsewhere".to_owned()),
            "CUTROOM_FILMS_DIR" => Some("/my/films".to_owned()),
            "CUTROOM_HEARTH_URL" => Some("http://hearth.test".to_owned()),
            _ => None,
        };
        let f = folders(env);
        let get = |k: &str| value(k, &layout(), &f, "tok", env);
        assert_eq!(get("CUTROOM_ACCESS_TOKEN").as_deref(), Some("tok"));
        assert_eq!(get("CUTROOM_PASSWORD").as_deref(), Some(""), "a web password must not apply to the desktop app");
        assert_eq!(get("CUTROOM_STATIC").as_deref(), Some("/res/page"));
        assert_eq!(get("SCARLET_HOME").as_deref(), Some("/h/data/agent"));
        assert_eq!(get("CUTROOM_ENGINE_BIN").as_deref(), Some("/res/bin/scarlet-engine"));
        assert_eq!(get("CUTROOM_NODE").as_deref(), Some("/res/bin/cutroom-node"));
        assert_eq!(get("CUTROOM_SCARLET").as_deref(), Some("/res/scarlet"));
        assert_eq!(get("CUTROOM_MCP").as_deref(), Some("/res/mcp/dist/index.js"));
        assert_eq!(get("CUTROOM_FILMS_DIR").as_deref(), Some("/my/films"));
        assert_eq!(get("CUTROOM_EXPORTS_DIR").as_deref(), Some("/h/Videos/OpenCutRoom/handoff"));
        assert_eq!(get("CUTROOM_ENGINE_PORT").as_deref(), Some("0"));
        assert_eq!(get("CUTROOM_MEDIA_ROOTS").as_deref(), Some("/h,/media"));
        assert_eq!(get("CUTROOM_HEARTH_URL").as_deref(), Some("http://hearth.test"));
        assert_eq!(get("CUTROOM_LOCAL_MODEL_URL"), None);
    }
}
