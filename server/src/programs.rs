//! What programs ask of the game, and have it do. They ask nothing else: see
//! [`game::program::World`].
//!
//! Whatever happens hands itself to the programs that wait for it, where it happens: [`Play::programs`]
//! has them, and those of the older language come first. The zone can refuse a trail to
//! somebody in it. The programs in `stories::programs` see a hunter pass.

use std::rc::Rc;

use game::channels::log::{self, Gods, Subject, logs};
use game::commands::Words;
use game::find::{self, Things, Wanted, unseen};
use game::gods::building;
use game::moment::{self, Deaths, Holds, Moment};
use game::newcomers::{self, Making};
use game::program::deeds;
use game::program::{
    self, ActIn, ActingIn, Being, CharacterFlags, CharacterNumber, CharacterText, Description,
    Entry, From, ItemFlags, ItemNumber, ItemText, NOWHERE, OfZone, Origin, Owner, OwnerHere, Pile,
    Programs, Time, ValueIn, VariablesIn,
};
use game::sight::{can_see, can_see_item};
use game::slot::Slot;
use game::telling::{Line, Stage, Telling};
use game::world::code::ItemKind;
use game::world::flags::{self, WearFlags};
use game::world::live::{
    CharacterId, Feeling, ItemId, Kind, Place, RoomId, Settled, Unbound, World,
    money::{Coins, Purse},
};
use game::world::number::{self, Direction, RoomNumber, ZoneNumber};
use game::world::template::KindRef;
use game::world::text::Text;
use game::{effects::change::Flags, fight, hunt, movement::come_into, recovery};

use crate::acting::Acting;
use crate::game::Game;
use crate::play::Play;

type Here<'moment, T> = moment::Here<'moment, T>;

impl<P> Play<'_, P> {
    /// What the program of the zone says in which they are. 0 if there is none.
    pub(crate) fn zone_says(&mut self, what: OfZone, who: CharacterId) -> i64 {
        let programs = self.programs();
        let says = programs.zone(self, &mut Moment::begins(), what, who);
        says.unwrap_or(0)
    }
}

impl<P> hunt::Tracking for Play<'_, P> {
    fn keeps_from_hunters(&mut self, whom: CharacterId) -> bool {
        self.zone_says(OfZone::Track, whom) != 0
    }
}

impl<P> Play<'_, P> {
    /// Whatever happens hands itself to all programs that wait for it.
    pub fn programs(&self) -> Rc<Programs> {
        Rc::clone(&self.game.programs)
    }

    /// Somebody hears a line before it is a command: the programs of `owner` for it.
    pub fn hears_a_line(
        &mut self,
        owner: Owner<CharacterId, ItemId, RoomId>,
        who: CharacterId,
        words: &Words,
    ) -> Option<i64> {
        let programs = self.programs();
        programs.command(self, &mut Moment::begins(), owner, who, words)
    }

    /// An hour of the day begins, for everybody from whoever came last to whoever came first.
    pub fn hears_the_hour(&mut self, hour: u8) {
        let programs = self.programs();
        let mut next = self.game.world.characters().next().map(|(who, _)| who);
        while let Some(who) = next {
            let moment = &mut Moment::begins();
            programs.old().weather(self, moment, who, hour.into());
            programs.weather(self, moment, who, hour.into());
            next = self.game.world.character_before(who);
        }
    }

    /// A round for all items: `oprog_random_trigger`.
    pub fn runs_programs_of_items(&mut self, round: i64) {
        let programs = self.programs();
        let mut next = self.game.world.items().next().map(|(item, _)| item);
        while let Some(item) = next {
            programs.random_of_item(self, &mut Moment::begins(), item, round);
            next = self.game.world.item_before(item);
        }
    }

    /// The same for all rooms, by their numbers: `rprog_random_trigger`.
    pub fn runs_programs_of_rooms(&mut self, round: i64) {
        let programs = self.programs();
        for number in programs.rooms.keys() {
            if let Some(room) = self.game.world.find_room(*number) {
                programs.random_of_room(self, &mut Moment::begins(), room, round);
            }
        }
    }

    /// Those that they have now in the same word go, but for the two of whoever charms or leads them.
    fn put_affections(&mut self, who: CharacterId, now: Flags, flags: Unbound) {
        let (now, _) = Unbound::split(now);
        if let Some(mut effects) = self.game.world.effects_mut(who) {
            effects.clear(now.without(flags));
            effects.set(flags);
        }
    }
}

