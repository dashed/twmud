//! Host names for incoming IPv4 connections. Only the worker calls the
//! name service. It never has a connection, only its address.

use std::net::Ipv4Addr;
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::thread;

struct Request {
    address: Ipv4Addr,
    reply: Sender<Option<Vec<u8>>>,
}

/// One worker, started only when asked. At most one more request can
/// wait behind a slow one. A late reply goes to a dropped receiver.
#[derive(Default)]
pub struct Resolver(Option<SyncSender<Request>>);

impl Resolver {
    /// None when the worker cannot be started or has no room.
    pub fn ask(&mut self, address: Ipv4Addr) -> Option<Receiver<Option<Vec<u8>>>> {
        if self.0.is_none() {
            let (send, requests) = mpsc::sync_channel::<Request>(1);
            thread::Builder::new()
                .name("hosts".into())
                .spawn(move || worker(requests))
                .map(drop)
                .ok()?;
            self.0 = Some(send);
        }
        let (reply, result) = mpsc::channel();
        self.0.as_ref()?.try_send(Request { address, reply }).ok()?;
        Some(result)
    }
}

/// Only the worker may wait for a name.
fn worker(requests: Receiver<Request>) {
    for request in requests {
        let _ = request.reply.send(name_of(request.address));
    }
}

fn name_of(address: Ipv4Addr) -> Option<Vec<u8>> {
    // SAFETY: sockaddr_in is plain data with zero for unused fields.
    let mut socket: libc::sockaddr_in = unsafe { std::mem::zeroed() };
    let length = size_of::<libc::sockaddr_in>() as libc::socklen_t;
    #[cfg(target_os = "macos")]
    {
        socket.sin_len = length as _;
    }
    socket.sin_family = libc::AF_INET as _;
    socket.sin_addr.s_addr = u32::from_ne_bytes(address.octets());
    // Keep the full name until the site check, like temphost in comm.c.
    let mut name = [0u8; 255];
    // SAFETY: the initialized address and the writable name have the
    // lengths given. There is no service buffer and the call keeps neither.
    let status = unsafe {
        libc::getnameinfo(
            (&raw const socket).cast(),
            length,
            name.as_mut_ptr().cast(),
            name.len() as _,
            std::ptr::null_mut(),
            0,
            libc::NI_NAMEREQD,
        )
    };
    if status != 0 {
        return None;
    }
    let end = name.iter().position(|byte| *byte == 0)?;
    let name = &name[..end];
    // A name in the list of addresses has to be a single word.
    name.iter().all(u8::is_ascii_graphic).then(|| name.to_vec())
}
