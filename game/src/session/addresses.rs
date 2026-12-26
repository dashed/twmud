//! Which players come from the same address, for the gods: `find`, and `trackchar.c` with its file
//! `trackchar.list`.
//!
//! Whoever enters the game while somebody plays from the same address is in one group with them from
//! then on, and so are all who were in a group with either. Two groups can ignore each other: a god
//! has said that they are not the same people, and then they stay two. A group that ignores all
//! never grows.
//!
//! The C++ server looked for everybody in the game in this list and used what it found, so whoever
//! was not in it ended the server (compat/0218). Groups pointed to groups that were gone
//! (compat/0224). Here nobody asks for the group of somebody in the game and gets none:
//! [`Addresses::listed`] makes one. Only [`Addresses::ends`] takes a group away, with all that others
//! know of it. And only [`Sessions`](super::Sessions) has the list to change, so nobody enters the
//! game, is deleted or gets another name without it.

use super::Sessions;
use super::outside::{Name, Outside};
use crate::calendar::UnixTime;
use crate::commands::first_that_counts;
use crate::world::template::number;

/// What the list says of a player. It is as old as their last save in the game.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Standing {
    /// The highest of all classes.
    pub level: i64,
    /// How many things a rented room would keep for them: `no_carried` of `OfferChar`.
    pub things: i64,
    pub last_on: Option<UnixTime>,
    pub host: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Member {
    name: Name,
    standing: Standing,
}

/// No number is used again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct GroupId(u64);

/// It has a member for as long as it is in the list. What is newest comes first, here and in the
/// list, as in C++.
#[derive(Debug)]
struct Group {
    id: GroupId,
    members: Vec<Member>,
    ignores_all: bool,
    ignores: Vec<GroupId>,
}

impl Group {
    fn ignores(&self, other: GroupId) -> bool {
        self.ignores_all || self.ignores.contains(&other)
    }

    fn no_more_ignores(&mut self, other: GroupId) {
        if let Some(at) = self.ignores.iter().position(|id| *id == other) {
            self.ignores.remove(at);
        }
    }

    /// They are in it, with whoever came last before the others.
    fn takes(&mut self, members: impl IntoIterator<Item = Member>) {
        for member in members {
            self.members.insert(0, member);
        }
    }

    /// It is known by whoever came last.
    fn name(&self) -> &[u8] {
        let last = self.members.first();
        last.map_or(b"", |member| member.name.as_bytes())
    }
}

/// The groups. Everybody is in one of them at most.
#[derive(Debug, Default)]
pub struct Addresses {
    groups: Vec<Group>,
    next: u64,
    /// How often something has changed, and how much of that is in the file.
    changes: u64,
    written: u64,
    /// What the log says of the changes: `dlog` in trackchar.c.
    said: Vec<Vec<u8>>,
}

/// `trackchar.list` as it is to be written. It is asked for again until it comes back by
/// [`Sessions::addresses_were_saved`](super::Sessions::addresses_were_saved), which is for whoever has
/// written it.
#[must_use]
pub struct Unsaved {
    pub file: Vec<u8>,
    /// Whatever changes meanwhile is not in it.
    changes: u64,
}

impl Addresses {
    /// From the file. Nobody there stays without a time or an address: `saved` looks for them, and
    /// whoever has no save goes.
    pub fn read(file: &[u8], mut saved: impl FnMut(&Name) -> Option<Standing>) -> Addresses {
        let mut all = Addresses::default();
        // Whom each group ignores, by the name of a member.
        let mut ignored = Vec::new();
        let mut group = None;
        for line in file.split(|byte| *byte == b'\n') {
            match line {
                [] => {}
                [b'$', ..] => break,
                [b'-', ..] => group = None,
                [b'*', b'*', ..] => {
                    if let Some(group) = group.and_then(|id| all.group(id)) {
                        group.ignores_all = true;
                    }
                }
                [b'*', name @ ..] => ignored.extend(group.map(|id| (id, words(name).next()))),
                line => {
                    let Some(member) = member(line).filter(|one| all.of(&one.name).is_none())
                    else {
                        continue;
                    };
                    match group.and_then(|id| all.group(id)) {
                        Some(group) => group.takes([member]),
                        None => group = Some(all.begins(member)),
                    }
                }
            }
        }
        for (id, name) in ignored {
            let name = name.unwrap_or_default();
            let Some(other) = all.of(&Name::saved(name.to_vec())) else {
                all.logs("Couldn't find a group for ", name, " to ignore!!");
                continue;
            };
            if let Some(group) = all.group(id) {
                group.ignores.insert(0, other);
            }
        }
        all.changes = 0;
        for name in all.names() {
            let standing = all.standing(&name);
            if standing.is_some_and(|it| it.last_on.is_none() || it.host.is_empty()) {
                all.logs("*TRACKCHAR* ", name.as_bytes(), " has no info! Updating!");
                all.looks_up(&name, saved(&name));
            }
        }
        all
    }

