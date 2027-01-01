//! The boards and the connections of `game`, with a world of two rooms and files in memory.
//!
//! What only the rest of the server does is done here at once: who comes is in the world before they
//! log in, and whoever leaves is out of it.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use conformance::disk::Files;
use conformance::land::{Character, Land, Ours, Room as LandRoom, Thing};
use conformance::movement::flag::ACT_ISNPC;
use conformance::places::{Place as In, blank};
use conformance::session::both::assert_reserved;
use conformance::shapes::{in_shape, somebody};
use conformance::telling::seeded;
use conformance::world::NOW;
use game::boards::{self, BoardNumber, Boarding, Boards, Draft, Ended, NotSaved, Shelf};
use game::calendar::UnixTime;
use game::channels::log::{self, LogLine};
use game::class::{Class, Levels};
use game::commands::{CommandNumber, Group, Groups};
use game::gods::building::{self, Editing, Replaced, RoomText};
use game::random::generators::Generators;
use game::random::{Chances, Random};
use game::save::InFile;
use game::session::{
    Account, Addresses, Back, Change, Door, Entry, Hash, Heard, Help, Id, Load, Name, Newcomer,
    Newcomers, Outside, Pager, Password, Prompt, Reader, Returning, Room, Salt, Seat, Sent,
    Sessions, Site, Standing, Then, Unreadable,
};
use game::sight::View;
use game::telling::{Attention, Connections, Noticed, Pages, Stage};
use game::world::live::{CharacterId, Place, Player, RoomId, Things, World};
use game::world::number::{Direction, ItemNumber, MonsterNumber};
use game::world::template::Notice;

use super::field::{BOTH, Description, LOST, Seen, Told, Workshop};
use super::{FILE, GOD, OTHER_FILE, Server, Way};

const BOARDS: [ItemNumber; 2] = [ItemNumber(3096), ItemNumber(3092)];
/// Whoever removes a message has to be trusted that much. All others need nothing.
const NEEDS: [i32; 4] = [0, 0, 1, 0];
const WRITE: CommandNumber = CommandNumber(149);
const READER: Reader = Reader {
    colors: false,
    pages: true,
    compact: false,
};

struct Plays {
    id: Id,
    name: Name,
    who: CharacterId,
}

/// All but the connections.
struct Rest {
    world: World,
    room: RoomId,
    /// With another board.
    elsewhere: RoomId,
    boards: Boards,
    files: Files,
    people: BTreeMap<String, Plays>,
    /// A departing writer must finish the post before the seat changes hands.
    leaving: Option<(Id, Name)>,
    /// What each has read since they typed something.
    read: BTreeMap<CharacterId, Vec<u8>>,
    random: Generators,
}

pub struct Rust {
    sessions: Sessions,
    rest: Rest,
}

/// Two rooms, and a wolf that is nowhere.
fn land() -> &'static Land {
    static LAND: OnceLock<Land> = OnceLock::new();
    LAND.get_or_init(|| Land {
        rooms: vec![LandRoom::default(); 2],
        items: BOARDS
            .into_iter()
            .enumerate()
            .map(|(room, number)| Thing {
                place: In::Room(room),
                board: Some(number.0),
                words: "board bulletin".into(),
                values: NEEDS,
                ..Thing::default()
            })
            .collect(),
        characters: vec![Character {
            words: "wolf".into(),
            name: "a wolf".into(),
            body: ACT_ISNPC,
            level: 1,
            position: 8,
            ..Character::default()
        }],
        ..Land::default()
    })
}

const WOLF: MonsterNumber = MonsterNumber(1);

impl Rest {
    fn new(files: Files) -> Rest {
        let Ours { world, rooms, .. } = Ours::new(land());
        Rest {
            world,
            room: rooms[0],
            elsewhere: rooms[1],
            boards: Boards::default(),
            files,
            people: BTreeMap::new(),
            leaving: None,
            read: BTreeMap::new(),
            random: seeded(0),
        }
    }

    fn reads(&mut self, who: CharacterId, text: &[u8]) {
        let who = self.world.who_is(who);
        self.read.entry(who).or_default().extend_from_slice(text);
    }

    fn sent(&mut self, sent: impl IntoIterator<Item = Sent>) {
        for sent in sent {
            let mut people = self.people.values();
            let to = people.find(|one| one.id == sent.to).map(|one| one.who);
            if let (Some(who), Then::Reads(text)) = (to, sent.then) {
                self.reads(who, &text);
            }
        }
    }
}

