//! HTTP/1.1 server on 127.0.0.1 for adapter tests: response per path, with
//! optional paced or paused body, no `Content-Length`, and one-shot routes.

use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

pub struct Route {
    pub path: &'static str,
    pub status: &'static str,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
    content_length: bool,
    pace: Option<(usize, Duration)>,
    pause: Option<(usize, Duration)>,
    once: bool,
}

impl Route {
    pub fn new(path: &'static str, status: &'static str, body: impl Into<Vec<u8>>) -> Self {
        Self {
            path,
            status,
            headers: Vec::new(),
            body: body.into(),
            content_length: true,
            pace: None,
            pause: None,
            once: false,
        }
    }

    pub fn header(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }

    /// Sends no `Content-Length`: the body ends when the connection closes.
    pub const fn without_content_length(mut self) -> Self {
        self.content_length = false;
        self
    }

    /// Writes the body in pieces of `bytes`, waiting `delay` after each.
    pub const fn paced(mut self, bytes: usize, delay: Duration) -> Self {
        self.pace = Some((bytes, delay));
        self
    }

    /// Waits `delay` once, after the first `bytes` of the body.
    pub const fn paused_at(mut self, bytes: usize, delay: Duration) -> Self {
        self.pause = Some((bytes, delay));
        self
    }

    /// Serves one request; later requests to the path use the next route.
    pub const fn once(mut self) -> Self {
        self.once = true;
        self
    }
}

pub struct Request {
    pub body: Vec<u8>,
}

/// Serves `routes` until the test ends; unknown paths get 404. Each request
/// is sent to the returned receiver after its response.
pub fn start(routes: Vec<Route>) -> (SocketAddr, mpsc::Receiver<Request>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut served = vec![false; routes.len()];
        for stream in listener.incoming() {
            let request = respond(&mut stream.unwrap(), &routes, &mut served);
            // The receiver may be dropped by tests that do not inspect requests.
            let _ = tx.send(request);
        }
    });
    (addr, rx)
}

fn respond(stream: &mut TcpStream, routes: &[Route], served: &mut [bool]) -> Request {
    let mut data = Vec::new();
    let mut chunk = [0u8; 4096];
    let body_start = loop {
        let n = stream.read(&mut chunk).unwrap();
        data.extend_from_slice(&chunk[..n]);
        if let Some(i) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
    };
    let head = String::from_utf8_lossy(&data[..body_start]).into_owned();
    let path = head.split(' ').nth(1).unwrap().to_owned();
    let length: usize = head
        .lines()
        .find_map(|l| {
            l.to_lowercase()
                .strip_prefix("content-length:")
                .map(str::to_owned)
        })
        .map_or(0, |v| v.trim().parse().unwrap());
    while data.len() < body_start + length {
        let n = stream.read(&mut chunk).unwrap();
        data.extend_from_slice(&chunk[..n]);
    }
    let not_found = Route::new("", "404 Not Found", "");
    let index = (0..routes.len()).find(|&i| routes[i].path == path && !served[i]);
    let route = index.map_or(&not_found, |i| {
        served[i] = routes[i].once;
        &routes[i]
    });
    let mut response = format!("HTTP/1.1 {}\r\nConnection: close\r\n", route.status);
    for (name, value) in &route.headers {
        let _ = write!(response, "{name}: {value}\r\n");
    }
    if route.content_length
        && !route
            .headers
            .iter()
            .any(|(n, _)| n.eq_ignore_ascii_case("content-length"))
    {
        let _ = write!(response, "Content-Length: {}\r\n", route.body.len());
    }
    response.push_str("\r\n");
    // The client may close early (speed test, truncation); write errors are expected.
    if stream.write_all(response.as_bytes()).is_ok() {
        write_body(stream, route);
    }
    Request {
        body: data[body_start..].to_vec(),
    }
}

fn write_body(stream: &mut TcpStream, route: &Route) {
    let Some((at, pause)) = route.pause else {
        write_paced(stream, &route.body, route.pace);
        return;
    };
    let (head, tail) = route.body.split_at(at.min(route.body.len()));
    if write_paced(stream, head, route.pace) {
        thread::sleep(pause);
        write_paced(stream, tail, route.pace);
    }
}

/// False on a write error.
fn write_paced(stream: &mut TcpStream, body: &[u8], pace: Option<(usize, Duration)>) -> bool {
    let Some((bytes, delay)) = pace else {
        return stream.write_all(body).is_ok();
    };
    for piece in body.chunks(bytes) {
        if stream.write_all(piece).is_err() {
            return false;
        }
        thread::sleep(delay);
    }
    true
}