    /// The file as it should be, if it is not so.
    pub fn unsaved(&self) -> Option<Unsaved> {
        (self.changes != self.written).then(|| Unsaved {
            file: self.file(),
            changes: self.changes,
        })
    }

    pub fn were_saved(&mut self, file: Unsaved) {
        self.written = file.changes;
    }

    fn file(&self) -> Vec<u8> {
        let mut file = Vec::new();
        for group in &self.groups {
            file.extend(b"---\n");
            for Member { name, standing } in &group.members {
                let last_on = standing.last_on.map_or(0, |time| time.0);
                let numbers = format!(" {} {} {last_on} ", standing.level, standing.things);
                file.extend([name.as_bytes(), numbers.as_bytes(), &standing.host, b"\n"].concat());
            }
            if group.ignores_all {
                file.extend(b"**\n");
            }
            for other in self.ignored_by(group) {
                file.extend([b"*", other.name(), b"\n"].concat());
            }
        }
        file.extend(b"$\n");
        file
    }

    /// What the log is to say of the changes since this was asked last.
    pub(super) fn said(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.said)
    }

    fn logs(&mut self, before: &str, name: &[u8], after: &str) {
        self.said.push(says(before, name, after));
    }

    // ---- What the sessions tell of ----

    /// This player has entered the game, where these play from the same address: `CheckChar`. The
    /// server goes through them from the newest body in the world to the oldest.
    pub(super) fn comes(&mut self, player: &Name, others: &[Name], outside: &mut impl Outside) {
        let name = player.as_bytes();
        for other in others {
            let theirs = self.listed(other, outside);
            let both = |between: &str| [name, between.as_bytes(), other.as_bytes()].concat();
            match self.of(player) {
                None => {
                    self.logs("Adding ", &both(" to "), "'s group");
                    self.joins(player, theirs);
                }
                Some(group) if group == theirs => {}
                Some(group) if self.are_apart(group, theirs) => {
                    self.logs("", &both(" and "), "'s groups are ignoring each other.");
                }
                Some(group) => {
                    let both = both("'s group and ");
                    self.logs("Merging ", &both, "'s group together.");
                    self.logs("Deleting ", name, "'s old group");
                    self.ends(group, Some(theirs));
                }
            }
        }
        self.listed(player, outside);
        self.is_now(player, outside.standing(player));
    }

    /// The group of somebody in the game, who gets one if they are not in the list. That is so for
    /// a player whom a god has brought into the world and who came back to that body.
    fn listed(&mut self, player: &Name, outside: &mut impl Outside) -> GroupId {
        self.of(player).unwrap_or_else(|| {
            self.logs("Adding Character ", player.as_bytes(), " to database");
            self.begins(Member {
                name: player.clone(),
                standing: outside.standing(player),
            })
        })
    }

    /// What there is to know of them now, if they are in the list: `UpdateCharFull`.
    pub(super) fn is_now(&mut self, player: &Name, standing: Standing) {
        if let Some(member) = self.member(player) {
            member.standing = standing;
            self.changes += 1;
        }
    }

    pub(super) fn deleted(&mut self, player: &Name) {
        let name = player.as_bytes();
        if self.of(player).is_none() {
            let after = " in any groups to delete!";
            return self.logs("Error in CharTracker! Couldn't find ", name, after);
        }
        self.logs("Deleting character from CharTracker list: ", name, "");
        self.leaves(player);
    }

    /// Nobody else has the new name, so whoever is in the list with it is gone.
    pub(super) fn renamed(&mut self, old: &Name, new: &Name) {
        if self.of(old).is_none() {
            return;
        }
        if old != new && self.of(new).is_some() {
            self.deleted(new);
        }
        if let Some(member) = self.member(old) {
            member.name = new.clone();
            self.changes += 1;
        }
    }

    // ---- Groups ----

    fn group(&mut self, id: GroupId) -> Option<&mut Group> {
        self.groups.iter_mut().find(|group| group.id == id)
    }

    fn members(&self) -> impl Iterator<Item = (GroupId, &Member)> {
        let groups = self.groups.iter();
        groups.flat_map(|group| group.members.iter().map(|member| (group.id, member)))
    }

    fn names(&self) -> Vec<Name> {
        let all = self.members();
        all.map(|(_, member)| member.name.clone()).collect()
    }

    fn of(&self, player: &Name) -> Option<GroupId> {
        let mut all = self.members();
        Some(all.find(|(_, member)| member.name == *player)?.0)
    }

    fn standing(&self, player: &Name) -> Option<&Standing> {
        let mut all = self.members();
        Some(&all.find(|(_, member)| member.name == *player)?.1.standing)
    }

    fn member(&mut self, player: &Name) -> Option<&mut Member> {
        let mut all = self.groups.iter_mut().flat_map(|group| &mut group.members);
        all.find(|member| member.name == *player)
    }

    /// The groups that this one ignores.
    fn ignored_by(&self, group: &Group) -> impl Iterator<Item = &Group> {
        let ids = group.ignores.iter();
        ids.filter_map(|id| self.groups.iter().find(|group| group.id == *id))
    }

    /// Whether one of the two ignores the other.
    fn are_apart(&self, one: GroupId, other: GroupId) -> bool {
        let mut groups = self.groups.iter();
        groups.any(|group| {
            (group.id == one && group.ignores(other)) || (group.id == other && group.ignores(one))
        })
    }

    /// A group with this member alone.
    fn begins(&mut self, member: Member) -> GroupId {
        let id = GroupId(self.next);
        self.next += 1;
        let group = Group {
            id,
            members: vec![member],
            ignores_all: false,
            ignores: Vec::new(),
        };
        self.groups.insert(0, group);
        self.changes += 1;
        id
    }

    /// Somebody who is in no group.
    fn joins(&mut self, player: &Name, group: GroupId) {
        let member = Member {
            name: player.clone(),
            standing: Standing::default(),
        };
        if let Some(group) = self.group(group) {
            group.takes([member]);
            self.changes += 1;
        }
    }

    /// Somebody goes, and their group with them if they were the last.
    fn leaves(&mut self, player: &Name) -> Option<Member> {
        let of = self.of(player)?;
        let group = self.group(of)?;
        let at = group.members.iter().position(|one| one.name == *player)?;
        let member = group.members.remove(at);
        if group.members.is_empty() {
            self.logs(NO_GROUP, member.name.as_bytes(), "");
            self.ends(of, None);
        }
        self.changes += 1;
        Some(member)
    }

    /// This group is no more. Its members are in the other one now, if there is one, and whoever
    /// ignored it, or was ignored by it, does so with that.
    fn ends(&mut self, id: GroupId, into: Option<GroupId>) {
        let Some(at) = self.groups.iter().position(|group| group.id == id) else {
            return;
        };
        let gone = self.groups.remove(at);
        let mut ignored = Vec::new();
        for group in &mut self.groups {
            let ignores_it = group.ignores.contains(&id);
            group.no_more_ignores(id);
            let Some(into) = into.filter(|into| *into != group.id) else {
                continue;
            };
            if ignores_it && !group.ignores.contains(&into) {
                group.ignores.insert(0, into);
            }
            if gone.ignores.contains(&group.id) {
                ignored.push(group.id);
            }
        }
        if let Some(into) = into.and_then(|into| self.group(into)) {
            into.takes(gone.members);
            for other in ignored {
                if !into.ignores.contains(&other) {
                    into.ignores.insert(0, other);
                }
            }
        }
        self.changes += 1;
    }

    // ---- find ----

    /// The command `find`, which is for gods, and what they read. These players are in the world.
    pub(super) fn find(
        &mut self,
        line: &[u8],
        there: &[Name],
        sessions: &mut Sessions,
        outside: &mut impl Outside,
        mut say: impl FnMut(&[u8]),
    ) {
        if line.iter().all(|byte| *byte == b' ') {
            for part in SYNTAX.split_inclusive('\n') {
                say(part.as_bytes());
            }
            return;
        }
        let (what, rest) = first_that_counts(line);
        let is = |command: &str| !what.is_empty() && command.as_bytes().starts_with(&what);
        let (first, rest) = first_that_counts(rest);
        let (second, _) = first_that_counts(rest);
        let answer = match &what[..] {
            b"all" => return self.show(|_| true, there, outside, say),
            [digit, ..] if digit.is_ascii_digit() => {
                let fewest = number(&what).map_or(0, |(fewest, _)| fewest);
                return self.show(|group| at_least(group, fewest), there, outside, say);
            }
            _ if is("!disconnect") => self.disconnect(first),
            _ if is("!move") => self.moves(first, second),
            _ if is("!ignore") => self.ignore(first, second),
            _ if is("!update") => self.update(first, |name| outside.saved_standing(sessions, name)),
            _ => match self.of(&Name::saved(what.clone())) {
                Some(id) => return self.show(|group| group.id == id, there, outside, say),
                None => says("Couldn't find ", &what, "'s group\n"),
            },
        };
        if !answer.is_empty() {
            say(&answer);
        }
    }

    /// They get a group of their own.
    fn disconnect(&mut self, who: Vec<u8>) -> Vec<u8> {
        let name = Name::saved(who);
        let Some(group) = self.of(&name).and_then(|id| self.group(id)) else {
            return says("Couldn't find ", name.as_bytes(), "'s group\n");
        };
        if group.members.len() > 1 {
            self.logs("Creating a new group for ", name.as_bytes(), "");
            if let Some(member) = self.leaves(&name) {
                self.begins(member);
            }
        }
        Vec::new()
    }

    fn moves(&mut self, who: Vec<u8>, to: Vec<u8>) -> Vec<u8> {
        let (name, other) = (Name::saved(who), Name::saved(to));
        let (Some(from), Some(into)) = (self.of(&name), self.of(&other)) else {
            return neither(&name, &other);
        };
        if from == into {
            return b"They're in the same group!\n".to_vec();
        }
        let both = [name.as_bytes(), b" over to ", other.as_bytes()].concat();
        self.logs("Moving ", &both, "'s group");
        let alone = self.group(from).filter(|group| group.members.len() == 1);
        if let Some(alone) = alone.map(|group| group.name().to_vec()) {
            self.logs(NO_GROUP, &alone, "");
            self.ends(from, Some(into));
        } else if let Some(member) = self.leaves(&name)
            && let Some(group) = self.group(into)
        {
            group.takes([member]);
        }
        Vec::new()
    }

    fn ignore(&mut self, who: Vec<u8>, whom: Vec<u8>) -> Vec<u8> {
        let (name, other) = (Name::saved(who), Name::saved(whom));
        let (one, two) = (self.of(&name), self.of(&other));
        if let Some(group) = one.and_then(|id| self.group(id))
            && other.as_bytes() == b"all"
        {
            group.ignores_all ^= true;
            let now = if group.ignores_all {
                "'s group is now ignoring everyone\n"
            } else {
                "'s group is no longer ignoring everyone\n"
            };
            self.changes += 1;
            return says("", name.as_bytes(), now);
        }
        let (Some(one), Some(two)) = (one, two) else {
            return neither(&name, &other);
        };
        let did = self.group(one).is_some_and(|it| it.ignores.contains(&two));
        for (id, other) in [(one, two), (two, one)] {
            match self.group(id) {
                Some(group) if did => group.no_more_ignores(other),
                Some(group) => group.ignores.insert(0, other),
                None => {}
            }
        }
        self.changes += 1;
        let now = if did {
            "'s groups are no longer ignoring each other.\n"
        } else {
            "'s groups are ignoring each other now.\n"
        };
        let both = [name.as_bytes(), b" and ", other.as_bytes()].concat();
        says("", &both, now)
    }

    fn update(
        &mut self,
        who: Vec<u8>,
        mut saved: impl FnMut(&Name) -> Option<Standing>,
    ) -> Vec<u8> {
        if who.is_empty() {
            return b"Need to supply a character to update, or use 'all'\n".to_vec();
        }
        if who == b"all" {
            for name in self.names() {
                self.looks_up(&name, saved(&name));
            }
            return b"All characters in the database have been updated\n".to_vec();
        }
        let name = Name::saved(who);
        let Some(member) = self.member(&name) else {
            return says("Couldn't find a group for ", name.as_bytes(), ".\n");
        };
        let name = member.name.clone();
        if !self.looks_up(&name, saved(&name)) {
            return Vec::new();
        }
        let now = "'s database information has been updated\n";
        says("", name.as_bytes(), now)
    }

    /// Whether they still are in the list: whoever has no save goes.
    fn looks_up(&mut self, name: &Name, saved: Option<Standing>) -> bool {
        let found = saved.is_some();
        match saved {
            Some(standing) => self.is_now(name, standing),
            None => self.deleted(name),
        }
        found
    }

    fn show(
        &self,
        which: impl Fn(&Group) -> bool,
        there: &[Name],
        outside: &mut impl Outside,
        mut say: impl FnMut(&[u8]),
    ) {
        let groups = self.groups.iter().filter(|group| which(group));
        for (index, group) in groups.enumerate() {
            if index == 0 {
                for part in HEAD.split_inclusive('\n') {
                    say(part.as_bytes());
                }
            }
            say(b"---\n");
            for Member { name, standing } in &group.members {
                let last_on = match standing.last_on {
                    _ if there.contains(name) => b"-connected-".to_vec(),
                    Some(time) => outside.ctime(time),
                    None => b"-unknown-".to_vec(),
                };
                let numbers = format!(" {:<5} {:<5} ", standing.level, standing.things);
                let mut row = wide(name.as_bytes(), 15);
                row.extend(numbers.as_bytes());
                row.extend(wide(&last_on, 25));
                row.push(b' ');
                row.extend(wide(&standing.host, 20));
                row.push(b'\n');
                say(&row);
            }
            if group.ignores_all {
                say(b"\nGroup is ignoring everyone.\n");
                continue;
            }
            for (at, other) in self.ignored_by(group).enumerate() {
                if at == 0 {
                    say(b"\nGroup is ignoring:\n");
                }
                say(&says("  -", other.name(), "'s group\n"));
            }
        }
    }
}