impl<P> Holds<CharacterId> for Play<'_, P> {
    fn holds(&self, who: CharacterId) -> bool {
        self.game.world.holds(who)
    }
}

impl<P> Holds<ItemId> for Play<'_, P> {
    fn holds(&self, item: ItemId) -> bool {
        self.game.world.holds(item)
    }
}

impl<P> Deaths<CharacterId> for Play<'_, P> {
    type Death = Settled;

    fn who_died(&self, death: &Settled) -> CharacterId {
        self.game.world.who_died(death)
    }

    fn is_dead(&self, who: CharacterId) -> bool {
        self.game.world.is_dead(who)
    }
}

/// Whoever or whatever the variables are of.
fn owner(of: Owner<Here<CharacterId>, Here<ItemId>, RoomId>) -> Owner<CharacterId, ItemId, RoomId> {
    match of {
        Owner::Character(who) => Owner::Character(who.id()),
        Owner::Item(item) => Owner::Item(item.id()),
        Owner::Room(room) => Owner::Room(room),
    }
}

/// The number that both GetFlags and the log of a program use, also inside DoWith.
fn mob_number(world: &World, kind: Kind) -> i64 {
    match kind {
        Kind::Monster(number) => number.0.into(),
        Kind::Player => {
            let first = world.monster_kinds().iter().next();
            first.map_or(0, |kind| kind.number.0.into())
        }
    }
}