impl Rust {
    pub fn new() -> Rust {
        Rust {
            sessions: nobody(),
            rest: Rest::new(Files::default()),
        }
    }

    fn comes_as(&mut self, person: &str, name: &str, trust: i8) {
        let rest = &mut self.rest;
        let traits = {
            let wolf = rest.world.new_monster(WOLF, NOW, &mut rest.random).unwrap();
            let traits = rest.world.character(wolf).unwrap().traits().clone();
            let _ = rest.world.extract_character(wolf, Things::Go).unwrap();
            traits
        };
        let mut trusted = Player::default();
        trusted.rank.trust = trust;
        if trust == 9 {
            trusted.rank.god.commands = u32::MAX;
        }
        let who = somebody(
            &mut rest.world,
            name,
            traits,
            Levels::one(Class::Warrior, 1),
            trusted,
        );
        let _ = rest.world.enter(who, rest.room).unwrap();
        let name = Name::saved(name.as_bytes().to_vec());
        let id = self.sessions.connect(b"10.0.0.1".to_vec(), b"").to;
        let plays = Plays { id, name, who };
        rest.people.insert(person.to_owned(), plays);
        let typed = rest.people[person].name.as_bytes().to_vec();
        for line in [&typed[..], b"secret", b"", b"1"] {
            let heard = self.sessions.line(id, line, Site::Open, rest);
            assert!(matches!(heard, Heard::Done(_)), "{heard:?}");
        }
        assert!(self.plays_now(person));
    }

    fn name(&self, who: CharacterId) -> Option<&Name> {
        let who = self.rest.world.who_is(who);
        let mut people = self.rest.people.values();
        people.find(|one| one.who == who).map(|one| &one.name)
    }

    fn prompt(&self, id: Id) -> Option<usize> {
        match self.sessions.prompt(id, &self.rest) {
            Prompt::Text(text) => {
                let text = String::from_utf8(text).unwrap();
                let number = text.strip_suffix("] ")?.trim();
                Some(number.parse().unwrap())
            }
            _ => None,
        }
    }
}

fn nobody() -> Sessions {
    let door = Door {
        locked: false,
        lawful: false,
        newcomers: Newcomers::Welcome,
        nobody_yet: false,
        passwords: true,
    };
    Sessions::new(door, Vec::new(), Addresses::default())
}

impl Server for Rust {
    fn starts(&mut self) {
        let mut files = std::mem::take(&mut self.rest.files);
        files.all.remove(OTHER_FILE);
        self.sessions = nobody();
        self.rest = Rest::new(files);
        self.comes(GOD, "zorbane");
    }

    fn set_disk(&mut self, can_save: bool) {
        self.rest.files.is_full = !can_save;
    }

    fn file(&self) -> Option<Vec<u8>> {
        self.rest.files.all.get(FILE).cloned()
    }

    fn remove_file(&mut self) {
        self.rest.files.all.clear();
    }

    fn comes(&mut self, person: &str, name: &str) {
        self.comes_as(person, name, NEEDS[2] as i8);
    }

    fn plays_now(&mut self, person: &str) -> bool {
        let one = self.rest.people.get(person);
        one.is_some_and(|one| self.sessions.controller(&one.name) == Some(one.id))
    }

    fn is_shaped(&mut self, person: &str) -> bool {
        let who = self.rest.people[person].who;
        self.rest.world.body_of(who) != who
    }

    fn takes_shape(&mut self, person: &str) {
        let Rest {
            world,
            room,
            people,
            random,
            ..
        } = &mut self.rest;
        let wolf = world.new_monster(WOLF, NOW, random).unwrap();
        in_shape(world, people[person].who, wolf);
        let _ = world.enter(wolf, *room).unwrap();
    }

    fn is_back(&mut self, person: &str) {
        let world = &mut self.rest.world;
        let body = world.body_of(self.rest.people[person].who);
        let _ = world.come_back(body, NOW).expect("a shape");
    }

