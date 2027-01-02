//! Admission and replay policy for `tw web` (B3).
//!
//! Pure decision over request properties (`Host`, `Origin`, `Sec-Fetch-Site`, path/navigation,
//! and local token vs proxy user header). Network parsing and socket handling stay in `runner::web`.

/// How `tw web` is exposed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Local loopback server protected by a per-start bearer token.
    Local,
    /// Behind an authenticating HTTPS reverse proxy that supplies a user header.
    Proxied,
}

/// Classification of the request's `Origin` header relative to this server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// No `Origin` header was present.
    Absent,
    /// Exactly one `Origin` header matching this server's scheme and host.
    Ours,
    /// Missing/duplicate/malformed `Origin` or one naming another origin.
    Other,
}

/// Classification of the request's `Sec-Fetch-Site` header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FetchSite {
    /// No `Sec-Fetch-Site` header was present.
    Absent,
    /// `Sec-Fetch-Site: same-origin`.
    SameOrigin,
    /// `Sec-Fetch-Site: none` (e.g. address bar / bookmark).
    None,
    /// Any other value (e.g. `cross-site`, `same-site`, or duplicate header).
    Other,
}

/// Why a request to `tw web` is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// `Host` is not this server: another name pointed at 127.0.0.1, or none.
    Host,
    /// `Origin` is another site, or missing from a WebSocket.
    Origin,
    /// `Sec-Fetch-Site` says another site asked.
    Site,
    /// The WebSocket did not carry the token.
    Token,
    /// The proxy did not say who signed in.
    User,
}

/// Request facts checked by [`admit`] and [`admit_game`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    /// Whether the sole `Host` header names this server.
    pub host_is_us: bool,
    /// Classification of the `Origin` header.
    pub origin: Origin,
    /// Classification of the `Sec-Fetch-Site` header.
    pub fetch_site: FetchSite,
    /// Whether the request is a top-level document navigation to `/`
    /// (`path == "/"`, `Sec-Fetch-Mode: navigate`, `Sec-Fetch-Dest: document`).
    pub opens_the_page: bool,
}

/// Credentials checked on a WebSocket game connection by [`admit_game`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameCredentials {
    /// In `Mode::Local`: constant-time token match for the game request.
    pub token_matches: bool,
    /// In `Mode::Proxied`: sole non-empty proxy user header present.
    pub has_user: bool,
}

/// Admit an ordinary HTTP request to `tw web`.
pub fn admit(mode: Mode, request: Request) -> Result<(), Refusal> {
    if !request.host_is_us {
        return Err(Refusal::Host);
    }
    if matches!(request.origin, Origin::Other) {
        return Err(Refusal::Origin);
    }
    match request.fetch_site {
        FetchSite::Absent | FetchSite::SameOrigin | FetchSite::None => Ok(()),
        FetchSite::Other => {
            if matches!(mode, Mode::Proxied) && request.opens_the_page {
                Ok(())
            } else {
                Err(Refusal::Site)
            }
        }
    }
}

/// Admit a stream, command or WebSocket to play the game through `tw web`.
/// Requires [`admit`], an explicit matching `Origin`, and valid credentials for `mode`.
pub fn admit_game(
    mode: Mode,
    request: Request,
    credentials: GameCredentials,
) -> Result<(), Refusal> {
    admit(mode, request)?;
    if !matches!(request.origin, Origin::Ours) {
        return Err(Refusal::Origin);
    }
    match mode {
        Mode::Local => {
            if credentials.token_matches {
                Ok(())
            } else {
                Err(Refusal::Token)
            }
        }
        Mode::Proxied => {
            if credentials.has_user {
                Ok(())
            } else {
                Err(Refusal::User)
            }
        }
    }
}

/// The first retained message to send after a page consumed `cursor`
/// messages. Only a complete suffix can be replayed. A gap, a future
/// cursor or an inconsistent history calls for a fresh snapshot.
pub fn replay_start(latest: u64, retained: u64, cursor: u64) -> Option<u64> {
    if retained > latest {
        return None;
    }
    let before = latest - retained;
    if cursor < before || cursor > latest {
        return None;
    }
    Some(cursor - before)
}

