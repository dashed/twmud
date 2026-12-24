//! What the C++ server lost or broke with the saves of players: patches 0096 to 0099.

use std::fs;

use conformance::playable::{PASSWORD, character, named};
use conformance::server::World;
use ephyra::Source;

/// A player types these lines, leaves and comes back. Returns what `alias` then says, and whether
/// the save was exact.
fn aliases_after(name: &str, lines: &[&str]) -> (String, bool) {
    let world = World::new("aliases");
    let mut save = named(character(&mut Source::new(1, 30)), name);
    save.aliases.clear();
    fs::write(world.save_path(name), save.encode()).unwrap();
    let server = world.start();
    let mut client = server.connect();
    client.log_in(name, PASSWORD);
    client.enter_game();
    for line in lines {
        client.send(line);
    }
    client.leave();
    let exact = tw::saves::check(&fs::read(world.save_path(name)).unwrap()).is_ok();
    let mut client = server.connect();
    client.log_in(name, PASSWORD);
    client.enter_game();
    client.send("alias");
    client.expect("Your aliases:");
    let said = client.expect("/20)");
    client.leave();
    server.stop();
    world.delete();
    (said, exact)
}

/// The C++ server counted them up to the first free place, and wrote all of them.
#[test]
fn unalias_leaves_the_others() {
    let three = ["alias one look", "alias two score", "alias three who"];
    for (gone, left) in [
        ("one", ["two: score", "three: who"]),
        ("two", ["one: look", "three: who"]),
    ] {
        let unalias = format!("unalias {gone}");
        let lines: Vec<&str> = three.into_iter().chain([unalias.as_str()]).collect();
        let (said, exact) = aliases_after("propalias", &lines);
        assert!(
            left.iter().all(|alias| said.contains(alias)),
            "without {gone}: {said}"
        );
        assert!(exact, "without {gone}");
    }
}