    fn says(&mut self, person: &str, line: &str) -> String {
        let Plays { id, who, .. } = self.rest.people[person];
        self.rest.read.clear();
        let heard = self
            .sessions
            .line(id, line.as_bytes(), Site::Open, &mut self.rest);
        match heard {
            Heard::Done(sent) => self.rest.sent(sent),
            Heard::Command(_, line) => {
                let line = std::str::from_utf8(line).unwrap();
                let (command, argument) = line.split_once(' ').unwrap_or((line, ""));
                let number = match command {
                    "look" => CommandNumber(15),
                    "read" => CommandNumber(63),
                    "remove" => CommandNumber(66),
                    "write" => WRITE,
                    _ => panic!("nobody does {command} here"),
                };
                let body = self.rest.world.body_of(who);
                let argument = format!(" {argument}");
                assert!(boards::hears(self, body, number, argument.as_bytes()));
            }
        }
        let read = self.rest.read.remove(&who).unwrap_or_default();
        String::from_utf8(read).unwrap()
    }

    /// They read it themselves, with a command of the editor.
    fn text(&mut self, person: &str) -> Option<String> {
        self.prompt(self.rest.people[person].id)?;
        Some(self.says(person, ".p"))
    }

    fn idles(&mut self, person: &str) -> String {
        let Plays { who, .. } = self.rest.people[person];
        self.rest.read.clear();
        let name = self.rest.people[person].name.clone();
        let sent = self.sessions.leaves_the_board(&name, &mut self.rest);
        self.rest.sent(sent);
        let read = self.rest.read.remove(&who).unwrap_or_default();
        String::from_utf8(read).unwrap()
    }

    fn writes_elsewhere(&mut self, person: &str) -> String {
        let Plays { who, .. } = self.rest.people[person];
        self.rest.read.clear();
        let body = self.rest.world.body_of(who);
        let _ = self.rest.world.enter(body, self.rest.elsewhere).unwrap();
        assert!(boards::hears(self, body, WRITE, b" elsewhere"));
        let read = self.rest.read.remove(&who).unwrap_or_default();
        self.says(person, "@");
        let _ = self.rest.world.enter(body, self.rest.room).unwrap();
        String::from_utf8(read).unwrap()
    }

    fn leaves(&mut self, person: &str, way: Way) -> bool {
        let Plays { id, name, who } = self.rest.people.remove(person).unwrap();
        let logged = self.rest.files.log.len();
        if self.prompt(id).is_some() {
            self.rest.leaving = Some((id, name.clone()));
        }
        if way == Way::HangsUp {
            self.sessions.lost(id, &mut self.rest);
        } else {
            let left = self.sessions.left_the_world(account(&name), &mut self.rest);
            assert_eq!(left.map(|sent| sent.to), Some(id));
        }
        assert!(self.rest.leaving.is_none(), "missing final board post");
        let world = &mut self.rest.world;
        let body = world.body_of(who);
        let _ = world.extract_unsaved(body, Things::Go).unwrap();
        self.rest.files.log.len() > logged
    }

    fn end(self: Box<Self>) {}
}

fn account(name: &Name) -> Account {
    Account {
        name: name.clone(),
        password: Password::Hash(hash()),
        trust: 0,
        unseen_below: 0,
        level: 1,
        denied: false,
        protected: false,
        reader: READER,
        room: Room::AUTO_SAVED,
        home: Room(0),
        host: None,
        description: None,
        menu: Default::default(),
    }
}

/// As good as any other.
fn hash() -> Hash {
    Hash::of(b"abcdefghijklm").unwrap()
}

impl Chances for Rest {
    fn random(&mut self) -> &mut impl Random {
        &mut self.random
    }
}

/// Everybody who comes has a save, and all have the same password.
impl Outside for Rest {
    fn current_text(&self, on: &game::session::Surface) -> Option<&[u8]> {
        on.text(&self.world)
    }

    fn keeps_text(&mut self, by: &Name, on: &game::session::Surface, text: Vec<u8>) -> bool {
        let who = self.people.values().find(|one| &one.name == by);
        let who = who.map(|one| self.world.body_of(one.who));
        on.put(&mut self.world, who, text)
    }

    fn load(&mut self, _: &mut Sessions, name: &Name) -> Load {
        Load::Found(account(name))
    }

    fn create(&mut self, _: &mut Sessions, newcomer: &Newcomer, _: &[u8]) {
        panic!("nobody makes {:?}", newcomer.name);
    }

    fn change(&mut self, _: &mut Sessions, name: &Name, _: Change<'_>) -> Result<(), InFile> {
        panic!("nobody changes {name:?}");
    }

