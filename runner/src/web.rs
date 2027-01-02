//! `tw web`: play in a browser, with a map.
//!
//! A small web server, on 127.0.0.1 unless told otherwise, serves the page, whose files are built into `tw`
//! (`runner/web/`). Server-Sent Events carry game messages, with one POST per input. A
//! reload can take over a game for one minute after the old stream detaches. Older pages
//! use a WebSocket. Both share the telnet protocol and GMCP (compat/0063-gmcp.patch), so the page learns where the
//! player is and how they are, and draws the map.
//!
//! Whoever can talk to the game port can play, and with `tw serve --no-passwords` play any
//! character, gods included. So that only the person who started `tw web` can:
//!
//! - it listens on 127.0.0.1 only;
//! - every request must name this server in `Host` (`127.0.0.1:PORT` or `localhost:PORT`),
//!   which a page that points its own name at 127.0.0.1 (DNS rebinding) cannot do;
//! - a request that says where it comes from (`Origin`, `Sec-Fetch-Site`) must come from
//!   this server's own page, and each game request must give its `Origin`;
//! - each game request must carry the token that `tw web` prints in the address, compared in
//!   constant time. The page reads it from the address's fragment, which browsers never
//!   send to a server, and sends it in a request header for the stream and commands.
//!
//! With `--public-url` it is for others instead, behind a proxy that holds that https
//! address and signs people in ([`Guard::Proxied`]). The proxy decides who may play, so there
//! is no token, and only the proxy may be able to reach this server. What stays: every
//! request must name the public address, and the WebSocket must come from its page and carry
//! the header in which the proxy says who signed in. That header proves nothing against
//! someone who can reach this server directly. It makes a proxy that has stopped asking
//! people to sign in shut everyone out, instead of letting everyone in.
//!
//! The page's files are the same for everyone and hold nothing secret. Every response
//! forbids inline script, framing and loading from anywhere else ([`Guard::policy`]).
//!
//! Between the page and `tw web`, each WebSocket message is text whose first character
//! says what it is:
//!
//! - to the page: `T` game text (each byte of the game's Latin-1 as one character), `G` a
//!   GMCP message (`Package.Message` and its JSON), `S` GMCP has started, `E0` the server
//!   echoes what is typed (a password follows) and `E1` it stops, `X` the game connection
//!   has ended, and why;
//! - from the page: `L` a line to send to the game, `G` a GMCP message to send.

mod history;
mod lease;
mod stream;
mod wiki;

use std::fmt::Write as _;
use std::fs::File;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, SocketAddrV4, TcpListener, TcpStream};
use std::os::fd::AsRawFd;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use tungstenite::protocol::{Role, WebSocketConfig};
use tungstenite::{Message, WebSocket};

use machine::signals;

use crate::error::{Context, Error, Result};
use crate::telnet;
use crate::telnet::page::from_page;

use rules::web::{self as policy, Refusal};

/// The game on 6000, its `who` service on 6001, the page on 6002.
pub const DEFAULT_PORT: u16 = 6002;

/// Ports from 1025 up that browsers refuse to load anything from (the Fetch standard's
/// "bad ports").
const BAD_PORTS: &[u16] = &[
    1719, 1720, 1723, 2049, 3659, 4045, 4190, 5060, 5061, 6000, 6566, 6665, 6666, 6667, 6668, 6669,
    6679, 6697, 10080,
];

/// Connections at once: loading the page takes a few, and each game one.
const MAX_CONNECTIONS: usize = 64;
/// Games played through this server at once.
const MAX_GAMES: usize = 16;
/// A request's head: the request line and its headers. A browser and a proxy that signs
/// people in send some 35 headers between them, with a signed token and cookies of
/// several KiB each.
const HEAD_MAX: usize = 64 * 1024;
const HEADERS_MAX: usize = 128;
/// How long a browser has to send a request's head, and to take a response.
const PATIENCE: Duration = Duration::from_secs(10);
/// The longest message the page may send. A typed line is far shorter: the game keeps 254
/// characters of one.
const FROM_PAGE_MAX: usize = 4 * 1024;
/// What may wait for a page that does not keep up, before its game is closed: far more
/// than the game sends in minutes.
const TO_PAGE_MAX: usize = 4 << 20;

/// How a page that has gone without a word is noticed: a phone out of reach, say. Until then
/// it would hold one of the [`MAX_GAMES`]. It also keeps a quiet connection from being
/// dropped on the way.
#[derive(Clone, Copy)]
struct Heartbeat {
    /// A browser answers a ping by itself, also for a page in the background.
    ping_every: Duration,
    /// Without anything from the page for this long, it is gone.
    silence_max: Duration,
}

const HEARTBEAT: Heartbeat = Heartbeat {
    ping_every: Duration::from_secs(30),
    silence_max: Duration::from_secs(90),
};

// ---- Who may use this server ---------------------------------------------------------------

/// The secret in the address that `tw web` prints, which the page must pass on.
struct Token(String);

impl Token {
    fn new() -> io::Result<Token> {
        let mut bytes = [0u8; 32];
        File::open("/dev/urandom")?.read_exact(&mut bytes)?;
        let mut hex = String::with_capacity(64);
        for b in bytes {
            let _ = write!(hex, "{b:02x}");
        }
        Ok(Token(hex))
    }

    /// In constant time, so that how long a refusal takes says nothing about the token.
    fn is(&self, given: &str) -> bool {
        same(self.0.as_bytes(), given.as_bytes())
    }
}

/// Equal, looking at every byte whatever the first difference: the length is not secret.
fn same(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut difference = 0u8;
    for (x, y) in a.iter().zip(b) {
        difference |= std::hint::black_box(x ^ y);
    }
    difference == 0
}

/// Witness that an ordinary request passed [`Guard::admit`].
#[derive(Debug, PartialEq, Eq)]
struct Admitted;

/// Witness that a game request passed [`Guard::admit_game`].
#[derive(Debug, PartialEq, Eq)]
struct AdmittedGame<'h>(Option<&'h str>);

