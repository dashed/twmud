//! `tw connect`: a line-based telnet client, because macOS no longer ships one.
//!
//! The terminal stays in its normal line mode, so the user edits a line locally and
//! sends it with Enter. One `poll(2)` loop watches the socket, stdin and a signal
//! pipe; the terminal is restored when [`Terminal`] is dropped on the way out.

use std::fs::File;
use std::io::{self, Read, Write};
use std::mem::ManuallyDrop;
use std::net::{TcpStream, ToSocketAddrs};
use std::os::fd::{AsRawFd, FromRawFd};
use std::process::ExitCode;
use std::time::Duration;

use machine::signals;

use crate::error::{Context, Error, Result};
use crate::telnet;
use crate::term::Terminal;

enum End {
    ServerClosed,
    /// Ctrl-D on a terminal, or a signal such as Ctrl-C.
    Disconnected,
}

pub fn run(host: &str, port: u16) -> Result<ExitCode> {
    let stream = dial(host, port)?;
    let wake = signals::wake_pipe().context("creating signal pipe")?;
    signals::install(&[
        signals::SIGINT,
        signals::SIGTERM,
        signals::SIGHUP,
        signals::SIGQUIT,
    ])
    .context("installing signal handlers")?;
    let terminal = Terminal::stdin().context("reading terminal settings")?;
    eprintln!(
        "tw: connected to {host}:{port}. Type `quit` in the game to leave; Ctrl-D or Ctrl-C disconnects."
    );

    let end = session(&stream, wake.as_raw_fd(), terminal.as_ref());
    drop(terminal);
    match end? {
        End::ServerClosed => {
            eprintln!("\ntw: connection closed by the server.");
            Ok(ExitCode::SUCCESS)
        }
        End::Disconnected => {
            eprintln!(
                "\ntw: disconnected (`quit` in the game is how to leave it with your character saved)."
            );
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn dial(host: &str, port: u16) -> Result<TcpStream> {
    let addrs = (host, port)
        .to_socket_addrs()
        .context(format_args!("looking up {host}"))?;
    let mut last = None;
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, Duration::from_secs(5)) {
            Ok(stream) => return Ok(stream),
            Err(e) => last = Some(e),
        }
    }
    Err(match last {
        Some(e) if e.kind() == io::ErrorKind::ConnectionRefused => Error::msg(format!(
            "can't connect to {host}:{port}: nothing is listening there; is `tw serve` running?"
        )),
        Some(e) => Error::msg(format!("can't connect to {host}:{port}: {e}")),
        None => Error::msg(format!("{host} has no addresses")),
    })
}

fn session(mut sock: &TcpStream, wake: libc::c_int, terminal: Option<&Terminal>) -> Result<End> {
    // Read stdin unbuffered: data held in a userspace buffer would be invisible to poll(2).
    // SAFETY: fd 0 stays open for the life of the process; ManuallyDrop never closes it.
    let mut stdin = ManuallyDrop::new(unsafe { File::from_raw_fd(libc::STDIN_FILENO) });
    let mut stdout = io::stdout().lock();
    let mut parser = telnet::Parser::new();
    let mut stdin_open = true;
    let mut buf = [0u8; 4096];
    let ready = libc::POLLIN | libc::POLLHUP | libc::POLLERR;

    loop {
        let mut fds = [
            libc::pollfd {
                fd: sock.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: wake,
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                // A negative descriptor is ignored, which is how stdin drops out after EOF.
                fd: if stdin_open { libc::STDIN_FILENO } else { -1 },
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        // SAFETY: fds is a valid array of pollfd for the duration of the call.
        if unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, -1) } < 0 {
            let e = io::Error::last_os_error();
            if e.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(e).context("waiting for input");
        }

        if fds[1].revents != 0 || signals::received() > 0 {
            return Ok(End::Disconnected);
        }

        if fds[0].revents & ready != 0 {
            let n = match sock.read(&mut buf) {
                Ok(0) => return Ok(End::ServerClosed),
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) if e.kind() == io::ErrorKind::ConnectionReset => {
                    return Ok(End::ServerClosed);
                }
                Err(e) => return Err(e).context("reading from the server"),
            };
            let out = parser.feed(&buf[..n]);
            stdout
                .write_all(&out.data)
                .and_then(|()| stdout.flush())
                .context("writing to the terminal")?;
            if !out.reply.is_empty() {
                sock.write_all(&out.reply)
                    .context("answering telnet negotiation")?;
            }
            if let (Some(on), Some(terminal)) = (out.local_echo, terminal) {
                terminal.set_echo(on).context("changing terminal echo")?;
            }
        }

        if fds[2].revents & ready != 0 {
            match stdin.read(&mut buf) {
                Ok(0) if terminal.is_some() => return Ok(End::Disconnected),
                // Piped input ran out: keep showing the server's output until it hangs up
                // (for example after a piped `quit`) or the user interrupts.
                Ok(0) => stdin_open = false,
                Ok(n) => sock
                    .write_all(&telnet::encode_input(&buf[..n]))
                    .context("sending to the server")?,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e).context("reading the keyboard"),
            }
        }
    }
}