    fn delete(&mut self, _: &mut Sessions, account: &Account) {
        panic!("nobody deletes {:?}", account.name);
    }

    fn crypt(&mut self, _: &[u8], _: Salt) -> Option<Hash> {
        Some(hash())
    }

    fn now(&mut self) -> UnixTime {
        NOW
    }

    fn is_monster(&mut self, _: &Name) -> bool {
        false
    }

    fn is_room(&mut self, _: Room) -> bool {
        true
    }

    fn help(&mut self, _: &mut Sessions, _: &[u8]) -> Help {
        Help::Short(Vec::new())
    }

    fn reader(&mut self, _: &Name) -> Reader {
        READER
    }

    fn enter(&mut self, _: &mut Sessions, _: Entry<'_>) -> Result<Vec<u8>, Unreadable> {
        Ok(Vec::new())
    }

    fn is_denied(&mut self, _: &Name) -> bool {
        false
    }

    fn lost_link(&mut self, _: &mut Sessions, _: &Seat, _: bool) {}

    fn left_the_menu(&mut self, _: &mut Sessions, _: &Name) {}

    fn written(&mut self, _: Notice, _: Vec<u8>) {
        panic!("no god writes for everybody here");
    }

    fn today(&mut self, _: bool) -> Vec<u8> {
        Vec::new()
    }

    fn posted(&mut self, sessions: &mut Sessions, ended: Ended) -> Option<Vec<u8>> {
        if let Some((id, name)) = self.leaving.take() {
            assert_eq!(sessions.at(id), None);
            assert_eq!(sessions.body_of(id), None);
            assert_reserved(sessions, &name);
        }
        let saved = self.boards.add(ended, &mut self.files);
        let saved = saved.report(|line| self.files.log.push(line));
        (saved == Err(NotSaved)).then(|| NotSaved::TEXT.into())
    }

    fn logs(&mut self, _: &mut Sessions, _: log::Entry<'_>) {}

    fn back(&mut self, _: &mut Sessions, _: &Seat, _: Returning<'_>) -> Back {
        Back::default()
    }

    fn saved_standing(&mut self, _: &mut Sessions, _: &Name) -> Option<Standing> {
        None
    }

    fn weekday_hour(&mut self, _: UnixTime) -> Option<(u8, u8)> {
        None
    }

    fn ctime(&mut self, _: UnixTime) -> Vec<u8> {
        Vec::new()
    }

    fn standing(&mut self, _: &Name) -> Standing {
        Standing::default()
    }

    fn newest_first(&mut self, _: &mut Vec<Name>) {}
}

impl View for Rust {
    fn world(&self) -> &World {
        &self.rest.world
    }

    fn night(&self, _: RoomId) -> bool {
        false
    }
}

impl Connections for Rust {
    fn attention(&self, who: CharacterId) -> Attention {
        let id = self
            .name(who)
            .and_then(|name| self.sessions.controller(name));
        match id.map(|id| self.prompt(id)) {
            None => Attention::Away,
            Some(None) => Attention::Reads,
            Some(Some(_)) => Attention::Writes,
        }
    }

    fn playing(&self) -> Vec<CharacterId> {
        let people = self.rest.people.values();
        people.map(|one| self.rest.world.body_of(one.who)).collect()
    }

    fn send(&mut self, who: CharacterId, text: &[u8]) {
        self.rest.reads(who, text);
    }

    fn watches(&self, _: CharacterId) -> bool {
        false
    }

    fn noticed(&mut self, _: CharacterId, _: Noticed) {}

    fn keep(&mut self, line: LogLine<'_>) {
        let line = String::from_utf8_lossy(line.text()).into_owned();
        self.rest.files.log.push(line);
    }
}

impl Pages for Rust {
    fn page(&mut self, who: CharacterId, text: &[u8]) {
        let (page, more) = Pager::show(text.into(), READER);
        assert!(more.is_none(), "one page is enough");
        self.send(who, &page);
    }
}

impl Chances for Rust {
    fn random(&mut self) -> &mut impl Random {
        &mut self.rest.random
    }
}

impl Stage for Rust {
    fn world_mut(&mut self) -> &mut World {
        &mut self.rest.world
    }
}

impl Boarding for Rust {
    fn boards(&mut self) -> (&mut Boards, impl Shelf) {
        (&mut self.rest.boards, &mut self.rest.files)
    }

