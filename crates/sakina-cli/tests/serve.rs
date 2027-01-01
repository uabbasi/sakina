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
    let (_server, addr, token) = start(workspace.path(), &["--read-only", "--allow", "tasks"]);
    let address = addr.to_string();
    let host = address.as_str();
    let wait = Duration::from_secs(10);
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

fn start(workspace: &std::path::Path, args: &[&str]) -> (Host, SocketAddr, String) {
    launch(workspace, args, false)
}
fn launch(workspace: &std::path::Path, args: &[&str], desktop: bool) -> (Host, SocketAddr, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_sakina"));
    cmd.env_remove("SAKINA_DESKTOP_SESSION");
    if desktop {
        cmd.env("SAKINA_DESKTOP_SESSION", "1").stdin(Stdio::piped());
    }
    let mut host = Host(
        cmd.env_remove("SAKINA_VAULT")
            .arg("--workspace")
            .arg(workspace)
            .args(["--json", "serve"])
            .args(args)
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
    let address = url
        .strip_prefix("http://")
        .unwrap()
        .split('/')
        .next()
        .unwrap();
    let addr: SocketAddr = address.parse().unwrap();
    assert_eq!(addr.ip().to_string(), "127.0.0.1");
    assert_ne!(addr.port(), 0);
    let token = url.split_once("#token=").unwrap().1;
    (host, addr, token.to_owned())
}

#[test]
fn rune_serves_only_the_client_and_scoped_workspace_api() {
    let workspace = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("client.js"), "test module").unwrap();
    std::fs::write(dir.path().join("sakina_bg.wasm"), "test wasm").unwrap();
    std::fs::write(dir.path().join("private.txt"), "secret").unwrap();
    let (_server, addr, token) = start(
        workspace.path(),
        &["--rune-dir", dir.path().to_str().unwrap()],
    );
    let request = |method: &str, path: &str, key: &str, body: &str| {
        let mut socket = TcpStream::connect(addr).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(4)))
            .unwrap();
        write!(socket,"{method} {path} HTTP/1.1\r\nHost: {addr}\r\nAuthorization: Bearer {key}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap();
        let mut response = String::new();
        socket.read_to_string(&mut response).unwrap();
        response
    };
    let page = request("GET", "/", "", "");
    assert!(page.contains("'wasm-unsafe-eval'") && page.contains("/client.js"));
    let wasm = request("GET", "/sakina_bg.wasm", "", "");
    assert!(wasm.contains("application/wasm") && wasm.ends_with("test wasm"));
    for path in ["/private.txt", "/app.js", "/../private.txt"] {
        assert!(request("GET", path, "", "").starts_with("HTTP/1.1 404"));
    }
    for mode in ["Pace", "Folio", "Rhythm", "Compass"] {
        let body = serde_json::json!({"method":"home","params":{"mode":mode}}).to_string();
        let res = request("POST", "/api", &token, &body);
        assert!(res.starts_with("HTTP/1.1 200") && res.contains(&format!(r#""mode":"{mode}""#)));
    }
    assert!(request("POST", "/api", &token, r#"{"method":"home"}"#).contains(r#""mode":"Calm""#));
    assert!(
        request(
            "POST",
            "/api",
            &token,
            r#"{"method":"home","params":{"mode":"unknown"}}"#
        )
        .starts_with("HTTP/1.1 409")
    );
    let notes = r#"{"method":"notes"}"#;
    assert!(request("POST", "/api", "missing", notes).starts_with("HTTP/1.1 401"));
    assert!(request("POST", "/api", &token, notes).starts_with("HTTP/1.1 200"));
    assert!(request("POST", "/api", &token, r#"{"method":"finance"}"#).starts_with("HTTP/1.1 409"));
}

#[test]
fn desktop_quit_keeps_the_browser_alive_but_stop_revokes_access() {
    let workspace = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("client.js"), "test module").unwrap();
    std::fs::write(dir.path().join("sakina_bg.wasm"), "test wasm").unwrap();
    let args = [
        "--rune-dir",
        dir.path().to_str().unwrap(),
        "--allow",
        "notes",
    ];
    let (mut orphan, addr, token) = launch(workspace.path(), &args, true);
    drop(orphan.0.stdin.take());
    for (method, status) in [("ping", 200), ("home", 409), ("notes", 200)] {
        let mut socket = TcpStream::connect(addr).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(4)))
            .unwrap();
        let body=json!({"method":method,"params":if method=="home"{json!({"mode":"Compass"})}else{json!({})}}).to_string();
        write!(socket,"POST /api HTTP/1.1\r\nHost: {addr}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap();
        let mut response = String::new();
        socket.read_to_string(&mut response).unwrap();
        assert!(response.starts_with(&format!("HTTP/1.1 {status}")));
        if method == "ping" {
            assert!(response.contains(r#""desktop":true"#));
        }
    }
    let (mut stopped, _, _) = launch(workspace.path(), &args, true);
    stopped.0.stdin.take().unwrap().write_all(b"q").unwrap();
    for _ in 0..100 {
        if let Some(status) = stopped.0.try_wait().unwrap() {
            assert!(status.success());
            return;
        }
        thread::sleep(Duration::from_millis(40));
    }
    panic!("Desktop stop timed out");
}
