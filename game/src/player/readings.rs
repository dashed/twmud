//! The reports of `read_player` and `getobjects`. The earlier hostname belongs only in its own file.

use super::{account, item};
use crate::channels::log::{all_gods_read, the_file_has};
use crate::newcomers::Making;
use crate::notes::{self, Full};
use crate::save::{self, Character, Damage, FileName, Item, LongText, Reading, Writable};
use crate::session::{Name, Standing};
use crate::sounds;
use crate::telling::{Connections, Stage};
use crate::world::live::Known;
use crate::world::making;
use crate::world::template::{ItemTemplate, Table};

/// Each report starts anew at a full list scan. Leave room even for a whole list of items
/// with a very long owner name repeated on each line. See `keep_report`.
const MOST: u64 = crate::notes::MOST_RECORDED;

/// Which parts a read takes, even though the game needs an intact save before it can play.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Read {
    /// `READ_PLAYER` at the name, password or menu, also `page` and `laston`.
    Character,
    /// As above, for the lists of gods and heroes.
    Lists,
    /// As the server starts with -p, the first reading also takes the items.
    ListsWithItems,
    /// `count_save` and `UpdateCharFull` also take the items.
    Count,
    /// READ_ALL with READ_TO_LOOK, for editing or a resurrection.
    Whole,
    /// READ_ALL without READ_TO_LOOK, for loading or a payment.
    Load,
    /// `READ_SECOND` or just `READ_ALIASES`. Wait until the rent has been settled.
    Equipment,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Report {
    Player,
    ByPlayer,
    ByObject,
    BySite,
}

impl Report {
    const ALL: [Report; 4] = [
        Report::Player,
        Report::ByPlayer,
        Report::ByObject,
        Report::BySite,
    ];

    pub fn file(self) -> &'static str {
        match self {
            Report::Player => "PLAYERS.LOG",
            Report::ByPlayer => "OBJECTSBYPLAYER.LOG",
            Report::ByObject => "OBJECTSBYOBJECT.LOG",
            Report::BySite => "OBJECTSBYSITE.LOG",
        }
    }
}

/// A complete line for one file, or the start of that file. Only a list scan starts them.
pub struct Entry<'a> {
    which: Report,
    line: Option<&'a [u8]>,
}

impl Entry<'_> {
    pub fn report(&self) -> Report {
        self.which
    }

    /// Only start a report afresh or add a line when there is room for the whole line.
    pub fn behind(&self, bytes: u64) -> Result<Option<&[u8]>, Full> {
        match self.line {
            Some(line) if !notes::fits(MOST, bytes, line.len()) => Err(Full),
            line => Ok(line),
        }
    }
}

pub trait Reports {
    fn records(&self, entry: Entry<'_>);
}

/// `boot_players` begins all four anew, even on `rewiz` with no saves.
pub fn begin(reports: &impl Reports) {
    for which in Report::ALL {
        reports.records(Entry { which, line: None });
    }
}

fn append(reports: &impl Reports, which: Report, row: &[u8]) {
    reports.records(Entry {
        which,
        line: Some(row),
    });
}

/// Which complete records reached the reports. `read_player` visits aliases before items,
/// and an error in `getobjects` leaves the lines of the preceding items.
#[derive(Clone, Copy)]
struct Rows {
    items: bool,
    player: bool,
}

impl Read {
    /// The first pass of boot_players. Only an explicit -p asks for the items too.
    fn list(count_saves: bool) -> Self {
        if count_saves {
            Self::ListsWithItems
        } else {
            Self::Lists
        }
    }

    pub fn takes_items(self) -> bool {
        matches!(
            self,
            Self::Whole | Self::Load | Self::Count | Self::ListsWithItems
        )
    }

    /// Which of the briefly made items get a turn, even before a read fails.
    fn draws_turn(self, known: bool) -> bool {
        known && matches!(self, Self::ListsWithItems | Self::Load)
    }

    /// An edit or resurrection makes the inventory just for the read. A payment
    /// or entry makes it later, unless the load stops partway through.
    fn makes_in_full_read(self, succeeded: bool) -> bool {
        self == Self::Whole || (self == Self::Load && !succeeded)
    }