    fn is_written_on(&self, board: BoardNumber) -> bool {
        self.sessions.writes_on(board)
    }

    fn begins(&mut self, who: CharacterId, draft: Draft) {
        let name = self.name(who).expect("somebody typed it").clone();
        let sent = self.sessions.write_on_board(&name, draft, &mut self.rest);
        self.rest.sent(sent.expect("nobody writes on it"));
    }

    fn clock(&mut self) -> Vec<u8> {
        b"Thu Dec 25 03:00:00 2026".to_vec()
    }
}

impl game::calendar::Clock for Rust {
    fn now(&self) -> UnixTime {
        NOW
    }
}

impl game::player::saving::Saving for Rust {
    fn keeps(&mut self, _: game::player::ToWrite) -> Result<game::save::Installed, InFile> {
        unreachable!("granting and removing commands never saves")
    }
}

impl Editing for Rust {
    fn writes_in_room(&mut self, who: CharacterId, on: RoomText) {
        let name = self.name(who).unwrap().clone();
        let sent = self.sessions.write_in_room(&name, on, &mut self.rest);
        self.rest.sent(sent);
    }

    fn stops_writing_in(&mut self, what: &Replaced) {
        self.rest.sent(self.sessions.stop_room_writing(what));
    }
}

impl Workshop for Rust {
    fn open(&mut self) {
        *self = Self::new();
        self.comes_as(GOD, "zorbane", 9);
    }

    fn number(&self) -> i64 {
        self.rest.world.room(self.rest.room).unwrap().number().0
    }

    fn elsewhere(&self) -> i64 {
        self.rest
            .world
            .room(self.rest.elsewhere)
            .unwrap()
            .number()
            .0
    }

    fn allow(&mut self, person: &str, can: bool) {
        let turn = if can { "all" } else { "off" };
        let line = format!("{turn} prop{person}");
        let god = self.rest.people[GOD].who;
        game::gods::powers::wizset(self, god, line.as_bytes());
    }

    fn edit(&mut self, person: &str, argument: &str) -> Told {
        let who = self.rest.people[person].who;
        self.rest.read.clear();
        building::edit(self, who, argument.as_bytes());
        let heard = |p: &&str| {
            let who = self.rest.people[*p].who;
            let Some(text) = self.rest.read.get(&who) else {
                return false;
            };
            let text = String::from_utf8_lossy(text);
            assert!(text.matches(LOST).count() <= 1);
            text.contains(LOST)
        };
        BOTH.into_iter().filter(heard).collect()
    }

    fn leave(&mut self, person: &str) {
        let one = &self.rest.people[person];
        let (id, name) = (one.id, one.name.clone());
        let note = blank(ItemNumber::NONE);
        let id_of_note = self
            .rest
            .world
            .add_item(note, Place::Carried(one.who))
            .unwrap();
        let paper = game::session::Surface::paper(id_of_note);
        let sent = self.sessions.write(&name, paper, 12, &mut self.rest);
        assert!(sent.is_none());
        let said = self.sessions.line(id, b"@", Site::Open, &mut self.rest);
        assert!(matches!(said, Heard::Done(_)));
        assert!(self.rest.world.remove_item(id_of_note).is_some());
    }

    fn seen(&mut self) -> Seen {
        let mut allowed = Told::new();
        let mut writes = Told::new();
        let world = &self.rest.world;
        for p in BOTH {
            let one = &self.rest.people[p];
            let player = world.character(one.who).unwrap().player().unwrap();
            if Groups(player.rank.god.commands.into()).has(Group::Redit) {
                allowed.insert(p);
            }
            if self.sessions.is_writing(&one.name, &self.rest) {
                assert!(self.prompt(one.id).is_some());
                writes.insert(p);
            } else {
                // A stale editor no longer hides the news, but the next
                // line still belongs to it until a game prompt returns.
                let prompt = self.sessions.prompt(one.id, &self.rest);
                assert_eq!(prompt, Prompt::Game(one.name.clone()));
            }
        }
        let north = &world.room(self.rest.room).unwrap().exits[Direction::North];
        let description = match north {
            None => Description::Gone,
            Some(way) => match way.description.present() {
                None => Description::Unwritten,
                Some(text) => Description::Written(text.to_vec()),
            },
        };
        Seen {
            to: north.as_ref().map(|way| way.to.0),
            description,
            allowed,
            writes,
        }
    }
}
