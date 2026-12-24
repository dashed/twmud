# The game server in Rust

The whole server is being ported to Rust, along the issues
[#1](https://github.com/dashed/twmud/issues/1) to #24, and this crate is where it goes.
Until it can do all that the C++ server does, `tw serve` runs that one, and nothing here
decides anything in a game that somebody plays.

## What is decided

**A whole server, not a mixture.** `tw serve --rules rust` has shown that a rule in Rust can
decide inside the C++ server. No other rule is put in there: each would cost a patch, a bridge
and counters that are thrown away at the end. The parts are built here instead, compared with the C++
server one by one, and joined to a server that is compared with it as a whole.

**The game decides, and the outside is handed in.** This crate opens no socket, reads no clock
and draws no random number of its own. It gets what the players typed, the time and a source of
random numbers, and gives back what each player reads and what is to be saved. The same input
gives the same game, which is what makes two servers comparable. Files are read and written by
the program around it, but the formats are here.

**One world has one owner.** The world owns every room, character and item. Everything else
holds a handle: a place in the world and its generation. A handle to what is gone finds
nothing, also when something else has taken the place. Nobody can keep a reference, so what
the C++ server does with a pointer to a freed character cannot be written here.

**Each kind of number has its own type.** The number of a room, a monster or an item in the
world's files is not a handle, not a place in a table and not a number of another kind. A
number that refers to nothing is kept as it is: old saves and scripts have them.

**Text is bytes.** The world's files, the saves and the players send bytes that need not be
UTF-8.

**Nothing is left out in silence.** What cannot be read is an error that says where. What can be
read and is odd is kept, and reported to whoever asked for it.

**The original is right.** A part does what the C++ server does, also where that looks like a
mistake. A real mistake is first fixed there, with a patch in `compat/` and a row in
`FIXES.md`, so that the two stay comparable.

## Which crate knows which

| Crate | What it is | It may use |
|---|---|---|
| `rules/` | rules that need only values, also for the C++ server | nothing |
| `game/` | the world and all that happens in it | `rules` |
| `runner/` | `tw`: starts, watches and repairs; later the program around `game` | `game`, `rules` |
| `conformance/` | the tests, with readers of its own that `game` must agree with | all of them |

`game` knows nothing of `runner` or `conformance`, and has no unsafe code.

## When a part is done

1. It answers as the C++ server does, on the shipped data and on generated input. Until the
   Rust server can start, that is a comparison with a program linked with the C++ server's own
   objects (`conformance/drive/`) or with what the C++ server says; after that also `compare`,
   which plays the same game on both.
2. What has states and orders that can go wrong has a model: [spock](../spec/README.md) for what
   must always hold, and a statechart in TLA+, checked with everystate, for lifecycles. The model
   is tied to the running program, and a broken variant shows that it can fail.
3. [Ephyra](https://crates.io/crates/ephyra) generates the histories, and a failure that it finds
   stays as a test of its own.
4. A defect put in on purpose is noticed, and `conformance/evidence.tsv` asks for the tests.
