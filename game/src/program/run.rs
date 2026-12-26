//! The newer language at work: `EvalFunc` and what it calls in `mobprog2.c`.

use super::builtin::Block as BlockName;
use super::look::Look;
use super::running::{Running, Steps};
use super::script::{
    Arguments, Block, Body, Call, Callee, Cut, Expression, Function, Lines, MOST_ARGUMENTS,
    MOST_FOR_A_BLOCK, Operand, Piece, Script, Statement, variable_name,
};
use super::value::{Kind, LONGEST_TEXT, Text, Value};
use super::world::{
    CharacterText, DIRECTIONS, DeathIn, From, ItemText, NOWHERE, Origin, OwnerIn, ValueHere,
    ValueIn, World,
};
use super::wrong::Wrong;
use crate::find::first_letters;
use crate::moment::{Here, Moment};

/// How often a `While` goes round.
const MOST_ROUNDS: u32 = 10_000;
/// How far a `ForEachMobInDir` looks.
const MOST_ROOMS: u32 = 15;

/// What a trigger or a call hands to a function.
pub(super) struct Given<W: World + ?Sized> {
    /// `$n` and the like. Empty in a call: then only the place counts.
    pub name: &'static [u8],
    pub value: ValueIn<W>,
}

/// Whose program it is, and who does its commands.
pub(super) struct Parents<'a, W: World + ?Sized> {
    pub origin: Origin<OwnerIn<W>>,
    pub actor: Option<W::Character>,
    /// If somebody's death started it.
    pub death: Option<&'a DeathIn<W>>,
}

impl<W: World + ?Sized> Clone for Parents<'_, W> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<W: World + ?Sized> Copy for Parents<'_, W> {}

/// Calls a function of a script. What it returns, or nothing if it did not run: too few values
/// for its parameters, or too many programs inside each other.
pub(super) fn call<W: World + ?Sized>(
    world: &mut W,
    moment: &mut Moment,
    running: &Running,
    script: &Script,
    place: usize,
    given: &[Given<W>],
    parents: Parents<'_, W>,
) -> Option<ValueIn<W>> {
    let function = &script.functions()[place];
    let mut frame = Frame {
        world,
        moment,
        running,
        script,
        function,
        parents,
        line: function.line,
        arguments: Vec::with_capacity(function.parameters.len()),
        variables: Vec::new(),
    };
    for (place, parameter) in function.parameters.iter().enumerate() {
        let named = |given: &&Given<W>| {
            let name = parameter.value.value::<W::Character, W::Item, W::Room>();
            !given.name.is_empty() && name == Value::text(given.name)
        };
        let value = if parameter.fixed {
            parameter.value.value()
        } else if let Some(given) = given.iter().find(named).or_else(|| given.get(place)) {
            given.value.clone()
        } else {
            let (wanted, got) = (function.parameters.len(), given.len());
            frame.complain(Wrong::TooFew { wanted, got });
            return None;
        };
        frame.arguments.push(value);
    }
    frame.run()
}

/// How a line ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Flow {
    On,
    Break,
    Continue,
    Return,
}

/// A place in a [`Frame`]. It stays the same while the function runs.
#[derive(Clone, Copy)]
enum Slot {
    Argument(usize),
    Variable(usize),
}

/// A function that runs.
pub(super) struct Frame<'a, W: World + ?Sized> {
    world: &'a mut W,
    /// Ends with each command, and with each function of the script.
    moment: &'a mut Moment,
    running: &'a Running,
    script: &'a Script,
    function: &'a Function,
    parents: Parents<'a, W>,
    line: u32,
    /// The value of each parameter.
    arguments: Vec<ValueIn<W>>,
    /// Those that the function has made itself.
    variables: Vec<(Vec<u8>, ValueIn<W>)>,
}

