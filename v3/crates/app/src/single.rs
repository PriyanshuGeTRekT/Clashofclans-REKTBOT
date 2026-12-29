//! Only one program per folder of settings. A second start brings the window of the first one to the front.
use core3::paths;
use std::fs::File;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

pub struct First {
    _lock: File,
    listener: TcpListener,
    word: String,
}

const PLACE: &str = "window.port";

/// None when the program is open already; it was asked to show its window then.
pub fn first() -> std::io::Result<Option<First>> {
    std::fs::create_dir_all(paths::data(""))?;
    let lock = File::create(paths::data("window.lock"))?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(std::fs::TryLockError::WouldBlock) => {
            let _ = call();
            return Ok(None);
        }
        Err(std::fs::TryLockError::Error(e)) => return Err(e),
    }
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let word = crate::web::secret();
    paths::write_whole(&paths::data(PLACE), format!("{} {word}", listener.local_addr()?.port()).as_bytes())?;
    Ok(Some(First { _lock: lock, listener, word }))
}

fn call() -> Option<()> {
    let text = std::fs::read_to_string(paths::data(PLACE)).ok()?;
    let (port, word) = text.split_once(' ')?;
    let mut s = TcpStream::connect_timeout(&([127, 0, 0, 1], port.parse().ok()?).into(), Duration::from_secs(2)).ok()?;
    s.write_all(word.as_bytes()).ok()
}

impl First {
    /// Wait for further starts, on a thread of its own.
    pub fn listen(self, show: impl Fn() + Send + 'static) {
        let _ = std::thread::Builder::new().name("second start".into()).spawn(move || {
            let me = self; // all of it: the lock has to live as long as the program
            for s in me.listener.incoming().flatten() {
                let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
                let mut got = String::new();
                if s.take(200).read_to_string(&mut got).is_ok() && got == me.word {
                    show();
                }
            }
        });
    }
}
