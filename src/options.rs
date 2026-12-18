use crate::{Error, Source, timecode};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    /// MP4 with H.264 and AAC up to 1080p, copied without re-encoding when possible.
    #[default]
    Premiere,
    Mp4,
    Mkv,
    Webm,
    Mp3,
    M4a,
    Wav,
}
impl Format {
    pub fn is_audio(self) -> bool {
        matches!(self, Self::Mp3 | Self::M4a | Self::Wav)
    }
    pub fn extension(self) -> &'static str {
        match self {
            Self::Premiere | Self::Mp4 => "mp4",
            Self::Mkv => "mkv",
            Self::Webm => "webm",
            Self::Mp3 => "mp3",
            Self::M4a => "m4a",
            Self::Wav => "wav",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Codec {
    #[default]
    Auto,
    H264,
    H265,
    Vp9,
    Av1,
}

/// Device that encodes H.264. Every choice falls back to the CPU.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Encoder {
    #[default]
    Auto,
    Nvidia,
    Intel,
    Amd,
    Cpu,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clip {
    /// `HH:MM:SS`
    pub start: String,
    /// `HH:MM:SS`
    pub end: String,
    /// Cut exactly at the given time by re-encoding instead of at a nearby keyframe.
    #[serde(default)]
    pub accurate: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Options {
    pub url: String,
    /// Absolute path. Created when missing.
    pub folder: PathBuf,
    pub format: Format,
    /// Limit for the short edge, 0 for the best available. Premiere always uses 1080.
    pub height: u32,
    /// Premiere always uses H.264.
    pub codec: Codec,
    /// Audio bitrate for MP3 and M4A, kbps.
    pub bitrate: u32,
    pub encoder: Encoder,
    /// Parallel fragments per download.
    pub segments: u8,
    pub clip: Option<Clip>,
    /// Lets the Premiere format re-encode when no compatible stream exists.
    pub allow_convert: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            url: String::new(),
            folder: PathBuf::new(),
            format: Format::Premiere,
            height: 1080,
            codec: Codec::Auto,
            bitrate: 192,
            encoder: Encoder::Auto,
            segments: 8,
            clip: None,
            allow_convert: false,
        }
    }
}
impl Options {
    pub(crate) fn premiere(&self) -> bool {
        self.format == Format::Premiere
    }
    pub(crate) fn limit(&self) -> u32 {
        if self.premiere() { 1080 } else { self.height }
    }
    pub(crate) fn target(&self) -> Codec {
        if self.premiere() {
            Codec::H264
        } else {
            self.codec
        }
    }
    /// Checks everything that is known before the download. Pass the duration if you have it.
    pub fn validate(&self, duration: Option<f64>) -> Result<(), Error> {
        Source::parse(&self.url)?;
        if !self.folder.is_absolute() {
            return Err(Error::MissingFolder);
        }
        if let Some(c) = &self.clip {
            timecode::range(&c.start, &c.end, duration)?;
        }
        if self.format == Format::Webm && matches!(self.codec, Codec::H264 | Codec::H265) {
            return Err(Error::IncompatibleCodec);
        }
        Ok(())
    }
}

#[test]
fn request_defaults() {
    let o: Options = serde_json::from_str(
        r#"{"url":"https://youtu.be/abc","format":"webm","codec":"h264","clip":{"start":"00:00:01","end":"00:00:03"}}"#,
    )
    .unwrap();
    assert_eq!((o.height, o.bitrate, o.segments), (1080, 192, 8));
    assert_eq!(o.validate(None), Err(Error::MissingFolder));
    let mut o = Options {
        folder: std::env::temp_dir(),
        ..o
    };
    assert_eq!(o.validate(None), Err(Error::IncompatibleCodec));
    o.format = Format::Mp4;
    assert_eq!(o.validate(Some(3.)), Ok(()));
    assert_eq!(o.validate(Some(2.)), Err(Error::InvalidRange));
    assert!(serde_json::from_str::<Options>(r#"{"hieght":720}"#).is_err());
}