impl<W: World + ?Sized> Frame<'_, W> {
    fn complain(&mut self, wrong: Wrong) {
        self.look().complain(wrong);
    }

    /// What the program can ask and change until it does something that can make somebody leave.
    fn look(&mut self) -> Look<'_, W> {
        let moment = &*self.moment;
        let actor = self.parents.actor;
        let actor = actor.and_then(|who| moment.here(self.world, who));
        Look {
            moment,
            from: From {
                origin: Some(self.parents.origin),
                actor: actor.map(Here::id),
                function: Some(self.function),
                line: self.line,
            },
            world: self.world,
        }
    }

    /// The value as it is now: whoever has left is nobody.
    fn now(&self, value: ValueIn<W>) -> ValueHere<'_, W> {
        value.now(self.world, self.moment)
    }

    fn run(mut self) -> Option<ValueIn<W>> {
        let Some(_turn) = self.running.starts() else {
            self.complain(Wrong::TooDeep);
            return None;
        };
        let mut result = Value::None;
        self.lines(&self.function.body, &mut result);
        Some(result)
    }

    // ---- Variables ----

    fn slot(&self, name: &[u8]) -> Option<Slot> {
        if name.is_empty() {
            return None;
        }
        let same = |other: &[u8]| other.eq_ignore_ascii_case(name);
        let mut parameters = self.function.parameters.iter();
        let argument = parameters.position(|parameter| same(&parameter.name));
        // The latest first, for one whose name was too long and is there twice.
        let variable = || self.variables.iter().rposition(|(other, _)| same(other));
        argument
            .map(Slot::Argument)
            .or_else(|| variable().map(Slot::Variable))
    }

    fn value_in(&self, slot: Slot) -> &ValueIn<W> {
        match slot {
            Slot::Argument(place) => &self.arguments[place],
            Slot::Variable(place) => &self.variables[place].1,
        }
    }

    fn value_mut(&mut self, slot: Slot) -> &mut ValueIn<W> {
        match slot {
            Slot::Argument(place) => &mut self.arguments[place],
            Slot::Variable(place) => &mut self.variables[place].1,
        }
    }

    /// The variable with this name, or a new one.
    fn slot_or_new(&mut self, name: &[u8], value: ValueIn<W>) -> Slot {
        self.slot(name).unwrap_or_else(|| {
            self.variables.push((variable_name(name), value));
            Slot::Variable(self.variables.len() - 1)
        })
    }

    // ---- Lines ----

    fn lines(&mut self, lines: &Lines, result: &mut ValueIn<W>) -> Flow {
        let Some(_level) = self.running.goes_in() else {
            self.complain(Wrong::TooManyLevels);
            return Flow::On;
        };
        for line in &lines.0 {
            self.line = line.number;
            if !self.step() {
                return Flow::On;
            }
            let flow = self.statement(&line.does, result);
            if flow != Flow::On || matches!(line.does, Statement::Stuck(_)) {
                return flow;
            }
        }
        Flow::On
    }

    fn step(&mut self) -> bool {
        match self.running.step() {
            Steps::More => return true,
            Steps::Last => self.complain(Wrong::TooManySteps),
            Steps::None => {}
        }
        false
    }

    fn statement(&mut self, statement: &Statement, result: &mut ValueIn<W>) -> Flow {
        match statement {
            Statement::Commands(commands) => {
                for command in commands {
                    self.command(command);
                }
            }
            Statement::Assign { name, how, value } => {
                let mut new = Value::None;
                if !self.value(value, &mut new) {
                    return Flow::On;
                }
                let slot = self.slot_or_new(name, Value::None);
                let new = self.now(new);
                let mut value = self.now(self.value_in(slot).clone());
                let done = value.assign(how, &new);
                let value = value.kept();
                *self.value_mut(slot) = value;
                if let Err(why) = done {
                    self.complain(Wrong::Mismatch(why));
                }
            }
            Statement::If {
                check,
                then,
                otherwise,
            } => {
                let mut value = Value::None;
                if self.expression(check, &mut value) {
                    let chosen = if self.now(value).is_true() {
                        then
                    } else {
                        otherwise
                    };
                    return self.lines(chosen, result);
                }
            }
            Statement::Own(value) => {
                self.expression(value, &mut Value::None);
            }
            Statement::Builtin(call) => {
                self.call(call, result);
            }
            Statement::Block(block) => return self.block(block, result),
            Statement::Return(value) => {
                if let Some(value) = value {
                    self.value(value, result);
                }
                return Flow::Return;
            }
            Statement::Break => return Flow::Break,
            Statement::Continue => return Flow::Continue,
            Statement::Wrong(wrong) | Statement::Stuck(wrong) => self.complain(wrong.clone()),
        }
        Flow::On
    }

    /// `HandleLiteralCall`
    fn command(&mut self, pieces: &[Piece]) {
        let mut line = Vec::new();
        for piece in pieces {
            match piece {
                Piece::Text(text) => line.extend_from_slice(text),
                Piece::Variable { name, constant } => {
                    let value = self
                        .slot(name)
                        .map(|slot| self.now(self.value_in(slot).clone()));
                    let value = value.or_else(|| constant.as_ref().map(|value| value.value()));
                    write(self.world, value, name, &mut line);
                }
            }
        }
        line.truncate(LONGEST_TEXT);
        if line.is_empty() {
            return;
        }
        let Parents { actor, death, .. } = self.parents;
        match actor.and_then(|who| self.moment.acting(self.world, who, death)) {
            Some(who) => self.world.command(who, &line),
            None => self.complain(Wrong::Nobody),
        }
    }

    // ---- Values ----

    /// Puts a value into `into`. Without one, that often keeps what it had, and this is false.
    fn expression(&mut self, expression: &Expression, into: &mut ValueIn<W>) -> bool {
        let Some(_level) = self.running.goes_in() else {
            self.complain(Wrong::TooManyLevels);
            return false;
        };
        let (first, operator, rest) = match expression {
            Expression::Empty => return false,
            Expression::Unreadable(wrong) => {
                if matches!(wrong, Wrong::Unreadable { .. }) {
                    *into = Value::None;
                }
                self.complain(wrong.clone());
                return false;
            }
            Expression::Minus(value) => {
                let mut number = Value::None;
                self.expression(value, &mut number);
                if let Value::Number(number) = number {
                    *into = Value::Number(number.wrapping_neg());
                    return true;
                }
                self.complain(Wrong::NotNegative(number.kind()));
                return false;
            }
            Expression::Value(first) => (first, None, None),
            Expression::Half(first, operator) => (first, Some(operator), None),
            Expression::Joined(first, operator, rest) => (first, Some(operator), Some(rest)),
        };
        let Some(first) = self.operand(first, into) else {
            return false;
        };
        let Some(operator) = operator else {
            *into = first;
            return true;
        };
        if operator.is_decided_by(self.now(first.clone()).is_true()) {
            *into = first;
            return true;
        }
        let Some(rest) = rest else {
            self.complain(Wrong::NothingBehind(Vec::new()));
            return false;
        };
        let mut second = Value::None;
        self.expression(rest, &mut second);
        // What came first may have left meanwhile.
        let (first, second) = (self.now(first), self.now(second));
        let mut result = self.now(std::mem::replace(into, Value::None));
        let done = first.join(operator, &second, &mut result);
        *into = result.kept();
        if let Err(why) = done {
            let failed = why.is_failure();
            self.complain(Wrong::Mismatch(why));
            return !failed;
        }
        true
    }

    /// The value of one part, or nothing if the whole expression has none.
    fn operand(&mut self, operand: &Operand, into: &mut ValueIn<W>) -> Option<ValueIn<W>> {
        let mut value = Value::None;
        match operand {
            Operand::Name { name, otherwise } => {
                if let Some(slot) = self.slot(name) {
                    return Some(self.value_in(slot).clone());
                }
                match otherwise {
                    Ok(literal) => return Some(literal.value()),
                    Err(wrong) => {
                        *into = Value::None;
                        self.complain(wrong.clone());
                        return None;
                    }
                }
            }
            Operand::Text(text) => value = Value::Text(text.clone()),
            Operand::Group(group) => {
                self.expression(group, &mut value);
            }
            Operand::Not(not) => {
                self.expression(not, &mut value);
                value = Value::truth(!self.now(value).is_true());
            }
            Operand::Call(call) => {
                if !self.call(call, &mut value) {
                    return None;
                }
            }
        }
        Some(value)
    }

    fn value(&mut self, value: &Result<Expression, Cut>, into: &mut ValueIn<W>) -> bool {
        match value {
            Ok(value) => self.expression(value, into),
            Err(cut) => {
                self.cut(cut);
                false
            }
        }
    }

    fn cut(&mut self, cut: &Cut) {
        if let Cut::Logged(wrong) = cut {
            self.complain(wrong.clone());
        }
    }

    /// Calls a function, and puts what it gives into `into`. Whether an expression with this
    /// call can go on.
    fn call(&mut self, call: &Call, into: &mut ValueIn<W>) -> bool {
        let (expressions, cut) = match &call.arguments {
            Arguments::List { values, cut } => (values, cut),
            Arguments::Missing(wrong) => {
                self.complain(wrong.clone());
                return false;
            }
        };
        let values = self.values(expressions, MOST_ARGUMENTS);
        if let Some(cut) = cut {
            self.cut(cut);
            // A function of the script is only left out.
            return matches!(call.what, Callee::Own(_));
        }
        match call.what {
            Callee::Own(place) => {
                let given = values.into_iter().map(|value| Given { name: b"", value });
                let given: Vec<_> = given.collect();
                let result = super::run::call(
                    self.world,
                    self.moment,
                    self.running,
                    self.script,
                    place,
                    &given,
                    self.parents,
                );
                if let Some(result) = result {
                    *into = result;
                }
            }
            Callee::Builtin(builtin) => {
                *into = self.look().builtin(builtin, values);
            }
        }
        true
    }

    /// Where a value cannot be read, the one before it is taken once more.
    fn values(&mut self, expressions: &[Expression], most: usize) -> Vec<ValueIn<W>> {
        let mut values = Vec::with_capacity(expressions.len());
        let mut last = Value::None;
        for expression in expressions {
            if values.len() == most {
                self.complain(Wrong::TooMany(most));
                continue;
            }
            self.expression(expression, &mut last);
            values.push(last.clone());
        }
        values
    }

    // ---- Blocks ----

    /// `HandleSpecificBrFunc`
    fn block(&mut self, block: &Block, result: &mut ValueIn<W>) -> Flow {
        if block.name == BlockName::While {
            return self.repeat(block, result);
        }
        // The first one too many ends the list.
        let most = MOST_FOR_A_BLOCK;
        let expressions = &block.values[..block.values.len().min(most + 1)];
        let values = self.values(expressions, most);
        if let Some(cut) = &block.cut {
            self.cut(cut);
            return Flow::On;
        }
        if values.len() != block.name.arguments() {
            self.complain(Wrong::BlockArguments(block.name));
            return Flow::On;
        }
        let kinds: Vec<Kind> = values.iter().map(Value::kind).collect();
        let mut wanted = block.name.takes().iter().zip(&kinds);
        if !wanted.all(|(wanted, kind)| wanted.contains(kind)) {
            self.complain(Wrong::BlockKinds(block.name, kinds));
            return Flow::On;
        }
        let body = match &block.body {
            Body::Lines(lines) => lines,
            Body::Text(text) => {
                self.make_string(&values, text);
                return Flow::On;
            }
        };
        match (block.name, &values[..]) {
            (BlockName::DoAt, [place]) => self.do_at(place, body),
            (BlockName::DoWith, [Value::Character(who)]) => {
                let who = who.and_then(|who| self.moment.here(self.world, who));
                let Some(who) = who.map(Here::id) else {
                    self.complain(Wrong::NobodyFor(block.name));
                    return Flow::On;
                };
                let before = self.parents.actor.replace(who);
                let flow = self.lines(body, &mut Value::None);
                self.parents.actor = before;
                only_return(flow)
            }
            (_, [Value::Text(name), rest @ ..]) => {
                let slot = self.slot_or_new(name.bytes(), Value::Number(-1));
                self.for_each(block.name, slot, rest, body)
            }
            _ => Flow::On,
        }
    }

    fn make_string(&mut self, values: &[ValueIn<W>], text: &Result<Text, Wrong>) {
        let [Value::Text(name)] = values else {
            return;
        };
        let slot = self.slot_or_new(name.bytes(), Value::Number(-1));
        match text {
            Ok(text) => *self.value_mut(slot) = Value::Text(text.clone()),
            Err(wrong) => self.complain(wrong.clone()),
        }
    }

    fn repeat(&mut self, block: &Block, result: &mut ValueIn<W>) -> Flow {
        let ([check], Body::Lines(body)) = (&block.values[..], &block.body) else {
            return Flow::On;
        };
        let mut value = Value::None;
        let line = self.line;
        for _ in 0..MOST_ROUNDS {
            self.line = line;
            if !self.step() || !self.expression(check, &mut value) {
                return Flow::On;
            }
            if !self.now(value.clone()).is_true() {
                return Flow::On;
            }
            match self.lines(body, result) {
                Flow::Return => return Flow::Return,
                Flow::Break => return Flow::On,
                Flow::On | Flow::Continue => {}
            }
        }
        self.line = line;
        self.complain(Wrong::TooManyRounds);
        Flow::On
    }

    /// Whoever does the commands goes to another room and comes back, unless the program has
    /// taken them elsewhere from there.
    fn do_at(&mut self, place: &ValueIn<W>, body: &Lines) -> Flow {
        let there = match self.now(place.clone()) {
            Value::Character(who) => who.map(|who| self.world.place_of(who)),
            place => number_of_place(self.world, &place),
        };
        let there = there.filter(|there| self.world.room(*there).is_some());
        let Some(there) = there else {
            self.complain(Wrong::NoRoomFor(BlockName::DoAt));
            return Flow::On;
        };
        let actor = self.parents.actor;
        let Some(who) = actor.and_then(|who| self.moment.here(self.world, who)) else {
            self.complain(Wrong::NobodyFor(BlockName::DoAt));
            return Flow::On;
        };
        let (goes, here) = (who.id(), self.world.place_of(who));
        if here != there {
            self.world.move_to(who, there);
        }
        let flow = self.lines(body, &mut Value::None);
        if here != there
            && let Some(who) = self.moment.here(self.world, goes)
            && self.world.place_of(who) == there
        {
            self.world.move_to(who, here);
        }
        only_return(flow)
    }

    fn room_in(&self, place: &ValueIn<W>) -> Option<W::Room> {
        match place {
            Value::Number(number) => self.world.room(*number),
            Value::Room(room) => *room,
            _ => None,
        }
    }

    fn for_each(
        &mut self,
        block: BlockName,
        slot: Slot,
        values: &[ValueIn<W>],
        body: &Lines,
    ) -> Flow {
        match (block, values) {
            (BlockName::ForEachMobInGroup, [Value::Character(who)]) => {
                let who = who.and_then(|who| self.moment.here(self.world, who));
                let Some(who) = who else {
                    self.complain(Wrong::NobodyFor(block));
                    return Flow::On;
                };
                let leader = self.world.leader_of(who);
                let leader = leader.and_then(|leader| self.moment.here(self.world, leader));
                let group = self.world.followers_of(leader.unwrap_or(who));
                let leader = leader.unwrap_or(who).id();
                let still = |world: &W, who: Here<_>| world.leader_of(who) == Some(leader);
                only_return(self.each(slot, group, still, body))
            }
            (BlockName::ForEachMobInZone, [place]) => {
                let zone = match place {
                    Value::Number(zone) => Some(i64::from(*zone as i32)),
                    place => self
                        .room_in(place)
                        .map(|room| self.world.zone_of(room).0.into()),
                };
                let Some(zone) = zone else {
                    self.complain(Wrong::NoRoomFor(block));
                    return Flow::On;
                };
                // Also those who come into the zone before their turn.
                let people = self.world.everybody();
                let still = |world: &W, who: Here<_>| {
                    let room = world.room(world.place_of(who));
                    room.is_some_and(|room| i64::from(world.zone_of(room).0) == zone)
                };
                only_return(self.each(slot, people, still, body))
            }
            (_, [place, direction @ ..]) => {
                let Some(mut room) = self.room_in(place) else {
                    self.complain(Wrong::NoRoomFor(block));
                    return Flow::On;
                };
                let [Value::Number(direction)] = direction else {
                    return only_return(self.each_in_room(slot, room, body));
                };
                let direction = i64::from(*direction as i32);
                let Some(direction) = index_below(direction, DIRECTIONS) else {
                    self.complain(Wrong::NoDirection(direction));
                    return Flow::On;
                };
                for _ in 0..MOST_ROOMS {
                    // A break only leaves the room.
                    if self.each_in_room(slot, room, body) == Flow::Return {
                        return Flow::Return;
                    }
                    let next = self.world.exit(room, direction);
                    let Some(next) = next.and_then(|next| self.world.room(next)) else {
                        return Flow::On;
                    };
                    room = next;
                }
                Flow::On
            }
            _ => Flow::On,
        }
    }

    fn each_in_room(&mut self, slot: Slot, room: W::Room, body: &Lines) -> Flow {
        let people = self.world.people_in(room);
        let number = self.world.number_of_room(room);
        self.each(
            slot,
            people,
            |world, who| world.place_of(who) == number,
            body,
        )
    }

    /// Everybody of a list has a turn, unless they are gone or elsewhere when it comes. Nobody
    /// who comes into the list later has one.
    fn each(
        &mut self,
        slot: Slot,
        people: Vec<W::Character>,
        still: impl Fn(&W, Here<W::Character>) -> bool,
        body: &Lines,
    ) -> Flow {
        for who in people {
            let here = self.moment.here(self.world, who);
            if !here.is_some_and(|who| still(self.world, who)) {
                continue;
            }
            *self.value_mut(slot) = Value::Character(Some(who));
            match self.lines(body, &mut Value::None) {
                Flow::On | Flow::Continue => {}
                flow => return flow,
            }
        }
        Flow::On
    }
}

