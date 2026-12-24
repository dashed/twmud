# Setting up on a Linux dev box

Ubuntu 24.04 needs these packages on top of Rust. In a container they are gone
after a restart, so install them again when `g++` is missing:

```sh
sudo apt-get update
sudo apt-get install -y --no-install-recommends \
  g++ libc6-dev libcrypt-dev make patch gdb z3 netcat-openbsd
```

`spock` 0.18.0 and `everystate` 0.4.6 are needed for `spec/`.
`cargo install --locked kani-verifier --version 0.69.0 && cargo kani setup` brings Kani (460 MB in
`~/.kani`) for `conformance/prove.sh`.

Check that it works, on a box shared with others with `CARGO_BUILD_JOBS=3`:

```sh
cargo test -p tw
cargo test -p tw --test play -- --ignored   # makes a character, restarts, logs in
spock check spec
```

Time travel, recording, replay and the server's confinement exist only on
macOS. On Linux `tw serve` says that the server runs unconfined.
