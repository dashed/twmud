# Conformance tests

These tests check the real programs, `tw` and the C++ server, against descriptions written
separately from them. They never load a real character: servers run on a copy of `lib/`
without `players.d` and `gods.d`, and every save is generated.

```sh
cargo test -p conformance                       # the default suite
cargo test -p conformance -- --ignored          # known bugs, which still fail
EPHYRA_REPLAY=SEED:N cargo test -p conformance NAME      # repeat one property failure
CONFORMANCE_SEED=N cargo test -p conformance --test roundtrip   # repeat one round trip
```

The first run builds the server into `target/conformance/`. Servers use ports 6800 to 6899,
at most three at a time. macOS only for now.

## What is checked

| Test | Claim | Where the expectation comes from |
|---|---|---|
| `telnet` | Text, replies and echo do not depend on how reads are split; no telnet command reaches the screen; typed input arrives unchanged | RFC 854 and 861, and the stream each test generates |
| `saves` | `tw check-saves` accepts every well-formed save, reports every truncation and every wrong length, count or offset, and agrees with a second reader on damaged files | `src/save.rs` here, written from `write_player`, `putobject` and `putaliases` |
| `roundtrip` | Generated characters load in the server and come back the same after two logins; the server's own saves pass `tw check-saves` | the same codec, and the list of fields a login changes in `tests/roundtrip.rs` |

A login may change only these fields:

| Field | Why |
|---|---|
| `logon` | the time of the save |
| `played` | grows by exactly the time since the last save |
| `armor` | worked out from dexterity at each login, so the stored value is never used |

The order of carried items turns round at each login, because loading puts each item in front
of the others. Two logins restore it.

A test marked `#[ignore]` names a bug that is not fixed yet. Remove the mark with the fix.