/// Of what ends lines inside a block, only a `return` ends those around it.
fn only_return(flow: Flow) -> Flow {
    if flow == Flow::Return { flow } else { Flow::On }
}

/// The number as an index, if it is one.
pub(super) fn index_below(number: i64, end: usize) -> Option<usize> {
    usize::try_from(number).ok().filter(|index| *index < end)
}

/// Whether somebody is in a room that exists.
pub(super) fn is_somewhere<W: World + ?Sized>(world: &W, who: Here<W::Character>) -> bool {
    world.place_of(who) != NOWHERE
}

/// The number of a room, or nothing without a room. That number may be no room's.
pub(super) fn number_of_place<W: World + ?Sized>(
    world: &W,
    place: &ValueHere<'_, W>,
) -> Option<i64> {
    match place {
        Value::Number(number) => Some(*number),
        Value::Room(room) => room.map(|room| world.number_of_room(room)),
        _ => None,
    }
}

/// A variable in a line of commands.
fn write<W: World + ?Sized>(
    world: &W,
    value: Option<ValueHere<'_, W>>,
    name: &[u8],
    line: &mut Vec<u8>,
) {
    match value {
        None => line.extend_from_slice(b"<var not found>"),
        Some(Value::Number(number)) => line.extend_from_slice(number.to_string().as_bytes()),
        Some(Value::Text(text)) => line.extend_from_slice(text.bytes()),
        Some(Value::Character(who)) => {
            let name = who.map(|who| world.text_of(who, CharacterText::Name));
            line.extend_from_slice(first_letters(name.unwrap_or_default()));
        }
        Some(Value::Item(item)) => {
            let name = item.map(|item| world.text_of_item(item, ItemText::Short));
            line.extend_from_slice(name.unwrap_or_default());
        }
        // Its name stays there.
        Some(Value::Room(_) | Value::None) => line.extend_from_slice(name),
    }
}
