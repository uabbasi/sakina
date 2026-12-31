use super::*;
use std::{
    io::{self, ErrorKind, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    sync::mpsc::TryRecvError,
};

const READ: Duration = Duration::from_secs(15);
const WAIT: Duration = Duration::from_secs(90);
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
    pub fn set_cloud_review(&mut self, id: Uuid, enabled: bool) {
        self.gate.set_cloud_review(id, enabled);
        if !enabled {
            self.clients
                .retain(|client| client.cloud_device != Some(id));
        }
    }
    pub fn disconnect_clients(&mut self) {
        self.clients.clear()
    }
    pub fn renew(&mut self) {
        self.gate.renew()
    }
    /// Run from the owner's poll callback. Dispatch and revocation stay
    /// serialized while a deferred answer can arrive on a later poll.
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
                // A caller that gave up while queued is no reason to end sharing.
                Err(e)
                    if matches!(
                        e.kind(),
                        ErrorKind::ConnectionAborted
                            | ErrorKind::ConnectionReset
                            | ErrorKind::Interrupted
                    ) => {}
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
    pending: Option<http::Pending>,
    cloud_device: Option<Uuid>,
}
impl<S: Read + Write> Connection<S> {
    fn new(socket: S, now: Instant) -> Self {
        Self {
            socket,
            input: vec![],
            output: vec![],
            written: 0,
            deadline: now + READ,
            pending: None,
            cloud_device: None,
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
        if let Some(id) = self.cloud_device
            && !gate
                .devices()
                .iter()
                .any(|device| device.id == id && device.cloud_review)
        {
            return Ok(false);
        }
        if let Some(wait) = &self.pending {
            if !wait.active() {
                return Ok(false);
            }
            // This protocol closes after a single request. EOF or pipelined
            // data while waiting cancels the operation rather than replaying it.
            match self.socket.read(&mut [0]) {
                Ok(_) => return Ok(false),
                Err(e) if e.kind() == ErrorKind::WouldBlock => {}
                Err(e) => return Err(e),
            }
            let reply = match wait.receiver.try_recv() {
                Ok(reply) => reply,
                Err(TryRecvError::Empty) => return Ok(true),
                Err(TryRecvError::Disconnected) => Reply::cloud_off(),
            };
            self.pending = None;
            self.output = reply.encode();
            *changed = true;
        } else if self.output.is_empty() {
            let mut buffer = [0u8; 8192];
            match self.socket.read(&mut buffer) {
                Ok(0) => return Ok(false),
                Ok(n) => self.input.extend_from_slice(&buffer[..n]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => return Ok(true),
                Err(e) => return Err(e),
            };
            let mut reply = match gate.dispatch_reply(&self.input, now, |device, command| {
                if matches!(
                    command,
                    Command::CloudReview { .. } | Command::CloudSend { .. }
                ) {
                    self.cloud_device = Some(device);
                }
                handle(device, command)
            }) {
                Ok(None) => return Ok(true),
                Ok(Some(response)) => response,
                Err(_) => Reply::invalid(),
            };
            *changed = true;
            self.input.clear();
            if let Some(wait) = reply.pending.take() {
                self.deadline = now + WAIT;
                self.pending = Some(wait);
                return Ok(true);
            }
            self.output = reply.encode();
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
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    };

    fn pending_send(now: Instant, reply: Reply) -> (Gate, Connection<UnixStream>, UnixStream) {
        let mut gate = Gate::new("https://example.ts.net", "test").unwrap();
        let device = Uuid::new_v4();
        gate.devices.push(Device {
            id: device,
            label: "test",
            token: "fixture".into(),
            cloud_review: true,
        });
        let review_id = Uuid::new_v4();
        let body = serde_json::json!({"reviewID":review_id}).to_string();
        let request = format!(
            "POST /api/v1/cloud/send HTTP/1.1\r\nX-Forwarded-Host: example.ts.net\r\nX-Forwarded-Proto: https\r\nTailscale-User-Login: test\r\nOrigin: https://example.ts.net\r\nContent-Type: application/json\r\nCookie: __Host-sakina=fixture\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        let (mut peer, socket) = UnixStream::pair().unwrap();
        socket.set_nonblocking(true).unwrap();
        let mut client = Connection::new(socket, now);
        peer.write_all(request.as_bytes()).unwrap();
        let mut once = Some(reply);
        let mut changed = false;
        assert!(
            client
                .advance(
                    &mut gate,
                    now,
                    &mut |id, cmd| {
                        assert_eq!(device, id);
                        assert_eq!(cmd, Command::CloudSend { review_id });
                        once.take().unwrap()
                    },
                    &mut changed
                )
                .unwrap()
        );
        assert!(changed);
        assert!(once.is_none());
        assert!(client.input.is_empty());
        (gate, client, peer)
    }

    #[test]
    fn deferred_send_polls_without_replaying_and_closes_after_one_reply() {
        for succeeds in [true, false] {
            let now = Instant::now();
            let (tx, rx) = mpsc::channel();
            let (mut gate, mut client, mut peer) = pending_send(
                now,
                Reply::deferred_cancellable(rx, Arc::new(AtomicBool::new(true))),
            );
            let mut changed = false;
            for _ in 0..3 {
                assert!(
                    client
                        .advance(&mut gate, now, &mut |_, _| panic!("replayed"), &mut changed)
                        .unwrap()
                );
                assert!(!changed);
            }
            if succeeds {
                tx.send(Reply::json(&"one reply")).unwrap();
                tx.send(Reply::json(&"second reply")).unwrap();
            }
            drop(tx);
            assert!(
                !client
                    .advance(&mut gate, now, &mut |_, _| panic!("replayed"), &mut changed)
                    .unwrap()
            );
            assert!(changed);
            drop(client);
            let mut response = String::new();
            peer.read_to_string(&mut response).unwrap();
            if succeeds {
                assert!(response.starts_with("HTTP/1.1 200"));
                assert!(response.contains("one reply"));
                assert!(!response.contains("second reply"));
            } else {
                assert!(response.starts_with("HTTP/1.1 409"));
            }
        }
    }

    #[test]
    fn revocation_expiry_and_disconnect_cancel_pending_sends_even_if_an_answer_is_queued() {
        for reason in ["revoked", "disabled", "timeout", "peer", "worker"] {
            let mut now = Instant::now();
            let (tx, rx) = mpsc::channel();
            let active = Arc::new(AtomicBool::new(true));
            let (mut gate, mut client, mut peer) =
                pending_send(now, Reply::deferred_cancellable(rx, active.clone()));
            let id = gate.devices()[0].id;
            assert!(active.load(Ordering::Acquire));
            tx.send(Reply::json(&"private")).unwrap();
            match reason {
                "revoked" => gate.revoke(id),
                "disabled" => gate.set_cloud_review(id, false),
                "timeout" => now += WAIT,
                "peer" => peer.shutdown(std::net::Shutdown::Write).unwrap(),
                _ => active.store(false, Ordering::Release),
            }
            assert!(
                !client
                    .advance(&mut gate, now, &mut |_, _| panic!("replayed"), &mut false)
                    .unwrap()
            );
            drop(client);
            assert!(!active.load(Ordering::Acquire));
            assert!(tx.send(Reply::json(&"too late")).is_err());
            let mut response = vec![];
            peer.read_to_end(&mut response).unwrap();
            assert!(response.is_empty());
        }
    }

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
