//! The rules of the game, ported from the C++ server one at a time.
//!
//! A rule decides, and does nothing else: it gets all that it depends on as values, and
//! answers with a value. It does not know the server's structures, says nothing to a player
//! and changes nothing. Whoever calls it does that, and turns the server's numbers into the
//! types here, or refuses them.
//!
//! The server has these rules decide when it is built with `tw build --rules rust`, through
//! `bridge/`, and by itself still uses its own. Each must answer as the C++ function that it names
//! does, which the tests in `conformance/` check by calling both, and by playing on both servers.

#![no_std]
#![forbid(unsafe_code)]

pub mod position;
