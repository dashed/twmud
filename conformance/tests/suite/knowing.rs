//! What a server knows during a story goes the way of `spec/places.spock`: each thing is in one place,
//! which knows of it.
//!
//! The comparison of two servers cannot show a fault that both of them have. The model can: it does not
//! ask what the other one does. So one recording for each story that is [`dealt`](crate::dealt) is
//! enough, for the lines of both are the same.

#![cfg(target_os = "linux")]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use conformance::known::Change;
use conformance::{repo, scratch};
use serde_json::{Value, json};
use spock_trace::Rejected;

/// All changes of a story, and in which pulse.
pub type Changes = Vec<(u64, Vec<Change>)>;

/// Where a thing is, in the words of the model.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Where {
    /// On a floor, or carried by somebody.
    Held(String),
    /// Worn there, where there is place for one thing.
    Worn(String),
    Inside(String),
}

/// What a thing says of where it is, and what the lists there say.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Places {
    points: BTreeSet<Where>,
    listed: BTreeSet<Where>,
}

impl Places {
    /// From a line as `i3120 carried by <c3>`: see `interpose/knows.cc`.
    fn read(line: &str) -> Places {
        let mut places = Places::default();
        let (_, all) = line.split_once(' ').expect("a name and a place");
        if all == "nowhere" {
            return places;
        }
        for place in all.split(" and ") {
            let (only_points, only_listed) = (" but not in the list", " by the list");
            let is = place
                .trim_end_matches(only_points)
                .trim_end_matches(only_listed);
            let is = Where::read(is).unwrap_or_else(|| panic!("where is {line:?}?"));
            if !place.ends_with(only_listed) {
                places.points.insert(is.clone());
            }
            if !place.ends_with(only_points) {
                places.listed.insert(is);
            }
        }
        places
    }
}

impl Where {
    fn read(place: &str) -> Option<Where> {
        if let Some(room) = place.strip_prefix("in room ") {
            return Some(Where::Held(format!("room_{room}")));
        }
        let key = |text: &str| text.strip_prefix('<')?.strip_suffix('>').map(str::to_owned);
        if let Some(who) = place.strip_prefix("carried by ") {
            return Some(Where::Held(key(who)?));
        }
        if let Some(worn) = place.strip_prefix("worn by ") {
            let (who, slot) = worn.split_once(" at ")?;
            return Some(Where::Worn(format!("{}_at_{slot}", key(who)?)));
        }
        Some(Where::Inside(key(place.strip_prefix("inside ")?)?))
    }

    fn holder(&self) -> Option<&str> {
        match self {
            Where::Held(holder) | Where::Worn(holder) => Some(holder),
            Where::Inside(_) => None,
        }
    }
}

type Things = BTreeMap<String, Places>;

/// What the model speaks of, of all that is there.
fn state(things: &Things) -> Value {
    let pairs = |ends: fn(&Places) -> &BTreeSet<Where>, inside: bool, turned: bool| -> Value {
        let all = things.iter().flat_map(|(item, places)| {
            ends(places).iter().filter_map(move |place| {
                let other = match place {
                    Where::Inside(other) if inside => other,
                    place if !inside => place.holder()?,
                    _ => return None,
                };
                Some(if turned {
                    json!([other, item])
                } else {
                    json!([item, other])
                })
            })
        });
        all.collect()
    };
    json!({
        "there": things.keys().collect::<Vec<_>>(),
        "held": pairs(|places| &places.points, false, false),
        "inside": pairs(|places| &places.points, true, false),
        "holds": pairs(|places| &places.listed, false, true),
        "contains": pairs(|places| &places.listed, true, true),
    })
}

/// The steps from `before` to `after`, in an order in which they can be done: a thing goes into
/// something that is there, and where another was before only when that is gone.
fn steps(before: &Things, after: &Things) -> Vec<(&'static str, Vec<String>)> {
    let mut now = before.clone();
    let mut comes: Vec<&String> = after
        .keys()
        .filter(|item| before.get(*item) != after.get(*item))
        .collect();
    let mut goes: Vec<&String> = before
        .keys()
        .filter(|item| !after.contains_key(*item))
        .collect();
    let mut steps = Vec::new();
    while !comes.is_empty() || !goes.is_empty() {
        let is_free = |item: &&String| match after[*item].points.first() {
            Some(Where::Inside(other)) => now.contains_key(other) && !comes.contains(&other),
            Some(place @ Where::Worn(_)) => !now.values().any(|is| is.points.contains(place)),
            _ => true,
        };
        if let Some(next) = comes.iter().position(is_free) {
            let item = comes.remove(next);
            let is_new = !now.contains_key(item);
            let place = after[item].points.first();
            let (name, other) = match (place, is_new) {
                (Some(Where::Inside(other)), true) => ("make_inside", Some(other)),
                (Some(Where::Inside(other)), false) => ("put_inside", Some(other)),
                (Some(Where::Held(other) | Where::Worn(other)), true) => ("make_in", Some(other)),
                (Some(Where::Held(other) | Where::Worn(other)), false) => ("put_in", Some(other)),
                (None, true) => ("make", None),
                (None, false) => ("take", None),
            };
            now.insert(item.clone(), after[item].clone());
            steps.push((
                name,
                [Some(item), other].into_iter().flatten().cloned().collect(),
            ));
            continue;
        }
        // What is inside ends with it, unless it has gone elsewhere before.
        let is_last = |item: &&String| {
            let mut inside = now
                .iter()
                .filter(|(_, is)| is.points.contains(&Where::Inside((*item).clone())));
            !inside.any(|(other, _)| after.contains_key(other))
        };
        let next = goes.iter().position(is_last);
        let Some(next) = next else {
            // Nothing of this can be done first. The model says so of any.
            let item = comes.pop().or(goes.pop()).expect("there is one");
            steps.push(("end", vec![item.clone()]));
            now.remove(item);
            continue;
        };
        let item = goes.remove(next);
        let is_inside_what_goes = now.get(item).is_some_and(|is| {
            is.points.iter().any(|place| match place {
                Where::Inside(other) => goes.contains(&other) || !now.contains_key(other),
                _ => false,
            })
        });
        if !is_inside_what_goes {
            steps.push(("end", vec![item.clone()]));
        }
        now.remove(item);
    }
    steps
}

