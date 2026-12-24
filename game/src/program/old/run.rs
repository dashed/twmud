//! The older language at work: `mprog_driver` and what it calls.

use super::super::running::{Running, Steps};
use super::super::text::{first_word, is_number, small_number, without_colours};
use super::super::value::{LONGEST_TEXT, Value};
use super::super::world::{
    Being, CharacterNumber, CharacterText, Entry, From, ItemNumber, ItemText, NOWHERE, Owner, Pile,
    Pronoun, World, immortality, peace,
};
use super::super::wrong;
use super::{
    Check, Comparison, Line, Object, OldProgram, Piece, Quantity, Step, Subject, Trait, Wrong,
};

/// To whom or what something was done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target<C, I> {
    Character(C),
    Item(I),
}

/// Those that a program is about. Each of them can leave while it runs.
pub(super) struct Cast<W: World + ?Sized> {
    pub monster: W::Character,
    pub actor: Option<W::Character>,
    pub item: Option<W::Item>,
    pub target: Option<Target<W::Character, W::Item>>,
}

/// Runs a program, unless its monster is charmed, or too many run inside each other.
pub(super) fn run<W: World + ?Sized>(
    world: &mut W,
    running: &Running,
    program: &OldProgram,
    cast: Cast<W>,
) {
    let monster = cast.monster;
    let is_ready = world.has_character(monster)
        && world.room(world.place_of(monster)).is_some()
        && !world.is(monster, Being::Charmed);
    if !is_ready {
        return;
    }
    let Some(_turn) = running.starts() else {
        return complain(world, monster, program.line, &wrong::Wrong::TooDeep);
    };
    let random = random_player(world, monster);
    let mut run = Run {
        world,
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
        owner: None,
        actor: Some(monster),
        function: None,
        line,
    };
    world.log(&from, Entry::Wrong(wrong));
}