/// Who may use this server: the policy, apart from the serving.
enum Guard {
    /// The person who started it, on this machine: whoever has the token.
    Local { port: u16, token: Token },
    /// Whoever the proxy in front lets through.
    Proxied(Public),
}

/// Where a proxy that signs people in offers this server.
#[derive(Clone, Debug)]
pub struct Public {
    /// The host of its https address, and the port if it is not 443.
    pub host: PublicHost,
    /// The header in which the proxy says who signed in. It must drop the one a browser sends.
    pub user_header: String,
    /// Where this server listens for the proxy.
    pub bind: IpAddr,
}

/// `HOST` or `HOST:PORT` of an https address, in lower case.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicHost(String);

impl std::str::FromStr for PublicHost {
    type Err = &'static str;

    /// From the whole address, `https://HOST` or `https://HOST:PORT`. The host ends up in
    /// headers, so it is held to the characters that a name can have.
    fn from_str(url: &str) -> std::result::Result<PublicHost, Self::Err> {
        const WANTED: &str = "expected https://HOST, without a path";
        let authority = url.strip_prefix("https://").ok_or(WANTED)?;
        let authority = authority.strip_suffix('/').unwrap_or(authority);
        let (host, port) = match authority.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        };
        let named = !host.is_empty()
            && host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
        if !named || port.is_some_and(|p| p.parse::<u16>().is_err()) {
            return Err(WANTED);
        }
        // Browsers leave out the usual port.
        let authority = authority.strip_suffix(":443").unwrap_or(authority);
        Ok(PublicHost(authority.to_ascii_lowercase()))
    }
}

impl Guard {
    /// Whether `authority` is this server's own name: `127.0.0.1:PORT` or `localhost:PORT`,
    /// or the public one.
    fn is_us(&self, authority: &str) -> bool {
        match self {
            Guard::Local { port: own, .. } => {
                let Some((host, port)) = authority.rsplit_once(':') else {
                    return false;
                };
                port == own.to_string()
                    && (host == "127.0.0.1" || host.eq_ignore_ascii_case("localhost"))
            }
            Guard::Proxied(public) => authority.eq_ignore_ascii_case(&public.host.0),
        }
    }

    fn is_our_origin(&self, origin: &str) -> bool {
        let scheme = match self {
            Guard::Local { .. } => "http://",
            Guard::Proxied(_) => "https://",
        };
        origin.strip_prefix(scheme).is_some_and(|a| self.is_us(a))
    }

    fn mode(&self) -> policy::Mode {
        match self {
            Guard::Local { .. } => policy::Mode::Local,
            Guard::Proxied(_) => policy::Mode::Proxied,
        }
    }

    fn classify(&self, head: &Head) -> policy::Request {
        let host_is_us = matches!(head.only("host"), Some(Some(host)) if self.is_us(host));
        let origin = match head.only("origin") {
            None => policy::Origin::Absent,
            Some(Some(origin)) if self.is_our_origin(origin) => policy::Origin::Ours,
            _ => policy::Origin::Other,
        };
        let fetch_site = match head.only("sec-fetch-site") {
            None => policy::FetchSite::Absent,
            Some(Some("same-origin")) => policy::FetchSite::SameOrigin,
            Some(Some("none")) => policy::FetchSite::None,
            _ => policy::FetchSite::Other,
        };
        let opens_the_page = matches!(head.path.as_str(), "/" | "/wiki" | "/wiki/")
            && head.only("sec-fetch-mode") == Some(Some("navigate"))
            && head.only("sec-fetch-dest") == Some(Some("document"));
        policy::Request {
            host_is_us,
            origin,
            fetch_site,
            opens_the_page,
        }
    }

    /// Any request: it must name this server, and if it says where it comes from, come
    /// from this server's page (or from the address bar: `Sec-Fetch-Site: none`). People come
    /// to a public page from elsewhere, though: from the site where they signed in, or by a
    /// link. The page itself holds nothing secret and cannot be framed.
    fn admit(&self, head: &Head) -> std::result::Result<(), Refusal> {
        policy::admit(self.mode(), self.classify(head))
    }

    /// Admit an ordinary request and mint the [`Admitted`] witness required to serve assets.
    fn admit_request(&self, head: &Head) -> std::result::Result<Admitted, Refusal> {
        self.admit(head).map(|()| Admitted)
    }

    /// A game request must give its `Origin`, which browsers always send, and the
    /// token or the name of who signed in. Returns that name, for the log.
    fn admit_game<'h>(&self, head: &'h Head) -> std::result::Result<Option<&'h str>, Refusal> {
        let (credentials, user) = match self {
            Guard::Local { token, .. } => (
                policy::GameCredentials {
                    token_matches: match head.path.as_str() {
                        "/ws" => head.query_value("k"),
                        _ => head.only("x-tw-key").flatten(),
                    }
                    .is_some_and(|given| token.is(given)),
                    has_user: false,
                },
                None,
            ),
            Guard::Proxied(public) => {
                let user = match head.only(&public.user_header.to_ascii_lowercase()) {
                    Some(Some(user)) if !user.is_empty() => Some(user),
                    _ => None,
                };
                (
                    policy::GameCredentials {
                        token_matches: false,
                        has_user: user.is_some(),
                    },
                    user,
                )
            }
        };
        policy::admit_game(self.mode(), self.classify(head), credentials)?;
        Ok(user)
    }

    fn admit_game_witness<'h>(
        &self,
        head: &'h Head,
    ) -> std::result::Result<AdmittedGame<'h>, Refusal> {
        self.admit_game(head).map(AdmittedGame)
    }

    /// The Content-Security-Policy of every response: scripts and styles only from the
    /// page's own files, never inline; no framing; connections only to this server.
    fn policy(&self) -> String {
        let connect = match self {
            Guard::Local { port, .. } => format!("ws://127.0.0.1:{port} ws://localhost:{port}"),
            Guard::Proxied(public) => format!("wss://{}", public.host.0),
        };
        format!(
            "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; \
             connect-src 'self' {connect}; base-uri 'none'; \
             form-action 'none'; frame-ancestors 'none'"
        )
    }

    /// The address to open, with the token in the fragment if one is needed.
    fn address(&self) -> String {
        match self {
            Guard::Local { port, token } => format!("http://127.0.0.1:{port}/#k={}", token.0),
            Guard::Proxied(public) => format!("https://{}/", public.host.0),
        }
    }

    /// `/access.js`: what the page must know of this policy.
    fn script(&self) -> String {
        let keyed = matches!(self, Guard::Local { .. });
        format!(
            "// Whether the page needs the key from the address that tw web printed.\n\
             export const keyed = {keyed};\n"
        )
    }

    /// What a player is told when the game cannot be reached. A game that is just ending may
    /// reset a connection instead of refusing it.
    fn no_game(&self, game: SocketAddrV4, error: &io::Error) -> String {
        match self {
            Guard::Local { .. } if error.kind() == io::ErrorKind::ConnectionRefused => {
                format!("Nothing is listening on {game}. Is `tw serve` running?")
            }
            Guard::Local { .. } => format!("Cannot connect to the game on {game}: {error}"),
            Guard::Proxied(_) => "The game is not running. Try again in a minute.".to_owned(),
        }
    }
}

