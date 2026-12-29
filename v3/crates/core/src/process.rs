//! Other programs, always without a window.
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub fn hidden(program: impl AsRef<std::ffi::OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

/// Run to the end and give what it printed; None when it cannot start or takes longer than `limit` seconds.
pub fn output(mut cmd: Command, input: Option<&[u8]>, limit: f64) -> Option<(bool, Vec<u8>)> {
    let mut child = cmd.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let feed = input.map(|i| (child.stdin.take(), i.to_vec()));
    let writer = feed.map(|(pipe, data)| std::thread::spawn(move || {
        if let Some(mut p) = pipe {
            let _ = p.write_all(&data);
        }
    }));
    let mut out = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut d = vec![];
        let _ = out.read_to_end(&mut d);
        d
    });
    let end = Instant::now() + Duration::from_secs_f64(limit);
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(5)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    if let Some(w) = writer {
        let _ = w.join();
    }
    Some((status.success(), reader.join().unwrap_or_default()))
}
