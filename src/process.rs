use crate::Error;
use std::{
    io::{BufRead, BufReader, Read},
    path::Path,
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};
/// Set to `true` to cancel the job and everything it started.
pub type Stop = Arc<AtomicBool>;
pub(crate) fn command(path: &Path) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x08000000);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        c.process_group(0);
    }
    c
}
fn read(stream: impl Read + Send + 'static, err: bool, tx: mpsc::Sender<(bool, String)>) {
    thread::spawn(move || {
        for l in BufReader::new(stream).split(b'\n').map_while(Result::ok) {
            if tx
                .send((err, String::from_utf8_lossy(&l).trim_end().into()))
                .is_err()
            {
                break;
            }
        }
    });
}
/// Runs a program, passes its output to `line` and returns the last line of it.
pub(crate) fn run(
    c: &mut Command,
    stop: &Stop,
    mut line: impl FnMut(&str),
) -> Result<String, Error> {
    if stop.load(Ordering::Relaxed) {
        return Err(Error::Cancelled);
    }
    let mut child = c
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let (tx, rx) = mpsc::channel();
    read(child.stdout.take().unwrap(), false, tx.clone());
    read(child.stderr.take().unwrap(), true, tx);
    let mut out = String::new();
    let mut err = String::new();
    loop {
        if stop.load(Ordering::Relaxed) {
            #[cfg(windows)]
            {
                let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
                let _ = command(&Path::new(&root).join("System32/taskkill.exe"))
                    .args(["/PID", &child.id().to_string(), "/T", "/F"])
                    .output();
            }
            #[cfg(unix)]
            unsafe {
                libc::kill(-(child.id() as i32), libc::SIGKILL);
            }
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::Cancelled);
        }
        match rx.recv_timeout(Duration::from_millis(80)) {
            Ok((true, s)) => {
                if !s.is_empty() {
                    err = s
                }
            }
            Ok((false, s)) => {
                line(&s);
                if !s.is_empty() {
                    out = s
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                if let Some(status) = child.try_wait()? {
                    return if status.success() {
                        Ok(out)
                    } else {
                        Err(Error::Tool(if err.is_empty() {
                            format!("{status} {out}")
                        } else {
                            err
                        }))
                    };
                }
                thread::sleep(Duration::from_millis(40))
            }
            _ => (),
        }
    }
}
