# The game and its web page for a container platform: one image, run as two containers that
# share a network, `serve` (the default) and `web`. See "In containers" in README.md.

# The default production image serves the standalone Rust server.
# Pass --build-arg GAME=thievesworld to build the C++ reference/rollback image.
ARG GAME=rust-server

FROM rust:1.100.1-slim-trixie@sha256:bdf548b9314415469f081d13981d641e7720fb716ca288af2006993cdf8fd819 AS build
ARG GAME
RUN if [ "$GAME" = "thievesworld" ]; then \
      apt-get update \
      && apt-get install -y --no-install-recommends g++ make libcrypt-dev \
      && rm -rf /var/lib/apt/lists/*; \
    fi
WORKDIR /game
COPY . .
RUN sh container/check-template.sh
RUN cargo build --release --locked -p tw
# Who decides the rules that are ported to Rust, as `tw build --rules` has it: cpp, rust or both.
# Without it, whoever does in `tw serve`.
ARG RULES=
ARG GAME
RUN case "$GAME" in \
      thievesworld) server=$(target/release/tw build ${RULES:+--rules "$RULES"}) && cp "$server" "$GAME" ;; \
      rust-server) test -z "$RULES" && cargo build --release --locked -p server && cp target/release/server "$GAME" ;; \
      *) exit 2 ;; \
    esac

# The same Debian release, for the same libraries. No compiler: TW_SERVER is the server above.
FROM debian:trixie-slim@sha256:faa19aad47c2bab02ff384beff2e98af8a452d6a089015a639b502e123d48979
ARG REVISION=unknown
ARG GAME
LABEL org.opencontainers.image.source=https://github.com/dashed/twmud \
      org.opencontainers.image.revision=$REVISION
COPY --from=build /game/target/release/tw /game/$GAME /usr/local/bin/
ENV TW_SERVER=/usr/local/bin/$GAME
# tw knows a checkout, and so the game data, by src/Makefile beside lib/. The old players'
# characters are not in this lib/: see .dockerignore.
WORKDIR /game
COPY src/Makefile src/
COPY lib lib
# Characters and logs, the only thing that is written. Mount a volume here.
RUN install -d -o 10001 -g 10001 -m 0700 /data
USER 10001:10001
EXPOSE 6002
ENTRYPOINT ["tw"]
CMD ["serve", "--dir", "/data/run"]