    // A reference per complete item at most. Name-only reads never collect an inventory.
    fn selected<'a>(self, items: impl Iterator<Item = &'a Item>) -> Vec<&'a Item> {
        if self.takes_items() {
            items.collect()
        } else {
            Vec::new()
        }
    }

    fn rows(self, aliases: bool, items: bool) -> Rows {
        let proceeds = match self {
            Self::Equipment => false,
            Self::Whole | Self::Load => aliases,
            _ => true,
        };
        Rows {
            items: proceeds && self.takes_items(),
            player: proceeds && (!self.takes_items() || items),
        }
    }
}

/// Watch the result of the ordinary read. A damaged file can still have a complete
/// character and some complete items. This cannot produce a save for writing.
pub fn observe(
    read: Result<&Reading, &[u8]>,
    part: Read,
    kinds: &Table<ItemTemplate>,
    reports: &impl Reports,
) {
    match read {
        Ok(reading) => {
            let save = reading.save();
            let who = &save.character;
            let name = who.names.name.as_bytes();
            let items = save.items.iter().map(|(.., item)| item);
            part.rows(true, true)
                .write(reports, kinds, who, name, items);
        }
        Err(file) => before_damage(file, part, |rows, who, items| {
            rows.write(
                reports,
                kinds,
                who,
                who.names.name.as_bytes(),
                items.into_iter(),
            );
        }),
    }
}

fn before_damage(file: &[u8], part: Read, see: impl FnOnce(Rows, &Character, Vec<&Item>)) {
    let _ = save::inspect(file, |seen| {
        let rows = part.rows(seen.alias_error.is_none(), seen.item_error.is_none());
        let items = part.selected(seen.items.map(|(.., item)| item));
        see(rows, seen.character, items);
    });
}

/// A successful load makes the items at entry or payment. On failure, getobjects
/// still made each complete item it reached before abandoning the whole save.
pub fn after_read(stage: &mut (impl Reports + Making), part: Read, read: Result<&Reading, &[u8]>) {
    if let Err(file) = read
        && part.makes_in_full_read(false)
    {
        before_damage(file, part, |rows, who, items| {
            if rows.items {
                for one in &items {
                    makes_briefly(stage, who, one, part);
                }
            }
            rows.write(
                stage,
                stage.world().item_kinds(),
                who,
                who.names.name.as_bytes(),
                items.into_iter(),
            );
        });
    } else {
        observe(read, part, stage.world().item_kinds(), stage);
    }
}

/// `LoadChar` after a failed read, as distinct from an absent file.
pub fn could_not_read(stage: &mut impl Connections, name: &[u8]) {
    all_gods_read(stage, &[b"Error reading char ", name].concat());
}

/// The name on the file is the one that counts.
pub fn other_name(stage: &mut impl Connections, file: &FileName, inside: &[u8]) {
    let start = format!("The save {} has the name ", file.as_str());
    let is = &inside[..inside.len().min(64)];
    all_gods_read(stage, &[start.as_bytes(), is, b" in it."].concat());
}

/// Keep the receipt check and the file notices together for all ordinary character reads.
/// Even if a caller only needs to know who the player is, the first good read counts.
///
/// # Errors
///
/// The damage found by the ordinary reader.
pub fn from_file(stage: &mut impl Stage, name: &Name, file: &[u8]) -> Result<Reading, Damage> {
    let result = super::away::read(stage.world_mut(), name, file);
    reported(stage, name, result)
}

fn reported(
    stage: &mut impl Stage,
    name: &Name,
    result: Result<Reading, Damage>,
) -> Result<Reading, Damage> {
    let shown = String::from_utf8_lossy(name.as_bytes());
    match &result {
        Ok(reading) => {
            for lost in reading.notes() {
                the_file_has(stage, &format!("The save of {shown}: {lost}"));
            }
        }
        Err(why) => the_file_has(stage, &format!("The save of {shown} is damaged: {why:?}")),
    }
    result
}

/// A directory entry can have an old spelling, even a different folder.
/// It belongs on the lists but cannot settle a payment made to the ordinary file.
pub struct Source<'a> {
    file: &'a [u8],
    current: bool,
}

impl<'a> Source<'a> {
    fn player(file: &'a [u8]) -> Self {
        Self {
            file,
            current: true,
        }
    }

    pub fn listed(file: &'a [u8], name: &FileName, folder: &[u8], leaf: &[u8]) -> Self {
        Self::at(
            file,
            (name.letter().as_bytes(), name.as_str().as_bytes()),
            (folder, leaf),
        )
    }

    fn at(file: &'a [u8], save: (&[u8], &[u8]), found: (&[u8], &[u8])) -> Self {
        Self {
            file,
            current: save == found,
        }
    }
}

