use super::*;
use crate::{Encoder, ToolPaths};

fn options(url: &str) -> Options {
    Options {
        url: url.into(),
        folder: std::env::temp_dir(),
        ..Default::default()
    }
}
fn clip(accurate: bool) -> Clip {
    Clip {
        start: "00:00:01".into(),
        end: "00:00:02".into(),
        accurate,
    }
}

#[test]
fn premiere_selection() {
    let mut o = options("https://www.youtube.com/shorts/abc");
    assert_eq!(args(&o)[1], PREMIERE);
    assert_eq!(sorting(&o), "lang,res:1080,vcodec:h264,acodec:aac");
    o.url = "https://www.tiktok.com/@a/video/1?tracking=1".into();
    assert_eq!(args(&o)[1], format!("{PREMIERE}/b/bv+ba/bv"));
    assert_eq!(
        args(&o).last().unwrap(),
        "https://www.tiktok.com/@a/video/1"
    );
    o.allow_convert = true;
    assert_eq!(args(&o)[1], "bv+ba/b/bv");
}
#[test]
fn prefers_native_codec() {
    let mut o = options("https://youtu.be/abc");
    o.format = Format::Mp4;
    o.height = 720;
    o.codec = Codec::H264;
    assert_eq!(args(&o)[1], "bv+ba/b/bv");
    assert_eq!(sorting(&o), "lang,res:720,vcodec:h264,acodec:aac");
    o.height = 0;
    o.format = Format::Webm;
    o.codec = Codec::Vp9;
    assert_eq!(sorting(&o), "lang,res,vcodec:vp9,acodec:opus");
    o.format = Format::Mp3;
    assert_eq!(args(&o)[1], "ba/b");
    assert!(!args(&o).contains(&"-S".into()));
}
#[test]
fn clips() {
    let mut o = options("https://youtu.be/abc");
    o.clip = Some(clip(false));
    assert!(args(&o).contains(&"*00:00:01-00:00:02".into()));
    assert!(!args(&o).contains(&"--force-keyframes-at-cuts".into()));
    o.clip = Some(clip(true));
    assert!(args(&o).contains(&"--force-keyframes-at-cuts".into()));
}
#[test]
fn progress_lines() {
    assert_eq!(
        serde_json::to_string(&progress("DL| 50.0%|2MB/s|01:20").unwrap()).unwrap(),
        r#"{"event":"stage","stage":"downloading","speed":"2MB/s","eta":"01:20","progress":0.5}"#
    );
    assert!(matches!(
        progress("DL|NA|NA|NA"),
        Some(Event::Stage { progress: None, .. })
    ));
    assert!(progress("DL|oops").is_none());
}
#[test]
fn keeps_existing_files() {
    let dir = tempfile::tempdir().unwrap();
    for expected in ["a.mp4", "a (1).mp4"] {
        let output = dir.path().join("result.tmp");
        std::fs::write(&output, expected).unwrap();
        let path = publish(&output, dir.path(), "a", "mp4").unwrap();
        assert_eq!(path.file_name().unwrap(), expected);
        let _ = std::fs::remove_file(output);
    }
    assert_eq!(
        std::fs::read_to_string(dir.path().join("a.mp4")).unwrap(),
        "a.mp4"
    );
}

