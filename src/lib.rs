//! Downloads video and audio with yt-dlp and FFmpeg.
//!
//! The engine knows nothing about its callers. It takes [`Options`], reports [`Event`]s
//! and returns the path of the finished file. Texts for people belong to the caller:
//! errors and stages have stable codes to translate.
mod download;
mod error;
mod ffmpeg;
mod info;
mod options;
mod process;
mod source;
pub mod timecode;
mod tools;

pub use download::{Event, Stage, download};
pub use error::Error;
pub use info::{Info, info};
pub use options::{Clip, Codec, Encoder, Format, Options};
pub use process::Stop;
pub use source::Source;
pub use tools::{ToolPaths, Tools, find_tool, update_yt_dlp};

/// Version of the JSON protocol spoken by `grab-engine.exe`.
pub const PROTOCOL: u32 = 1;
