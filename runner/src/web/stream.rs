//! An admitted game owns one telnet connection. Its reader stays alive
//! between HTTP requests. Each page takes a new writer turn. A command
//! and a change of writer are serialized at the game, including the write.

use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::thread;
use std::time::{Duration, Instant};

use super::history::{self, History};
use super::lease::Lease;
use super::{AdmittedGame, FROM_PAGE_MAX, Head, MAX_GAMES, PATIENCE, Server, Slot, Token, headers};
use crate::telnet;

const PING: Duration = Duration::from_secs(10);
const MAX_SAFE_INTEGER: u64 = (1 << 53) - 1;

type Http<T> = Result<T, u16>;

pub(super) enum Reply {
    Streaming,
    Accepted,
}

fn number(text: &str) -> Http<u64> {
    if text.is_empty() || !text.bytes().all(|c| c.is_ascii_digit()) {
        return Err(400);
    }
    text.parse()
        .ok()
        .filter(|n| *n <= MAX_SAFE_INTEGER)
        .ok_or(400)
}

fn single<'a>(head: &'a Head, name: &str) -> Http<&'a str> {
    head.only(name).flatten().ok_or(400)
}

fn command(stream: &mut TcpStream, head: &Head, mut bytes: Vec<u8>, length: usize) -> Http<String> {
    if length > FROM_PAGE_MAX {
        return Err(413);
    }
    let kind = single(head, "content-type")?
        .split(';')
        .next()
        .unwrap_or("")
        .trim();
    if !kind.eq_ignore_ascii_case("text/plain") || length == 0 || bytes.len() > length {
        return Err(400);
    }
    let initial = bytes.len();
    bytes.resize(length, 0);
    stream
        .read_exact(&mut bytes[initial..])
        .map_err(|_| 400u16)?;
    if !matches!(bytes.first(), Some(b'L' | b'G')) {
        return Err(400);
    }
    String::from_utf8(bytes).map_err(|_| 400)
}

pub(super) fn serve(
    server: &Server,
    stream: &mut TcpStream,
    head: &Head,
    rest: Vec<u8>,
    admitted: AdmittedGame<'_>,
) -> Http<Reply> {
    if !head.query.is_empty() || head.only("transfer-encoding").is_some() {
        return Err(400);
    }
    let turn = number(single(head, "x-tw-turn")?)?;
    if turn == 0 {
        return Err(400);
    }
    let length = usize::try_from(number(single(head, "content-length")?)?).map_err(|_| 413u16)?;
    let session = match head.only("x-tw-session") {
        None => None,
        Some(Some(id)) if id.len() == 64 && id.bytes().all(|c| c.is_ascii_hexdigit()) => Some(id),
        _ => return Err(400),
    };
    if head.path == "/command" {
        let id = session.ok_or(400u16)?;
        let ordinal = number(single(head, "x-tw-ordinal")?)?;
        let text = command(stream, head, rest, length)?;
        // Read the complete request before checking the turn. Even a slow
        // upload that began before a refresh must own the game at handoff.
        server
            .streams
            .find(id, admitted.0)?
            .send(turn, ordinal, &text)?;
        return Ok(Reply::Accepted);
    }
    if length != 0 || !rest.is_empty() || head.only("x-tw-ordinal").is_some() {
        return Err(400);
    }
    let after = match head.only("last-event-id") {
        None => None,
        Some(Some(id)) => Some(number(id)?),
        Some(None) => return Err(400),
    };
    if after == Some(0) {
        return Err(400);
    }
    let subscription = match session {
        None if turn == 1 && after.is_none() => Subscription::start(server, admitted.0)?,
        Some(id) => server
            .streams
            .find(id, admitted.0)?
            .subscribe(turn, after)?,
        _ => return Err(400),
    };
    let response = headers(&server.guard, 200, "text/event-stream; charset=utf-8", None);
    let _ = stream.set_nodelay(true);
    let _ = stream
        .write_all(response.as_bytes())
        .and_then(|()| subscription.deliver(stream));
    Ok(Reply::Streaming)
}

/// The registry never owns a game. Its only lock covers a short scan of
/// at most the live games and recently released entries, never network I/O.
#[derive(Default)]
pub(super) struct Streams(Mutex<Vec<Weak<Game>>>);

impl Streams {
    fn remember(&self, game: &Arc<Game>) -> Http<()> {
        let mut list = self.0.lock().map_err(|_| 503u16)?;
        list.retain(|entry| entry.strong_count() != 0);
        list.push(Arc::downgrade(game));
        Ok(())
    }

    fn find(&self, id: &str, user: Option<&str>) -> Http<Arc<Game>> {
        self.0
            .lock()
            .map_err(|_| 503u16)?
            .iter()
            .filter_map(Weak::upgrade)
            .find(|game| game.id.is(id) && game.user.as_deref() == user)
            .ok_or(410)
    }
}

struct Game {
    id: Token,
    user: Option<String>,
    live: Mutex<Live>,
    changed: Condvar,
}

struct Live {
    lease: Lease,
    socket: TcpStream,
    gmcp: bool,
    history: History,
    end: Option<&'static str>,
}

impl Live {
    fn finish(&mut self, reason: &'static str) {
        self.lease.finish();
        self.end.get_or_insert(reason);
        let _ = self.socket.shutdown(Shutdown::Both);
    }
}

impl Game {
    fn send(&self, turn: u64, ordinal: u64, text: &str) -> Http<()> {
        let mut live = self.live.lock().map_err(|_| 503u16)?;
        if live.lease.expire(Instant::now()) {
            return Err(410);
        }
        if !live.lease.claim(turn, ordinal) {
            return Err(409);
        }
        if telnet::page::from_page(text, live.gmcp, &mut live.socket).is_err() {
            live.finish("The connection to the game failed.");
            self.changed.notify_all();
            return Err(503);
        }
        Ok(())
    }

