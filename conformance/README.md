# Conformance tests

These tests check the real programs, `tw` and the C++ server, against descriptions written
separately from them. They never load a real character: servers run on a copy of `lib/`
without `players.d` and `gods.d`, and every save is generated.

```sh
cargo test -p conformance                       # the default suite
cargo test -p conformance -- --ignored          # known bugs, which still fail
EPHYRA_REPLAY=SEED:N cargo test -p conformance NAME      # repeat one property failure
CONFORMANCE_SEED=N cargo test -p conformance roundtrip   # repeat one round trip
EPHYRA_TESTS=100000 cargo test -p conformance saves      # more cases than the default
```

The first run builds the server into `target/conformance/`. Servers use ports 6800 to 6899,
at most five at a time. macOS only for now.

## What is checked

| Test | Claim | Where the expectation comes from |
|---|---|---|
| `telnet` | Text, replies and echo do not depend on how reads are split; no telnet command reaches the screen; typed input arrives unchanged | RFC 854 and 861, and the stream each test generates |
| `saves` | `tw check-saves` accepts every well-formed save, reports every truncation and every wrong length, count or offset, and agrees with a second reader on damaged files | `src/save.rs` here, written from `write_player`, `putobject` and `putaliases` |
| `roundtrip` | Generated characters load in the server and come back the same after two logins; the server's own saves pass `tw check-saves` | the same codec, and the list of fields a login changes, below |
| `save_trace` | Every file operation of the unmodified server is a step of `spec/save.spock`, also when it is killed before any of them, when a save fails, or when it crashes, for a mortal and for a god | `trace_original` in the spec, checked with `spock_trace` 0.18.0 |

`save_trace` loads `interpose/fileops.c` into the real server with `DYLD_INSERT_LIBRARIES`. It
logs each operation with the state of the character's four files, and can kill the server
before the Nth. The test only gives operations the spec's names; spock decides whether their
order is allowed. Three wrong recordings must be rejected: the original order against the
fixed model, two exchanged renames, and a login that finds less than there was. A match shows
that these runs fit the spec. It does not show that every run would.

A login may change only these fields:

| Field | Why |
|---|---|
| `logon` | the time of the save |
| `played` | grows by exactly the time since the last save |
| `armor` | worked out from dexterity at each login, so the stored value is never used |

`max_move` also drops to 0 for now, which is a bug with its own ignored test.

The order of carried items turns round at each login, because loading puts each item in front
of the others. Two logins restore it.

A test marked `#[ignore]` names a bug that is not fixed yet. Remove the mark with the fix.
