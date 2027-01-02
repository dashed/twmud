//! `tw web` end to end, between a browser (WebSocket or event stream) and a stand-in
//! for the game that speaks telnet and GMCP as the patched server does.

use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use tungstenite::client::IntoClientRequest;
use tungstenite::http::HeaderValue;
use tungstenite::protocol::frame::Frame;
use tungstenite::protocol::frame::coding::{Data, OpCode};
use tungstenite::{Message, WebSocket};

const IAC: u8 = 255;
const WILL: u8 = 251;
const WONT: u8 = 252;
const DO: u8 = 253;
const DONT: u8 = 254;
const SB: u8 = 250;
const SE: u8 = 240;
const GMCP: u8 = 201;
const ECHO: u8 = 1;

/// `tw web` on `port`, for a game on `game_port`, and the address it printed.
struct Web {
    child: Child,
    port: u16,
    token: String,
}

impl Web {
    fn start(port: u16, game_port: u16) -> Web {
        let mut child = Command::new(env!("CARGO_BIN_EXE_tw"))
            .args(["web", "--port", &port.to_string(), "--game-port"])
            .arg(game_port.to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        let prefix = format!("http://127.0.0.1:{port}/#k=");
        let token = line
            .trim()
            .strip_prefix(&prefix)
            .unwrap_or_else(|| panic!("printed {line:?}"))
            .to_owned();
        assert_eq!(token.len(), 64);
        Web { child, port, token }
    }

    fn connect(&self) -> TcpStream {
        let stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        // A request that is wrongly let through does not hang the test.
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        stream
    }

    /// Send a raw request and return the whole response.
    fn request(&self, text: &str) -> String {
        let mut stream = self.connect();
        stream.write_all(text.as_bytes()).unwrap();
        let mut response = Vec::new();
        stream.read_to_end(&mut response).unwrap();
        String::from_utf8_lossy(&response).into_owned()
    }

    fn get(&self, path: &str, headers: &str) -> String {
        self.request(&format!(
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n{headers}\r\n",
            self.port
        ))
    }

    /// Open the game's WebSocket with `origin` and `token`; `Err` holds the status.
    fn socket(&self, origin: &str, token: &str) -> Result<WebSocket<TcpStream>, u16> {
        let mut request = format!("ws://127.0.0.1:{}/ws?k={token}", self.port)
            .into_client_request()
            .unwrap();
        request
            .headers_mut()
            .insert("Origin", HeaderValue::from_str(origin).unwrap());
        let stream = self.connect();
        match tungstenite::client(request, stream) {
            Ok((socket, _)) => Ok(socket),
            Err(tungstenite::HandshakeError::Failure(tungstenite::Error::Http(response))) => {
                Err(response.status().as_u16())
            }
            Err(e) => panic!("{e}"),
        }
    }

    fn origin(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    fn play(&self) -> WebSocket<TcpStream> {
        self.socket(&self.origin(), &self.token).unwrap()
    }
}

impl Drop for Web {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A stand-in game: a listener, and the connections it takes.
struct Game {
    listener: TcpListener,
}

impl Game {
    fn new() -> Game {
        Game {
            listener: TcpListener::bind("127.0.0.1:0").unwrap(),
        }
    }

    fn port(&self) -> u16 {
        self.listener.local_addr().unwrap().port()
    }

    fn accept(&self) -> TcpStream {
        let (stream, _) = self.listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        stream
    }

    fn no_new_connection(&self) {
        self.listener.set_nonblocking(true).unwrap();
        assert_eq!(
            self.listener.accept().unwrap_err().kind(),
            ErrorKind::WouldBlock
        );
        self.listener.set_nonblocking(false).unwrap();
    }
}

/// Read from `stream` until `want` has arrived, and return everything read.
fn read_until(stream: &mut TcpStream, want: &[u8]) -> Vec<u8> {
    let mut got = Vec::new();
    let mut buffer = [0u8; 4096];
    while !got.windows(want.len()).any(|w| w == want) {
        let n = stream.read(&mut buffer).expect("the game waited in vain");
        assert!(n > 0, "closed before {want:?}; got {got:?}");
        got.extend_from_slice(&buffer[..n]);
    }
    got
}

fn gmcp(message: &str) -> Vec<u8> {
    let mut wire = vec![IAC, SB, GMCP];
    wire.extend(message.as_bytes());
    wire.extend([IAC, SE]);
    wire
}

/// The next text message from `tw web`.
fn next(socket: &mut WebSocket<TcpStream>) -> String {
    loop {
        match socket.read().expect("tw web went quiet") {
            Message::Text(text) => return text.as_str().to_owned(),
            Message::Close(_) => panic!("closed"),
            _ => {}
        }
    }
}

fn next_of(socket: &mut WebSocket<TcpStream>, kind: char) -> String {
    through(socket, kind).1
}

/// Read messages until one starts with `kind`, keeping the game text before it.
fn through(socket: &mut WebSocket<TcpStream>, kind: char) -> (String, String) {
    let mut text = String::new();
    loop {
        let message = next(socket);
        if message.starts_with(kind) {
            return (text, message[1..].to_owned());
        }
        if let Some(t) = message.strip_prefix('T') {
            text += t;
        }
    }
}

fn status(response: &str) -> u16 {
    response
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("{response:?}"))
}

fn header<'a>(response: &'a str, name: &str) -> Option<&'a str> {
    response
        .lines()
        .take_while(|l| !l.is_empty())
        .find_map(|l| {
            let (n, v) = l.split_once(':')?;
            n.eq_ignore_ascii_case(name).then(|| v.trim())
        })
}