// ---- Requests -------------------------------------------------------------------------------

/// A request's head, parsed.
#[derive(Debug)]
struct Head {
    method: String,
    path: String,
    query: String,
    /// Names in lower case.
    headers: Vec<(String, String)>,
}

impl Head {
    /// The header `name`: `None` when absent, `Some(None)` when given more than once.
    fn only(&self, name: &str) -> Option<Option<&str>> {
        let mut found = self.headers.iter().filter(|(n, _)| n == name);
        let first = found.next()?;
        Some(found.next().is_none().then_some(first.1.as_str()))
    }

    /// Whether the header `name` holds `word` in its comma-separated list, in any case.
    fn has_word(&self, name: &str, word: &str) -> bool {
        self.headers
            .iter()
            .filter(|(n, _)| n == name)
            .flat_map(|(_, v)| v.split(','))
            .any(|w| w.trim().eq_ignore_ascii_case(word))
    }

    fn query_value(&self, key: &str) -> Option<&str> {
        self.query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v)
    }
}

/// What came in on a connection.
#[derive(Debug)]
enum Request {
    /// A head, and whatever followed it in the same reads.
    Head(Head, Vec<u8>),
    /// Something that is not a request this server takes, with the status to answer.
    Bad(u16),
    /// The browser closed the connection or took too long.
    Gone,
}

/// Read a request's head, at most [`HEAD_MAX`] bytes of it.
fn read_head(stream: &mut impl Read) -> Request {
    let mut bytes = Vec::with_capacity(1024);
    let mut chunk = [0u8; 4096];
    let end = loop {
        if let Some(at) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
            break at + 4;
        }
        if bytes.len() > HEAD_MAX {
            return Request::Bad(431);
        }
        match stream.read(&mut chunk) {
            Ok(0) => return Request::Gone,
            Ok(n) => bytes.extend_from_slice(&chunk[..n]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return Request::Gone,
        }
    };
    if end > HEAD_MAX {
        return Request::Bad(431);
    }
    let mut headers = [httparse::EMPTY_HEADER; HEADERS_MAX];
    let mut parsed = httparse::Request::new(&mut headers);
    match parsed.parse(&bytes[..end]) {
        Ok(httparse::Status::Complete(_)) => {}
        Err(httparse::Error::TooManyHeaders) => return Request::Bad(431),
        _ => return Request::Bad(400),
    }
    let (Some(method), Some(target)) = (parsed.method, parsed.path) else {
        return Request::Bad(400);
    };
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let mut list = Vec::new();
    for header in parsed.headers.iter() {
        let Ok(value) = std::str::from_utf8(header.value) else {
            return Request::Bad(400);
        };
        list.push((header.name.to_ascii_lowercase(), value.trim().to_owned()));
    }
    let head = Head {
        method: method.to_owned(),
        path: path.to_owned(),
        query: query.to_owned(),
        headers: list,
    };
    Request::Head(head, bytes[end..].to_vec())
}

// ---- Responses ------------------------------------------------------------------------------

struct Asset {
    path: &'static str,
    kind: &'static str,
    body: &'static [u8],
}

const SCRIPT: &str = "text/javascript; charset=utf-8";

// Keep each public module's route tied to its source at compile time.
// Only files explicitly registered here can be served by the bridge.
macro_rules! script {
    ($module:literal) => {
        Asset {
            path: concat!("/", $module, ".js"),
            kind: SCRIPT,
            body: include_bytes!(concat!("../web/", $module, ".js")),
        }
    };
}

/// The page's files, built into `tw`. `/access.js` is made by [`Guard::script`] and
/// `/wiki-data.js` by [`wiki::module_js`].
const ASSETS: &[Asset] = &[
    Asset {
        path: "/",
        kind: "text/html; charset=utf-8",
        body: include_bytes!("../web/index.html"),
    },
    Asset {
        path: "/wiki",
        kind: "text/html; charset=utf-8",
        body: include_bytes!("../web/wiki.html"),
    },
    Asset {
        path: "/wiki/",
        kind: "text/html; charset=utf-8",
        body: include_bytes!("../web/wiki.html"),
    },
    Asset {
        path: "/style.css",
        kind: "text/css; charset=utf-8",
        body: include_bytes!("../web/style.css"),
    },
    Asset {
        path: "/wiki.css",
        kind: "text/css; charset=utf-8",
        body: include_bytes!("../web/wiki.css"),
    },
    script!("text"),
    script!("map"),
    script!("styles"),
    script!("stream"),
    script!("scenery"),
    script!("tabletop"),
    script!("mesh"),
    script!("room"),
    script!("gestures"),
    script!("miniature"),
    script!("motion"),
    script!("effects"),
    script!("appearance"),
    script!("figure"),
    script!("character"),
    script!("walk"),
    script!("panels"),
    script!("visit"),
    script!("app"),
    script!("wiki"),
    script!("wiki-links"),
    Asset {
        path: "/landscapes.webp",
        kind: "image/webp",
        body: include_bytes!("../web/landscapes.webp"),
    },
    Asset {
        path: "/terrain.webp",
        kind: "image/webp",
        body: include_bytes!("../web/terrain.webp"),
    },
    Asset {
        path: "/icon.svg",
        kind: "image/svg+xml",
        body: include_bytes!("../web/icon.svg"),
    },
];

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        410 => "Gone",
        413 => "Content Too Large",
        426 => "Upgrade Required",
        431 => "Request Header Fields Too Large",
        _ => "Service Unavailable",
    }
}

