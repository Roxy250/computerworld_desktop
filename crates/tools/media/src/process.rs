//! Running a helper program without a console window, with Cancel.

use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::Duration;

use cw_core::jobs::JobContext;
use cw_core::{AppError, Result};

enum Line {
    Out(String),
    Err(String),
}

#[cfg(windows)]
fn hide_window(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_window(_command: &mut Command) {}

/// yt-dlp starts further programs, so on Windows the whole family is stopped.
fn stop(child: &mut Child) {
    #[cfg(windows)]
    {
        let mut kill = Command::new("taskkill");
        kill.args(["/T", "/F", "/PID", &child.id().to_string()]);
        hide_window(&mut kill);
        let _ = kill.output();
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn read(from: impl Read + Send + 'static, to: Sender<Line>, wrap: fn(String) -> Line) {
    std::thread::spawn(move || {
        let mut from = BufReader::new(from);
        let mut bytes = Vec::new();
        while from.read_until(b'\n', &mut bytes).is_ok_and(|n| n > 0) {
            let text = String::from_utf8_lossy(&bytes).trim_end().to_owned();
            bytes.clear();
            if to.send(wrap(text)).is_err() {
                break;
            }
        }
    });
}

/// Calls `on_line` for each line of normal output. A failure carries the last
/// thing the program complained about.
pub fn run(
    program: &Path,
    args: &[String],
    job: &JobContext,
    mut on_line: impl FnMut(&str),
) -> Result<()> {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    hide_window(&mut command);
    let mut child = command.spawn()?;
    let (tx, rx) = mpsc::channel();
    if let Some(out) = child.stdout.take() {
        read(out, tx.clone(), Line::Out);
    }
    if let Some(err) = child.stderr.take() {
        read(err, tx.clone(), Line::Err);
    }
    drop(tx);
    let mut complaint = String::new();
    loop {
        if job.is_cancelled() {
            stop(&mut child);
            return Err(AppError::Cancelled);
        }
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(Line::Out(line)) => on_line(&line),
            // Keep an ERROR line over whatever follows it.
            Ok(Line::Err(line)) => {
                if !line.is_empty()
                    && (line.starts_with("ERROR") || !complaint.starts_with("ERROR"))
                {
                    complaint = line;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    let status = child.wait()?;
    if status.success() {
        return Ok(());
    }
    let name = cw_core::files::stem(program);
    Err(AppError::InvalidInput(if complaint.is_empty() {
        format!("{name} could not finish")
    } else {
        format!("{name}: {complaint}")
    }))
}