#[cfg(kani)]
mod proofs {
    use super::*;

    fn any_mode() -> Mode {
        if kani::any() {
            Mode::Local
        } else {
            Mode::Proxied
        }
    }

    fn any_origin() -> Origin {
        match kani::any::<u8>() % 3 {
            0 => Origin::Absent,
            1 => Origin::Ours,
            _ => Origin::Other,
        }
    }

    fn any_fetch_site() -> FetchSite {
        match kani::any::<u8>() % 4 {
            0 => FetchSite::Absent,
            1 => FetchSite::SameOrigin,
            2 => FetchSite::None,
            _ => FetchSite::Other,
        }
    }

    fn any_request() -> Request {
        Request {
            host_is_us: kani::any(),
            origin: any_origin(),
            fetch_site: any_fetch_site(),
            opens_the_page: kani::any(),
        }
    }

    fn any_credentials() -> GameCredentials {
        GameCredentials {
            token_matches: kani::any(),
            has_user: kani::any(),
        }
    }

    #[kani::proof]
    fn admit_enforces_host_origin_and_fetch_site() {
        let mode = any_mode();
        let req = any_request();
        let res = admit(mode, req);
        let site_ok = match req.fetch_site {
            FetchSite::Absent | FetchSite::SameOrigin | FetchSite::None => true,
            FetchSite::Other => matches!(mode, Mode::Proxied) && req.opens_the_page,
        };
        let expected_ok = req.host_is_us && !matches!(req.origin, Origin::Other) && site_ok;
        assert!(res.is_ok() == expected_ok);
        if !req.host_is_us {
            assert!(res == Err(Refusal::Host));
        } else if matches!(req.origin, Origin::Other) {
            assert!(res == Err(Refusal::Origin));
        } else if !site_ok {
            assert!(res == Err(Refusal::Site));
        }
        kani::cover!(res.is_ok() && matches!(mode, Mode::Local), "local ok");
        kani::cover!(
            res.is_ok()
                && matches!(mode, Mode::Proxied)
                && matches!(req.fetch_site, FetchSite::Other),
            "proxied top-level navigation"
        );
        kani::cover!(res == Err(Refusal::Host), "bad host");
        kani::cover!(res == Err(Refusal::Origin), "bad origin");
        kani::cover!(res == Err(Refusal::Site), "bad site");
    }

    #[kani::proof]
    fn admit_game_requires_our_origin_and_mode_credentials() {
        let mode = any_mode();
        let req = any_request();
        let creds = any_credentials();
        let res = admit_game(mode, req, creds);
        let creds_ok = match mode {
            Mode::Local => creds.token_matches,
            Mode::Proxied => creds.has_user,
        };
        let expected_ok =
            admit(mode, req).is_ok() && matches!(req.origin, Origin::Ours) && creds_ok;
        assert!(res.is_ok() == expected_ok);
        if res.is_ok() {
            assert!(req.host_is_us);
            assert!(matches!(req.origin, Origin::Ours));
            assert!(creds_ok);
        }
        kani::cover!(res.is_ok() && matches!(mode, Mode::Local), "local game ok");
        kani::cover!(
            res.is_ok() && matches!(mode, Mode::Proxied),
            "proxied game ok"
        );
        kani::cover!(res == Err(Refusal::Origin), "missing or foreign origin");
        kani::cover!(res == Err(Refusal::Token), "bad local token");
        kani::cover!(res == Err(Refusal::User), "missing proxy user");
    }

    #[kani::proof]
    #[kani::should_panic]
    fn admitting_a_game_without_origin_is_noticed() {
        let mode = any_mode();
        let req = Request {
            host_is_us: true,
            origin: Origin::Absent,
            fetch_site: FetchSite::SameOrigin,
            opens_the_page: false,
        };
        let creds = GameCredentials {
            token_matches: true,
            has_user: true,
        };
        let res = admit_game(mode, req, creds);
        kani::cover!(res == Err(Refusal::Origin), "absent origin refused");
        assert!(res.is_ok());
    }
}
