//! A small web server on this computer, so no test talks to a real one.
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug)]
pub struct Request {
    pub path: String,
    #[allow(dead_code)] // not every test looks at it
    pub head: String,
    pub body: String,
}

pub struct Server {
    pub address: String,
    pub seen: Arc<Mutex<Vec<Request>>>,
}

impl Server {
    /// `answer` gives status and JSON for a request.
    pub fn start(answer: impl Fn(&Request) -> (u16, String) + Send + Sync + 'static) -> Server {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let (seen, answer) = (Arc::new(Mutex::new(vec![])), Arc::new(answer));
        let list = seen.clone();
        std::thread::spawn(move || {
            for s in listener.incoming().flatten() {
                let (list, answer) = (list.clone(), answer.clone());
                std::thread::spawn(move || {
                    let mut r = BufReader::new(s);
                    let (mut head, mut size) = (String::new(), 0);
                    loop {
                        let mut line = String::new();
                        if r.read_line(&mut line).unwrap_or(0) == 0 {
                            return;
                        }
                        if let Some(v) = line.to_lowercase().strip_prefix("content-length:") {
                            size = v.trim().parse().unwrap();
                        }
                        if line == "\r\n" {
                            break;
                        }
                        head += &line;
                    }
                    let mut body = vec![0; size];
                    r.read_exact(&mut body).unwrap();
                    let path = head.split(' ').nth(1).unwrap_or("").to_string();
                    let q = Request { path, head, body: String::from_utf8_lossy(&body).into_owned() };
                    let (status, text) = answer(&q);
                    list.lock().unwrap().push(q);
                    let _ = write!(r.get_mut(), "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}", text.len());
                });
            }
        });
        Server { address, seen }
    }

    pub fn requests(&self, part: &str) -> Vec<Request> {
        self.seen.lock().unwrap().iter().filter(|r| r.path.contains(part)).cloned().collect()
    }
}

/// Real time, but only as long as needed.
pub fn until(what: &str, mut ok: impl FnMut() -> bool) {
    for _ in 0..500 {
        if ok() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("waited too long: {what}");
}
