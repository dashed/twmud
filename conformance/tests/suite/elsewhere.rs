//! Somebody looks into another room, or gives something away there, in the whole game: `scry`, the
//! mirrors and `donate`, which nobody has ported. Neither the light nor the river there or here is
//! another one afterwards. `telling::looking` compares how one looks through a door.

use conformance::compile::Build;
use conformance::session::Game;

/// Where the one who looks is, alone.
const HERE: i64 = 373;
/// Where the gifts go, and what the mirror shows: `DONATION_ROOM` and `MIRROR_TARG_ROOM`.
const GIFTS: i64 = 2625;
const BEHIND_THE_MIRROR: i64 = 30036;
/// Where the ghost of a captain is under water, and the water flows if somebody comes.
const WRECK: i64 = 33613;

/// Somebody with a quiver that gives light, and somebody with a sword that takes it, in another
/// room. If one came to the other, both would give nothing any more. Neither thing costs 5,000 or
/// more: one that does lacks some of its effects each third time (`clone_object`).
struct Two {
    game: Game,
    light: u32,
    dark: u32,
}

impl Two {
    fn new() -> Two {
        let mut game = Game::start(Build::Normal);
        game.start_again(1);
        let holds = |game: &mut Game, name: &str, item: i64, word: &str| {
            let who = game.make(name);
            game.types(who, "1");
            for (what, value) in [("trust", 9), ("scrying", 50)] {
                game.see(&format!("set {name} {what} {value}"));
            }
            game.see(&format!("place {name} {HERE}"));
            game.see(&format!("give {name} {item}"));
            game.types(who, &format!("hold {word}"));
            who
        };
        // One after the other, so that they never meet with both.
        let light = holds(&mut game, "zorbane", 3216, "quiver");
        game.see(&format!("place zorbane {GIFTS}"));
        let dark = holds(&mut game, "mira", 2554, "gladius");
        game.see(&format!("place mira {BEHIND_THE_MIRROR}"));
        game.see(&format!("place zorbane {HERE}"));
        game.see("set mira trust 0");
        // PLR_CONTINUOUS: all of "stat" at once.
        game.see("set zorbane flags 2");
        let mut two = Two { game, light, dark };
        assert_eq!(two.effects(), [true, true]);
        two
    }

    /// Whether each of them still has the effect of what they hold.
    fn effects(&mut self) -> [bool; 2] {
        let mut has = |who: &str, effect: &str| {
            let text = self.game.types(self.light, &format!("stat {who}")).text();
            let (_, affected) = text.split_once("Affected by:").expect("what stat shows");
            affected.contains(effect)
        };
        [
            has("zorbane", "CONTINUAL-LIGHT"),
            has("mira", "CONTINUAL-DARK"),
        ]
    }

    /// The one with the light types this, and nothing has faded.
    fn types(&mut self, line: &str) -> [String; 2] {
        self.game.send(self.light, line);
        let mut seen = self.game.see("pulse");
        let texts = [self.light, self.dark].map(|who| seen.clients.remove(&who).unwrap().text());
        for text in &texts {
            assert!(!text.contains("fades"), "{line}: {text}");
        }
        assert_eq!(self.effects(), [true, true], "{line}");
        let place = |name: &str| {
            seen.bodies
                .iter()
                .find(|body| body.name == name)
                .unwrap()
                .room
        };
        assert_eq!(place("Zorbane"), HERE);
        texts
    }

    fn stirs(&mut self, room: i64) -> bool {
        self.game.ask(&format!("stirs {room}")) == ["1"]
    }
}

#[test]
fn nothing_changes_where_somebody_looks_from_afar() {
    let mut two = Two::new();
    let [seen, _] = two.types("scry mira");
    assert!(seen.contains("envision your target"), "{seen}");
    assert!(seen.contains("A dimensional plane"), "{seen}");

    // Nobody has been there, and the water stands still.
    assert!(!two.stirs(WRECK));
    let [seen, _] = two.types("scry ahab");
    assert!(seen.contains("Undersea Graveyard"), "{seen}");
    assert!(!two.stirs(WRECK));

    two.game.see("give zorbane 30041");
    two.game.types(two.light, "drop mirror");
    let [seen, heard] = two.types("look mirror");
    assert!(seen.contains("swirling lights"), "{seen}");
    assert!(seen.contains("A dimensional plane"), "{seen}");
    assert_eq!(heard, "", "nobody has appeared there");

    // The gift is seen where it comes to.
    two.game.see(&format!("place mira {GIFTS}"));
    two.game.see("give zorbane 3013");
    let [_, heard] = two.types("donate biscuit");
    assert!(heard.contains("materializes thanks to"), "{heard}");
    two.game.end();
}
