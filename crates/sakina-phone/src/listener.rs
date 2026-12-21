use super::*;
use std::{
    io::{self, ErrorKind, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
};

const READ: Duration = Duration::from_secs(15);
const WRITE: Duration = Duration::from_secs(120);
const MAX_CLIENTS: usize = 24;

/// Owned by the desktop app. No independent runtime or background process.
/// Dropping this object closes the listener, clients and pairing session.
pub struct Server {
    listener: TcpListener,
    gate: Gate,
    clients: Vec<Connection<TcpStream>>,
}

impl Server {
    pub fn start(gate: Gate) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 47832))?;
        listener.set_nonblocking(true)?;
        Ok(Self {
            listener,
            gate,
            clients: vec![],
        })
    }
    pub fn gate(&self) -> &Gate {
        &self.gate
    }
    pub fn revoke(&mut self, id: Uuid) {
        self.gate.revoke(id);
        self.disconnect_clients()
    }
    pub fn disconnect_clients(&mut self) {
        self.clients.clear()
    }
    pub fn renew(&mut self) {
        self.gate.renew()
    }
    /// Run from the owner's poll callback. Approval and writes execute on
    /// the same thread as revocation, so there is no pending worker to race.
    pub fn poll(&mut self, mut handle: impl FnMut(Uuid, Command) -> Reply) -> io::Result<bool> {
        let now = Instant::now();
        for _ in 0..MAX_CLIENTS {
            match self.listener.accept() {
                Ok((socket, addr)) => {
                    if self.clients.len() < MAX_CLIENTS
                        && addr.ip().is_loopback()
                        && socket.set_nonblocking(true).is_ok()
                    {
                        self.clients.push(Connection::new(socket, now));
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) => return Err(e),
            }
        }
        let mut changed = false;
        self.clients.retain_mut(|client| {
            client
                .advance(&mut self.gate, now, &mut handle, &mut changed)
                .unwrap_or(false)
        });
        Ok(changed)
    }
}

struct Connection<S> {
    socket: S,
    input: Vec<u8>,
    output: Vec<u8>,
    written: usize,
    deadline: Instant,
}
impl<S: Read + Write> Connection<S> {
    fn new(socket: S, now: Instant) -> Self {
        Self {
            socket,
            input: vec![],
            output: vec![],
            written: 0,
            deadline: now + READ,
        }
    }
    fn advance(
        &mut self,
        gate: &mut Gate,
        now: Instant,
        handle: &mut impl FnMut(Uuid, Command) -> Reply,
        changed: &mut bool,
    ) -> io::Result<bool> {
        if now >= self.deadline {
            return Ok(false);
        }
        if self.output.is_empty() {
            let mut buffer = [0u8; 8192];
            match self.socket.read(&mut buffer) {
                Ok(0) => return Ok(false),
                Ok(n) => self.input.extend_from_slice(&buffer[..n]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => return Ok(true),
                Err(e) => return Err(e),
            };
            self.output = match gate.dispatch(&self.input, now, handle) {
                Ok(None) => return Ok(true),
                Ok(Some(response)) => response,
                Err(_) => Reply::invalid().encode(),
            };
            *changed = true;
            self.deadline = now + WRITE;
        }
        match self.socket.write(&self.output[self.written..]) {
            Ok(0) => Ok(false),
            Ok(n) => {
                self.written += n;
                Ok(self.written < self.output.len())
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => Ok(true),
            Err(e) => Err(e),
        }
    }
}

#[cfg(all(unix, test))]
mod tests {
    use super::*;
    use std::os::unix::net::UnixStream;

    #[test]
    fn private_socket_pair_handles_partial_framing_and_deadlines() {
        let now = Instant::now();
        let mut gate = Gate::new("https://example.ts.net", "test").unwrap();
        let (mut peer, server) = UnixStream::pair().unwrap();
        server.set_nonblocking(true).unwrap();
        let mut client = Connection::new(server, now);
        let mut changed = false;
        peer.write_all(b"GET / HTTP/1.1\r\n").unwrap();
        assert!(
            client
                .advance(&mut gate, now, &mut |_, _| panic!(), &mut changed)
                .unwrap()
        );
        assert!(!changed);
        peer.write_all(b"\r\n").unwrap();
        assert!(
            !client
                .advance(&mut gate, now, &mut |_, _| panic!(), &mut changed)
                .unwrap()
        );
        assert!(changed);
        drop(client);
        let mut response = String::new();
        peer.read_to_string(&mut response).unwrap();
        assert!(response.starts_with("HTTP/1.1 403"));
        let (_peer, server) = UnixStream::pair().unwrap();
        let mut client = Connection::new(server, now);
        assert!(
            !client
                .advance(&mut gate, now + READ, &mut |_, _| panic!(), &mut changed)
                .unwrap()
        );
    }
}
