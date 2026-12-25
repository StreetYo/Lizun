//! As much of an HTTP/1.1 server as MCP needs: one request per connection, with its body in one
//! piece. Clients open a new connection for the next one.

use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

const MAX_HEAD: usize = 32 * 1024;
const MAX_HEADERS: usize = 64;
/// Requests carry paths and short texts; widgets are read from the disk.
const MAX_BODY: usize = 1024 * 1024;
const READ_TIMEOUT: Duration = Duration::from_secs(10);
const WRITE_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Default)]
pub struct Request {
    pub method: String,
    pub path: String,
    /// What follows the `?` of the address.
    pub query: String,
    /// Names in lowercase.
    headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(known, _)| known == name).map(|(_, value)| value.as_str())
    }
}

#[derive(Debug, PartialEq)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(&'static str, String)>,
    /// JSON; empty for an answer without a body.
    pub body: String,
}

impl Response {
    pub fn empty(status: u16) -> Self {
        Self { status, headers: Vec::new(), body: String::new() }
    }

    pub fn json(status: u16, body: &serde_json::Value) -> Self {
        Self { status, headers: Vec::new(), body: body.to_string() }
    }
}

/// Reads a request, or gives the answer for one that cannot be read. `None` when the
/// connection broke, so there is nobody to answer.
pub fn read(stream: &mut TcpStream) -> Option<Result<Request, Response>> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(READ_TIMEOUT)).ok()?;
    stream.set_write_timeout(Some(WRITE_TIMEOUT)).ok()?;
    read_from(stream).ok()
}

fn read_from(stream: &mut (impl Read + Write)) -> io::Result<Result<Request, Response>> {
    let mut received = Vec::new();
    let mut chunk = [0; 8 * 1024];
    let (mut request, body_start) = loop {
        match parse_head(&received) {
            Ok(Some(parsed)) => break parsed,
            Ok(None) if received.len() > MAX_HEAD => return Ok(Err(Response::empty(431))),
            Ok(None) => {}
            Err(()) => return Ok(Err(Response::empty(400))),
        }
        match stream.read(&mut chunk)? {
            0 => return Err(io::ErrorKind::UnexpectedEof.into()),
            count => received.extend_from_slice(&chunk[..count]),
        }
    };

    if request.header("transfer-encoding").is_some() {
        return Ok(Err(Response::empty(411)));
    }
    let length = match request.header("content-length").map(str::parse::<usize>) {
        None => 0,
        Some(Ok(length)) if length <= MAX_BODY => length,
        Some(Ok(_)) => return Ok(Err(Response::empty(413))),
        Some(Err(_)) => return Ok(Err(Response::empty(400))),
    };
    let mut body = received.split_off(body_start);
    if body.len() < length {
        if request.header("expect").is_some_and(|expect| expect.eq_ignore_ascii_case("100-continue")) {
            stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n")?;
        }
        let have = body.len();
        body.resize(length, 0);
        stream.read_exact(&mut body[have..])?;
    }
    body.truncate(length);
    request.body = body;
    Ok(Ok(request))
}

/// The request line and headers with the place where the body starts; `None` until all of them
/// are there.
fn parse_head(received: &[u8]) -> Result<Option<(Request, usize)>, ()> {
    let mut headers = [httparse::EMPTY_HEADER; MAX_HEADERS];
    let mut parsed = httparse::Request::new(&mut headers);
    let httparse::Status::Complete(length) = parsed.parse(received).map_err(|_| ())? else { return Ok(None) };
    let (path, query) = parsed.path.map_or(("", ""), |target| target.split_once('?').unwrap_or((target, "")));
    let request = Request {
        method: parsed.method.unwrap_or_default().to_string(),
        path: path.to_string(),
        query: query.to_string(),
        headers: parsed
            .headers
            .iter()
            .map(|header| (header.name.to_ascii_lowercase(), String::from_utf8_lossy(header.value).trim().to_string()))
            .collect(),
        body: Vec::new(),
    };
    Ok(Some((request, length)))
}

pub fn write(stream: &mut TcpStream, response: &Response) {
    if let Err(err) = write_to(stream, response) {
        log::debug!("an agent did not take the answer: {err}");
    }
}