// The tests below need real programs. Run scripts/tools.ps1 and add the folder to PATH.
fn probe(tools: &Tools, file: &Path, entries: &str) -> Vec<String> {
    let mut lines = vec![];
    run(
        command(&tools.ffprobe)
            .args(["-v", "error", "-of", "csv=p=0", "-show_entries", entries])
            .arg(file),
        &Stop::default(),
        |s| lines.push(s.to_string()),
    )
    .unwrap();
    lines
}
fn sample(tools: &Tools, file: &Path, size: &str, codec: &str) {
    run(
        command(&tools.ffmpeg)
            .args(["-v", "error", "-f", "lavfi", "-i"])
            .arg(format!("testsrc2=size={size}:rate=24"))
            .args(["-f", "lavfi", "-i", "sine=frequency=440", "-t", "3"])
            .args(["-c:v", codec, "-c:a", "aac"])
            .arg(file),
        &Stop::default(),
        |_| {},
    )
    .unwrap();
}
#[test]
#[ignore = "requires FFmpeg"]
fn media_formats() {
    let find = |n| crate::find_tool(n, Path::new("")).expect(n);
    let tools = Tools {
        yt_dlp: PathBuf::new(),
        ffmpeg: find("ffmpeg"),
        ffprobe: find("ffprobe"),
        deno: None,
    };
    let stop = Stop::default();
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("Тест папка");
    std::fs::create_dir(&folder).unwrap();
    let file = folder.join("sample.mp4");
    sample(&tools, &file, "180x320", "libx264");
    let mut o = options("https://www.tiktok.com/@a/video/1");
    o.encoder = Encoder::Cpu;
    for (format, height, expected) in [
        (Format::Premiere, 0, vec!["h264,180,320", "aac"]),
        (Format::Mkv, 0, vec!["h264,180,320", "aac"]),
        (Format::Mp4, 90, vec!["h264,90,160", "aac"]),
        (Format::Webm, 0, vec!["vp9,180,320", "opus"]),
        (Format::Mp3, 0, vec!["mp3"]),
        (Format::M4a, 0, vec!["aac"]),
        (Format::Wav, 0, vec!["pcm_s16le"]),
    ] {
        o.format = format;
        o.height = height;
        let output = folder.join(format!("out{height}.{}", format.extension()));
        ffmpeg::finish(&o, &tools, &file, &output, &stop, &|_| {}).unwrap();
        assert_eq!(
            probe(&tools, &output, "stream=codec_name,width,height"),
            expected
        );
    }
    let hevc = folder.join("hevc.mp4");
    sample(&tools, &hevc, "180x320", "libx265");
    o.format = Format::Premiere;
    let output = folder.join("converted.mp4");
    let finish = |o: &Options| ffmpeg::finish(o, &tools, &hevc, &output, &stop, &|_| {});
    assert_eq!(finish(&o), Err(Error::ConversionRequired));
    o.allow_convert = true;
    finish(&o).unwrap();
    assert_eq!(probe(&tools, &output, "stream=codec_name")[0], "h264");

    let cut = local_clip(&o, &clip(true), &tools.ffmpeg, &file, &stop).unwrap();
    assert!(cut.to_string_lossy().contains("[00-00-01-00-00-02]"));
    let length: f32 = probe(&tools, &cut, "format=duration")[0].parse().unwrap();
    assert!((length - 1.).abs() < 0.2, "unexpected length {length}");
}
#[test]
#[ignore = "requires yt-dlp and FFmpeg"]
fn yt_dlp_arguments() {
    let tools = Tools::find(&ToolPaths::default()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("sample.mp4");
    sample(&tools, &file, "180x320", "libx264");
    // Both selectors must be accepted by the real yt-dlp. The file stands in for a site.
    for format in [Format::Premiere, Format::Mkv] {
        let mut o = options("https://www.tiktok.com/@a/video/1");
        o.format = format;
        let mut list = args(&o);
        list.pop();
        let work = tempfile::tempdir_in(dir.path()).unwrap();
        let (mut path, mut seen) = (None, false);
        run(
            yt(&tools.yt_dlp, None)
                .current_dir(work.path())
                .arg("--enable-file-urls")
                .arg("--ffmpeg-location")
                .arg(&tools.ffmpeg)
                .args(list)
                .arg(url::Url::from_file_path(&file).unwrap().as_str()),
            &Stop::default(),
            |s| {
                seen |= matches!(
                    progress(s),
                    Some(Event::Stage {
                        progress: Some(_),
                        ..
                    })
                );
                if let Some(p) = s.strip_prefix("FILE|") {
                    path = Some(work.path().join(p))
                }
            },
        )
        .unwrap();
        assert!(path.unwrap().is_file());
        assert!(seen);
    }
}
