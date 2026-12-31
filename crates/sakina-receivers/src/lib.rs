//! One request per connection. No request, identity or payload logs.
use std::{
    fs,
    io::{self, BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    time::Duration,
};
pub mod backup;
pub struct Request<'a> {
    pub method: &'a str,
    pub target: &'a str,
    headers: &'a [httparse::Header<'a>],
}
impl Request<'_> {
    pub fn header(&self, key: &str) -> Result<Option<&str>, Response> {
        let mut matches = self
            .headers
            .iter()
            .filter(|h| h.name.eq_ignore_ascii_case(key));
        let Some(h) = matches.next() else {
            return Ok(None);
        };
        if matches.next().is_some() {
            return Err(empty(400));
        }
        std::str::from_utf8(h.value)
            .map(Some)
            .map_err(|_| empty(400))
    }
    pub fn body(&self, r: &mut dyn Read, max: usize, bad: u16) -> Result<Vec<u8>, Response> {
        let len = self.header("Content-Length")?.ok_or_else(|| empty(bad))?;
        if len.is_empty() || !len.bytes().all(|c| c.is_ascii_digit()) {
            return Err(empty(bad));
        }
        if len.len() > max.to_string().len() {
            return Err(empty(413));
        }
        let n = len.parse::<usize>().map_err(|_| empty(413))?;
        if n > max {
            return Err(empty(413));
        }
        let mut data = vec![0; n];
        r.read_exact(&mut data).map_err(|_| empty(400))?;
        Ok(data)
    }
}
#[derive(Debug)]
pub struct Response {
    pub code: u16,
    pub data: Vec<u8>,
    name: Option<String>,
}
pub fn empty(code: u16) -> Response {
    Response {
        code,
        data: vec![],
        name: None,
    }
}
pub type Reply = Result<Response, Response>;
fn dispatch(r: &mut impl BufRead, handle: impl FnOnce(&Request, &mut dyn Read) -> Reply) -> Reply {
    let mut head = vec![];
    let mut bounded = r.take(16384);
    loop {
        let start = head.len();
        let n = bounded
            .read_until(b'\n', &mut head)
            .map_err(|_| empty(400))?;
        if n == 0 || !head.ends_with(b"\r\n") {
            return Err(empty(400));
        }
        if &head[start..] == b"\r\n" {
            break;
        }
    }
    let mut headers = [httparse::EMPTY_HEADER; 64];
    let mut h = httparse::Request::new(&mut headers);
    if !matches!(h.parse(&head), Ok(httparse::Status::Complete(_))) {
        return Err(empty(400));
    }
    let req = Request {
        method: h.method.unwrap(),
        target: h.path.unwrap(),
        headers: h.headers,
    };
    if req.header("Transfer-Encoding")?.is_some() {
        return Err(empty(400));
    }
    handle(&req, r)
}
pub fn connection(
    mut stream: TcpStream,
    timeout: u64,
    handle: impl FnOnce(&Request, &mut dyn Read) -> Reply,
) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(timeout)))?;
    stream.set_write_timeout(Some(Duration::from_secs(timeout)))?;
    let resp = dispatch(&mut BufReader::new(&stream), handle).unwrap_or_else(|e| e);
    let reason = match resp.code {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        411 => "Length Required",
        412 => "Precondition Failed",
        413 => "Payload Too Large",
        415 => "Unsupported Media Type",
        422 => "Unprocessable Entity",
        503 => "Service Unavailable",
        507 => "Insufficient Storage",
        _ => "Error",
    };
    write!(
        stream,
        "HTTP/1.1 {} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
        resp.code,
        resp.data.len()
    )?;
    if let Some(n) = resp.name {
        write!(stream, "X-Daybook-Backup: {n}\r\n")?;
    }
    stream.write_all(b"\r\n")?;
    stream.write_all(&resp.data)
}
pub fn listen(port: u16) -> io::Result<TcpListener> {
    TcpListener::bind(("127.0.0.1", port))
}
pub fn directory(p: &Path) -> io::Result<()> {
    let mut b = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        b.mode(0o700);
    }
    b.recursive(true).create(p)?;
    if !p.symlink_metadata()?.is_dir() {
        return Err(io::Error::other("Not a private directory"));
    }
    Ok(())
}
pub fn read(p: &Path, max: usize) -> io::Result<Vec<u8>> {
    if !p.symlink_metadata()?.is_file() {
        return Err(io::Error::other("Expected regular file"));
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use rustix::fs::OFlags;
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32);
    }
    let f = options.open(p)?;
    if !f.metadata()?.is_file() {
        return Err(io::Error::other("Expected regular file"));
    }
    let mut data = vec![];
    f.take(max as u64 + 1).read_to_end(&mut data)?;
    if data.len() > max {
        return Err(io::Error::other("File too large"));
    }
    Ok(data)
}
#[cfg(test)]
fn test_request(raw: &[u8], handle: impl FnOnce(&Request, &mut dyn Read) -> Reply) -> Response {
    dispatch(&mut &raw[..], handle).unwrap_or_else(|r| r)
}