/// Keep the usual whole read and its notices. A request that skips aliases
/// still takes all complete items before any damage. Only a complete list can
/// be counted, and none of these partial readings gives a writable save.
fn read_character<S: Reports + Stage, T>(
    stage: &mut S,
    part: Read,
    owner: &Name,
    source: Source<'_>,
    mut item: impl FnMut(&mut S, &Character, &Item),
    see: impl FnOnce(&mut S, &Character, Option<LongText>, Vec<&Item>) -> T,
) -> Result<T, Damage> {
    let file = source.file;
    let read = if source.current {
        from_file(stage, owner, file)
    } else {
        reported(stage, owner, save::read(file))
    };
    let visit = |who: &Character, items: Vec<&Item>, damage: Option<Damage>| {
        for line in super::warnings(who) {
            all_gods_read(stage, &line);
        }
        let inside = who.names.name.as_bytes();
        let rows = part.rows(true, damage.is_none());
        for one in &items {
            item(stage, who, one);
        }
        rows.write(
            stage,
            stage.world().item_kinds(),
            who,
            inside,
            items.iter().copied(),
        );
        if let Some(why) = damage.filter(|_| !rows.player) {
            return Err(why);
        }
        Ok(see(
            stage,
            who,
            Writable::replacement_name(inside, owner),
            items,
        ))
    };
    let damage = match read {
        Ok(reading) => {
            let save = reading.save();
            let items = part.selected(save.items.iter().map(|(.., item)| item));
            return visit(&save.character, items, None);
        }
        Err(why) => why,
    };
    let mut answer = Err(damage);
    let _ = save::inspect(file, |seen| {
        let items = part.selected(seen.items.map(|(.., item)| item));
        answer = visit(seen.character, items, seen.item_error);
    });
    answer
}

/// Laston, Page and posting a letter ask only who is saved here. As in LoadChar,
/// the report uses the stored name, the command uses the corrected one.
pub fn look_up<T>(
    stage: &mut (impl Reports + Stage),
    name: &FileName,
    file: &[u8],
    see: impl FnOnce(&Character, &LongText) -> T,
) -> Option<T> {
    let owner = Name::saved(name.as_str().as_bytes().to_vec());
    let read = read_character(
        stage,
        Read::Character,
        &owner,
        Source::player(file),
        |_, _, _| {},
        |stage, who, corrected, _| {
            if corrected.is_some() {
                other_name(stage, name, who.names.name.as_bytes());
            }
            see(who, corrected.as_ref().unwrap_or(&who.names.name))
        },
    );
    if read.is_err() {
        could_not_read(stage, owner.as_bytes());
    }
    read.ok()
}

/// A complete inventory has already made its reports. Copying it for a menu
/// edit or an offline resurrection reads the same kinds but takes no turn.
pub fn after_character(stage: &mut impl Making, part: Read, saved: &Writable) {
    let save = saved.save();
    if part.makes_in_full_read(true) {
        for (_, _, one) in save.items.iter() {
            makes_briefly(stage, &save.character, one, part);
        }
    } else if part.takes_items() {
        for line in super::equipment_notices(stage.world(), save) {
            all_gods_read(stage, &line);
        }
    }
}

/// ReadPlayer and count_save both make the items, then discard them.
/// At the turn of an hour they still draw their first sound.
fn makes_briefly(stage: &mut impl Making, who: &Character, one: &Item, part: Read) {
    let mut notices = Vec::new();
    {
        let mut parts = stage.parts();
        let name = who.names.name.as_bytes();
        let kind = item::read_kind(parts.world, one, Some(name), &mut notices);
        if part.draws_turn(kind.is_some()) {
            making::beat(parts.random);
        }
        let pulses = kind.map_or_else(|| sounds::of_item(&item::to_look_at(one)), sounds::of_kind);
        let _ = sounds::first(pulses, &mut parts);
    }
    for line in notices {
        all_gods_read(stage, &line);
    }
}