    fn subscribe(self: Arc<Self>, turn: u64, after: Option<u64>) -> Http<Subscription> {
        let mut live = self.live.lock().map_err(|_| 503u16)?;
        let now = Instant::now();
        if live.lease.expire(now) {
            return Err(410);
        }
        if !live.lease.attach(turn, now) {
            return Err(409);
        }
        let (initial, cursor) = live.history.start(&self.id.0, turn, after, live.gmcp);
        drop(live);
        self.changed.notify_all();
        Ok(Subscription {
            game: self,
            turn,
            initial,
            cursor,
        })
    }

    fn read_game(&self, mut reader: TcpStream, _slot: Slot) {
        let mut parser = telnet::Parser::with_gmcp();
        let mut buffer = vec![0u8; 16 * 1024];
        loop {
            let input = reader.read(&mut buffer);
            let Ok(mut live) = self.live.lock() else {
                return;
            };
            if live.lease.expire(Instant::now()) {
                live.finish("The game connection expired.");
                break;
            }
            let n = match input {
                Ok(0) => {
                    live.finish("The game closed the connection.");
                    break;
                }
                Ok(n) => n,
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::Interrupted
                            | io::ErrorKind::WouldBlock
                            | io::ErrorKind::TimedOut
                    ) =>
                {
                    continue;
                }
                Err(_) => {
                    live.finish("The connection to the game failed.");
                    break;
                }
            };
            let output = parser.feed(&buffer[..n]);
            if live.socket.write_all(&output.reply).is_err() {
                live.finish("The connection to the game failed.");
                break;
            }
            live.gmcp = parser.gmcp_on();
            telnet::page::to_page(&output, |kind, body| {
                live.history.record(kind, body);
                true
            });
            self.changed.notify_all();
        }
        self.changed.notify_all();
    }
}

/// Dropping the HTTP writer detaches only its own turn, including on an
/// error writing the first response byte. A replacement can race this drop.
struct Subscription {
    game: Arc<Game>,
    turn: u64,
    initial: String,
    cursor: u64,
}

impl Drop for Subscription {
    fn drop(&mut self) {
        if let Ok(mut live) = self.game.live.lock() {
            live.lease.detach(self.turn, Instant::now());
        }
    }
}

impl Subscription {
    fn start(server: &Server, user: Option<&str>) -> Http<Self> {
        let slot = Slot::take(&server.games, MAX_GAMES).ok_or(503u16)?;
        let id = Token::new().map_err(|_| 503u16)?;
        let socket =
            TcpStream::connect_timeout(&SocketAddr::V4(server.game), Duration::from_secs(5))
                .map_err(|_| 503u16)?;
        socket
            .set_write_timeout(Some(PATIENCE))
            .map_err(|_| 503u16)?;
        let reader = socket.try_clone().map_err(|_| 503u16)?;
        // An idle game still checks its finite grace period.
        reader
            .set_read_timeout(Some(Duration::from_secs(1)))
            .map_err(|_| 503u16)?;
        let history = History::default();
        let (initial, cursor) = history.start(&id.0, 1, None, false);
        let game = Arc::new(Game {
            id,
            user: user.map(str::to_owned),
            live: Mutex::new(Live {
                lease: Lease::new(),
                socket,
                gmcp: false,
                history,
                end: None,
            }),
            changed: Condvar::new(),
        });
        server.streams.remember(&game)?;
        let worker = Arc::clone(&game);
        thread::Builder::new()
            .name("web game".into())
            .spawn(move || worker.read_game(reader, slot))
            .map_err(|_| 503u16)?;
        Ok(Self {
            game,
            turn: 1,
            initial,
            cursor,
        })
    }

    fn deliver(mut self, stream: &mut TcpStream) -> io::Result<()> {
        stream.write_all(self.initial.as_bytes())?;
        let mut output = String::new();
        loop {
            let live = self
                .game
                .live
                .lock()
                .map_err(|_| io::Error::other("game unavailable"))?;
            let (live, _) = self
                .game
                .changed
                .wait_timeout_while(live, PING, |live| {
                    live.lease.owns(self.turn) && self.cursor == live.history.last()
                })
                .map_err(|_| io::Error::other("game unavailable"))?;
            let end = live.end;
            output.clear();
            match rules::web::delivery(
                live.lease.state(),
                self.turn,
                end.is_some(),
                live.history.last(),
                live.history.retained(),
                self.cursor,
            ) {
                rules::web::Delivery::Replaced => {
                    history::data(&mut output, "XThis game continued in another page.");
                    drop(live);
                    return stream.write_all(output.as_bytes());
                }
                rules::web::Delivery::Resync => {
                    // A slow reader will ask for a snapshot upon reconnect.
                    return Ok(());
                }
                rules::web::Delivery::Send(start) => {
                    if !live
                        .history
                        .append_from(start, &mut self.cursor, &mut output)
                    {
                        return Ok(());
                    }
                    drop(live);
                }
                rules::web::Delivery::Finish(start) => {
                    if !live
                        .history
                        .append_from(start, &mut self.cursor, &mut output)
                    {
                        return Ok(());
                    }
                    drop(live);
                    if let Some(reason) = end {
                        history::data(&mut output, &telnet::page::message('X', reason));
                        return stream.write_all(output.as_bytes());
                    }
                }
            }
            if output.is_empty() {
                output.push_str(":ping\n\n");
            }
            // Never make the game or its next writer wait for this page.
            stream.write_all(output.as_bytes())?;
        }
    }
}