const NO_GROUP: &str = "Deleting character group from CharTracker list: ";

const SYNTAX: &str = "Syntax: \n\
    \tfind !disconnect <n1>        - forms a new group for n1.\n\
    \tfind !move <n1> <n2>         - moves n1 to n2's group.\n\
    \tfind !ignore <n1> <n2 | all> - makes n1 ignore n2 or everyone.\n\
    \tfind !update <n1 | all>      - updates n1 or everyone's info (LAG).\n\
    \tfind <name>                  - finds name's group.\n\
    \tfind all                     - finds all people in the database.\n\
    \tfind <number>                - finds all groups with > number people.\n";

const HEAD: &str = concat!(
    "Name            Level Objs  Laston                    Host                \n",
    "-----------------------------------------------------------",
);

fn says(before: &str, name: &[u8], after: &str) -> Vec<u8> {
    [before.as_bytes(), name, after.as_bytes()].concat()
}

fn neither(one: &Name, other: &Name) -> Vec<u8> {
    let both = [one.as_bytes(), b", or ", other.as_bytes()].concat();
    says("Couldn't find either ", &both, "'s group\n")
}

/// Filled up with spaces.
fn wide(text: &[u8], width: usize) -> Vec<u8> {
    let mut text = text.to_vec();
    text.resize(text.len().max(width), b' ');
    text
}

fn at_least(group: &Group, fewest: i64) -> bool {
    i64::try_from(group.members.len()).is_ok_and(|members| members >= fewest)
}

fn words(line: &[u8]) -> impl Iterator<Item = &[u8]> {
    let words = line.split(u8::is_ascii_whitespace);
    words.filter(|word| !word.is_empty())
}

/// `Zorbane 12 3 1000000000 10.0.0.1`, of which only the name must be there.
fn member(line: &[u8]) -> Option<Member> {
    let mut words = words(line);
    let name = Name::saved(words.next()?.to_vec());
    let mut next = || number(words.next()?).map(|(number, _)| number);
    let (level, things, last_on) = (next(), next(), next());
    let standing = Standing {
        level: level.unwrap_or(0),
        things: things.unwrap_or(0),
        last_on: last_on.filter(|time| *time > 0).map(UnixTime),
        host: words.next().unwrap_or_default().to_vec(),
    };
    Some(Member { name, standing })
}
