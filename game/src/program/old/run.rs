//! The older language at work: `mprog_driver` and what it calls.

use super::super::running::{Running, Steps};
use super::super::text::{is_number, small_number};
use super::super::value::{LONGEST_TEXT, Value};
use super::super::world::{
    Being, CharacterNumber, CharacterText, DeathIn, Entry, From, ItemNumber, ItemText, NOWHERE,
    Owner, Pile, Pronoun, World, immortality, peace,
};
use super::super::wrong;
use super::{
    Check, Comparison, Line, Object, OldProgram, Piece, Quantity, Step, Subject, Trait, Wrong,
};
use crate::commands::first_that_counts;
use crate::moment::{Here, Moment};
use crate::random::Random as _;
use crate::telling::colored;

/// To whom or what something was done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target<C, I> {
    Character(C),
    Item(I),
}

/// Those that a program is about. Each of them can leave while it runs.
pub(super) struct Cast<'a, W: World + ?Sized> {
    pub monster: W::Character,
    /// If it is about the death of the monster.
    pub death: Option<&'a DeathIn<W>>,
    pub actor: Option<W::Character>,
    pub item: Option<W::Item>,
    pub target: Option<Target<W::Character, W::Item>>,
}

impl<W: World + ?Sized> Clone for Cast<'_, W> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<W: World + ?Sized> Copy for Cast<'_, W> {}

/// Runs a program, unless its monster is charmed, or too many run inside each other.
pub(super) fn run<W: World + ?Sized>(
    world: &mut W,
    moment: &mut Moment,
    running: &Running,
    program: &OldProgram,
    cast: Cast<'_, W>,
) {
    let Some(monster) = moment.here(world, cast.monster) else {
        return;
    };
    if world.room(world.place_of(monster)).is_none() || world.is(monster, Being::Charmed) {
        return;
    }
    let Some(_turn) = running.starts() else {
        return complain(world, cast.monster, program.line, &wrong::Wrong::TooDeep);
    };
    let random = random_player(world, moment, monster);
    let mut run = Run {
        world,
        moment,
        running,
        cast,
        random,
        line: program.line,
    };
    run.lines(&program.steps);
}

/// Says that a program has come to its bounds.
fn complain<W: World + ?Sized>(
    world: &mut W,
    monster: W::Character,
    line: u32,
    wrong: &wrong::Wrong,
) {
    let from = From {
        origin: None,
        actor: Some(monster),
        function: None,
        line,
    };
    world.log(&from, Entry::Wrong(wrong));
}

/// A mortal player in the room whom the monster sees, each as likely as the others.
fn random_player<W: World + ?Sized>(
    world: &mut W,
    moment: &Moment,
    monster: Here<W::Character>,
) -> Option<W::Character> {
    let room = world.room(world.place_of(monster))?;
    let mut chosen = None;
    let mut count = 0;
    let people = world.people_in(room).into_iter();
    for who in people
        .filter_map(|who| moment.here(world, who))
        .collect::<Vec<_>>()
    {
        let is_mortal = world.is(who, Being::Player) && immortality(world, who) == 0;
        if is_mortal && world.can_see(monster, who) {
            if world.random().number(0, count) == 0 || chosen.is_none() {
                chosen = Some(who.id());
            }
            count += 1;
        }
    }
    chosen
}

/// What becomes of a check.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Answer {
    Yes,
    No,
    /// The program ends.
    End,
}

impl Answer {
    /// The server takes -1 for an error, also where it is the result of a `&`.
    fn of(number: i32) -> Answer {
        match number {
            0 => Answer::No,
            -1 => Answer::End,
            _ => Answer::Yes,
        }
    }

    fn truth(truth: bool) -> Answer {
        if truth { Answer::Yes } else { Answer::No }
    }
}

struct Run<'a, W: World + ?Sized> {
    world: &'a mut W,
    /// Ends with each command.
    moment: &'a mut Moment,
    running: &'a Running,
    cast: Cast<'a, W>,
    random: Option<W::Character>,
    line: u32,
}

/// Whether the program goes on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Flow {
    On,
    End,
}