/// ReadPlayer skips a misnamed character. With -p it needs the items too.
/// This confers no right to enter the game.
pub fn for_list(
    stage: &mut (impl Reports + Making),
    known: &mut Known,
    name: &Name,
    label: &str,
    source: Source<'_>,
    count_saves: bool,
) -> bool {
    let part = Read::list(count_saves);
    let read = read_character(
        stage,
        part,
        name,
        source,
        |stage, who, one| makes_briefly(stage, who, one, part),
        |_, who, corrected, _| {
            if corrected.is_some() {
                let start = format!("{label}: file contains wrong player (");
                let line =
                    super::reading_notice(&[start.as_bytes(), who.names.name.as_bytes(), b")"]);
                return (false, line);
            }
            known.add_character(who);
            let short = who.names.short_description.as_bytes();
            (true, super::reading_notice(&[b"Loading Player: ", short]))
        },
    );
    let (listed, line) = read.unwrap_or_else(|damage| {
        let what = match damage.at.section {
            save::Section::Header => "is not a player file",
            save::Section::Character => "error 10 parsing player file",
            save::Section::Items => "error 12 parsing player file",
            save::Section::Aliases => "error 14 parsing player file",
        };
        (false, format!("{label}: {what}").into_bytes())
    });
    all_gods_read(stage, &line);
    listed
}

/// A bad alias does not hide the equipment. A cut item list counts nothing.
/// READ_TO_LOOK gives no item a turn. It still makes each one, even at play.
fn counted<S: Reports + Making, T>(
    stage: &mut S,
    name: &Name,
    file: &FileName,
    bytes: &[u8],
    see: impl FnOnce(&mut S, &Character, Vec<&Item>) -> T,
) -> Result<T, Damage> {
    let read = read_character(
        stage,
        Read::Count,
        name,
        Source::player(bytes),
        |stage, who, one| makes_briefly(stage, who, one, Read::Count),
        |stage, who, corrected, items| {
            if corrected.is_some() {
                other_name(stage, file, who.names.name.as_bytes());
            }
            see(stage, who, items)
        },
    );
    if read.is_err() {
        could_not_read(stage, name.as_bytes());
    }
    read
}

/// Only the second read of a listed player at startup supplies new counts.
pub fn count_at_start(
    stage: &mut (impl Reports + Making),
    name: &Name,
    file: &FileName,
    bytes: &[u8],
) {
    let _ = counted(stage, name, file, bytes, |stage, _, items| {
        super::away::count_items(stage.world_mut(), name.as_bytes(), items);
    });
}

/// What UpdateCharFull sees. At departure the world already knows what
/// the save counts, but count_save reads the same records again.
pub fn standing(
    stage: &mut (impl Reports + Making),
    name: &Name,
    file: &FileName,
    bytes: &[u8],
) -> Result<Standing, Damage> {
    counted(stage, name, file, bytes, |_, who, items| {
        account::standing_with(who, items.into_iter())
    })
}

/// The second read has the name used after the first correction, still with the saved host.
/// If they could not pay the rent, there are no more items.
pub(crate) fn at_login(
    reports: &impl Reports,
    kinds: &Table<ItemTemplate>,
    save: &Writable,
    whose: &Name,
) {
    let save = save.save();
    let who = &save.character;
    let correction = Writable::replacement_name(who.names.name.as_bytes(), whose);
    let name = correction.as_ref().unwrap_or(&who.names.name);
    let items = save.items.iter().map(|(.., item)| item);
    Rows {
        items: true,
        player: true,
    }
    .write(reports, kinds, who, name.as_bytes(), items);
}

/// `printf` counts bytes. Its minimum widths leave a long name whole.
fn field(row: &mut Vec<u8>, name: &[u8], width: usize) {
    row.extend_from_slice(name);
    row.extend(std::iter::repeat_n(b' ', width.saturating_sub(name.len())));
}

fn player(reports: &impl Reports, who: &Character, name: &[u8]) {
    let mut row = Vec::new();
    field(&mut row, name, 15);
    row.extend(
        format!(
            " {:<15} {:<3}\n",
            who.points.experience,
            account::level_of(who)
        )
        .bytes(),
    );
    append(reports, Report::Player, &row);
}