/// The things that have to do with each other: one was in the other, or both were worn at one place. The
/// model asks nothing else of two things but in which order they lie, which nobody has recorded.
fn groups(story: &[Things]) -> Vec<BTreeSet<String>> {
    let mut groups: Vec<BTreeSet<String>> = Vec::new();
    // Whatever is in the same place is under one key here.
    let mut together: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (item, is) in story.iter().flatten() {
        together
            .entry(item.clone())
            .or_default()
            .insert(item.clone());
        for place in is.points.iter().chain(&is.listed) {
            if let Where::Inside(other) | Where::Worn(other) = place {
                together
                    .entry(other.clone())
                    .or_default()
                    .insert(item.clone());
            }
        }
    }
    for (place, mut group) in together {
        if place.starts_with('i') {
            group.insert(place);
        }
        let (with, without) = groups.into_iter().partition(|one| !one.is_disjoint(&group));
        groups = without;
        let with: Vec<BTreeSet<String>> = with;
        group.extend(with.into_iter().flatten());
        groups.push(group);
    }
    groups
}

/// The story of some of the things as a log for the model, and the model with these things.
fn told(story: &[Things], group: &BTreeSet<String>) -> (String, String) {
    let mut before = Things::new();
    let mut log = format!("{}\n", json!({"state": state(&before)}));
    let [mut holders, mut slots] = [(); 2].map(|()| BTreeSet::new());
    for things in story {
        let now: Things = things
            .iter()
            .filter(|(item, _)| group.contains(*item))
            .map(|(item, is)| (item.clone(), is.clone()))
            .collect();
        for place in now
            .values()
            .flat_map(|is| is.points.iter().chain(&is.listed))
        {
            match place {
                Where::Held(holder) => drop(holders.insert(holder.clone())),
                Where::Worn(slot) => drop(slots.insert(slot.clone())),
                Where::Inside(_) => {}
            }
        }
        let steps = steps(&before, &now);
        let last = steps.len().saturating_sub(1);
        for (n, (action, args)) in steps.iter().enumerate() {
            let mut line = json!({"action": action, "args": args});
            if n == last {
                line["state"] = state(&now);
            }
            log += &format!("{line}\n");
        }
        before = now;
    }
    let set = |names: &mut dyn Iterator<Item = &String>| {
        let names: Vec<_> = names.map(String::as_str).collect();
        format!("{{{}}}", names.join(", "))
    };
    let model = format!(
        "\nmodel story {{\n    ..places;\n    type Item = {};\n    type Holder = {};\n    \
         const HANDS = {};\n    const SLOTS = {};\n    const HOLLOW = {};\n}}\n",
        set(&mut group.iter()),
        set(&mut holders.iter().chain(&slots)),
        set(&mut holders.iter().filter(|holder| holder.starts_with('c'))),
        set(&mut slots.iter()),
        set(&mut group.iter()),
    );
    (model, log)
}

/// Asks the model whether things can go this way. How many things there were.
pub fn things_go_as_in_the_model(changes: &Changes) -> Result<usize, Rejected> {
    let mut things = Things::new();
    let mut story = Vec::new();
    for (_, changes) in changes {
        let changes = changes.iter().filter(|change| change.key.starts_with('i'));
        for Change { key, now } in changes {
            match now {
                Some(line) => drop(things.insert(key.clone(), Places::read(line))),
                None => drop(things.remove(key)),
            }
        }
        story.push(things.clone());
    }
    let spec = fs::read_to_string(repo().join("spec/places.spock")).unwrap();
    let folder = scratch("places");
    let file = folder.join("places.spock");
    let groups = groups(&story);
    let checked = groups.iter().try_for_each(|group| {
        let (model, log) = told(&story, group);
        fs::write(&file, format!("{spec}{model}")).unwrap();
        spock_trace::check_str(&file, Some("story"), &log).map(drop)
    });
    fs::remove_dir_all(folder).unwrap();
    checked.map(|()| groups.iter().map(BTreeSet::len).sum())
}

/// The same story, but the last things that came somewhere are in a room as well.
pub fn with_things_in_two_places(mut changes: Changes) -> Changes {
    let last = changes.iter_mut().rev().find_map(|(_, changes)| {
        let things = changes
            .iter_mut()
            .filter(|change| change.key.starts_with('i'));
        let came: Vec<_> = things.filter_map(|change| change.now.as_mut()).collect();
        (!came.is_empty()).then_some(came)
    });
    for line in last.expect("things come") {
        *line += " and in room 1";
    }
    changes
}