/// Send a whole response and close: no request shares a connection with another.
fn respond_admitted(
    stream: &mut TcpStream,
    guard: &Guard,
    status: u16,
    kind: &str,
    body: &[u8],
    _admitted: Admitted,
) {
    respond(stream, guard, status, kind, body);
}

/// Shared by complete responses and the close-delimited event stream.
fn headers(guard: &Guard, status: u16, kind: &str, length: Option<usize>) -> String {
    let mut head = format!(
        "HTTP/1.1 {status} {}\r\n\
         Content-Type: {kind}\r\n\
         Cache-Control: no-store, no-transform\r\n\
         X-Content-Type-Options: nosniff\r\n\
         Referrer-Policy: no-referrer\r\n\
         X-Frame-Options: DENY\r\n\
         Cross-Origin-Opener-Policy: same-origin\r\n\
         Cross-Origin-Resource-Policy: same-origin\r\n\
         Content-Security-Policy: {}\r\n\
         Connection: close\r\n",
        reason(status),
        guard.policy(),
    );
    match length {
        Some(n) if status != 204 => {
            let _ = write!(head, "Content-Length: {n}\r\n");
        }
        None => head += "X-Accel-Buffering: no\r\n",
        _ => {}
    }
    if status == 405 {
        head += "Allow: GET\r\n";
    }
    head + "\r\n"
}

fn respond(stream: &mut TcpStream, guard: &Guard, status: u16, kind: &str, body: &[u8]) {
    let head = headers(guard, status, kind, Some(body.len()));
    let _ = stream
        .write_all(head.as_bytes())
        .and_then(|()| stream.write_all(body))
        .and_then(|()| stream.flush());
    let _ = stream.shutdown(Shutdown::Write);
}

fn refuse(stream: &mut TcpStream, guard: &Guard, status: u16, why: &str) {
    respond(
        stream,
        guard,
        status,
        "text/plain; charset=utf-8",
        why.as_bytes(),
    );
}

// ---- Serving --------------------------------------------------------------------------------

/// One of a limited number of places, given back when dropped.
struct Slot(Arc<AtomicUsize>);

