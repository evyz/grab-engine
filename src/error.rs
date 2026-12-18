use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The JSON request could not be read.
    InvalidRequest(String),
    UnsupportedUrl,
    MissingFolder,
    InvalidTime,
    /// The clip is empty or ends after the video.
    InvalidRange,
    /// The container cannot hold the chosen codec.
    IncompatibleCodec,
    /// Names of the programs that were not found.
    MissingTools(Vec<&'static str>),
    /// Only re-encoding can produce the file, and `allow_convert` is off.
    ConversionRequired,
    NoAudio,
    NoVideo,
    /// yt-dlp finished without reporting a file.
    NoOutput,
    Cancelled,
    /// Last message of yt-dlp or FFmpeg.
    Tool(String),
    Io(String),
}

impl Error {
    /// Stable identifier for translation and for other programs.
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidRequest(_) => "invalid_request",
            Self::UnsupportedUrl => "unsupported_url",
            Self::MissingFolder => "missing_folder",
            Self::InvalidTime => "invalid_time",
            Self::InvalidRange => "invalid_range",
            Self::IncompatibleCodec => "incompatible_codec",
            Self::MissingTools(_) => "missing_tools",
            Self::ConversionRequired => "conversion_required",
            Self::NoAudio => "no_audio",
            Self::NoVideo => "no_video",
            Self::NoOutput => "no_output",
            Self::Cancelled => "cancelled",
            Self::Tool(_) => "tool_failed",
            Self::Io(_) => "io",
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::InvalidRequest(e) => write!(f, "Invalid request: {e}"),
            Self::UnsupportedUrl => f.write_str("Unsupported link"),
            Self::MissingFolder => f.write_str("The output folder must be an absolute path"),
            Self::InvalidTime => f.write_str("Time must look like HH:MM:SS"),
            Self::InvalidRange => f.write_str("The clip is empty or ends after the video"),
            Self::IncompatibleCodec => f.write_str("WebM needs VP9, AV1 or auto"),
            Self::MissingTools(names) => write!(f, "Not found: {}", names.join(", ")),
            Self::ConversionRequired => f.write_str("No compatible stream without conversion"),
            Self::NoAudio => f.write_str("No audio stream"),
            Self::NoVideo => f.write_str("No video stream"),
            Self::NoOutput => f.write_str("yt-dlp returned no file path"),
            Self::Cancelled => f.write_str("Cancelled"),
            Self::Tool(e) | Self::Io(e) => f.write_str(e),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e.to_string())
    }
}