impl<W: World + ?Sized> Run<'_, W> {
    fn complain(&mut self, wrong: &Wrong) {
        let from = From {
            origin: None,
            actor: Some(self.cast.monster),
            function: None,
            line: self.line,
        };
        self.world.log(&from, Entry::Old(wrong));
    }

    fn who(&self, subject: Subject) -> Option<Here<'_, W::Character>> {
        let who = match subject {
            Subject::Monster => Some(self.cast.monster),
            Subject::Actor => self.cast.actor,
            Subject::Target => match self.cast.target {
                Some(Target::Character(who)) => Some(who),
                _ => None,
            },
            Subject::Random => self.random,
        };
        who.and_then(|who| self.moment.here(self.world, who))
    }

    fn what(&self, object: Object) -> Option<Here<'_, W::Item>> {
        let item = match object {
            Object::Item => self.cast.item,
            Object::Target => match self.cast.target {
                Some(Target::Item(item)) => Some(item),
                _ => None,
            },
        };
        item.and_then(|item| self.moment.here(self.world, item))
    }

    fn lines(&mut self, lines: &[Line]) -> Flow {
        for line in lines {
            self.line = line.number;
            match &line.does {
                Step::Command(pieces) => {
                    self.command(pieces);
                    if self.who(Subject::Monster).is_none() {
                        return Flow::End;
                    }
                }
                Step::If {
                    checks,
                    then,
                    otherwise,
                } => {
                    let Some(_level) = self.running.goes_in() else {
                        let wrong = wrong::Wrong::TooManyLevels;
                        complain(self.world, self.cast.monster, self.line, &wrong);
                        return Flow::End;
                    };
                    let mut is_true = false;
                    for check in checks {
                        match self.check(check) {
                            Answer::Yes => is_true = true,
                            Answer::No => {}
                            Answer::End => return Flow::End,
                        }
                    }
                    if self.lines(if is_true { then } else { otherwise }) == Flow::End {
                        return Flow::End;
                    }
                }
                Step::End => return Flow::End,
                Step::Stuck(wrong) => {
                    self.complain(wrong);
                    return Flow::End;
                }
            }
        }
        Flow::On
    }

    // ---- Commands ----

    /// `mprog_process_cmnd`
    fn command(&mut self, pieces: &[Piece]) {
        match self.running.step() {
            Steps::More => {}
            Steps::Last => {
                let wrong = wrong::Wrong::TooManySteps;
                return complain(self.world, self.cast.monster, self.line, &wrong);
            }
            Steps::None => return,
        }
        let mut line = Vec::new();
        for piece in pieces {
            match piece {
                Piece::Text(text) => line.extend_from_slice(text),
                Piece::Unknown(letter) => self.complain(&Wrong::Variable(*letter)),
                piece => {
                    let text = self.written(piece).unwrap_or_default();
                    line.append(&mut colored(&text, false));
                }
            }
        }
        line.truncate(LONGEST_TEXT);
        let Cast { monster, death, .. } = self.cast;
        if let Some(monster) = self.moment.acting(self.world, monster, death) {
            self.world.command(monster, &line);
        }
    }

    /// `mprog_translate`. Whom the monster does not see is `someone`, and nothing stands for whoever
    /// has left.
    fn written(&self, piece: &Piece) -> Option<Vec<u8>> {
        let world = &*self.world;
        let monster = self.who(Subject::Monster)?;
        let text = |who, what| world.text_of(who, what).to_vec();
        Some(match *piece {
            Piece::Name(subject) => {
                let who = self.who(subject)?;
                let name = text(
                    who,
                    if subject == Subject::Target {
                        CharacterText::NameInShape
                    } else {
                        CharacterText::Name
                    },
                );
                if subject == Subject::Monster {
                    first_that_counts(&name).0
                } else if !world.can_see(monster, who) {
                    b"Someone".to_vec()
                } else if world.is(who, Being::Monster) {
                    first_that_counts(&name).0
                } else {
                    name
                }
            }
            Piece::Full(Subject::Monster) => text(monster, CharacterText::Short),
            Piece::Full(subject) => {
                let who = self.who(subject)?;
                if !world.can_see(monster, who) {
                    b"someone".to_vec()
                } else if world.is(who, Being::Monster) {
                    text(who, CharacterText::Short)
                } else {
                    let name = text(who, CharacterText::Name);
                    [&name[..], b" ", &text(who, CharacterText::Title)].concat()
                }
            }
            Piece::Pronoun(subject, pronoun) => {
                let who = self.who(subject)?;
                let sees = subject == Subject::Monster || world.can_see(monster, who);
                match pronoun {
                    pronoun if sees => pronoun.of(world, who).to_vec(),
                    Pronoun::His => b"someone's".to_vec(),
                    _ => b"someone".to_vec(),
                }
            }
            Piece::ItemNames(object) | Piece::ItemShort(object) => {
                let item = self.what(object)?;
                let what = match piece {
                    Piece::ItemNames(_) => ItemText::Name,
                    _ => ItemText::Short,
                };
                if world.can_see_item(monster, item) {
                    world.text_of_item(item, what).to_vec()
                } else {
                    b"something".to_vec()
                }
            }
            Piece::Article(object) => {
                let names = world.text_of_item(self.what(object)?, ItemText::Name);
                match names.first() {
                    Some(b'a' | b'e' | b'i' | b'o' | b'u') => b"an".to_vec(),
                    _ => b"a".to_vec(),
                }
            }
            Piece::Text(_) | Piece::Nothing | Piece::Unknown(_) => return None,
        })
    }

    // ---- Checks ----

    fn check(&mut self, check: &Check) -> Answer {
        match check {
            Check::Chance(percent) => Answer::truth(self.world.random().number(1, 100) <= *percent),
            Check::InRoom(name) => {
                let place = self.who(Subject::Actor).map(|who| self.world.place_of(who));
                let place = place.filter(|place| *place != NOWHERE);
                let found = place.and_then(|place| self.world.find_in_room(name, place));
                Answer::truth(found.is_some())
            }
            Check::Peaceful => {
                let place = self
                    .who(Subject::Monster)
                    .map(|who| self.world.place_of(who));
                let room = place.and_then(|place| self.world.room(place));
                Answer::truth(room.is_some_and(|room| peace(self.world, room) != 0))
            }
            Check::Is(subject, what) => match self.who(*subject) {
                Some(who) => Answer::truth(self.is(who, *what)),
                None => Answer::End,
            },
            Check::Follows(subject, whom, comparison) => {
                let Some(who) = self.who(*subject) else {
                    return Answer::End;
                };
                // Somebody without a leader follows nobody, who may be the one that is asked for.
                let follows = self.world.leader_of(who) == self.who(*whom).map(Here::id);
                self.compare(follows.into(), comparison)
            }
            Check::FollowsWrong(subject, wrong) => {
                if self.who(*subject).is_none() {
                    return Answer::End;
                }
                self.complain(wrong);
                Answer::No
            }
            Check::Has(subject, name, comparison) => {
                let who = self.who(*subject);
                let found = who.and_then(|who| self.world.find_item_in(Pile::Carried(who), name));
                self.compare(found.is_some().into(), comparison)
            }
            Check::LiesHere(name, comparison) => {
                let Some(monster) = self.who(Subject::Monster) else {
                    return Answer::End;
                };
                let place = self.world.place_of(monster);
                // Room 0 has nothing.
                let found = (place != 0).then(|| self.world.find_item_for(monster, name));
                let found = found.flatten();
                let found = found.and_then(|item| self.moment.here(self.world, item));
                let lies = found.is_some_and(|item| self.world.place_of_item(item) == place);
                self.compare(lies.into(), comparison)
            }
            Check::Number(subject, quantity, comparison) => match self.who(*subject) {
                Some(who) => self.compare(self.quantity(who, *quantity), comparison),
                None => Answer::End,
            },
            Check::OfItem(object, number, comparison) => match self.what(*object) {
                Some(item) => {
                    let number = self.world.number_of_item(item, *number);
                    self.compare(number as i32, comparison)
                }
                None => Answer::End,
            },
            Check::Variable(subject, name, comparison) => self.variable(*subject, name, comparison),
            Check::Kind(subject, object, comparison) => self.kind(*subject, *object, comparison),
            Check::Name(subject, comparison) => {
                let Some(who) = self.who(*subject) else {
                    return Answer::End;
                };
                let name = self.world.text_of(who, CharacterText::NameInShape).to_vec();
                let is_monster = *subject == Subject::Monster || self.world.is(who, Being::Monster);
                self.compare_texts(&name, comparison, is_monster)
            }
            Check::ItemName(object, comparison) => {
                let Some(item) = self.what(*object) else {
                    return Answer::End;
                };
                let name = self.world.text_of_item(item, ItemText::Name).to_vec();
                self.compare_texts(&name, comparison, true)
            }
            Check::Unknown => Answer::Yes,
            Check::No => Answer::No,
            Check::LoggedNo(wrong) => {
                self.complain(wrong);
                Answer::No
            }
            Check::Wrong(wrong) => {
                self.complain(wrong);
                Answer::End
            }
        }
    }

    fn is(&self, who: Here<W::Character>, what: Trait) -> bool {
        // GOOD and EVIL in utils.h.
        const GOOD: i64 = 350;
        let world = &*self.world;
        let alignment = || world.number_of(who, CharacterNumber::Alignment);
        match what {
            Trait::Player => world.is(who, Being::Player),
            Trait::Monster => world.is(who, Being::Monster),
            Trait::Evil => alignment() <= -GOOD,
            Trait::Good => alignment() >= GOOD,
            Trait::Neutral => alignment().abs() < GOOD,
            Trait::Fighting => world.enemy_of(who).is_some(),
            Trait::Immortal => immortality(world, who) != 0,
            Trait::Charmed => world.is(who, Being::Charmed),
            Trait::WithLeader => {
                let leader = world.leader_of(who);
                let leader = leader.and_then(|leader| self.moment.here(world, leader));
                leader.is_some_and(|leader| world.place_of(leader) == world.place_of(who))
            }
            Trait::Affected(flags) => {
                world.number_of(who, CharacterNumber::Affections) & i64::from(flags) != 0
            }
        }
    }

    fn quantity(&self, who: Here<W::Character>, quantity: Quantity) -> i32 {
        let number = |what| self.world.number_of(who, what);
        match quantity {
            Quantity::Of(what) => number(what) as i32,
            Quantity::Room => self.world.place_of(who) as i32,
            // HEALTH in utils.h.
            Quantity::Health => {
                let hit = f64::from(number(CharacterNumber::Hit) as f32) * 100.0;
                (hit / f64::from(number(CharacterNumber::MostHit) as f32)) as i32
            }
        }
    }

    fn variable(&mut self, subject: Subject, name: &[u8], comparison: &Comparison) -> Answer {
        let Some(who) = self.who(subject) else {
            return Answer::No;
        };
        // Here capital letters do make a difference.
        let variables = self.world.variables(Owner::Character(who));
        let found = variables.iter().find(|(other, _)| *other == name);
        let Some(value) = found.map(|(_, value)| value.clone()) else {
            return Answer::No;
        };
        if comparison.value.is_empty() {
            return Answer::Yes;
        }
        // The variable still exists when its character or item has left.
        let value = value.now(self.world, self.moment).kept();
        let (text, number) = match &value {
            Value::Number(number) => (&b""[..], *number as i32),
            Value::Text(text) => (text.bytes(), i32::from(!text.bytes().is_empty())),
            // The server compares the address of whoever it is, which is none that a program knows.
            Value::Character(Some(_)) | Value::Item(Some(_)) | Value::Room(Some(_)) => {
                (&b""[..], 1)
            }
            _ => (&b""[..], 0),
        };
        let is_text = !is_number(&comparison.value) || matches!(value, Value::Text(_));
        if is_text {
            return self.compare_texts(text, comparison, false);
        }
        self.compare(number, comparison)
    }

    fn kind(
        &mut self,
        subject: Option<Subject>,
        object: Object,
        comparison: &Comparison,
    ) -> Answer {
        const ALL: [Subject; 4] = [
            Subject::Monster,
            Subject::Actor,
            Subject::Target,
            Subject::Random,
        ];
        let from = subject.and_then(|subject| ALL.iter().position(|other| *other == subject));
        for subject in &ALL[from.unwrap_or(ALL.len())..] {
            let Some(who) = self.who(*subject) else {
                return Answer::End;
            };
            if self.world.is(who, Being::Monster) {
                let number = self.world.number_of(who, CharacterNumber::Number);
                return self.compare(number as i32, comparison);
            }
        }
        let Some(item) = self.what(object) else {
            return Answer::End;
        };
        let number = self.world.number_of_item(item, ItemNumber::Number);
        self.compare(number as i32, comparison)
    }

    /// `mprog_veval`
    fn compare(&mut self, number: i32, comparison: &Comparison) -> Answer {
        let value = small_number(&comparison.value);
        Answer::of(match &comparison.operator[..] {
            b"==" => (number == value).into(),
            b"!=" => (number != value).into(),
            b">" => (number > value).into(),
            b"<" => (number < value).into(),
            b"<=" => (number <= value).into(),
            b">=" => (number >= value).into(),
            b"&" => number & value,
            b"|" => number | value,
            operator => {
                self.complain(&Wrong::NoOperator(operator.to_vec()));
                0
            }
        })
    }

    /// `mprog_seval` for the name of a player, and `mprog_seval_abbrev` for that of a monster or an
    /// item: there `==` asks whether the value begins with the name.
    fn compare_texts(&mut self, text: &[u8], comparison: &Comparison, begins: bool) -> Answer {
        let value = &comparison.value[..];
        let is_same = || {
            if begins {
                let start = value.get(..text.len()).filter(|start| !start.is_empty());
                start.is_some_and(|start| start.eq_ignore_ascii_case(text))
            } else {
                text.eq_ignore_ascii_case(value)
            }
        };
        Answer::truth(match &comparison.operator[..] {
            b"==" => is_same(),
            b"!=" => !is_same(),
            b"/" => contains(text, value),
            b"!/" => !contains(text, value),
            operator => {
                self.complain(&Wrong::NoOperator(operator.to_vec()));
                false
            }
        })
    }
}

/// Whether a text is in another one: `str_infix`. An empty one is in all of them.
pub(super) fn contains(text: &[u8], part: &[u8]) -> bool {
    let mut places = text.windows(part.len().max(1));
    part.is_empty() || places.any(|place| place.eq_ignore_ascii_case(part))
}