impl Slot {
    fn take(count: &Arc<AtomicUsize>, most: usize) -> Option<Slot> {
        if count.fetch_add(1, Ordering::SeqCst) >= most {
            count.fetch_sub(1, Ordering::SeqCst);
            return None;
        }
        Some(Slot(Arc::clone(count)))
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

struct Server {
    guard: Guard,
    game: SocketAddrV4,
    games: Arc<AtomicUsize>,
    streams: stream::Streams,
}

impl Server {
    /// Answer one connection.
    fn serve(&self, mut stream: TcpStream) {
        let _ = stream.set_read_timeout(Some(PATIENCE));
        let _ = stream.set_write_timeout(Some(PATIENCE));
        let (head, rest) = match read_head(&mut stream) {
            Request::Head(head, rest) => (head, rest),
            Request::Bad(status) => {
                return refuse(&mut stream, &self.guard, status, reason(status));
            }
            Request::Gone => return,
        };
        let Ok(admitted) = self.guard.admit_request(&head) else {
            return refuse(&mut stream, &self.guard, 403, "Refused");
        };
        if head.method == "POST" && matches!(head.path.as_str(), "/events" | "/command") {
            let Ok(game) = self.guard.admit_game_witness(&head) else {
                return refuse(&mut stream, &self.guard, 403, "Refused");
            };
            return match stream::serve(self, &mut stream, &head, rest, game) {
                Ok(stream::Reply::Streaming) => (),
                Ok(stream::Reply::Accepted) => {
                    respond_admitted(&mut stream, &self.guard, 204, "text/plain", b"", admitted)
                }
                Err(code) => refuse(&mut stream, &self.guard, code, reason(code)),
            };
        }
        if head.method != "GET" {
            return refuse(&mut stream, &self.guard, 405, "Only GET");
        }
        if head.path == "/ws" {
            return self.upgrade(stream, &head, rest, admitted);
        }
        if head.path == "/access.js" {
            let script = self.guard.script();
            return respond_admitted(
                &mut stream,
                &self.guard,
                200,
                SCRIPT,
                script.as_bytes(),
                admitted,
            );
        }
        if head.path == "/wiki-data.js" {
            return respond_admitted(
                &mut stream,
                &self.guard,
                200,
                SCRIPT,
                wiki::module_js().as_bytes(),
                admitted,
            );
        }
        match ASSETS.iter().find(|a| a.path == head.path) {
            Some(asset) => respond_admitted(
                &mut stream,
                &self.guard,
                200,
                asset.kind,
                asset.body,
                admitted,
            ),
            None => refuse(&mut stream, &self.guard, 404, "Not found"),
        }
    }

    /// The WebSocket to the game (RFC 6455), and the game behind it.
    fn upgrade(&self, mut stream: TcpStream, head: &Head, rest: Vec<u8>, _admitted: Admitted) {
        let Ok(admitted_game) = self.guard.admit_game_witness(head) else {
            return refuse(&mut stream, &self.guard, 403, "Refused");
        };
        let key = match head.only("sec-websocket-key") {
            Some(Some(key))
                if head.has_word("upgrade", "websocket")
                    && head.has_word("connection", "upgrade")
                    && head.only("sec-websocket-version") == Some(Some("13")) =>
            {
                key.to_owned()
            }
            _ => return refuse(&mut stream, &self.guard, 426, "A WebSocket, version 13"),
        };
        let Some(_slot) = Slot::take(&self.games, MAX_GAMES) else {
            return refuse(&mut stream, &self.guard, 503, "Too many games are open");
        };
        let accept = tungstenite::handshake::derive_accept_key(key.as_bytes());
        let answer = format!(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
             Sec-WebSocket-Accept: {accept}\r\n\r\n"
        );
        if stream.write_all(answer.as_bytes()).is_err() {
            return;
        }
        // What a proxy says is a name still must not write lines of its own in the log.
        let user: Option<String> = admitted_game
            .0
            .map(|u| u.chars().filter(|c| !c.is_control()).take(64).collect());
        if let Some(user) = &user {
            status!("{user} opened a game");
        }
        play(stream, rest, self.game, &self.guard, admitted_game);
        if let Some(user) = &user {
            status!("{user} left");
        }
    }
}

/// The game, between the page and the server, until either ends it.
fn play(
    stream: TcpStream,
    rest: Vec<u8>,
    game: SocketAddrV4,
    guard: &Guard,
    _admitted: AdmittedGame<'_>,
) {
    let config = WebSocketConfig::default()
        .read_buffer_size(16 * 1024)
        .write_buffer_size(0)
        .max_write_buffer_size(TO_PAGE_MAX)
        .max_message_size(Some(FROM_PAGE_MAX))
        .max_frame_size(Some(FROM_PAGE_MAX));
    if stream.set_nonblocking(true).is_err() {
        return;
    }
    let mut page = Page {
        socket: WebSocket::from_partially_read(stream, rest, Role::Server, Some(config)),
        waiting: false,
    };
    let why = match TcpStream::connect_timeout(&SocketAddr::V4(game), Duration::from_secs(5)) {
        Ok(mut server) => match relay(&mut page, &mut server, HEARTBEAT) {
            Ok(Some(why)) => why,
            // The page left: the character stays in the game as after a dropped line.
            Ok(None) | Err(_) => return,
        },
        Err(e) => guard.no_game(game, &e),
    };
    page.end(&why);
}

/// The page's WebSocket, which may not take everything at once.
struct Page {
    socket: WebSocket<TcpStream>,
    /// Some of what was written still waits for the browser.
    waiting: bool,
}

/// Why a game ended: the page left (`Ok(None)`), or the game did, with what to tell the
/// player.
type Ending = io::Result<Option<String>>;

impl Page {
    /// Queue a message. False when the page is gone or does not keep up.
    fn say(&mut self, kind: char, body: &str) -> bool {
        self.queue(Message::text(telnet::page::message(kind, body)))
    }

    fn queue(&mut self, message: Message) -> bool {
        match self.socket.write(message) {
            Ok(()) => true,
            Err(tungstenite::Error::Io(e)) if e.kind() == io::ErrorKind::WouldBlock => {
                self.waiting = true;
                true
            }
            Err(_) => false,
        }
    }

    /// Write what waits. False when the page is gone.
    fn flush(&mut self) -> bool {
        match self.socket.flush() {
            Ok(()) => {
                self.waiting = false;
                true
            }
            Err(tungstenite::Error::Io(e)) if e.kind() == io::ErrorKind::WouldBlock => {
                self.waiting = true;
                true
            }
            Err(_) => false,
        }
    }

    /// Tell the page why its game ended, and close the WebSocket.
    fn end(&mut self, why: &str) {
        self.say('X', why);
        let _ = self.socket.close(None);
        let until = Instant::now() + Duration::from_secs(2);
        while Instant::now() < until {
            match self.socket.read() {
                Err(tungstenite::Error::Io(e)) if e.kind() == io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(20));
                }
                Err(_) => return,
                Ok(_) => {}
            }
        }
    }
}

fn readable(fd: libc::c_int, also_writable: bool) -> libc::pollfd {
    libc::pollfd {
        fd,
        events: libc::POLLIN | if also_writable { libc::POLLOUT } else { 0 },
        revents: 0,
    }
}

/// Pass the game's text and GMCP to the page, and the page's lines to the game.
fn relay(page: &mut Page, server: &mut TcpStream, beat: Heartbeat) -> Ending {
    server.set_write_timeout(Some(PATIENCE))?;
    let mut heard = Instant::now();
    let mut pinged = heard;
    let mut parser = telnet::Parser::with_gmcp();
    let mut buffer = vec![0u8; 16 * 1024];
    loop {
        let mut fds = [
            readable(page.socket.get_ref().as_raw_fd(), page.waiting),
            readable(server.as_raw_fd(), false),
        ];
        // Rounded up, so that it does not wake just before the time and find nothing to do.
        let wait = beat.ping_every.saturating_sub(pinged.elapsed()).as_millis() + 1;
        let wait = libc::c_int::try_from(wait).unwrap_or(libc::c_int::MAX);
        // SAFETY: fds is a valid array of pollfd for the duration of the call.
        if unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, wait) } < 0 {
            let e = io::Error::last_os_error();
            if e.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(e);
        }

        if fds[1].revents != 0 {
            let n = match server.read(&mut buffer) {
                Ok(0) => return Ok(Some("The game closed the connection.".to_owned())),
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => 0,
                Err(e) => return Ok(Some(format!("The connection to the game failed: {e}"))),
            };
            let out = parser.feed(&buffer[..n]);
            server.write_all(&out.reply)?;
            if !telnet::page::to_page(&out, |kind, body| page.say(kind, body)) {
                return Ok(None);
            }
        }

        if fds[0].revents != 0 {
            loop {
                match page.socket.read() {
                    Ok(message) => {
                        heard = Instant::now();
                        // Pings are answered by tungstenite; nothing else is used.
                        if let Message::Text(text) = message {
                            from_page(text.as_str(), parser.gmcp_on(), server)?;
                        }
                    }
                    Err(tungstenite::Error::Io(e)) if e.kind() == io::ErrorKind::WouldBlock => {
                        break;
                    }
                    // Closed, or a message over the limit: the page is gone.
                    Err(_) => return Ok(None),
                }
            }
        }
        if heard.elapsed() >= beat.silence_max {
            return Ok(None);
        }
        if pinged.elapsed() >= beat.ping_every {
            pinged = Instant::now();
            if !page.queue(Message::Ping(Vec::new().into())) {
                return Ok(None);
            }
        }
        if !page.flush() {
            return Ok(None);
        }
    }
}

