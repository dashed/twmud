fn planted_bypass_respond(stream: &mut TcpStream, guard: &Guard) {
    respond(stream, guard, 200, SCRIPT, b""); //~ web-through-admit
}

fn planted_bypass_play(stream: TcpStream, game: SocketAddrV4, guard: &Guard) {
    play(stream, Vec::new(), game, guard, AdmittedGame(None)); //~ web-through-admit
}

fn planted_forge_admitted() -> Admitted { //~ web-through-admit
    Admitted //~ web-through-admit
}
