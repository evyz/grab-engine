use crate::{Error, Source, Stop, process::*};
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Info {
    pub title: String,
    pub uploader: Option<String>,
    /// Seconds.
    pub duration: Option<f64>,
    /// Estimated size of the source in bytes.
    pub size: Option<f64>,
    /// Available resolutions by the short edge.
    pub heights: Vec<u64>,
    pub codecs: Vec<String>,
    pub thumbnail_url: Option<String>,
    /// Cover as an encoded image file. Its format may not match the one the site claims.
    #[serde(skip)]
    pub cover: Option<Vec<u8>>,
}

pub(crate) fn yt(path: &Path, deno: Option<&Path>) -> Command {
    let mut c = command(path);
    c.args([
        "--ignore-config",
        "--no-playlist",
        "--playlist-items",
        "1",
        "--encoding",
        "utf-8",
        "--no-color",
    ]);
    if let Some(d) = deno {
        c.arg("--js-runtimes").arg(format!("deno:{}", d.display()));
    }
    c
}

/// Reads metadata without downloading the media. Needs only yt-dlp.
pub fn info(yt_dlp: &Path, url: &str, cover: bool, stop: &Stop) -> Result<Info, Error> {
    Source::parse(url)?;
    let tmp = tempfile::tempdir()?;
    let deno: Option<PathBuf> = crate::find_tool("deno", Path::new(""));
    let mut c = yt(yt_dlp, deno.as_deref());
    c.args(["-j", "--skip-download"]);
    if cover {
        c.args(["--no-simulate", "--write-thumbnail", "-o", "cover.%(ext)s"])
            .current_dir(tmp.path());
    }
    let raw = run(c.args(["--", &Source::normalized(url)]), stop, |_| {})?;
    let v: Value = serde_json::from_str(&raw).map_err(|e| Error::Tool(e.to_string()))?;
    let mut info = parse(&v, url);
    if cover {
        info.cover = std::fs::read_dir(tmp.path())?
            .flatten()
            .find_map(|f| std::fs::read(f.path()).ok());
    }
    Ok(info)
}

fn parse(v: &Value, url: &str) -> Info {
    let mut heights = BTreeSet::new();
    let mut codecs = BTreeSet::new();
    for f in v["formats"].as_array().into_iter().flatten() {
        if let Some(h) = f["height"].as_u64() {
            heights.insert(h.min(f["width"].as_u64().unwrap_or(h)));
        }
        for k in ["vcodec", "acodec"] {
            if let Some(s) = f[k].as_str().filter(|s| *s != "none") {
                codecs.insert(s.split('.').next().unwrap_or(s).to_owned());
            }
        }
    }
    let text = |k: &str| v[k].as_str().map(str::to_owned);
    Info {
        title: text("title").unwrap_or_else(|| url.into()),
        uploader: text("uploader"),
        duration: v["duration"].as_f64(),
        size: v["filesize"].as_f64().or(v["filesize_approx"].as_f64()),
        heights: heights.into_iter().collect(),
        codecs: codecs.into_iter().collect(),
        thumbnail_url: text("thumbnail"),
        cover: None,
    }
}

#[test]
fn metadata() {
    let v = serde_json::json!({
        "title": "T", "duration": 12.5, "filesize_approx": 1000,
        "formats": [
            {"height": 1920, "width": 1080, "vcodec": "avc1.64", "acodec": "none"},
            {"height": 720, "vcodec": "vp9", "acodec": "mp4a.40.2"}
        ]
    });
    let i = parse(&v, "u");
    assert_eq!(i.heights, [720, 1080]);
    assert_eq!(i.codecs, ["avc1", "mp4a", "vp9"]);
    assert_eq!((i.duration, i.size), (Some(12.5), Some(1000.)));
    assert_eq!(parse(&Value::Null, "u").title, "u");
}