#[test]
fn the_page_is_served_with_a_strict_policy() {
    let game = Game::new();
    let web = Web::start(6561, game.port());
    // Exercise every module through HTTP. A newly imported file left out of
    // the bridge used to be invisible to the page tests running from disk.
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("web");
    let mut modules = Vec::new();
    for file in std::fs::read_dir(&folder).unwrap() {
        let name = file.unwrap().file_name().into_string().unwrap();
        if name.ends_with(".js") {
            modules.push(format!("/{name}"));
        }
    }
    modules.sort();
    let fixed = [
        "/",
        "/access.js",
        "/landscapes.webp",
        "/terrain.webp",
        "/style.css",
        "/icon.svg",
    ];
    for path in fixed.into_iter().chain(modules.iter().map(String::as_str)) {
        let response = web.get(path, "Sec-Fetch-Site: same-origin\r\n");
        assert_eq!(status(&response), 200, "{path}");
        if path.ends_with(".js") {
            assert_eq!(
                header(&response, "Content-Type"),
                Some("text/javascript; charset=utf-8")
            );
            if path != "/access.js" {
                let body = response.split_once("\r\n\r\n").unwrap().1;
                let source = std::fs::read_to_string(folder.join(&path[1..])).unwrap();
                assert_eq!(body, source, "{path}");
            }
        }
        if path.ends_with(".webp") {
            assert_eq!(header(&response, "Content-Type"), Some("image/webp"));
            let body = response.split_once("\r\n\r\n").unwrap().1;
            assert!(body.starts_with("RIFF") && body.contains("WEBP"));
        }
        let policy = header(&response, "Content-Security-Policy").unwrap();
        assert!(policy.contains("script-src 'self';"), "{policy}");
        let port = web.port;
        assert!(policy.contains(&format!(
            "connect-src 'self' ws://127.0.0.1:{port} ws://localhost:{port};"
        )));
        assert!(!policy.contains("unsafe"), "{policy}");
        assert_eq!(header(&response, "X-Frame-Options"), Some("DENY"));
        assert_eq!(header(&response, "X-Content-Type-Options"), Some("nosniff"));
    }
    let page = web.get("/", "");
    assert!(page.contains("<!doctype html>"), "{page}");
    assert!(!page.contains(&web.token), "the page holds no secret");
    assert_eq!(status(&web.get("/nothing", "")), 404);
    assert_eq!(
        status(&web.request(&format!(
            "POST / HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Length: 0\r\n\r\n",
            web.port
        ))),
        405
    );
}

#[test]
fn other_hosts_sites_origins_and_tokens_are_refused() {
    let game = Game::new();
    let web = Web::start(6562, game.port());
    let port = web.port;
    // DNS rebinding: a page whose own name now points at 127.0.0.1.
    let rebound = web.request(&format!(
        "GET / HTTP/1.1\r\nHost: attacker.example:{port}\r\n\r\n"
    ));
    assert_eq!(status(&rebound), 403);
    assert!(!rebound.contains("<html"));
    assert_eq!(status(&web.request("GET / HTTP/1.1\r\n\r\n")), 403);
    assert_eq!(status(&web.get("/", "Sec-Fetch-Site: cross-site\r\n")), 403);
    assert_eq!(
        status(&web.get("/", "Origin: http://attacker.example\r\n")),
        403
    );

    // The WebSocket: another site's page, no Origin, and wrong tokens.
    assert_eq!(
        web.socket("http://attacker.example", &web.token).err(),
        Some(403)
    );
    assert_eq!(
        web.socket(&format!("http://127.0.0.1:{}", port + 1), &web.token)
            .err(),
        Some(403)
    );
    let other = if web.token.ends_with('0') { '1' } else { '0' };
    let wrong = format!("{}{other}", &web.token[..63]);
    assert_eq!(web.socket(&web.origin(), &wrong).err(), Some(403));
    assert_eq!(web.socket(&web.origin(), "").err(), Some(403));
    let no_origin = web.request(&format!(
        "GET /ws?k={} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\n\
         Connection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n",
        web.token
    ));
    assert_eq!(status(&no_origin), 403);

    // None of these reached the game; the right one does.
    game.no_new_connection();
    let _socket = web.play();
    game.accept();
}

