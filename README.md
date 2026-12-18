# grab-engine

Download engine for YouTube, Instagram and TikTok. It drives yt-dlp and FFmpeg and is shared by the [desktop app](https://github.com/evyz/yt-dlp-ui) and editor plugins. The engine has no window, no settings file and no knowledge of its callers.

Only download content you own or have permission to download.

## Use from Rust

```toml
grab-engine = { git = "https://github.com/evyz/grab-engine", tag = "v0.1.0" }
```

```rust
let tools = grab_engine::Tools::find(&Default::default())?;
let options = grab_engine::Options {
    url: "https://youtu.be/...".into(),
    folder: r"D:\Videos".into(),
    ..Default::default()
};
let file = grab_engine::download(&options, &tools, &Default::default(), &|event| println!("{event:?}"))?;
```

## Use from any other program

Start `grab-engine.exe <command>`, write one line of JSON in UTF-8 to stdin and read JSON lines from stdout. One process runs one job. The exit code is 0 on success.

| Command | Request | Last line |
| --- | --- | --- |
| `download` | options below | `{"event":"done","path":"..."}` |
| `info` | `{"url":"..."}` | `{"event":"info","info":{...}}` |
| `tools` | none | paths of the programs found |
| `update` | none | updates yt-dlp, run it without active jobs |
| `version` | none | engine version and protocol number |

```powershell
'{"url":"https://youtu.be/...","folder":"D:\\Videos","format":"mp4","height":720}' | .\grab-engine.exe download
```

### Options

Only `url` and `folder` are required. Unknown fields are rejected.

| Field | Values | Default |
| --- | --- | --- |
| `url` | link | |
| `folder` | absolute path, created when missing | |
| `format` | `premiere`, `mp4`, `mkv`, `webm`, `mp3`, `m4a`, `wav` | `premiere` |
| `height` | limit for the short edge, `0` for the best | `1080` |
| `codec` | `auto`, `h264`, `h265`, `vp9`, `av1` | `auto` |
| `bitrate` | kbps for MP3 and M4A | `192` |
| `encoder` | `auto`, `nvidia`, `intel`, `amd`, `cpu` | `auto` |
| `segments` | 1 to 32 | `8` |
| `clip` | `{"start":"00:00:05","end":"00:00:20","accurate":false}` | none |
| `allow_convert` | lets `premiere` re-encode | `false` |
| `tools` | `{"yt_dlp":"...","ffmpeg":"...","ffprobe":"..."}` | none |

`premiere` means MP4 with H.264 and AAC up to 1080p. It copies compatible streams and fails with `conversion_required` when there are none.

### Events

```json
{"event":"title","title":"..."}
{"event":"stage","stage":"downloading","speed":"2.00MiB/s","eta":"00:12","progress":0.42}
{"event":"error","code":"conversion_required","message":"..."}
```

Stages: `reading_info`, `downloading`, `processing`, `full_download`, `cutting`, `converting`, `remuxing`. `progress` runs from 0 to 1 or is `null`, and starts over for every stream and stage.

Error codes: `invalid_request`, `unsupported_url`, `missing_folder`, `invalid_time`, `invalid_range`, `incompatible_codec`, `missing_tools`, `conversion_required`, `no_audio`, `no_video`, `no_output`, `cancelled`, `tool_failed`, `io`. Show your own text for a code. `message` is in English and meant for logs.

### Cancel

Write the line `cancel` to stdin. With `--cancel-on-eof` the job also stops when stdin closes, so nothing keeps running after the host program crashes. Do not kill the process: yt-dlp and FFmpeg would keep running.

## Programs

The engine needs yt-dlp, FFmpeg and FFprobe. Deno is optional and helps with YouTube. Each one is looked up next to the running EXE, on `PATH`, in `%LOCALAPPDATA%\MediaTools` and finally at the path from the request.

## Development

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
pwsh -File .\scripts\tools.ps1
$env:PATH = "$PWD\.tools\bin;$env:PATH"
cargo test -- --ignored
```

Pushing a tag such as `v0.1.0` publishes a release with `grab-engine.exe`. Keep the tag equal to the version in `Cargo.toml`. Raise `PROTOCOL` when a change breaks existing callers.