impl Rows {
    fn write<'a>(
        self,
        reports: &impl Reports,
        table: &Table<ItemTemplate>,
        who: &Character,
        name: &[u8],
        items: impl Iterator<Item = &'a Item>,
    ) {
        if self.items {
            let host = who.host.0.as_bytes();
            let host = if host.is_empty() { b"(null)" } else { host };
            let mut row = Vec::new();
            for one in items {
                let words = one.name.as_bytes();
                let index = table
                    .place(item::number(one))
                    .map_or(-1, |place| place as i32);
                row.clear();
                field(&mut row, name, 15);
                row.push(b' ');
                field(&mut row, words, 40);
                row.extend(format!(" {index:<7}\n").bytes());
                append(reports, Report::ByPlayer, &row);
                row.clear();
                field(&mut row, words, 40);
                row.extend_from_slice(b"    ");
                field(&mut row, name, 15);
                row.push(b'\n');
                append(reports, Report::ByObject, &row);
                row.clear();
                row.extend_from_slice(words);
                row.extend_from_slice(b", ");
                row.extend_from_slice(host);
                row.push(b'(');
                row.extend_from_slice(name);
                row.extend_from_slice(b")\n");
                append(reports, Report::BySite, &row);
            }
        }
        if self.player {
            player(reports, who, name);
        }
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// A character-only request succeeds despite either damaged list. A counting pass needs
    /// only the objects, a full pass the aliases first. Equipment waits for rent.
    #[kani::proof]
    fn only_complete_records_are_reported() {
        let (letter, first, last): (u8, u8, u8) = kani::any();
        let location = Source::at(&[], (b"a", b"ab"), (&[letter], &[first, last]));
        assert_eq!(
            location.current,
            letter == b'a' && first == b'a' && last == b'b'
        );
        assert!(Source::player(&[]).current);
        kani::cover!(
            !location.current && letter == b'a' && first == b'A' && last == b'b',
            "a listed name in capitals"
        );
        let which: u8 = kani::any();
        let aliases: bool = kani::any();
        let items: bool = kani::any();
        let part = match which {
            0 => Read::Character,
            1 => Read::Lists,
            2 => Read::Count,
            3 => Read::Whole,
            4 => Read::ListsWithItems,
            5 => Read::Load,
            _ => Read::Equipment,
        };
        let rows = part.rows(aliases, items);
        let counting: bool = kani::any();
        let known: bool = kani::any();
        let first = Read::list(counting);
        assert_eq!(first.draws_turn(known), counting && known);
        assert!(!Read::Count.draws_turn(known));
        assert!(!Read::Whole.draws_turn(known));
        let succeeds = aliases && items;
        assert!(Read::Whole.makes_in_full_read(succeeds));
        assert_eq!(Read::Load.makes_in_full_read(succeeds), !succeeds);
        kani::cover!(
            part == Read::Whole && succeeds && part.makes_in_full_read(succeeds),
            "an edit makes the items before the count"
        );
        assert_eq!(Read::Load.draws_turn(known), known);
        assert_eq!(
            Read::Load.rows(aliases, items).items && Read::Load.draws_turn(known),
            aliases && known
        );
        let listing = first.rows(aliases, items);
        assert_eq!(listing.items, counting);
        assert_eq!(listing.player, !counting || items);
        kani::cover!(
            counting && listing.player && !aliases,
            "a startup count needs no aliases"
        );
        kani::cover!(
            counting && listing.items && !listing.player,
            "a cut item list reports the whole items only"
        );
        match part {
            Read::Character | Read::Lists => assert!(rows.player && !rows.items),
            Read::Count | Read::ListsWithItems => assert!(rows.items && rows.player == items),
            Read::Whole | Read::Load => {
                assert!(rows.items == aliases && rows.player == (aliases && items))
            }
            Read::Equipment => assert!(!rows.player && !rows.items),
        }
        kani::cover!(
            part == Read::Lists && !items && !aliases && rows.player,
            "a whole character with both lists damaged"
        );
        kani::cover!(
            part == Read::Load && !items && rows.items && part.draws_turn(known),
            "a known item before a failed load"
        );
        kani::cover!(
            part == Read::Whole && rows.items && !rows.player,
            "whole items before damage"
        );
        kani::cover!(
            part == Read::Count && !aliases && rows.player,
            "aliases not asked for"
        );
        kani::cover!(
            part == Read::Equipment && aliases && items && !rows.player,
            "rent first"
        );
    }

    /// The size bound applies to each line. Even an old overlong file can start anew.
    #[kani::proof]
    fn only_a_whole_line_when_there_is_room() {
        let length: u64 = kani::any();
        let data = [1_u8, 2, 3];
        let row = Entry {
            which: Report::BySite,
            line: Some(&data),
        };
        let reset = Entry {
            which: Report::BySite,
            line: None,
        };
        assert!(reset.behind(length) == Ok(None));
        match row.behind(length) {
            Ok(Some(line)) => assert!(length <= MOST - 3 && line.len() == 3),
            Err(Full) => assert!(length > MOST - 3),
            Ok(None) => unreachable!(),
        }
        kani::cover!(length == MOST - 3, "fits exactly");
        kani::cover!(length > MOST, "already too long");
    }
}