#[test]
fn a_game_is_played_through_the_websocket() {
    let game = Game::new();
    let web = Web::start(6563, game.port());
    let mut page = web.play();
    let mut server = game.accept();

    // The server offers GMCP and asks for a password; tw web accepts GMCP, the page hides
    // what is typed.
    server.write_all(b"Welcome to \xe9 Sanctuary\n\r").unwrap();
    server.write_all(&[IAC, WILL, GMCP]).unwrap();
    assert_eq!(next_of(&mut page, 'S'), "");
    read_until(&mut server, &[IAC, DO, GMCP]);
    page.send(Message::text(r#"GCore.Supports.Set ["Room 1","Char 1"]"#))
        .unwrap();
    read_until(
        &mut server,
        &gmcp(r#"Core.Supports.Set ["Room 1","Char 1"]"#),
    );

    server.write_all(b"Password: ").unwrap();
    server.write_all(&[IAC, WILL, ECHO]).unwrap();
    assert_eq!(next_of(&mut page, 'E'), "0");
    page.send(Message::text("Lsecret")).unwrap();
    read_until(&mut server, b"secret\r\n");
    server.write_all(&[IAC, WONT, ECHO]).unwrap();
    assert_eq!(next_of(&mut page, 'E'), "1");

    let room = r#"Room.Info {"num":3001,"name":"The \"Temple\"","exits":{"n":{"to":3002}}}"#;
    server.write_all(b"\x1b[32mThe Temple\x1b[0m\n\r").unwrap();
    server.write_all(&gmcp(room)).unwrap();
    let (text, panel) = through(&mut page, 'G');
    assert_eq!(text, "\x1b[32mThe Temple\x1b[0m\n\r");
    assert_eq!(panel, room);
    // A line is one line: a CR LF typed in it does not become a second command.
    page.send(Message::text("Lsay hi\r\nquit")).unwrap();
    read_until(&mut server, b"say hiquit\r\n");

    // Text arrives as the game's Latin-1, colours and all.
    let mut all = String::new();
    server.write_all(b"\xff\xff end\n\r").unwrap();
    while !all.contains("end") {
        if let Some(text) = next(&mut page).strip_prefix('T') {
            all += text;
        }
    }
    assert!(all.contains("\u{ff} end"), "{all:?}");

    // The game hangs up: the page is told, and its WebSocket closes.
    drop(server);
    let why = next_of(&mut page, 'X');
    assert!(why.contains("closed"), "{why}");
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        match page.read() {
            Err(tungstenite::Error::ConnectionClosed | tungstenite::Error::AlreadyClosed) => break,
            Err(tungstenite::Error::Io(_)) | Err(tungstenite::Error::Protocol(_)) => break,
            _ => assert!(Instant::now() < until, "still open"),
        }
    }
}

/// Wait until nothing listens on `port`. A program that another test is just starting holds
/// a copy of a closed listener for a moment.
fn until_refused(port: u16) {
    let end = Instant::now() + Duration::from_secs(10);
    while !matches!(TcpStream::connect(("127.0.0.1", port)),
        Err(e) if e.kind() == ErrorKind::ConnectionRefused)
    {
        assert!(Instant::now() < end, "{port} still answers");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn the_page_learns_when_nothing_is_listening() {
    let unused = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = unused.local_addr().unwrap().port();
    drop(unused);
    until_refused(port);
    let web = Web::start(6564, port);
    let mut page = web.play();
    let why = next_of(&mut page, 'X');
    assert!(why.contains("Nothing is listening"), "{why}");
}

/// A game gives its place back when the bridge sees the close.
fn when_available<T>(mut open: impl FnMut() -> Result<T, u16>) -> T {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        match open() {
            Ok(connection) => return connection,
            Err(503) if Instant::now() < until => thread::sleep(Duration::from_millis(20)),
            Err(status) => panic!("opening a game returned {status}"),
        }
    }
}

#[test]
fn messages_and_games_are_limited() {
    let game = Game::new();
    let web = Web::start(6565, game.port());

    // A message over 4 KiB ends that game, and only that one: in one frame or in pieces.
    let mut small = web.play();
    let mut small_server = game.accept();
    for in_pieces in [false, true] {
        let mut big = web.play();
        let mut big_server = game.accept();
        if in_pieces {
            let piece = |data: String, opcode: Data, last: bool| {
                Message::Frame(Frame::message(data, OpCode::Data(opcode), last))
            };
            let _ = big.send(piece(format!("L{}", "x".repeat(1999)), Data::Text, false));
            let _ = big.send(piece("x".repeat(2000), Data::Continue, false));
            let _ = big.send(piece("x".repeat(2000), Data::Continue, true));
        } else {
            let _ = big.send(Message::text(format!("L{}", "x".repeat(5000))));
        }
        let mut buffer = [0u8; 64];
        assert_eq!(
            big_server.read(&mut buffer).unwrap(),
            0,
            "the game was not closed (in pieces: {in_pieces})"
        );
    }
    small.send(Message::text("Llook")).unwrap();
    read_until(&mut small_server, b"look\r\n");

    // At most sixteen games at once.
    let mut open = vec![small];
    let mut servers = vec![small_server];
    for _ in 0..15 {
        open.push(when_available(|| web.socket(&web.origin(), &web.token)));
        servers.push(game.accept());
    }
    let browser = Posts::local(&web);
    assert_eq!(web.socket(&web.origin(), &web.token).err(), Some(503));
    assert_eq!(browser.attach(None, 1, None).err(), Some(503));
    // Both transports share the limit. A refresh can reuse the last
    // place without having to obtain a seventeenth game.
    drop(open.pop());
    drop(servers.pop());
    let last = when_available(|| browser.attach(None, 1, None));
    let last_game = game.accept();
    let mut resumed = browser.attach(Some(&last.session), 2, None).unwrap();
    assert_eq!(resumed.next().as_deref(), Some("E1"));
    assert_eq!(resumed.last, 0, "no game output to acknowledge yet");
    assert_eq!(web.socket(&web.origin(), &web.token).err(), Some(503));
    drop(last_game);
    assert!(resumed.next().unwrap().starts_with('X'));
    // The game ending releases its slot.
    when_available(|| web.socket(&web.origin(), &web.token));
}

/// `tw web` behind a proxy, which these tests play the part of. Its token is empty.
fn behind_a_proxy(port: u16, game_port: u16) -> Web {
    let mut child = Command::new(env!("CARGO_BIN_EXE_tw"))
        .args(["web", "--public-url", "https://mud.example.org"])
        .args(["--user-header", "X-Signed-In", "--bind", "0.0.0.0"])
        .args(["--port", &port.to_string()])
        .args(["--game-port", &game_port.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut line = String::new();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    output.read_line(&mut line).unwrap();
    assert_eq!(line, "https://mud.example.org/\n");
    let token = String::new();
    Web { child, port, token }
}

#[test]
fn behind_a_proxy_whoever_signed_in_plays_and_nobody_else() {
    let game = Game::new();
    let web = behind_a_proxy(6567, game.port());
    let open = |host: &str, origin: &str, user: &str| {
        let stream = TcpStream::connect(("127.0.0.1", web.port)).unwrap();
        let limit = Some(Duration::from_secs(10));
        stream.set_read_timeout(limit).unwrap();
        let mut request = "ws://mud.example.org/ws".into_client_request().unwrap();
        for (name, value) in [("Host", host), ("Origin", origin), ("X-Signed-In", user)] {
            let value = HeaderValue::from_str(value).unwrap();
            request.headers_mut().insert(name, value);
        }
        match tungstenite::client(request, stream) {
            Ok((socket, _)) => Ok(socket),
            Err(tungstenite::HandshakeError::Failure(tungstenite::Error::Http(r))) => {
                Err(r.status().as_u16())
            }
            Err(e) => panic!("{e}"),
        }
    };
    let (host, origin) = ("mud.example.org", "https://mud.example.org");
    assert_eq!(open(host, origin, "").err(), Some(403));
    assert_eq!(open(host, "https://example.org", "alice").err(), Some(403));
    let own = format!("127.0.0.1:{}", web.port);
    assert_eq!(open(&own, origin, "alice").err(), Some(403));
    assert_eq!(
        status(&web.get("/", "")),
        403,
        "by the address of the machine"
    );
    game.no_new_connection();

    let get = |path: &str| {
        web.request(&format!(
            "GET {path} HTTP/1.1\r\nHost: {host}\r\nSec-Fetch-Site: same-origin\r\n\r\n"
        ))
    };
    let access = get("/access.js");
    assert!(access.contains("export const keyed = false;"), "{access}");
    let page = get("/");
    let policy = header(&page, "Content-Security-Policy").unwrap();
    assert!(policy.contains("connect-src 'self' wss://mud.example.org;"));

    let mut page = open(host, origin, "alice").unwrap();
    let mut server = game.accept();
    page.send(Message::text("Llook")).unwrap();
    read_until(&mut server, b"look\r\n");
    let port = game.port();
    drop((server, game));
    assert_eq!(next_of(&mut page, 'X'), "The game closed the connection.");
    until_refused(port);

    // Players are not told of ports and commands that they cannot see.
    let mut page = open(host, origin, "alice").unwrap();
    let why = next_of(&mut page, 'X');
    assert_eq!(why, "The game is not running. Try again in a minute.");
}

/// A visit as it really arrives: a browser's headers, what Traefik adds, and all that
/// Authentik says about who signed in, of which `tw web` reads one.
#[test]
fn a_real_proxy_says_much_more_than_a_name() {
    let game = Game::new();
    let web = behind_a_proxy(6569, game.port());
    let token = "t".repeat(6 * 1024);
    let mut lines: Vec<String> = [
        "Host: mud.example.org",
        "User-Agent: Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) Chrome/143.0.0.0",
        "Accept: text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        "Accept-Encoding: gzip, deflate, br, zstd",
        "Accept-Language: en-US,en;q=0.9",
        "Cache-Control: max-age=0",
        "Priority: u=0, i",
        "Referer: https://auth.example.org/",
        "Sec-Ch-Ua: \"Chromium\";v=\"143\"",
        "Sec-Ch-Ua-Mobile: ?0",
        "Sec-Ch-Ua-Platform: \"macOS\"",
        "Upgrade-Insecure-Requests: 1",
        "X-Forwarded-For: 192.0.2.1",
        "X-Forwarded-Host: mud.example.org",
        "X-Forwarded-Port: 443",
        "X-Forwarded-Proto: https",
        "X-Forwarded-Server: traefik-abcde",
        "X-Real-Ip: 192.0.2.1",
        "X-Signed-In: alice",
        "X-Authentik-Email: alice@example.org",
        "X-Authentik-Entitlements: ",
        "X-Authentik-Groups: authentik Admins|players",
        "X-Authentik-Meta-App: thieves-world",
        "X-Authentik-Meta-Jwks: https://auth.example.org/application/o/thieves-world/jwks/",
        "X-Authentik-Meta-Outpost: thieves-world",
        "X-Authentik-Meta-Provider: Thieves World Proxy",
        "X-Authentik-Meta-Version: goauthentik.io/outpost/2026.8.7",
        "X-Authentik-Name: Alice Ålesund",
        "X-Authentik-Uid: 0123456789abcdef",
    ]
    .map(str::to_owned)
    .to_vec();
    lines.push(format!("X-Authentik-Jwt: {token}"));
    lines.push(format!("Cookie: authentik_proxy_0123={token}; other=1"));
    let request = |path: &str, more: &[&str]| {
        let (lines, more) = (lines.join("\r\n"), more.join("\r\n"));
        format!("GET {path} HTTP/1.1\r\n{lines}\r\n{more}\r\n\r\n")
    };
    let page = web.request(&request(
        "/",
        &[
            "Sec-Fetch-Dest: document",
            "Sec-Fetch-Mode: navigate",
            "Sec-Fetch-Site: same-site",
            "Sec-Fetch-User: ?1",
        ],
    ));
    assert_eq!(status(&page), 200, "{page}");

    let opens = request(
        "/ws",
        &[
            "Origin: https://mud.example.org",
            "Upgrade: websocket",
            "Connection: Upgrade",
            "Sec-WebSocket-Version: 13",
            "Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==",
            "Sec-WebSocket-Extensions: permessage-deflate; client_max_window_bits",
        ],
    );
    let mut stream = TcpStream::connect(("127.0.0.1", web.port)).unwrap();
    let limit = Some(Duration::from_secs(10));
    stream.set_read_timeout(limit).unwrap();
    stream.write_all(opens.as_bytes()).unwrap();
    let mut answer = [0; 12];
    stream.read_exact(&mut answer).unwrap();
    assert_eq!(&answer, b"HTTP/1.1 101");
    game.accept();
}

#[test]
fn others_reach_it_only_with_a_proxy_that_names_them() {
    for args in [
        &["--bind", "0.0.0.0"][..],
        &["--public-url", "https://mud.example.org"],
        &["--user-header", "X-Signed-In"],
        &[
            "--public-url",
            "http://mud.example.org",
            "--user-header",
            "X-Signed-In",
        ],
    ] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_tw"));
        let output = command.args(["web", "--port", "6568"]).args(args).output();
        assert_eq!(output.unwrap().status.code(), Some(2), "{args:?}");
    }
}

#[test]
fn a_port_that_browsers_refuse_is_refused() {
    let output = Command::new(env!("CARGO_BIN_EXE_tw"))
        .args(["web", "--port", "6566"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("browsers refuse"));
}

/// The same browser sends both kinds of POST. Its next attachment can
/// overlap the old one, so keep the two response readers independent.
struct Posts<'a> {
    web: &'a Web,
    headers: String,
}

struct Events {
    reader: BufReader<TcpStream>,
    session: String,
    turn: u64,
    last: u64,
    reset: bool,
    echo: bool,
}

/// Both the HTTP head and each event end with a blank line. Never read
/// the whole response into a string: the stream stays open during play.
fn record(reader: &mut BufReader<TcpStream>) -> Option<String> {
    let mut block = String::new();
    loop {
        if reader.read_line(&mut block).expect("tw web went quiet") == 0 {
            assert!(block.is_empty(), "truncated record");
            return None;
        }
        if block.ends_with("\r\n\r\n") || block.ends_with("\n\n") {
            return Some(block);
        }
    }
}

/// Send a whole POST or its final bytes. Stop at the response headers
/// even if an unexpected success leaves the connection open.
fn reply(mut wire: TcpStream, bytes: &[u8]) -> (String, BufReader<TcpStream>) {
    wire.write_all(bytes).unwrap();
    let mut reader = BufReader::new(wire);
    let head = record(&mut reader).expect("no HTTP response");
    (head, reader)
}

impl<'a> Posts<'a> {
    fn local(web: &'a Web) -> Self {
        let headers = format!(
            "Host: 127.0.0.1:{}\r\nOrigin: {}\r\nX-Tw-Key: {}\r\n",
            web.port,
            web.origin(),
            web.token
        );
        Self { web, headers }
    }

    fn post(&self, path: &str, fields: &str, body: &str) -> String {
        format!(
            "POST {path} HTTP/1.1\r\n{}{fields}Content-Length: {}\r\n\r\n{body}",
            self.headers,
            body.len()
        )
    }

    fn attach(&self, session: Option<&str>, turn: u64, after: Option<u64>) -> Result<Events, u16> {
        let mut fields = format!("X-Tw-Turn: {turn}\r\n");
        if let Some(id) = session {
            fields += &format!("X-Tw-Session: {id}\r\n");
        }
        if let Some(id) = after {
            fields += &format!("Last-Event-ID: {id}\r\n");
        }
        let request = self.post("/events", &fields, "");
        let (head, mut reader) = reply(self.web.connect(), request.as_bytes());
        let code = status(&head);
        if code != 200 {
            return Err(code);
        }
        assert!(head.starts_with("HTTP/1.1 200 "));
        assert!(
            header(&head, "Content-Type")
                .unwrap()
                .starts_with("text/event-stream")
        );
        assert!(header(&head, "Cache-Control").unwrap().contains("no-store"));
        assert!(
            header(&head, "Cache-Control")
                .unwrap()
                .contains("no-transform")
        );
        assert_eq!(header(&head, "X-Accel-Buffering"), Some("no"));
        assert_eq!(header(&head, "Content-Length"), None);
        assert_eq!(header(&head, "Transfer-Encoding"), None);
        let first = record(&mut reader).expect("no ready event");
        let data = first
            .strip_prefix("event: ready\ndata: ")
            .expect("ready must precede any id");
        let ready: serde_json::Value = serde_json::from_str(data).unwrap();
        let id = ready["session"].as_str().unwrap();
        assert_eq!(id.len(), 64);
        assert!(
            id.bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        );
        if let Some(previous) = session {
            assert_eq!(id, previous);
        }
        assert_eq!(ready["turn"], turn);
        assert_eq!(ready["resumed"], session.is_some());
        let reset = ready["reset"].as_bool().unwrap();
        if after.is_none() {
            assert!(reset, "a new document needs a snapshot");
        }
        Ok(Events {
            reader,
            session: id.to_owned(),
            turn,
            last: if reset { 0 } else { after.unwrap() },
            reset,
            echo: ready["echo"].as_bool().unwrap(),
        })
    }

    fn start(&self) -> Events {
        let fresh = self.attach(None, 1, None).unwrap();
        assert!(fresh.echo);
        fresh
    }

    fn command_request(&self, page: &Events, ordinal: u64, message: &str) -> String {
        self.post(
            "/command",
            &format!(
                "X-Tw-Session: {}\r\nX-Tw-Turn: {}\r\nX-Tw-Ordinal: {ordinal}\r\n\
                 Content-Type: text/plain; charset=UTF-8\r\n",
                page.session, page.turn
            ),
            message,
        )
    }

    fn command(&self, page: &Events, ordinal: u64, message: &str) -> u16 {
        let request = self.command_request(page, ordinal, message);
        status(&reply(self.web.connect(), request.as_bytes()).0)
    }
}

impl Events {
    fn next(&mut self) -> Option<String> {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            let frame = record(&mut self.reader)?;
            if frame.starts_with(':') {
                assert!(Instant::now() < end, "only heartbeats");
                continue;
            }
            let payload = if let Some(indexed) = frame.strip_prefix("id: ") {
                let (id, rest) = indexed.split_once('\n').unwrap();
                let id = id.parse().unwrap();
                assert!(id > self.last, "event order");
                self.last = id;
                rest
            } else {
                &frame
            };
            let data = payload.strip_prefix("data: ").expect("no data");
            return Some(serde_json::from_str(data).unwrap());
        }
    }

    /// The game may split its text at any byte. Collect it until a known
    /// control or panel, preserving every intervening non-text message.
    fn before(&mut self, marker: &str) -> (String, Vec<String>) {
        let mut text = String::new();
        let mut other = Vec::new();
        loop {
            let message = self.next().expect("game closed before marker");
            if message == marker {
                return (text, other);
            }
            if let Some(part) = message.strip_prefix('T') {
                text.push_str(part);
            } else {
                other.push(message);
            }
        }
    }

    /// A fresh GMCP packet marks the end of replay, so the test needn't
    /// guess how long to wait for an old panel or a duplicate echo.
    fn snapshot(&mut self, server: &mut TcpStream, echo: &str) -> String {
        assert_eq!(self.echo, echo == "E1", "ready must restore the input mode");
        let (text, other) = self.before(echo);
        assert_eq!(other, ["S"]);
        assert!(self.last > 0);
        let mark = format!("Core.Ping {}", self.turn);
        server.write_all(&gmcp(&mark)).unwrap();
        assert_eq!(
            self.before(&format!("G{mark}")),
            (String::new(), Vec::new())
        );
        text
    }
}

#[test]
fn a_refresh_keeps_the_game_and_echo_but_requests_fresh_panels() {
    let game = Game::new();
    let web = Web::start(6611, game.port());
    let browser = Posts::local(&web);
    let mut first = browser.start();
    let mut server = game.accept();
    server.write_all(&[IAC, WILL, GMCP]).unwrap();
    first.before("S");
    read_until(&mut server, &[IAC, DO, GMCP]);
    server.write_all(b"Password: ").unwrap();
    server.write_all(&[IAC, WILL, ECHO]).unwrap();
    assert_eq!(first.before("E0").0, "Password: ");
    read_until(&mut server, &[IAC, DO, ECHO]);
    let session = first.session.clone();
    drop(first);

    let mut login = browser.attach(Some(&session), 2, None).unwrap();
    assert_eq!(login.snapshot(&mut server, "E0"), "Password: ");
    assert_eq!(browser.command(&login, 1, "Ltest-input"), 204);
    assert_eq!(read_until(&mut server, b"\r\n"), b"test-input\r\n");
    server.write_all(&[IAC, WONT, ECHO]).unwrap();
    login.before("E1");
    read_until(&mut server, &[IAC, DONT, ECHO]);
    let room = r#"Room.Info {"num":3005}"#;
    server.write_all(b"\x1b[32mCaf\xe9\n\r").unwrap();
    server.write_all(&gmcp(room)).unwrap();
    assert_eq!(login.before(&format!("G{room}")).0, "\x1b[32mCafé\n\r");

    // Another refresh before the previous stream has gone away.
    let mut playing = browser.attach(Some(&session), 3, None).unwrap();
    let text = playing.snapshot(&mut server, "E1");
    assert!(text.ends_with("\x1b[32mCafé\n\r"));
    assert!(!text.contains("test-input"));
    let supports = r#"Core.Supports.Set ["Room 1","Char 1"]"#;
    assert_eq!(browser.command(&playing, 1, &format!("G{supports}")), 204);
    assert_eq!(read_until(&mut server, &gmcp(supports)), gmcp(supports));

    game.no_new_connection();
    drop(server);
    let last_id = playing.last;
    let last = playing.next().unwrap();
    assert!(last.starts_with('X') && last.contains("closed"), "{last}");
    assert_eq!(playing.last, last_id);
    assert_eq!(playing.next(), None);
    assert_eq!(browser.attach(Some(&session), 4, None).err(), Some(410));
    assert_eq!(browser.command(&playing, 2, "Llook"), 410);
}

#[test]
fn a_retained_event_id_replays_only_the_unseen_tail() {
    let game = Game::new();
    let web = Web::start(6612, game.port());
    let browser = Posts::local(&web);
    let mut first = browser.start();
    let mut server = game.accept();
    server.write_all(&[IAC, WILL, GMCP]).unwrap();
    first.before("S");
    read_until(&mut server, &[IAC, DO, GMCP]);
    server.write_all(b"Old town\n\r").unwrap();
    server.write_all(&gmcp("Room.Info 1")).unwrap();
    assert_eq!(first.before("GRoom.Info 1").0, "Old town\n\r");
    let checkpoint = first.last;
    assert!(checkpoint > 0);

    // Data in flight when the document disconnects. Read it here only to
    // know exactly which messages and ids the next response must repeat.
    server.write_all(b"Town gate\n\r").unwrap();
    server.write_all(&gmcp("Room.Info 2")).unwrap();
    let tail = first.before("GRoom.Info 2");
    assert_eq!(tail.0, "Town gate\n\r");
    assert!(tail.1.is_empty());
    let last = first.last;
    assert!(last > checkpoint);
    let session = first.session.clone();
    drop(first);

    let mut resumed = browser.attach(Some(&session), 2, Some(checkpoint)).unwrap();
    assert!(!resumed.reset);
    assert_eq!(resumed.before("GRoom.Info 2"), tail);
    assert_eq!(resumed.last, last);
    server.write_all(&gmcp("Room.Info 3")).unwrap();
    assert_eq!(resumed.before("GRoom.Info 3"), (String::new(), Vec::new()));
    assert!(resumed.last > last);
}

#[test]
fn commands_commit_once_in_order_only_after_the_body_on_the_current_turn() {
    let game = Game::new();
    let web = Web::start(6613, game.port());
    let browser = Posts::local(&web);
    let mut first = browser.start();
    let mut server = game.accept();
    server.write_all(&[IAC, WILL, GMCP]).unwrap();
    first.before("S");
    read_until(&mut server, &[IAC, DO, GMCP]);

    assert_eq!(browser.command(&first, 2, "Least"), 409);
    assert_eq!(browser.command(&first, 1, "Lnorth"), 204);
    assert_eq!(browser.command(&first, 1, "Lsouth"), 409);
    let pending = browser.command_request(&first, 2, "Lwest");
    let (begin, end) = pending.as_bytes().split_at(pending.len() - 2);
    let mut late = web.connect();
    late.write_all(begin).unwrap();

    // A refresh while a command is still arriving. The previous request
    // must recheck the turn before committing anything to the game.
    let id = Some(first.session.as_str());
    let current = browser.attach(id, 3, None).unwrap();
    assert_eq!(status(&reply(late, end).0), 409);
    assert_eq!(browser.attach(id, 2, None).err(), Some(409));
    assert_eq!(browser.attach(id, 3, None).err(), Some(409));
    assert_eq!(browser.command(&first, 2, "Ldown"), 409);
    assert!(first.next().is_some_and(|message| message.starts_with('X')));
    assert_eq!(first.next(), None);

    // Split the current turn's first command inside a UTF-8 character.
    // It must reach the game once, in Latin-1, as a single line.
    let say = browser.command_request(&current, 1, "Lsay café\r\nhere");
    let (begin, end) = say.as_bytes().split_at(say.find('é').unwrap() + 1);
    let mut wire = web.connect();
    wire.write_all(begin).unwrap();
    assert_eq!(browser.command(&current, 2, "Lup"), 409);
    assert_eq!(status(&reply(wire, end).0), 204);
    assert_eq!(browser.command(&current, 2, "Llook"), 204);
    assert_eq!(
        read_until(&mut server, b"look\r\n"),
        b"north\r\nsay caf\xe9here\r\nlook\r\n"
    );
}

#[test]
fn local_streams_and_commands_both_require_the_page_origin_and_key() {
    let game = Game::new();
    let web = Web::start(6614, game.port());
    let browser = Posts::local(&web);
    let first = browser.start();
    let mut server = game.accept();
    for field in ["Origin:", "X-Tw-Key:"] {
        let headers = browser
            .headers
            .split_inclusive('\n')
            .filter(|line| !line.starts_with(field))
            .collect();
        let incomplete = Posts { web: &web, headers };
        assert_eq!(incomplete.attach(None, 1, None).err(), Some(403), "{field}");
        assert_eq!(incomplete.command(&first, 1, "Lwest"), 403, "{field}");
    }
    game.no_new_connection();
    assert_eq!(browser.command(&first, 1, "Llook"), 204);
    assert_eq!(read_until(&mut server, b"look\r\n"), b"look\r\n");
}

#[test]
fn proxy_streams_and_commands_stay_with_the_signed_in_player() {
    let game = Game::new();
    let web = behind_a_proxy(6615, game.port());
    let signed = |name| Posts {
        web: &web,
        headers: format!(
            "Host: mud.example.org\r\nOrigin: https://mud.example.org\r\nX-Signed-In: {name}\r\n"
        ),
    };
    let (a, b, guest) = (signed("alice"), signed("bob"), signed(""));
    let first = a.start();
    let mut first_game = game.accept();
    let second = b.start();
    let mut second_game = game.accept();
    assert_ne!(first.session, second.session);
    assert_eq!(guest.attach(None, 1, None).err(), Some(403));
    assert_eq!(guest.command(&first, 1, "Lwest"), 403);
    assert_eq!(b.attach(Some(&first.session), 2, None).err(), Some(410));
    assert_eq!(b.command(&first, 1, "Least"), 410);

    let resumed = a.attach(Some(&first.session), 2, None).unwrap();
    game.no_new_connection();
    assert_eq!(a.command(&resumed, 1, "Lnorth"), 204);
    assert_eq!(b.command(&second, 1, "Lsouth"), 204);
    assert_eq!(read_until(&mut first_game, b"north\r\n"), b"north\r\n");
    assert_eq!(read_until(&mut second_game, b"south\r\n"), b"south\r\n");
}

#[test]
fn invalid_stream_requests_leave_the_next_command_available() {
    let game = Game::new();
    let web = Web::start(6616, game.port());
    let browser = Posts::local(&web);
    let code = |request: &str| status(&reply(web.connect(), request.as_bytes()).0);
    let fresh = browser.post("/events", "X-Tw-Turn: 1\r\n", "");
    assert_eq!(code(&fresh.replace("Content-Length: 0\r\n", "")), 400);
    assert_eq!(code(&browser.post("/events", "X-Tw-Turn: 1\r\n", "a")), 400);
    for turn in [0, 2, 1 << 53] {
        assert_eq!(browser.attach(None, turn, None).err(), Some(400));
    }
    game.no_new_connection();

    let page = browser.start();
    let mut server = game.accept();
    let id = Some(page.session.as_str());
    assert_eq!(browser.attach(id, 2, Some(0)).err(), Some(400));
    assert_eq!(browser.attach(id, 1 << 53, None).err(), Some(400));
    assert_eq!(browser.command(&page, 1 << 53, "Llook"), 400);
    assert_eq!(browser.command(&page, 1, ""), 400);
    assert_eq!(browser.command(&page, 1, "X"), 400);
    let valid = browser.command_request(&page, 1, "Llook");
    assert_eq!(code(&valid.replace("text/plain", "application/json")), 400);

    let limit = format!("L{}", "x".repeat(4095));
    assert_eq!(browser.command(&page, 1, &format!("{limit}x")), 413);
    assert_eq!(browser.command(&page, 1, &limit), 204);
    let next = browser.command_request(&page, 2, "Llook");
    assert_eq!(code(&next.replace("; charset=UTF-8", "")), 204);
    // The telnet bridge has its own, shorter bound on a typed line.
    let delivered = read_until(&mut server, b"look\r\n");
    assert_eq!(
        delivered,
        format!("{}\r\nlook\r\n", "x".repeat(1024)).as_bytes()
    );
}

#[test]
fn an_evicted_cursor_restores_bounded_text_and_current_panels() {
    let game = Game::new();
    let web = Web::start(6617, game.port());
    let browser = Posts::local(&web);
    let mut first = browser.start();
    let mut server = game.accept();
    server.write_all(&[IAC, WILL, GMCP]).unwrap();
    first.before("S");
    read_until(&mut server, &[IAC, DO, GMCP]);
    let checkpoint = first.last;

    // Cross the history byte limit in batches. The receipt of each
    // marker keeps the reader caught up regardless of TCP read sizes.
    server.write_all(b"Old map\n\r").unwrap();
    let mut batch = vec![b'.'; 24 * 1024];
    batch.extend(gmcp("Room.Info 1"));
    for _ in 0..12 {
        server.write_all(&batch).unwrap();
        first.before("GRoom.Info 1");
    }
    server.write_all(b"New map\n\r").unwrap();
    server.write_all(&gmcp("Room.Info 2")).unwrap();
    first.before("GRoom.Info 2");
    let mut fresh = browser
        .attach(Some(&first.session), 2, Some(checkpoint))
        .unwrap();
    assert!(fresh.reset);
    let text = fresh.snapshot(&mut server, "E1");
    assert!(text.len() <= 32 * 1024);
    assert!(!text.contains("Old map"));
    assert!(text.ends_with("New map\n\r"));
}

#[test]
fn a_game_ending_during_handoff_delivers_final_output_only_to_the_new_turn() {
    let game = Game::new();
    let web = Web::start(6618, game.port());
    let browser = Posts::local(&web);
    let mut first = browser.start();
    let mut server = game.accept();
    server.write_all(&[IAC, WILL, GMCP]).unwrap();
    first.before("S");
    read_until(&mut server, &[IAC, DO, GMCP]);
    server.write_all(b"Before handoff\n\r").unwrap();
    server.write_all(&gmcp("Room.Info 1")).unwrap();
    assert_eq!(first.before("GRoom.Info 1").0, "Before handoff\n\r");
    let checkpoint = first.last;

    // Hand off to turn 2 while turn 1 is still open, then end the game with final text.
    let mut second = browser
        .attach(Some(&first.session), 2, Some(checkpoint))
        .unwrap();
    assert!(!second.reset);
    server.write_all(b"Final farewell\n\r").unwrap();
    drop(server);

    // Turn 2 receives the final unread output followed by the game-closed reason.
    let (tail, other) = second.before("XThe game closed the connection.");
    assert_eq!(tail, "Final farewell\n\r");
    assert!(other.is_empty(), "{other:?}");
    assert_eq!(second.next(), None);

    // Turn 1 was already superseded and must be told it was replaced without final output.
    assert_eq!(
        first.next().as_deref(),
        Some("XThis game continued in another page.")
    );
    assert_eq!(first.next(), None);
}

#[test]
fn the_wiki_is_served_with_all_pages_and_strict_policy() {
    let game = Game::new();
    let web = Web::start(6619, game.port());
    let port = web.port;

    for (path, want_type) in [
        ("/wiki", "text/html; charset=utf-8"),
        ("/wiki/", "text/html; charset=utf-8"),
        ("/wiki?q=Sanctuary", "text/html; charset=utf-8"),
        ("/wiki.js", "text/javascript; charset=utf-8"),
        ("/wiki-links.js", "text/javascript; charset=utf-8"),
        ("/wiki.css", "text/css; charset=utf-8"),
        ("/wiki-data.js", "text/javascript; charset=utf-8"),
    ] {
        let response = web.get(path, "Sec-Fetch-Site: same-origin\r\n");
        assert_eq!(status(&response), 200, "{path}");
        assert_eq!(header(&response, "Content-Type"), Some(want_type), "{path}");
        let policy = header(&response, "Content-Security-Policy").unwrap();
        assert!(policy.contains("script-src 'self';"), "{path}: {policy}");
        assert!(!policy.contains("unsafe"), "{path}: {policy}");
        assert_eq!(header(&response, "X-Frame-Options"), Some("DENY"), "{path}");
        assert_eq!(
            header(&response, "X-Content-Type-Options"),
            Some("nosniff"),
            "{path}"
        );
    }

    let wiki_html = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("web")
            .join("wiki.html"),
    )
    .unwrap();
    let query_response = web.get("/wiki?q=Sanctuary", "Sec-Fetch-Site: same-origin\r\n");
    assert_eq!(status(&query_response), 200);
    assert_eq!(
        query_response.split_once("\r\n\r\n").unwrap().1,
        wiki_html,
        "/wiki?q=Sanctuary must serve wiki.html"
    );

    let data_response = web.get("/wiki-data.js", "Sec-Fetch-Site: same-origin\r\n");
    let body = data_response.split_once("\r\n\r\n").unwrap().1;
    assert!(!body.contains("</"), "closing tag sequence must be escaped");
    let json = body
        .strip_prefix("export const WIKI_PAGES = ")
        .and_then(|s| s.strip_suffix(";\n"))
        .expect("/wiki-data.js must export WIKI_PAGES");
    let pages: Vec<serde_json::Value> = serde_json::from_str(json).unwrap();
    let expected_ids = [
        "Home",
        "Getting-Started",
        "Web-Client-Manual",
        "Command-Reference",
        "Combat-and-Equipment",
        "Classes-and-Races",
        "Spells-and-Skills",
        "Guilds-and-Clans",
        "World-and-Zones",
        "Glossary",
        "Builder-and-Gods-Manual",
    ];
    let got_ids: Vec<&str> = pages.iter().map(|p| p["id"].as_str().unwrap()).collect();
    assert_eq!(got_ids, expected_ids);
    let wiki_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("docs")
        .join("wiki");
    for page in &pages {
        let file = page["file"].as_str().unwrap();
        let title = page["title"].as_str().unwrap();
        let category = page["category"].as_str().unwrap();
        let markdown = page["markdown"].as_str().unwrap();
        assert!(!title.is_empty() && !category.is_empty());
        assert!(!markdown.is_empty(), "{file} markdown is empty");
        let on_disk = std::fs::read_to_string(wiki_dir.join(file)).unwrap();
        assert_eq!(markdown, on_disk, "{file}");
    }

    // Wrong Host and cross-site requests are refused for both /wiki and /wiki-data.js.
    for path in ["/wiki", "/wiki-data.js"] {
        let bad_host = web.request(&format!(
            "GET {path} HTTP/1.1\r\nHost: attacker.example:{port}\r\n\r\n"
        ));
        assert_eq!(status(&bad_host), 403, "{path} wrong host");
        assert_eq!(
            status(&web.get(path, "Sec-Fetch-Site: cross-site\r\n")),
            403,
            "{path} cross-site"
        );
        assert_eq!(
            status(&web.get(path, "Origin: http://attacker.example\r\n")),
            403,
            "{path} foreign origin"
        );
    }

    drop(web);
    until_refused(6619);

    // Behind a proxy, top-level document navigation to /wiki with Sec-Fetch-Site: same-site succeeds,
    // while non-navigation or script fetches remain refused.
    let proxied = behind_a_proxy(6619, game.port());
    let nav = |path: &str, mode: &str, dest: &str| {
        proxied.request(&format!(
            "GET {path} HTTP/1.1\r\nHost: mud.example.org\r\n\
             Sec-Fetch-Site: same-site\r\nSec-Fetch-Mode: {mode}\r\n\
             Sec-Fetch-Dest: {dest}\r\n\r\n"
        ))
    };
    assert_eq!(status(&nav("/wiki", "navigate", "document")), 200);
    assert_eq!(status(&nav("/wiki/", "navigate", "document")), 200);
    assert_eq!(
        status(&nav("/wiki?q=Sanctuary", "navigate", "document")),
        200
    );
    assert_eq!(status(&nav("/wiki", "no-cors", "script")), 403);
    assert_eq!(status(&nav("/wiki-data.js", "navigate", "document")), 403);
    let proxied_data = proxied.request(
        "GET /wiki-data.js HTTP/1.1\r\nHost: mud.example.org\r\n\
         Sec-Fetch-Site: same-origin\r\n\r\n",
    );
    assert_eq!(status(&proxied_data), 200);
}