impl<P> program::World for Play<'_, P> {
    type Character = CharacterId;
    type Item = ItemId;
    type Room = RoomId;
    type ItemKind = KindRef<number::ItemNumber>;

    // ---- Characters ----

    fn number_of(&self, who: Here<CharacterId>, what: CharacterNumber) -> i64 {
        let who = who.id();
        let world = &self.game.world;
        let Some(is) = world.character(who) else {
            return 0;
        };
        let flags = || world.flags_of(who).unwrap_or_default();
        match what {
            CharacterNumber::Number => mob_number(world, is.kind()),
            CharacterNumber::Behaviour => is.traits().flags.0 as i64,
            CharacterNumber::Settings => world.chosen(who).0 as i64,
            CharacterNumber::Affections => flags().affected.0 as i64,
            CharacterNumber::MoreAffections => flags().more.0 as i64,
            CharacterNumber::Level => is.life().level().into(),
            CharacterNumber::Hit => is.life().hit_points().into(),
            CharacterNumber::Mana => is.energy().mana().into(),
            CharacterNumber::MostHit => world.most_hit_points(who, self.game.heart.now()).into(),
            CharacterNumber::MostMana => {
                let body = recovery::body(self, who, self.game.heart.now());
                body.map_or(0, |body| body.most_mana().into())
            }
            CharacterNumber::Experience => is.life().experience(),
            // 0 for who has none, as in the save.
            CharacterNumber::Home => world.home_of(who).map_or(0, |room| room.0),
            CharacterNumber::Clan => world.guild_of(who).map_or(0, |guild| guild.number().into()),
            CharacterNumber::Gold => world.gold_in(Purse::Hand(who)).unwrap_or(0),
            CharacterNumber::Alignment => is.traits().alignment.into(),
            CharacterNumber::Class => {
                let classes = world.classes_of(who);
                classes.map_or(0, |classes| classes.set.0.into())
            }
            CharacterNumber::Position => is.life().position().number().into(),
            CharacterNumber::Sex => world
                .numbers_of(who)
                .map_or(0, |numbers| numbers.sex.into()),
            CharacterNumber::Trust => is.player().map_or(0, |player| player.rank.trust.into()),
            CharacterNumber::State => is.program_state().into(),
            CharacterNumber::Quest => is.quest_number().into(),
        }
    }

    fn monster_with_script(&self, who: Here<CharacterId>) -> Option<number::MonsterNumber> {
        let world = &self.game.world;
        match world.character(who.id())?.kind() {
            Kind::Monster(_) => world.numbered_monster(who.id()),
            // Where a program reads the number of a player it sees the first entry.
            Kind::Player => {
                let kinds = world.monster_kinds();
                kinds.indexed_number(kinds.iter().next()?.entry())
            }
        }
    }

    fn text_of(&self, who: Here<CharacterId>, what: CharacterText) -> &[u8] {
        let who = who.id();
        let world = &self.game.world;
        let about = world.character(who).map(|is| is.about());
        let text = match what {
            CharacterText::Name => return unseen::real_names(world, who),
            CharacterText::NameInShape => return world.name_of(who).unwrap_or_default(),
            CharacterText::Title => {
                let player = world.player_of(who);
                return player.map_or(b"", |player| player.title());
            }
            CharacterText::Short => about.map(|about| &about.short_description),
            CharacterText::Description => about.and_then(|about| about.description.as_ref()),
            CharacterText::Long => about.and_then(|about| about.long_description.as_ref()),
        };
        text.map(Text::as_bytes).unwrap_or_default()
    }

    fn is(&self, who: Here<CharacterId>, what: Being) -> bool {
        let who = who.id();
        let world = &self.game.world;
        let is = world.character(who);
        match what {
            Being::Monster => is.is_some_and(|is| is.kind() != Kind::Player),
            Being::Player => is.is_some_and(|is| is.is_player()),
            Being::Awake => world.is_awake(who),
            Being::Charmed => world.is_charmed(who),
            Being::Hunting => world.hunt_of(who).is_some(),
        }
    }

    fn place_of(&self, who: Here<CharacterId>) -> i64 {
        let room = self.game.world.room_of(who.id());
        room.map_or(NOWHERE, |room| self.number_of_room(room))
    }

    fn enemy_of(&self, who: Here<CharacterId>) -> Option<CharacterId> {
        self.game.world.opponent(who.id())
    }

    fn leader_of(&self, who: Here<CharacterId>) -> Option<CharacterId> {
        self.game.world.leader(who.id())
    }

    fn followers_of(&self, who: Here<CharacterId>) -> Vec<CharacterId> {
        self.game.world.followers(who.id()).collect()
    }

    fn carried_by(&self, who: Here<CharacterId>) -> Vec<ItemId> {
        self.game.world.items_in(Place::Carried(who.id())).collect()
    }

    fn worn_by(&self, who: Here<CharacterId>, place: usize) -> Option<ItemId> {
        self.game.world.worn(who.id(), *Slot::ALL.get(place)?)
    }

    fn rank_of(&self, who: Here<CharacterId>) -> i64 {
        unseen::number_of(&self.game.world, who.id()).map_or(0, i64::from)
    }

    fn can_see(&self, who: Here<CharacterId>, whom: Here<CharacterId>) -> bool {
        can_see(self, who.id(), whom.id())
    }

    fn can_see_item(&self, who: Here<CharacterId>, item: Here<ItemId>) -> bool {
        can_see_item(self, who.id(), item.id())
    }

    // ---- Items ----

    fn number_of_item(&self, item: Here<ItemId>, what: ItemNumber) -> i64 {
        let item = item.id();
        let world = &self.game.world;
        let Some(is) = world.item(item) else { return 0 };
        match what {
            ItemNumber::Number => {
                let kind = world.item_kinds().find(is.entry());
                kind.map_or(NOWHERE, |_| is.number().0.into())
            }
            ItemNumber::Wear => is.wear.0.into(),
            ItemNumber::Extra => is.flags.0 as i64,
            ItemNumber::Type => is.kind.number().into(),
            ItemNumber::Value(0) if is.kind.known() == Some(ItemKind::Money) => {
                world.gold_in(Purse::Pile(item)).unwrap_or(0)
            }
            ItemNumber::Value(place) => is.values.get(place).copied().unwrap_or(0).into(),
            ItemNumber::Tick => is.beat.into(),
        }
    }

    fn text_of_item(&self, item: Here<ItemId>, what: ItemText) -> &[u8] {
        let is = self.game.world.item(item.id());
        let text = is.and_then(|is| match what {
            ItemText::Name => Some(&is.name),
            ItemText::Short => Some(&is.short_description),
            ItemText::Description => is.description.as_ref(),
        });
        text.map(Text::as_bytes).unwrap_or_default()
    }

    fn carrier_of(&self, item: Here<ItemId>) -> Option<CharacterId> {
        match self.game.world.place(item.id())? {
            Place::Carried(who) => Some(who),
            _ => None,
        }
    }

    fn wearer_of(&self, item: Here<ItemId>) -> Option<CharacterId> {
        match self.game.world.place(item.id())? {
            Place::Worn(who, _) => Some(who),
            _ => None,
        }
    }

    fn container_of(&self, item: Here<ItemId>) -> Option<ItemId> {
        match self.game.world.place(item.id())? {
            Place::Inside(container) => Some(container),
            _ => None,
        }
    }

    fn place_of_item(&self, item: Here<ItemId>) -> i64 {
        match self.game.world.place(item.id()) {
            Some(Place::Room(room)) => self.number_of_room(room),
            _ => NOWHERE,
        }
    }

    fn holder_of(&self, item: Here<ItemId>) -> Option<CharacterId> {
        self.game.world.holder(item.id())
    }

    fn rank_of_item(&self, item: Here<ItemId>) -> i64 {
        unseen::number_of_item(&self.game.world, item.id()).map_or(0, i64::from)
    }

    fn item_with_script(&self, item: Here<ItemId>) -> Option<number::ItemNumber> {
        self.game
            .world
            .item_kinds()
            .indexed_number(self.kind_of(item)?)
    }

    fn kind_of(&self, item: Here<ItemId>) -> Option<Self::ItemKind> {
        let world = &self.game.world;
        let entry = world.item(item.id())?.entry();
        Some(world.item_kinds().find(entry)?.entry())
    }

    fn kind_with_number(&self, number: i32) -> Option<Self::ItemKind> {
        let kinds = self.game.world.item_kinds();
        Some(kinds.find(number::ItemNumber(number))?.entry())
    }

    fn kind_named(&self, name: &[u8]) -> Option<Self::ItemKind> {
        find::in_index(self.game.world.item_kinds(), name).map(|(_, kind)| kind.entry())
    }

    // ---- Rooms ----

    fn room(&self, number: i64) -> Option<RoomId> {
        self.game.world.find_room(RoomNumber(number))
    }

    fn number_of_room(&self, room: RoomId) -> i64 {
        let room = self.game.world.room(room);
        room.map_or(NOWHERE, |room| room.number().0)
    }

    fn room_with_script(&self, room: RoomId) -> Option<RoomNumber> {
        self.game.world.room_with_script(room)
    }

    fn zone_of(&self, room: RoomId) -> ZoneNumber {
        let room = self.game.world.room(room);
        room.map_or(ZoneNumber(0), |room| room.zone)
    }

    fn name_of_room(&self, room: RoomId) -> &[u8] {
        let room = self.game.world.room(room);
        room.map_or(b"", |room| room.name.as_bytes())
    }

    fn flags_of_room(&self, room: RoomId) -> i64 {
        let room = self.game.world.room(room);
        room.map_or(0, |room| room.flags.0)
    }

    fn exit(&self, room: RoomId, direction: usize) -> Option<i64> {
        let direction = Direction::from_number(direction as i64)?;
        let exit = self.game.world.room(room)?.exits[direction].as_ref()?;
        Some(exit.to.0)
    }

    fn people_in(&self, room: RoomId) -> Vec<CharacterId> {
        self.game.world.people(room).collect()
    }

    fn floor_of(&self, room: RoomId) -> Vec<ItemId> {
        self.game.world.items_in(Place::Room(room)).collect()
    }

    fn everybody(&self) -> Vec<CharacterId> {
        self.game.world.characters().map(|(who, _)| who).collect()
    }

    // ---- Names ----

    fn find(&self, name: &[u8]) -> Option<CharacterId> {
        unseen::person(&self.game.world, Wanted::read(name))
    }

    fn find_in_room(&self, name: &[u8], room: i64) -> Option<CharacterId> {
        let world = &self.game.world;
        let room = world.find_room(RoomNumber(room))?;
        unseen::person_in(world, room, Wanted::read(name))
    }

    fn find_item(&self, name: &[u8]) -> Option<ItemId> {
        unseen::item(&self.game.world, Wanted::read(name))
    }

    fn find_item_for(&self, who: Here<CharacterId>, name: &[u8]) -> Option<ItemId> {
        find::item(self, who.id(), Wanted::read(name), Things::Anywhere)
    }

    fn find_item_in(&self, pile: Pile<Here<CharacterId>, RoomId>, name: &[u8]) -> Option<ItemId> {
        let place = match pile {
            Pile::Carried(who) => Place::Carried(who.id()),
            Pile::Floor(room) => Place::Room(room),
        };
        unseen::item_in(&self.game.world, place, Wanted::read(name))
    }

    // ---- Variables ----

    fn variables(&self, of: OwnerHere<Self>) -> &VariablesIn<Self> {
        self.game.world.variables_of(owner(of))
    }

    fn set_variable(&mut self, of: OwnerHere<Self>, name: &[u8], value: ValueIn<Self>) {
        self.game.world.leaves_variable(owner(of), name, value);
    }

    // ---- What a program changes ----

    fn put_flags(&mut self, who: Here<CharacterId>, flags: CharacterFlags) {
        let who = who.id();
        let world = &mut self.game.world;
        match flags {
            CharacterFlags::Behaviour(habits) => world.has_only(who, habits),
            CharacterFlags::Settings(flags) => {
                let now = world.chosen(who);
                world.choose(who, now.without(flags), false);
                world.choose(who, flags, true);
            }
            CharacterFlags::Affections(flags) => {
                let now = world.flags_of(who).unwrap_or_default().affected;
                self.put_affections(who, Flags::affected(now), flags);
            }
            CharacterFlags::MoreAffections(more) => {
                let now = world.flags_of(who).unwrap_or_default().more;
                let of = |more| Flags {
                    more,
                    ..Flags::NONE
                };
                self.put_affections(who, of(now), Unbound::split(of(more)).0);
            }
        }
    }

    fn give_hit_points(&mut self, who: Here<CharacterId>, asked: i64) {
        let now = self.game.heart.now();
        self.game.world.give_hit_points(who.id(), asked, now);
    }

    fn put_mana(&mut self, who: Here<CharacterId>, mana: i16) {
        let who = who.id();
        let world = &mut self.game.world;
        let now = world.character(who).map_or(0, |is| is.energy().mana());
        let by = i32::from(now) - i32::from(mana);
        if by > 0 {
            world.pay_mana(who, by);
        } else {
            world.mana_comes_back(who, by.unsigned_abs(), mana);
        }
    }

    fn lose_experience(&mut self, who: Here<CharacterId>, to: i64) {
        self.game.world.is_robbed_of_experience(who.id(), to);
    }

    fn put_home(&mut self, who: Here<CharacterId>, room: i32) {
        self.game.world.has_a_home(who.id(), room);
    }

    fn stand_up(&mut self, who: Here<CharacterId>) {
        self.game.world.get_up(who.id());
    }

    /// Whoever does something of theirs asks [`game::moment::Acting::position`].
    fn rises(&mut self, _: &Settled) {}

    fn heap_of_gold(&mut self, who: Here<CharacterId>, amount: i32) -> Option<ItemId> {
        let who = who.id();
        let coins = Coins::new(u32::try_from(amount).ok()?)?;
        let Game { world, random, .. } = &mut *self.game;
        let pile = world.new_pile(Purse::Hand(who), coins, Place::Carried(who), random);
        pile.ok()
    }

    fn put_flags_of_item(&mut self, item: Here<ItemId>, which: ItemFlags, flags: i64) {
        let Some(item) = self.game.world.item_mut(item.id()) else {
            return;
        };
        match which {
            ItemFlags::Wear => item.wear = WearFlags(flags as _),
            ItemFlags::Extra => item.flags = flags::ItemFlags(flags as _),
        }
    }

    fn put_flags_of_room(&mut self, room: RoomId, flags: i64) {
        building::flags_of_room(&mut self.game.world, room, flags::RoomFlags(flags));
    }

    fn lead_exit(&mut self, room: RoomId, direction: usize, to: i64) {
        if let Some(way) = Direction::from_number(direction as i64) {
            building::leads_to(&mut self.game.world, room, way, RoomNumber(to));
        }
    }

    fn describe(&mut self, who: Here<CharacterId>, what: Description, text: &[u8]) {
        let who = who.id();
        let text = Text::from(text);
        let world = &mut self.game.world;
        if what == Description::Name {
            world.name_monster(who, text);
            return;
        }
        let Some(about) = world.about_mut(who) else {
            return;
        };
        match what {
            Description::Name => {}
            Description::Short => about.short_description = text,
            Description::Long => about.long_description = Some(text),
            Description::Close => about.description = Some(text),
        }
    }

    fn describe_item(&mut self, item: Here<ItemId>, what: ItemText, text: &[u8]) {
        let Some(item) = self.game.world.item_mut(item.id()) else {
            return;
        };
        let text = Text::from(text);
        match what {
            ItemText::Name => item.name = text,
            ItemText::Short => item.short_description = text,
            ItemText::Description => item.description = Some(text),
        }
    }

    fn name_room(&mut self, room: RoomId, name: &[u8]) {
        building::name_room(self, room, name);
    }

    // ---- What a program does ----

    /// By the way that the lines of players go.
    fn command(&mut self, who: ActingIn<Self>, line: &[u8]) {
        Acting::by(self, &who).does(line);
    }

    fn move_to(&mut self, who: Here<CharacterId>, room: i64) {
        if let Some(room) = self.game.world.find_room_or_void(RoomNumber(room)) {
            // Whoever cannot come in stays where they are.
            let _ = come_into(self, who.id(), room);
        }
    }

    fn tell(&mut self, who: Here<CharacterId>, text: &[u8]) {
        Telling::tell(self, who.id(), Line::Colored(text));
    }

    fn tell_room(&mut self, room: i32, text: &[u8], but: [Option<Here<CharacterId>>; 2]) {
        let but: Vec<CharacterId> = but.into_iter().flatten().map(Here::id).collect();
        if let Some(room) = self.game.world.find_room(RoomNumber(room.into())) {
            Telling::tell_room(self, room, Line::Colored(text), &but);
        }
    }

    fn load_item(&mut self, kind: Self::ItemKind, onto: Here<CharacterId>) -> Option<ItemId> {
        newcomers::item(kind, Place::Carried(onto.id()), &mut self.parts()).ok()
    }

    fn hunt(&mut self, who: Here<CharacterId>, prey: Here<CharacterId>) {
        hunt::is_sent_after(self, who.id(), prey.id());
    }

    fn walk_to_item(&mut self, who: Here<CharacterId>, item: Here<ItemId>) {
        let to = hunt::Destination::Item(item.id());
        hunt::is_sent_to(self.world_mut(), who.id(), to);
    }

    fn walk_to_room(&mut self, who: Here<CharacterId>, room: i64) {
        let to = hunt::Destination::Room(RoomNumber(room));
        hunt::is_sent_to(self.world_mut(), who.id(), to);
    }

    fn stop_hunting(&mut self, who: Here<CharacterId>) {
        hunt::end(self.world_mut(), who.id(), hunt::End::Tracking);
    }

    fn forgive(&mut self, who: Here<CharacterId>) {
        self.game.world.nobody_feels(Feeling::Hate, who.id());
    }

    fn stop_fighting(&mut self, who: Here<CharacterId>) {
        fight::stop(self, who.id());
    }

    fn stop_opponents(&mut self, who: Here<CharacterId>) {
        let who = who.id();
        let world = &self.game.world;
        let Some(room) = world.room_of(who) else {
            return;
        };
        let people: Vec<CharacterId> = world.people(room).collect();
        for one in people {
            if self.game.world.opponent(one) == Some(who) {
                fight::stop(self, one);
            }
        }
    }

    fn wait(&mut self, who: Here<CharacterId>, pulses: i64) {
        // The server keeps 32 bits of it, and whoever waits for less than nothing does not wait.
        let pulses = u32::try_from(pulses as i32).unwrap_or(0);
        self.game.world.holds_back(who.id(), pulses);
    }

    fn time(&self) -> Time {
        let shown = self.game.calendar.shows();
        Time {
            hour: shown.hour().into(),
            day: shown.day().into(),
            month: shown.month().number().into(),
            year: shown.year().into(),
        }
    }

    fn keep_seen(&mut self, who: Here<CharacterId>, act: ActIn<Self>) {
        self.game.memory.saw(who.id(), act);
    }

    fn take_seen(&mut self, who: Here<CharacterId>) -> Option<ActIn<Self>> {
        self.game.memory.forgets_what_they_saw(who.id())
    }

    fn log(&mut self, from: &From<Self>, entry: Entry) {
        use program::old::Wrong::FollowingLetter;
        use program::{MOST_LEVELS, MOST_PROGRAMS, MOST_STEPS, Wrong};
        // mlog in mobprog2.c uses the ordinary log. Only the older language has its own subject.
        let (subject, mut text) = match entry {
            Entry::Said(said) => (Subject::Errors, said.to_vec()),
            Entry::Old(wrong @ FollowingLetter) => {
                (Subject::Errors, wrong.to_string().into_bytes())
            }
            Entry::Old(wrong) => (
                Subject::Programs,
                format!("Line {}: {wrong}", from.line).into_bytes(),
            ),
            Entry::Wrong(wrong) => {
                let message = match wrong {
                    Wrong::TooDeep => {
                        format!("{MOST_PROGRAMS} programs run inside each other: no more")
                    }
                    Wrong::TooManySteps => {
                        format!("A program and what it started did {MOST_STEPS} steps: they end")
                    }
                    Wrong::TooManyLevels => {
                        format!(
                            "Parts of programs are {MOST_LEVELS} deep inside each other: no more"
                        )
                    }
                    _ => format!("Line {}: {wrong}", from.line),
                };
                (Subject::Errors, message.into_bytes())
            }
        };
        let world = &self.game.world;
        if (from.function.is_some() || matches!(subject, Subject::Programs))
            && let Some(actor) = from.actor.and_then(|id| world.character(id))
        {
            let number = mob_number(world, actor.kind());
            text.extend(format!(" [Mob #{number}]").bytes());
        }
        match from.origin {
            Some(Origin::Owner(Owner::Room(room))) => {
                text.extend(format!(" [Room #{}]", self.number_of_room(room)).bytes());
            }
            Some(Origin::Owner(Owner::Item(item))) => {
                if let Some(item) = world.item(item) {
                    text.extend(format!(" [Obj #{}]", item.number()).bytes());
                }
            }
            Some(Origin::Zone(zone)) => {
                if let Some(zone) = world.zones().get(usize::from(zone.0)) {
                    text.extend(b" [Zone ");
                    text.extend(zone.name.as_bytes());
                    text.push(b']');
                }
            }
            Some(Origin::Owner(Owner::Character(_))) | None => {}
        }
        text.truncate(4095);
        logs(self, log::Entry::new(subject, Gods::All, &text));
    }
}

/// What the commands need that only monsters have.
impl<P> deeds::Scene for Play<'_, P> {
    fn goes_on(&mut self, who: CharacterId, death: Option<&Settled>, line: &[u8]) {
        let mut moment = Moment::begins();
        if let Some(who) = moment.acting(self, who, death) {
            Acting::by(self, &who).does(line);
        }
    }

    fn writes_variable(&mut self, who: CharacterId, name: &[u8], value: ValueIn<Self>) {
        if let Some(here) = Moment::begins().here(self, who) {
            let owner = Owner::Character(here);
            if program::World::variables(self, owner).get(name).is_some() {
                program::World::set_variable(self, owner, name, value);
            }
        }
    }
}
