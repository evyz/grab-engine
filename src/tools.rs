use crate::{Error, Stop, process::*};
use serde::{Deserialize, Serialize};
use std::{
    env,
    path::{Path, PathBuf},
};

/// Locations chosen by the user. Used only when the usual places have no such program.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ToolPaths {
    pub yt_dlp: PathBuf,
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Tools {
    pub yt_dlp: PathBuf,
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
    /// Optional, helps yt-dlp with YouTube.
    pub deno: Option<PathBuf>,
}
impl Tools {
    pub fn find(manual: &ToolPaths) -> Result<Self, Error> {
        let mut missing = vec![];
        let mut get = |name, path: &Path| {
            find_tool(name, path).unwrap_or_else(|| {
                missing.push(name);
                PathBuf::new()
            })
        };
        let tools = Self {
            yt_dlp: get("yt-dlp", &manual.yt_dlp),
            ffmpeg: get("ffmpeg", &manual.ffmpeg),
            ffprobe: get("ffprobe", &manual.ffprobe),
            deno: find_tool("deno", Path::new("")),
        };
        if missing.is_empty() {
            Ok(tools)
        } else {
            Err(Error::MissingTools(missing))
        }
    }
}

/// Looks next to the running program, on `PATH`, in `%LOCALAPPDATA%\MediaTools`, then at `manual`.
pub fn find_tool(name: &str, manual: &Path) -> Option<PathBuf> {
    let file = format!("{name}{}", env::consts::EXE_SUFFIX);
    let mut dirs = vec![];
    if let Some(dir) = env::current_exe()
        .ok()
        .and_then(|p| Some(p.parent()?.to_owned()))
    {
        dirs.push(dir)
    }
    dirs.extend(
        env::split_paths(&env::var_os("PATH").unwrap_or_default()).filter(|p| p.is_absolute()),
    );
    if let Some(p) = dirs::data_local_dir() {
        dirs.push(p.join("MediaTools"))
    }
    dirs.into_iter()
        .map(|p| p.join(&file))
        .chain([manual.to_owned()])
        .find(|p| p.is_file())
}

/// Runs the updater built into yt-dlp and returns its last message.
pub fn update_yt_dlp(yt_dlp: &Path, stop: &Stop) -> Result<String, Error> {
    run(command(yt_dlp).arg("-U"), stop, |_| {})
}