/// `tw web`: serve the page on `port` for the game on 127.0.0.1:`game_port`, to this machine
/// or, given `public`, to the proxy in front.
pub fn run(port: u16, game_port: u16, public: Option<Public>) -> Result<ExitCode> {
    if public.is_none() && BAD_PORTS.contains(&port) {
        return Err(Error::msg(format!(
            "browsers refuse to load pages from port {port}; choose another with --port"
        )));
    }
    let bind = public
        .as_ref()
        .map_or(IpAddr::V4(Ipv4Addr::LOCALHOST), |p| p.bind);
    let listener = TcpListener::bind((bind, port)).map_err(|e| {
        Error::msg(if e.kind() == io::ErrorKind::AddrInUse {
            format!("port {port} is in use; choose another with --port")
        } else {
            format!("can't listen on {}: {e}", SocketAddr::new(bind, port))
        })
    })?;
    let wake = signals::wake_pipe().context("creating signal pipe")?;
    signals::install(&[signals::SIGINT, signals::SIGTERM, signals::SIGHUP])
        .context("installing signal handlers")?;
    let server = Arc::new(Server {
        guard: match public {
            Some(public) => Guard::Proxied(public),
            None => Guard::Local {
                port,
                token: Token::new().context("reading /dev/urandom")?,
            },
        },
        game: SocketAddrV4::new(Ipv4Addr::LOCALHOST, game_port),
        games: Arc::new(AtomicUsize::new(0)),
        streams: stream::Streams::default(),
    });
    let connections = Arc::new(AtomicUsize::new(0));

    match &server.guard {
        Guard::Local { .. } => {
            status!("serving the game on 127.0.0.1:{game_port} to a browser. Open this address,");
            status!("which only works on this machine; anyone who has it can play:");
        }
        Guard::Proxied(_) => {
            let own = SocketAddr::new(bind, port);
            status!("serving the game on 127.0.0.1:{game_port} to a proxy, on {own}. Whoever");
            status!("the proxy lets through can play, and so can whoever else reaches {own}:");
        }
    }
    println!("{}", server.guard.address());
    let _ = io::stdout().flush();
    status!("Ctrl-C stops it; players in the game stay there as after a dropped line.");

    listener.set_nonblocking(true)?;
    while signals::received() == 0 {
        let mut fds = [
            readable(listener.as_raw_fd(), false),
            readable(wake.as_raw_fd(), false),
        ];
        // SAFETY: fds is a valid array of pollfd for the duration of the call.
        if unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, -1) } < 0 {
            let e = io::Error::last_os_error();
            if e.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(e).context("waiting for connections");
        }
        if fds[1].revents != 0 {
            break;
        }
        loop {
            let stream = match listener.accept() {
                Ok((stream, _)) => stream,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                // About that one connection, or a passing shortage: the games that are
                // open go on.
                Err(e) => {
                    status!("could not take a connection: {e}");
                    thread::sleep(Duration::from_millis(100));
                    break;
                }
            };
            // Too many: the browser sees the connection close and may try again.
            let Some(slot) = Slot::take(&connections, MAX_CONNECTIONS) else {
                continue;
            };
            let _ = stream.set_nonblocking(false);
            let server = Arc::clone(&server);
            let started = thread::Builder::new().name("web".into()).spawn(move || {
                let _slot = slot;
                server.serve(stream);
            });
            if let Err(e) = started {
                status!("could not serve a connection: {e}");
            }
        }
    }
    status!("stopped");
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guard() -> Guard {
        Guard::Local {
            port: 6552,
            token: Token("ab".repeat(32)),
        }
    }

    fn proxied() -> Guard {
        Guard::Proxied(Public {
            host: "https://mud.example.org".parse().unwrap(),
            user_header: "X-Signed-In".to_owned(),
            bind: Ipv4Addr::UNSPECIFIED.into(),
        })
    }

    fn head(lines: &str) -> Head {
        match read_head(&mut format!("{lines}\r\n\r\n").as_bytes()) {
            Request::Head(head, rest) => {
                assert!(rest.is_empty());
                head
            }
            other => panic!("{other:?}"),
        }
    }

    const GOOD_SOCKET: &str = "GET /ws?k=abababababababababababababababababababababababababababababababab HTTP/1.1\r\n\
        Host: 127.0.0.1:6552\r\nOrigin: http://127.0.0.1:6552\r\nSec-Fetch-Site: same-origin";

    #[test]
    fn only_whoever_runs_the_game_is_told_where_it_should_be() {
        let game = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 6000);
        for kind in [
            io::ErrorKind::ConnectionRefused,
            io::ErrorKind::ConnectionReset,
            io::ErrorKind::TimedOut,
        ] {
            let told = |guard: Guard| guard.no_game(game, &kind.into());
            assert!(told(guard()).contains("127.0.0.1:6000"), "{kind}");
            let public = "The game is not running. Try again in a minute.";
            assert_eq!(told(proxied()), public, "{kind}");
        }
    }

    #[test]
    fn tokens_are_long_random_and_compared_whole() {
        let (a, b) = (Token::new().unwrap(), Token::new().unwrap());
        assert_eq!(a.0.len(), 64);
        assert_ne!(a.0, b.0);
        assert!(a.is(&a.0.clone()));
        assert!(!a.is(&b.0));
        assert!(!a.is(&a.0[..63]), "a prefix is not the token");
        assert!(!a.is(&format!("{}0", a.0)));
        assert!(!a.is(""));
        assert!(same(b"", b""));
    }

    #[test]
    fn the_page_is_served_only_under_this_servers_own_name() {
        let g = guard();
        for host in ["127.0.0.1:6552", "localhost:6552", "LocalHost:6552"] {
            assert_eq!(
                g.admit(&head(&format!("GET / HTTP/1.1\r\nHost: {host}"))),
                Ok(())
            );
        }
        for host in [
            "evil.example:6552", // DNS rebinding: another name pointed at 127.0.0.1
            "127.0.0.1",
            "127.0.0.1:6553",
            "127.0.0.1:6552.evil.example",
            "localhost.:6552",
            "[::1]:6552",
            "",
        ] {
            assert_eq!(
                g.admit(&head(&format!("GET / HTTP/1.1\r\nHost: {host}"))),
                Err(Refusal::Host),
                "{host}"
            );
        }
        assert_eq!(g.admit(&head("GET / HTTP/1.1")), Err(Refusal::Host));
        assert_eq!(
            g.admit(&head(
                "GET / HTTP/1.1\r\nHost: 127.0.0.1:6552\r\nHost: evil:6552"
            )),
            Err(Refusal::Host)
        );
    }

    #[test]
    fn requests_from_other_sites_are_refused() {
        let g = guard();
        let with = |extra: &str| {
            g.admit(&head(&format!(
                "GET / HTTP/1.1\r\nHost: 127.0.0.1:6552\r\n{extra}"
            )))
        };
        assert_eq!(with("Origin: http://localhost:6552"), Ok(()));
        assert_eq!(with("Sec-Fetch-Site: none"), Ok(()));
        for origin in [
            "http://evil.example",
            "null",
            "https://127.0.0.1:6552",
            "http://127.0.0.1:8080",
            "http://127.0.0.1:6552/",
        ] {
            assert_eq!(
                with(&format!("Origin: {origin}")),
                Err(Refusal::Origin),
                "{origin}"
            );
        }
        for site in ["cross-site", "same-site"] {
            assert_eq!(
                with(&format!("Sec-Fetch-Site: {site}")),
                Err(Refusal::Site),
                "{site}"
            );
        }
    }

    #[test]
    fn the_game_needs_its_origin_and_the_token() {
        let g = guard();
        assert_eq!(g.admit_game(&head(GOOD_SOCKET)), Ok(None));
        let without_origin = GOOD_SOCKET.replace("\r\nOrigin: http://127.0.0.1:6552", "");
        assert_eq!(g.admit_game(&head(&without_origin)), Err(Refusal::Origin));
        let other_origin =
            GOOD_SOCKET.replace("Origin: http://127.0.0.1", "Origin: http://evil.example");
        assert_eq!(g.admit_game(&head(&other_origin)), Err(Refusal::Origin));
        for query in [
            "",
            "?k=",
            "?k=abab",
            "?x=1",
            "?k=ABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABAB",
        ] {
            let other = GOOD_SOCKET.replacen(
                "?k=abababababababababababababababababababababababababababababababab",
                query,
                1,
            );
            assert_eq!(g.admit_game(&head(&other)), Err(Refusal::Token), "{query}");
        }
    }

    #[test]
    fn a_public_address_is_an_https_host() {
        for (url, host) in [
            ("https://mud.example.org", "mud.example.org"),
            ("https://MUD.example.org/", "mud.example.org"),
            ("https://mud.example.org:443", "mud.example.org"),
            ("https://mud.example.org:8443", "mud.example.org:8443"),
        ] {
            assert_eq!(url.parse(), Ok(PublicHost(host.to_owned())), "{url}");
        }
        for url in [
            "http://mud.example.org",
            "mud.example.org",
            "https://",
            "https://:443",
            "https://mud.example.org/play",
            "https://mud.example.org:",
            "https://mud.example.org:https",
            "https://me@mud.example.org",
            "https://mud.example.org; script-src *",
            "https://mud.example.org\r\nX: 1",
            "https://[::1]",
        ] {
            assert!(url.parse::<PublicHost>().is_err(), "{url}");
        }
    }

    const SIGNED_IN: &str = "GET /ws HTTP/1.1\r\nHost: mud.example.org\r\n\
        Origin: https://mud.example.org\r\nSec-Fetch-Site: same-origin\r\nX-Signed-In: alice";

    #[test]
    fn behind_a_proxy_a_game_needs_a_name_and_the_public_page() {
        let g = proxied();
        let game = |from: &str, to: &str| {
            assert!(SIGNED_IN.contains(from), "{from}");
            let head = head(&SIGNED_IN.replacen(from, to, 1));
            g.admit_game(&head).map(|user| user.map(str::to_owned))
        };
        assert_eq!(game("", ""), Ok(Some("alice".to_owned())));
        for nobody in [
            "",
            "\r\nX-Signed-In:",
            "\r\nX-Signed-In: a\r\nX-Signed-In: b",
        ] {
            let got = game("\r\nX-Signed-In: alice", nobody);
            assert_eq!(got, Err(Refusal::User), "{nobody}");
        }
        for host in [
            "127.0.0.1:6552",
            "localhost:6552",
            "example.org",
            "10.42.0.7:6002",
        ] {
            let got = game("Host: mud.example.org", &format!("Host: {host}"));
            assert_eq!(got, Err(Refusal::Host), "{host}");
        }
        for origin in [
            "http://mud.example.org",
            "https://example.org",
            "https://mud.example.org.evil.example",
            "null",
        ] {
            let got = game(
                "Origin: https://mud.example.org",
                &format!("Origin: {origin}"),
            );
            assert_eq!(got, Err(Refusal::Origin), "{origin}");
        }
        let got = game("\r\nOrigin: https://mud.example.org", "");
        assert_eq!(got, Err(Refusal::Origin));
        for site in ["same-site", "cross-site"] {
            let got = game("Site: same-origin", &format!("Site: {site}"));
            assert_eq!(got, Err(Refusal::Site), "{site}");
        }
    }

    #[test]
    fn people_come_to_a_public_page_from_where_they_signed_in() {
        let arrive = |g: &Guard, host: &str, path: &str, mode: &str, dest: &str| {
            g.admit(&head(&format!(
                "GET {path} HTTP/1.1\r\nHost: {host}\r\nSec-Fetch-Site: cross-site\r\n\
                 Sec-Fetch-Mode: {mode}\r\nSec-Fetch-Dest: {dest}"
            )))
        };
        let public = "mud.example.org";
        let (g, no) = (proxied(), Err(Refusal::Site));
        assert_eq!(arrive(&g, public, "/", "navigate", "document"), Ok(()));
        assert_eq!(arrive(&g, public, "/wiki", "navigate", "document"), Ok(()));
        assert_eq!(arrive(&g, public, "/wiki/", "navigate", "document"), Ok(()));
        // Only the page, only as a page of its own, and only where others are meant to come.
        assert_eq!(arrive(&g, public, "/app.js", "navigate", "document"), no);
        assert_eq!(
            arrive(&g, public, "/wiki-data.js", "navigate", "document"),
            no
        );
        assert_eq!(arrive(&g, public, "/", "navigate", "iframe"), no);
        assert_eq!(arrive(&g, public, "/wiki", "navigate", "iframe"), no);
        assert_eq!(arrive(&g, public, "/", "no-cors", "script"), no);
        let own = "127.0.0.1:6552";
        assert_eq!(arrive(&guard(), own, "/", "navigate", "document"), no);
        assert_eq!(arrive(&guard(), own, "/wiki", "navigate", "document"), no);
    }

    /// A page and the game behind it, joined by a relay with this heartbeat. Returns the
    /// browser's end, and how long the relay lasts after `browser` has done its part.
    fn relayed(beat: Heartbeat, browser: impl FnOnce(TcpStream)) -> (Duration, bool) {
        let pair = || {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let near = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
            (near, listener.accept().unwrap().0)
        };
        let (far_page, near_page) = pair();
        let (_game, mut server) = pair();
        near_page.set_nonblocking(true).unwrap();
        let mut page = Page {
            socket: WebSocket::from_raw_socket(near_page, Role::Server, None),
            waiting: false,
        };
        let start = Instant::now();
        let relay = thread::spawn(move || {
            let left = matches!(relay(&mut page, &mut server, beat), Ok(None));
            (start.elapsed(), left)
        });
        browser(far_page);
        relay.join().unwrap()
    }

    #[test]
    fn a_page_that_has_gone_silent_is_noticed_and_a_quiet_one_is_kept() {
        let beat = Heartbeat {
            ping_every: Duration::from_millis(50),
            silence_max: Duration::from_millis(400),
        };
        let mut kept = None;
        let (lasted, left) = relayed(beat, |stream| kept = Some(stream));
        assert!(left && lasted >= beat.silence_max, "{lasted:?}");
        assert!(lasted < beat.silence_max * 5, "{lasted:?}");

        // A browser that says nothing, but answers pings, as they all do.
        let quiet = beat.silence_max * 3;
        let (lasted, left) = relayed(beat, |stream| {
            stream.set_read_timeout(Some(beat.silence_max)).unwrap();
            let mut socket = WebSocket::from_raw_socket(stream, Role::Client, None);
            let until = Instant::now() + quiet;
            while Instant::now() < until {
                assert!(matches!(socket.read(), Ok(Message::Ping(_))));
                socket.flush().unwrap();
            }
        });
        assert!(left && lasted >= quiet, "{lasted:?}");
    }

    #[test]
    fn heads_are_bounded() {
        let long = format!(
            "GET / HTTP/1.1\r\nHost: 127.0.0.1:6552\r\nX: {}\r\n\r\n",
            "a".repeat(HEAD_MAX)
        );
        assert!(matches!(read_head(&mut long.as_bytes()), Request::Bad(431)));
        let mut many = String::from("GET / HTTP/1.1\r\n");
        for i in 0..=HEADERS_MAX {
            many += &format!("X-{i}: 1\r\n");
        }
        many += "\r\n";
        assert!(matches!(read_head(&mut many.as_bytes()), Request::Bad(431)));
        assert!(matches!(
            read_head(&mut &b"GET / HTTP/1.1\r\nHost"[..]),
            Request::Gone
        ));
        assert!(matches!(
            read_head(&mut &b"\x16\x03\x01junk\r\n\r\n"[..]),
            Request::Bad(400)
        ));
    }

    #[test]
    fn what_follows_a_head_is_kept_for_the_websocket() {
        match read_head(&mut &b"GET /ws HTTP/1.1\r\nHost: a\r\n\r\n\x81\x80"[..]) {
            Request::Head(head, rest) => {
                assert_eq!(head.path, "/ws");
                assert_eq!(rest, b"\x81\x80");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_policy_allows_no_inline_script_and_only_this_server() {
        let policy = guard().policy();
        assert!(policy.contains("script-src 'self';"));
        assert!(!policy.contains("unsafe"));
        assert!(policy.contains("frame-ancestors 'none'"));
        assert!(policy.contains("connect-src 'self' ws://127.0.0.1:6552 ws://localhost:6552;"));
        let public = proxied().policy();
        assert!(public.contains("connect-src 'self' wss://mud.example.org;"));
        assert_eq!(
            public.replace("wss://mud.example.org", ""),
            policy.replace("ws://127.0.0.1:6552 ws://localhost:6552", "")
        );
    }

    #[test]
    fn a_line_from_the_page_is_one_line_for_the_game() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (mut server, _) = listener.accept().unwrap();
        from_page("Lsay hi\r\nquit\u{7}\u{ff} é ✓", false, &mut client).unwrap();
        for gmcp_on in [false, true] {
            from_page(r#"GCore.Supports.Set ["Room 1"]"#, gmcp_on, &mut client).unwrap();
        }
        from_page("Qnothing", true, &mut client).unwrap();
        from_page("", true, &mut client).unwrap();
        drop(client);
        let mut got = Vec::new();
        server.read_to_end(&mut got).unwrap();
        let mut want = b"say hiquit\xff\xff \xe9 ?\r\n".to_vec();
        want.extend(telnet::encode_gmcp(br#"Core.Supports.Set ["Room 1"]"#));
        assert_eq!(got, want);
    }

    #[test]
    fn the_address_has_the_token_in_its_fragment() {
        let g = guard();
        assert_eq!(
            g.address(),
            format!("http://127.0.0.1:6552/#k={}", "ab".repeat(32))
        );
        assert_eq!(proxied().address(), "https://mud.example.org/");
        assert!(BAD_PORTS.contains(&6000) && !BAD_PORTS.contains(&DEFAULT_PORT));
    }
}
