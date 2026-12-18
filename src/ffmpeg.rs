use crate::{Codec, Encoder, Error, Event, Format, Options, Stage, Stop, Tools, process::*};
use std::path::Path;

fn encoders(choice: Encoder) -> Vec<&'static str> {
    let mut list = vec![];
    for (device, encoder) in [
        (Encoder::Nvidia, "h264_nvenc"),
        (Encoder::Intel, "h264_qsv"),
        (Encoder::Amd, "h264_amf"),
    ] {
        if choice == Encoder::Auto || choice == device {
            list.push(encoder)
        }
    }
    list.push("libx264");
    list
}
// Hardware encoders default to a low fixed bitrate (2 Mbps for NVENC), so always ask for
// constant quality. The values aim at visually close copies for further editing.
pub(crate) fn quality(encoder: &str) -> &'static [&'static str] {
    match encoder {
        "h264_nvenc" => &["-rc", "vbr", "-cq", "19", "-b:v", "0"],
        "h264_qsv" => &["-global_quality", "19"],
        "h264_amf" => &["-rc", "cqp", "-qp_i", "19", "-qp_p", "21"],
        "libx264" => &["-crf", "18"],
        "libx265" => &["-crf", "20"],
        "libvpx-vp9" => &["-crf", "24", "-b:v", "0"],
        "libsvtav1" => &["-crf", "24"],
        _ => &[],
    }
}
// Skips encoders that this computer does not have.
fn works(tools: &Tools, encoder: &str, stop: &Stop) -> bool {
    run(
        command(&tools.ffmpeg)
            .args(["-v", "error", "-f", "lavfi", "-i", "color=size=320x240"])
            .args(["-frames:v", "1", "-c:v", encoder])
            .args(quality(encoder))
            .args(["-f", "null", "-"]),
        stop,
        |_| {},
    )
    .is_ok()
}
/// Turns the downloaded file into the requested format, copying streams where possible.
pub(crate) fn finish(
    o: &Options,
    tools: &Tools,
    input: &Path,
    output: &Path,
    stop: &Stop,
    on: &dyn Fn(Event),
) -> Result<(), Error> {
    let mut raw = String::new();
    run(
        command(&tools.ffprobe)
            .args(["-v", "error", "-of", "json", "-show_entries"])
            .arg("stream=codec_type,codec_name,width,height:format=duration")
            .arg(input),
        stop,
        |s| raw.push_str(s),
    )?;
    let v: serde_json::Value =
        serde_json::from_str(&raw).map_err(|e| Error::Tool(e.to_string()))?;
    let stream = |kind: &str| {
        v["streams"]
            .as_array()?
            .iter()
            .find(|s| s["codec_type"] == kind)
    };
    let audio = stream("audio");
    if audio.is_none() && o.format.is_audio() {
        return Err(Error::NoAudio);
    }
    let audio_codec = audio.and_then(|s| s["codec_name"].as_str()).unwrap_or("");
    let duration = v["format"]["duration"]
        .as_str()
        .and_then(|s| s.parse::<f32>().ok())
        .filter(|d| *d > 0.);
    let mut vc = "copy";
    let mut scale = None;
    if !o.format.is_audio() {
        let video = stream("video").ok_or(Error::NoVideo)?;
        let source = video["codec_name"].as_str().unwrap_or("");
        let target = match o.target() {
            Codec::H264 => "h264",
            Codec::H265 => "hevc",
            Codec::Vp9 => "vp9",
            Codec::Av1 => "av1",
            Codec::Auto if o.format == Format::Webm && !matches!(source, "vp8" | "vp9" | "av1") => {
                "vp9"
            }
            Codec::Auto => source,
        };
        let cap = o.limit() as u64;
        if cap > 0
            && let (Some(w), Some(h)) = (video["width"].as_u64(), video["height"].as_u64())
            && w.min(h) > cap
        {
            scale = Some(if w < h {
                format!("scale={cap}:-2")
            } else {
                format!("scale=-2:{cap}")
            });
        }
        if source != target || scale.is_some() {
            vc = match target {
                "hevc" => "libx265",
                "vp9" => "libvpx-vp9",
                "av1" => "libsvtav1",
                _ => "libx264",
            }
        }
    }
    let ac = match o.format {
        _ if audio.is_none() => "copy",
        Format::Mp3 => "libmp3lame",
        Format::M4a => "aac",
        Format::Wav => "pcm_s16le",
        Format::Premiere | Format::Mp4 if audio_codec != "aac" => "aac",
        Format::Webm if audio_codec != "opus" => "libopus",
        _ => "copy",
    };
    let converting = vc != "copy" || ac != "copy";
    if converting && o.premiere() && !o.allow_convert {
        return Err(Error::ConversionRequired);
    }
    let candidates = if vc == "libx264" {
        encoders(o.encoder)
    } else {
        vec![vc]
    };
    let mut error = Error::NoOutput;
    for encoder in candidates {
        if encoder.starts_with("h264_") && !works(tools, encoder, stop) {
            continue;
        }
        let stage = if converting {
            Stage::Converting {
                encoder: if o.format.is_audio() || encoder == "copy" {
                    ac
                } else {
                    encoder
                },
            }
        } else {
            Stage::Remuxing
        };
        on(Event::stage(stage.clone(), None));
        let mut c = command(&tools.ffmpeg);
        c.args(["-y", "-v", "error", "-nostats", "-progress", "pipe:1", "-i"])
            .arg(input);
        if o.format.is_audio() {
            c.arg("-vn");
        } else {
            c.args(["-map", "0:v:0", "-c:v", encoder])
                .args(quality(encoder));
            if encoder != "copy" {
                c.args(["-pix_fmt", "yuv420p"]);
            }
        }
        if let Some(filter) = &scale {
            c.args(["-vf", filter]);
        }
        c.args(["-map", "0:a:0?", "-c:a", ac]);
        if ac != "copy" && ac != "pcm_s16le" {
            let rate = if o.format.is_audio() { o.bitrate } else { 192 };
            c.args(["-b:a", &format!("{rate}k")]);
        }
        match run(c.arg(output), stop, |s| {
            if let (Some(t), Some(d)) = (
                s.strip_prefix("out_time_us=")
                    .and_then(|t| t.parse::<f32>().ok()),
                duration,
            ) {
                on(Event::stage(
                    stage.clone(),
                    Some((t / 1e6 / d).clamp(0., 1.)),
                ));
            }
        }) {
            Ok(_) => return Ok(()),
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(e) => error = e,
        }
    }
    Err(error)
}
