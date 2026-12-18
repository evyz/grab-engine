use crate::{
    Clip, Codec, Error, Format, Options, Source, Stop, Tools, ffmpeg, info, info::yt, process::*,
    timecode,
};
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "stage", rename_all = "snake_case")]
pub enum Stage {
    ReadingInfo,
    Downloading {
        speed: Option<String>,
        eta: Option<String>,
    },
    /// yt-dlp is merging or fixing streams.
    Processing,
    /// The source cannot send a part, so the whole video is downloaded first.
    FullDownload,
    Cutting,
    Converting {
        encoder: &'static str,
    },
    Remuxing,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    Title {
        title: String,
    },
    Stage {
        #[serde(flatten)]
        stage: Stage,
        /// From 0 to 1. Starts over for every stream and stage.
        progress: Option<f32>,
    },
}
impl Event {
    pub(crate) fn stage(stage: Stage, progress: Option<f32>) -> Self {
        Self::Stage { stage, progress }
    }
}

// Codec names differ by site: YouTube reports avc1/mp4a, TikTok reports h264/aac.
const PREMIERE: &str = "bv[vcodec~='^(avc|h264)']+ba[acodec~='^(mp4a|aac)']/b[vcodec~='^(avc|h264)'][acodec~='^(mp4a|aac)'][format_id!^=download]";
// Rank formats instead of filtering them. In yt-dlp "res" is the short edge, so 1080 also
// covers 1080x1920, and a native stream in the requested codec wins at equal resolution.
// "lang" stays first to keep the original audio track on dubbed videos.
fn sorting(o: &Options) -> String {
    let mut s = String::from("lang,res");
    if o.limit() > 0 {
        s += &format!(":{}", o.limit());
    }
    s += match o.target() {
        Codec::H264 => ",vcodec:h264",
        Codec::H265 => ",vcodec:h265",
        Codec::Vp9 => ",vcodec:vp9",
        Codec::Av1 => ",vcodec:av01",
        Codec::Auto => "",
    };
    s += match o.format {
        Format::Premiere | Format::Mp4 => ",acodec:aac",
        Format::Webm => ",acodec:opus",
        _ => "",
    };
    s
}
fn args(o: &Options) -> Vec<String> {
    let copy_only = o.premiere() && !o.allow_convert;
    let selector = if o.format.is_audio() {
        "ba/b".into()
    } else if copy_only {
        if matches!(Source::parse(&o.url), Ok(Source::Youtube)) {
            PREMIERE.into()
        } else {
            // Instagram and TikTok can return a single MP4 without codec hints.
            // Take it anyway, then verify the actual streams with FFprobe.
            format!("{PREMIERE}/b/bv+ba/bv")
        }
    } else {
        "bv+ba/b/bv".into()
    };
    let mut a = vec![
        "-f".into(),
        selector,
        "-N".into(),
        o.segments.clamp(1, 32).to_string(),
        "--merge-output-format".into(),
        if copy_only { "mp4" } else { "mkv" }.into(),
    ];
    if !o.format.is_audio() {
        a.extend(["-S".into(), sorting(o)]);
    }
    let mut suffix = String::new();
    if let Some(c) = &o.clip {
        a.extend([
            "--download-sections".into(),
            format!("*{}-{}", c.start, c.end),
        ]);
        if c.accurate {
            a.push("--force-keyframes-at-cuts".into());
        }
        suffix = clip_suffix(c);
    }
    a.extend(
        [
            "--windows-filenames",
            "-o",
            &format!("%(title).85s [%(id)s]{suffix}.%(ext)s"),
            "--newline",
            "--progress",
            "--no-simulate",
            "--progress-template",
            "download:DL|%(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s",
            "--progress-template",
            "postprocess:PP|%(progress.postprocessor)s",
            "--print",
            "after_move:FILE|%(filepath)s",
            "--",
            &Source::normalized(&o.url),
        ]
        .map(String::from),
    );
    a
}
fn clip_suffix(c: &Clip) -> String {
    format!(" [{}-{}]", c.start, c.end).replace(':', "-")
}
fn progress(s: &str) -> Option<Event> {
    if s.starts_with("PP|") || s.starts_with("[Merger]") {
        return Some(Event::stage(Stage::Processing, None));
    }
    let mut p = s.strip_prefix("DL|")?.split('|').map(str::trim);
    let value = p
        .next()?
        .trim_end_matches('%')
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite())
        .map(|v| (v / 100.).clamp(0., 1.));
    let known = |s: &str| (!matches!(s, "" | "NA" | "N/A")).then(|| s.to_owned());
    let (speed, eta) = (known(p.next()?), known(p.next()?));
    Some(Event::stage(Stage::Downloading { speed, eta }, value))
}
fn local_clip(
    o: &Options,
    clip: &Clip,
    ff: &Path,
    file: &Path,
    stop: &Stop,
) -> Result<PathBuf, Error> {
    let duration = timecode::range(&clip.start, &clip.end, None)?;
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    let dest = file.with_file_name(format!("{stem}{}.mkv", clip_suffix(clip)));
    let mut c = command(ff);
    c.args(["-v", "error", "-ss", &clip.start, "-i"])
        .arg(file)
        .args(["-t", &duration.to_string()]);
    if !clip.accurate {
        c.args(["-c", "copy"]);
    } else if o.format.is_audio() {
        c.args(["-vn", "-c:a", "flac"]);
    } else {
        c.args(["-c:v", "libx264"])
            .args(ffmpeg::quality("libx264"))
            .args(["-c:a", "aac", "-b:a", "192k"]);
    }
    run(c.arg(&dest), stop, |_| {})?;
    Ok(dest)
}
/// Downloads one link and returns the finished file. Existing files are never overwritten.
/// Blocks until the job ends. Set `stop` from another thread to cancel.
pub fn download(
    o: &Options,
    tools: &Tools,
    stop: &Stop,
    on: &dyn Fn(Event),
) -> Result<PathBuf, Error> {
    o.validate(None)?;
    on(Event::stage(Stage::ReadingInfo, None));
    let meta = info(&tools.yt_dlp, &o.url, false, stop)?;
    on(Event::Title { title: meta.title });
    o.validate(meta.duration)?;
    std::fs::create_dir_all(&o.folder)?;
    let tmp = tempfile::tempdir_in(&o.folder)?;
    let start = Stage::Downloading {
        speed: None,
        eta: None,
    };
    on(Event::stage(start, None));
    let fetch = |opts: &Options| -> Result<PathBuf, Error> {
        let mut input = None;
        run(
            yt(&tools.yt_dlp, tools.deno.as_deref())
                .current_dir(tmp.path())
                .arg("--ffmpeg-location")
                .arg(&tools.ffmpeg)
                .args(args(opts)),
            stop,
            |s| {
                if let Some(f) = s.strip_prefix("FILE|") {
                    input = Some(tmp.path().join(f))
                }
                if let Some(e) = progress(s) {
                    on(e);
                }
            },
        )
        .map_err(|e| match e {
            Error::Tool(m)
                if o.premiere()
                    && !o.allow_convert
                    && m.contains("Requested format is not available") =>
            {
                Error::ConversionRequired
            }
            e => e,
        })?;
        input.ok_or(Error::NoOutput)
    };
    let input = match (fetch(o), &o.clip) {
        (Err(Error::Tool(m)), Some(clip)) if m.contains("cannot be partially downloaded") => {
            on(Event::stage(Stage::FullDownload, None));
            let file = fetch(&Options {
                clip: None,
                ..o.clone()
            })?;
            on(Event::stage(Stage::Cutting, None));
            local_clip(o, clip, &tools.ffmpeg, &file, stop)?
        }
        (other, _) => other?,
    };
    let ext = o.format.extension();
    let output = tmp.path().join(format!("result.{ext}"));
    ffmpeg::finish(o, tools, &input, &output, stop, on)?;
    let stem = input
        .file_stem()
        .ok_or(Error::NoOutput)?
        .to_string_lossy()
        .into_owned();
    publish(&output, &o.folder, &stem, ext)
}
// Moves the result under a free name.
fn publish(output: &Path, folder: &Path, stem: &str, ext: &str) -> Result<PathBuf, Error> {
    for n in 0..10000 {
        let dest = folder.join(if n == 0 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem} ({n}).{ext}")
        });
        if dest.exists() {
            continue;
        }
        #[cfg(windows)]
        let result = std::fs::rename(output, &dest);
        #[cfg(not(windows))]
        let result = std::fs::hard_link(output, &dest);
        match result {
            Ok(()) => return Ok(dest),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err(Error::Io("Too many files with the same name".into()))
}

#[cfg(test)]
mod tests;
