use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpStream},
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

struct Host(Child);
impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn json_server_announces_a_private_loopback_url_and_enforces_grants() {
    let workspace = tempfile::tempdir().unwrap();
    let mut host = Host(
        Command::new(env!("CARGO_BIN_EXE_sakina"))
            .env_remove("SAKINA_VAULT")
            .arg("--workspace")
            .arg(workspace.path())
            .args(["--json", "serve", "--read-only", "--allow", "tasks"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let stdout = host.0.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut line = String::new();
        let _ = BufReader::new(stdout).read_line(&mut line);
        let _ = tx.send(line);
    });
    let wait = Duration::from_secs(10);
    let line = rx.recv_timeout(wait).expect("Missing server startup line");
    let startup: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(startup["version"], 1);
    let url = startup["url"].as_str().unwrap();
    let host = url
        .strip_prefix("http://")
        .unwrap()
        .split('/')
        .next()
        .unwrap();
    let addr: SocketAddr = host.parse().unwrap();
    assert_eq!(addr.ip().to_string(), "127.0.0.1");
    assert_ne!(addr.port(), 0);
    let token = url.split_once("#token=").unwrap().1;
    let send = |from: &str, payload: Value| {
        let mut socket = TcpStream::connect_timeout(&addr, wait).unwrap();
        socket.set_read_timeout(Some(wait)).unwrap();
        let payload = payload.to_string();
        write!(socket,"POST /api HTTP/1.1\r\nHost: {from}\r\nConnection: close\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{payload}",payload.len()).unwrap();
        let mut response = String::new();
        socket.read_to_string(&mut response).unwrap();
        response
    };
    let call = |payload: Value| {
        let response = send(host, payload);
        let (_, body) = response.split_once("\r\n\r\n").unwrap();
        serde_json::from_str::<Value>(body).unwrap()
    };
    // A page on another name that resolves to this address must not get in.
    assert!(send("evil.example", json!({"method":"settings"})).starts_with("HTTP/1.1 403"));
    // Neither a huge declared body nor clients that never send theirs may
    // stop the server for everyone else.
    let mut stalled = vec![];
    for length in [
        "1000000000000000000",
        "2000",
        "2000",
        "2000",
        "2000",
        "2000",
    ] {
        let mut socket = TcpStream::connect_timeout(&addr, wait).unwrap();
        write!(socket, "POST /api HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {length}\r\n\r\n").unwrap();
        stalled.push(socket);
    }
    let mut refused = String::new();
    stalled[0].set_read_timeout(Some(wait)).unwrap();
    stalled[0].read_to_string(&mut refused).unwrap();
    assert!(refused.starts_with("HTTP/1.1 413"));
    // A browser opens spare connections and leaves them idle beside real ones.
    for _ in 0..20 {
        let burst: Vec<_> = (0..6)
            .map(|_| TcpStream::connect_timeout(&addr, wait).unwrap())
            .collect();
        for mut socket in burst.iter().skip(1).step_by(2) {
            socket.set_read_timeout(Some(wait)).unwrap();
            write!(socket, "GET / HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
            let mut page = String::new();
            socket.read_to_string(&mut page).unwrap();
            assert!(page.starts_with("HTTP/1.1 200") && page.ends_with("</html>\n"));
        }
    }
    let settings = call(json!({"method":"settings"}));
    assert_eq!(settings["data"]["read_only"], true);
    assert_eq!(settings["data"]["manage_plugins"], false);
    let plugins = settings["data"]["plugins"].as_array().unwrap();
    assert_eq!(plugins.len(), 1);
    assert_eq!(plugins[0]["id"], "tasks");
    assert!(call(json!({"method":"finance"}))["error"].is_string());
    assert!(call(json!({"method":"tasks.add","params":{"title":"No write"},"revision":settings["revision"]}))["error"].is_string());
    assert_eq!(std::fs::read_dir(workspace.path()).unwrap().count(), 0);
}
