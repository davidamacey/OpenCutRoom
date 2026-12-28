//! The mask videos already made, under the data folder, each named by what was asked: the file as it is, the model, the
//! range and the prompts. Asking the same again costs nothing.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{FollowRequest, MaskError};

/// How much is kept: the oldest go first.
const MOST: usize = 64;
const MOST_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// What is written beside a kept mask video.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(super) struct Record {
    pub(super) start_us: u64,
    pub(super) frames: u64,
    /// The media item it became, by project.
    #[serde(default)]
    pub(super) media: BTreeMap<String, String>,
}

/// The name of one asking.
pub(super) fn key(source_key: &str, model: &str, request: &FollowRequest) -> Result<String, MaskError> {
    let asked = serde_json::to_vec(&(source_key, model, request)).map_err(std::io::Error::other)?;
    Ok(Sha256::digest(asked).iter().fold(String::new(), |mut name, byte| {
        // Writing to a String cannot fail.
        let _ = write!(name, "{byte:02x}");
        name
    }))
}

fn folder(data_dir: &Path) -> PathBuf {
    data_dir.join("masks")
}

pub(super) fn video(data_dir: &Path, key: &str) -> PathBuf {
    folder(data_dir).join(format!("{key}.mov"))
}

fn record(data_dir: &Path, key: &str) -> PathBuf {
    folder(data_dir).join(format!("{key}.json"))
}

/// What is kept of this asking, when its video is there too.
pub(super) async fn look(data_dir: &Path, key: &str) -> Option<Record> {
    let text = tokio::fs::read(record(data_dir, key)).await.ok()?;
    let kept = serde_json::from_slice(&text).ok()?;
    tokio::fs::try_exists(video(data_dir, key)).await.is_ok_and(|there| there).then_some(kept)
}

pub(super) async fn write(data_dir: &Path, key: &str, kept: &Record) -> Result<(), MaskError> {
    let text = serde_json::to_vec(kept).map_err(std::io::Error::other)?;
    let part = record(data_dir, key).with_extension("part");
    tokio::fs::write(&part, text).await?;
    tokio::fs::rename(part, record(data_dir, key)).await?;
    Ok(())
}

/// Moves a finished video in and records it. The record comes last, so half of one is never taken for kept.
pub(super) async fn put(data_dir: &Path, key: &str, finished: &Path, kept: &Record) -> Result<PathBuf, MaskError> {
    tokio::fs::create_dir_all(folder(data_dir)).await?;
    prune(data_dir).await?;
    tokio::fs::rename(finished, video(data_dir, key)).await?;
    write(data_dir, key, kept).await?;
    Ok(video(data_dir, key))
}

/// Makes room for one more.
async fn prune(data_dir: &Path) -> Result<(), MaskError> {
    let mut entries = tokio::fs::read_dir(folder(data_dir)).await?;
    let mut videos = Vec::new();
    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "mov") {
            let found = entry.metadata().await?;
            videos.push((found.modified().unwrap_or(SystemTime::UNIX_EPOCH), found.len(), path));
        }
    }
    videos.sort_by_key(|video| std::cmp::Reverse(video.0));
    let mut bytes = 0;
    for (number, (_, size, path)) in videos.into_iter().enumerate() {
        bytes += size;
        if number + 1 >= MOST || bytes > MOST_BYTES {
            tokio::fs::remove_file(path.with_extension("json")).await.ok();
            tokio::fs::remove_file(path).await?;
        }
    }
    Ok(())
}