fn write_to(stream: &mut impl Write, response: &Response) -> io::Result<()> {
    let mut head = format!("HTTP/1.1 {} {}\r\nConnection: close\r\nCache-Control: no-store\r\n", response.status, reason(response.status));
    for (name, value) in &response.headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    if !response.body.is_empty() {
        head.push_str("Content-Type: application/json\r\n");
    }
    head.push_str(&format!("Content-Length: {}\r\n\r\n", response.body.len()));
    stream.write_all(head.as_bytes())?;
    stream.write_all(response.body.as_bytes())?;
    stream.flush()
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        411 => "Length Required",
        413 => "Content Too Large",
        431 => "Request Header Fields Too Large",
        _ => "Error",
    }
}

#[cfg(test)]
pub fn request(method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> Request {
    Request {
        method: method.into(),
        path: path.into(),
        query: String::new(),
        headers: headers.iter().map(|(name, value)| (name.to_ascii_lowercase(), value.to_string())).collect(),
        body: body.as_bytes().to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A connection that hands out what the client sent in pieces.
    struct Client {
        sends: Vec<Vec<u8>>,
        receives: Vec<u8>,
    }

    impl Read for Client {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            let Some(next) = self.sends.first_mut() else { return Ok(0) };
            let count = next.len().min(buffer.len());
            buffer[..count].copy_from_slice(&next[..count]);
            next.drain(..count);
            if next.is_empty() {
                self.sends.remove(0);
            }
            Ok(count)
        }
    }

    impl Write for Client {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.receives.extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn client(sends: &[&str]) -> Client {
        Client { sends: sends.iter().map(|text| text.as_bytes().to_vec()).collect(), receives: Vec::new() }
    }

    #[test]
    fn reads_a_request_that_comes_in_pieces() {
        let mut client = client(&["POST /mcp?x=1 HT", "TP/1.1\r\nHost: a\r\nContent-Le", "ngth: 7\r\n\r\n{\"a\"", ":1}extra"]);
        let request = read_from(&mut client).unwrap().unwrap();
        assert_eq!((request.method.as_str(), request.path.as_str(), request.query.as_str()), ("POST", "/mcp", "x=1"));
        assert_eq!(request.header("host"), Some("a"));
        assert_eq!(request.body, b"{\"a\":1}");
        assert!(client.receives.is_empty());
    }

    #[test]
    fn asks_for_a_body_the_client_holds_back() {
        let mut client = client(&["POST /mcp HTTP/1.1\r\nExpect: 100-continue\r\nContent-Length: 2\r\n\r\n", "{}"]);
        assert_eq!(read_from(&mut client).unwrap().unwrap().body, b"{}");
        assert!(client.receives.starts_with(b"HTTP/1.1 100"));
    }

    #[test]
    fn turns_down_what_it_cannot_read() {
        let status = |sends: &[&str]| read_from(&mut client(sends)).unwrap().unwrap_err().status;
        assert_eq!(status(&["nonsense\r\n\r\n"]), 400);
        assert_eq!(status(&["POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n"]), 411);
        assert_eq!(status(&["POST / HTTP/1.1\r\nContent-Length: 99999999\r\n\r\n"]), 413);
        assert_eq!(status(&["POST / HTTP/1.1\r\nContent-Length: -1\r\n\r\n"]), 400);
        let long = format!("GET / HTTP/1.1\r\nX: {}", "a".repeat(MAX_HEAD + 1));
        assert_eq!(status(&[&long]), 431);
        assert!(read_from(&mut client(&["POST / HTTP/1.1\r\nContent-Length: 9\r\n\r\n{}"])).is_err(), "the client left");
    }

    #[test]
    fn writes_an_answer() {
        let mut out = Vec::new();
        let mut response = Response::json(200, &serde_json::json!({ "a": "б" }));
        response.headers.push(("Mcp-Session-Id", "1".into()));
        write_to(&mut out, &response).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.starts_with("HTTP/1.1 200 OK\r\n"), "{text}");
        assert!(text.contains("Mcp-Session-Id: 1\r\nContent-Type: application/json\r\nContent-Length: 10\r\n\r\n"), "{text}");
        assert!(text.ends_with("{\"a\":\"б\"}"));
    }
}
