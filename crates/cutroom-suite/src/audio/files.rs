//! Files on their way to and from the engine: sound goes in through the shared folder and is removed when its guard is
//! dropped; a file the engine makes comes back in chunks and is checked against the size and hash it names.

use std::fmt::Write as _;
use std::path::Path;

use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

use super::EngineError;
use super::config::Share;
use super::proto::{Source, source};

/// The largest file taken from the engine (a WAV of a few hours).
const MAX_FILE: u64 = 4 * 1024 * 1024 * 1024;

/// A file in the shared folder. It is removed when this is dropped.
#[derive(Debug)]
pub(super) struct SharedFile {
    file: tempfile::TempPath,
    /// Where the engine reads it.
    pub(super) source: Source,
}

impl SharedFile {
    pub(super) fn path(&self) -> &Path {
        &self.file
    }
}

impl Share {
    /// A new empty `.wav` in the folder. `reduced_to_hz` is the rate a copy was cut down to; 0 for the original's own.
    pub(super) async fn file(&self, reduced_to_hz: u32) -> Result<SharedFile, EngineError> {
        tokio::fs::create_dir_all(&self.local).await?;
        let file = tempfile::Builder::new().suffix(".wav").tempfile_in(&self.local)?.into_temp_path();
        // The engine runs as another user and only reads.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            tokio::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).await?;
        }
        let name = file.file_name().and_then(|name| name.to_str()).unwrap_or_default();
        let path = format!("{}/{name}", self.engine.trim_end_matches('/'));
        let source = Source { location: Some(source::Location::ScratchPath(path)), reduced_to_hz };
        Ok(SharedFile { file, source })
    }

    /// A copy of `input` in the folder.
    pub(super) async fn copy(&self, input: &Path, reduced_to_hz: u32) -> Result<SharedFile, EngineError> {
        let shared = self.file(reduced_to_hz).await?;
        let mut from = tokio::fs::File::open(input).await?;
        // Not `fs::copy`, which would also copy a mode the engine cannot read.
        let mut to = tokio::fs::OpenOptions::new().write(true).open(shared.path()).await?;
        tokio::io::copy(&mut from, &mut to).await?;
        to.flush().await?;
        Ok(shared)
    }
}

/// One file being received.
pub(super) struct Incoming {
    file: tokio::fs::File,
    hash: Sha256,
    written: u64,
    done: bool,
}

impl Incoming {
    pub(super) async fn create(path: &Path) -> Result<Self, EngineError> {
        Ok(Self { file: tokio::fs::File::create(path).await?, hash: Sha256::new(), written: 0, done: false })
    }

    /// Takes the next bytes; the last chunk carries the totals.
    pub(super) async fn take(&mut self, data: &[u8], last: bool, bytes: u64, sha256: &str) -> Result<(), EngineError> {
        self.written += data.len() as u64;
        if self.done || self.written > MAX_FILE {
            return Err(EngineError::failed("it sent more data than announced."));
        }
        self.hash.update(data);
        self.file.write_all(data).await?;
        if last {
            self.file.flush().await?;
            let hash = self.hash.clone().finalize().iter().fold(String::with_capacity(64), |mut hex, byte| {
                // Writing to a String cannot fail.
                let _ = write!(hex, "{byte:02x}");
                hex
            });
            if bytes != self.written || !sha256.eq_ignore_ascii_case(&hash) {
                return Err(EngineError::failed("the file arrived damaged."));
            }
            self.done = true;
        }
        Ok(())
    }

    pub(super) fn finished(&self) -> Result<(), EngineError> {
        if self.done { Ok(()) } else { Err(EngineError::failed("it stopped before the file was complete.")) }
    }
}