/// A mortal player in the room whom the monster sees, each as likely as the others.
fn random_player<W: World + ?Sized>(world: &mut W, monster: W::Character) -> Option<W::Character> {
    let room = world.room(world.place_of(monster))?;
    let mut chosen = None;
    let mut count = 0;
    for who in world.people_in(room) {
        let is_mortal = world.is(who, Being::Player) && immortality(world, who) == 0;
        if is_mortal && world.can_see(monster, who) {
            if world.number(0, count) == 0 || chosen.is_none() {
                chosen = Some(who);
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
    running: &'a Running,
    cast: Cast<W>,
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
            owner: None,
            actor: Some(self.cast.monster),
            function: None,
            line: self.line,
        };
        self.world.log(&from, Entry::Old(wrong));
    }

    fn who(&self, subject: Subject) -> Option<W::Character> {
        let who = match subject {
            Subject::Monster => Some(self.cast.monster),
            Subject::Actor => self.cast.actor,
            Subject::Target => match self.cast.target {
                Some(Target::Character(who)) => Some(who),
                _ => None,
            },
            Subject::Random => self.random,
        };
        who.filter(|who| self.world.has_character(*who))
    }

    fn what(&self, object: Object) -> Option<W::Item> {
        let item = match object {
            Object::Item => self.cast.item,
            Object::Target => match self.cast.target {
                Some(Target::Item(item)) => Some(item),
                _ => None,
            },
        };
        item.filter(|item| self.world.has_item(*item))
    }

    fn lines(&mut self, lines: &[Line]) -> Flow {
        for line in lines {
            self.line = line.number;
            match &line.does {
                Step::Command(pieces) => {
                    self.command(pieces);
                    if !self.world.has_character(self.cast.monster) {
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
                piece => line.append(&mut without_colours(&self.written(piece))),
            }
        }
        line.truncate(LONGEST_TEXT);
        self.world.command(self.cast.monster, &line);
    }

    /// `mprog_translate`. Whom the monster does not see is `someone`.
    fn written(&self, piece: &Piece) -> Vec<u8> {
        let world = &*self.world;
        let monster = self.cast.monster;
        let text = |who, what| world.text_of(who, what).to_vec();
        match *piece {
            Piece::Name(subject) => {
                let Some(who) = self.who(subject) else {
                    return Vec::new();
                };
                let shape = subject == Subject::Target;
                let name = text(
                    who,
                    if shape {
                        CharacterText::NameInShape
                    } else {
                        CharacterText::Name
                    },
                );
                if subject == Subject::Monster {
                    return first_word(&name).0;
                }
                if !world.can_see(monster, who) {
                    return b"Someone".to_vec();
                }
                if world.is(who, Being::Monster) {
                    return first_word(&name).0;
                }
                name
            }
            Piece::Full(Subject::Monster) => text(monster, CharacterText::Short),
            Piece::Full(subject) => {
                let Some(who) = self.who(subject) else {
                    return Vec::new();
                };
                if !world.can_see(monster, who) {
                    return b"someone".to_vec();
                }
                if world.is(who, Being::Monster) {
                    return text(who, CharacterText::Short);
                }
                let name = text(who, CharacterText::Name);
                [&name[..], b" ", &text(who, CharacterText::Title)].concat()
            }
            Piece::Pronoun(subject, pronoun) => {
                let Some(who) = self.who(subject) else {
                    return Vec::new();
                };
                let sees = subject == Subject::Monster || world.can_see(monster, who);
                match pronoun {
                    pronoun if sees => pronoun.of(world, who).to_vec(),
                    Pronoun::His => b"someone's".to_vec(),
                    _ => b"someone".to_vec(),
                }
            }
            Piece::ItemNames(object) | Piece::ItemShort(object) => {
                let Some(item) = self.what(object) else {
                    return Vec::new();
                };
                if !world.can_see_item(monster, item) {
                    return b"something".to_vec();
                }
                let what = match piece {
                    Piece::ItemNames(_) => ItemText::Name,
                    _ => ItemText::Short,
                };
                world.text_of_item(item, what).to_vec()
            }
            Piece::Article(object) => {
                let Some(item) = self.what(object) else {
                    return Vec::new();
                };
                let vowel = matches!(
                    world.text_of_item(item, ItemText::Name).first(),
                    Some(b'a' | b'e' | b'i' | b'o' | b'u')
                );
                if vowel { b"an".to_vec() } else { b"a".to_vec() }
            }
            Piece::Text(_) | Piece::Nothing | Piece::Unknown(_) => Vec::new(),
        }
    }

    // ---- Checks ----

    fn check(&mut self, check: &Check) -> Answer {
        match check {
            Check::Chance(percent) => Answer::truth(self.world.number(1, 100) <= *percent),
            Check::InRoom(name) => {
                let place = self.who(Subject::Actor).map(|who| self.world.place_of(who));
                let place = place.filter(|place| *place != NOWHERE);
                let found = place.and_then(|place| self.world.find_in_room(name, place));
                Answer::truth(found.is_some())
            }
            Check::Peaceful => {
                let room = self.world.room(self.world.place_of(self.cast.monster));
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
                let follows = self.world.leader_of(who) == self.who(*whom);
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
                let monster = self.cast.monster;
                let place = self.world.place_of(monster);
                // Room 0 has nothing.
                let found = (place != 0).then(|| self.world.find_item_for(monster, name));
                let lies = found
                    .flatten()
                    .is_some_and(|item| self.world.place_of_item(item) == place);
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

    fn is(&self, who: W::Character, what: Trait) -> bool {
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
            Trait::WithLeader => world
                .leader_of(who)
                .is_some_and(|leader| world.place_of(leader) == world.place_of(who)),
            Trait::Affected => false,
        }
    }

    fn quantity(&self, who: W::Character, quantity: Quantity) -> i32 {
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
    /// item: there both `==` and `!=` ask whether the value begins with the name.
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
            b"!=" => is_same() == begins,
            b"/" => contains(text, value),
            b"!/" => !contains(text, value),
            operator => {
                self.complain(&Wrong::NoOperator(operator.to_vec()));
                false
            }
        })
    }
}

/// Whether a text is in another one, unless it is empty: `str_infix`.
pub(super) fn contains(text: &[u8], part: &[u8]) -> bool {
    let mut places = text.windows(part.len().max(1));
    !part.is_empty() && places.any(|place| place.eq_ignore_ascii_case(part))
}
