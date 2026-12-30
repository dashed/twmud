//! The optional list in eqlist.d. Keep only the details that the binary save
//! omits. Names too long for the file share their original allocation.

use std::io::{self, Write};

use super::away::Authority;
use super::item;
use super::leave::NotPacked;
use crate::last_corpse::transfer::{Packed, Writer};
use crate::save::{Holder, ItemIndex, Items, NotAdded};
use crate::world::live::{At, Belonging, Place, Slot, World};
use crate::world::text::Text;

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Equipment(
    Vec<(usize, Detail)>,
    Option<Packed>,
    Option<Writer>,
    Option<Authority>,
);

#[derive(Debug, PartialEq, Eq)]
enum Detail {
    Prefix(&'static [u8]),
    Contains,
    Names(Text, Text),
}

fn prefix(holder: Holder) -> &'static [u8] {
    match holder {
        Holder::Worn(Slot::Wielded) => b"WIELD: ",
        Holder::Worn(Slot::Held) => b"HOLD: ",
        _ => b"",
    }
}

impl Equipment {
    pub(super) fn for_player(
        world: &World,
        who: crate::world::live::CharacterId,
        name: &[u8],
    ) -> Self {
        Self(
            Vec::new(),
            Some(Packed::for_player(world, who)),
            Some(Writer::for_player(world, who)),
            Some(Authority::live(world, who, name)),
        )
    }

    pub(super) fn with_authority(mut self, authority: Authority) -> Self {
        self.3 = Some(authority);
        self
    }

    pub(super) fn authority(&self) -> Option<&Authority> {
        self.3.as_ref()
    }

    pub(super) fn authority_mut(&mut self) -> Option<&mut Authority> {
        self.3.as_mut()
    }

    pub(super) fn after_save(&mut self, world: &World) {
        if let Some(recorded) = &mut self.1 {
            recorded.after_save(world);
        }
    }

    pub(super) fn writer(&self) -> Option<&Writer> {
        self.2.as_ref()
    }

    pub(super) fn records(&self) -> Option<&Packed> {
        self.1.as_ref()
    }

    /// putobject visits each kept container before its contents. An excluded
    /// item gets no record, but its equipment prefix or container still shows.
    pub(super) fn pack(
        &mut self,
        world: &World,
        belongings: Vec<Belonging>,
        holder: impl Fn(Place) -> Holder,
        items: &mut Items,
        lost: &mut usize,
    ) -> Result<(), NotPacked> {
        let mut packed: Vec<Option<ItemIndex>> = Vec::new();
        let mut things = belongings.into_iter().peekable();
        while let Some(Belonging { item, at, is_kept }) = things.next() {
            if !is_kept {
                if let At::Place(place) = at {
                    let tag = prefix(holder(place));
                    if !tag.is_empty() {
                        self.0.push((items.len(), Detail::Prefix(tag)));
                    }
                }
                packed.push(None);
                continue;
            }
            let holder = match at {
                At::Place(place) => holder(place),
                At::Inside(bag) => {
                    let bag = packed.get(bag).copied().flatten();
                    Holder::In(bag.ok_or(NotPacked::Items(NotAdded::NoHolder))?)
                }
            };
            let (saved, more) = item::to_save(world, item).ok_or(NotPacked::Gone(item))?;
            if more != 0 {
                let one = world.item(item).ok_or(NotPacked::Gone(item))?;
                let names = Detail::Names(one.short_description.clone(), one.name.clone());
                self.0.push((items.len(), names));
            }
            if things
                .peek()
                .is_some_and(|next| next.at == At::Inside(packed.len()) && !next.is_kept)
            {
                self.0.push((items.len(), Detail::Contains));
            }
            *lost += more;
            let index = items.add(holder, saved).map_err(NotPacked::Items)?;
            if let Some(source) = &mut self.1 {
                source.recorded(item);
            }
            packed.push(Some(index));
        }
        Ok(())
    }

    /// The save is already in preorder. Close as many containers as needed
    /// before the next record, even on a list too deep for recursion.
    pub(super) fn write(&self, items: &Items, out: &mut impl Write) -> io::Result<()> {
        const CARRYING: &[u8] = b"\n --Carrying:\n";
        let mut details = self.0.iter().peekable();
        let mut records = items.iter().peekable();
        let mut bags = Vec::new();
        let mut carrying = false;
        out.write_all(b" --Equipment:\n")?;
        // A skipped hand can still have a prefix after the last saved item.
        for at in 0..=items.len() {
            let mut shown = None;
            let mut contains = false;
            while let Some((_, detail)) = details.next_if(|(n, _)| *n == at) {
                match detail {
                    Detail::Prefix(tag) => out.write_all(tag)?,
                    Detail::Contains => contains = true,
                    Detail::Names(short, name) => shown = Some((short.as_bytes(), name.as_bytes())),
                }
            }
            let Some((index, holder, item)) = records.next() else {
                break;
            };
            if !carrying && holder == Holder::Carried {
                out.write_all(CARRYING)?;
                carrying = true;
            }
            out.write_all(prefix(holder))?;
            let (short, name) =
                shown.unwrap_or((item.short_description.as_bytes(), item.name.as_bytes()));
            line(out, short, name)?;
            let next = records.peek().map(|(_, holder, _)| *holder);
            let (opens, closed) = containers(&mut bags, index, contains, next);
            if opens {
                out.write_all(b"\n --Contains:\n")?;
            }
            for _ in 0..closed {
                out.write_all(b"\n")?;
            }
        }
        if !carrying {
            out.write_all(CARRYING)?;
        }
        Ok(())
    }
}

/// An omitted first item still starts the contents. If none are kept,
/// the matching blank line comes immediately, before any outer ones.
fn containers<I: Copy + Eq>(
    bags: &mut Vec<I>,
    index: I,
    omitted: bool,
    next: Option<Holder<I>>,
) -> (bool, usize) {
    let opens = omitted || next == Some(Holder::In(index));
    if opens {
        bags.push(index);
    }
    let depth = bags.len();
    while let Some(&bag) = bags.last()
        && next != Some(Holder::In(bag))
    {
        let _ = bags.pop();
    }
    (opens, depth - bags.len())
}

fn visible(text: &[u8]) -> &[u8] {
    text.split(|&byte| byte == 0).next().unwrap_or_default()
}

fn padding(bytes: usize) -> &'static [u8] {
    const SPACES: &[u8; 35] = &[b' '; 35];
    &SPACES[..SPACES.len().saturating_sub(bytes)]
}

fn line(out: &mut impl Write, short: &[u8], name: &[u8]) -> io::Result<()> {
    let short = visible(short);
    out.write_all(short)?;
    out.write_all(padding(short.len()))?;
    out.write_all(b" - ")?;
    out.write_all(visible(name))?;
    out.write_all(b"\n")
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// The two hand slots have a prefix even when the item itself is
    /// absent from the file. The column is a minimum, in bytes.
    #[kani::proof]
    #[kani::unwind(9)]
    fn hands_and_columns() {
        let slot: usize = kani::any();
        let holder = Slot::from_number(slot).map_or(Holder::Carried, Holder::Worn);
        let tag = prefix(holder);
        match slot {
            16 => assert!(tag == b"WIELD: "),
            17 => assert!(tag == b"HOLD: "),
            _ => assert!(tag.is_empty()),
        }
        let bytes: usize = kani::any();
        let spaces = padding(bytes);
        assert!(bytes + spaces.len() == bytes.max(35));
        let at: usize = kani::any();
        if at < spaces.len() {
            assert!(spaces[at] == b' ');
        }
        kani::cover!(slot == 16 && bytes < 35);
        kani::cover!(slot == 17 && bytes == 35);
        kani::cover!(slot == 18 && bytes > 35);
        kani::cover!(tag.is_empty() && bytes == usize::MAX);
    }

    /// Two enclosing bags and all possible destinations of the next
    /// item, including the end of the list and omitted contents.
    #[kani::proof]
    #[kani::unwind(6)]
    fn contents_end_before_the_next_item() {
        let mut bags = Vec::with_capacity(3);
        bags.push(0_u8);
        bags.push(1);
        let omitted: bool = kani::any();
        let next = match kani::any::<u8>() {
            0 => None,
            1 => Some(Holder::Carried),
            2 => Some(Holder::Worn(Slot::Held)),
            _ => Some(Holder::In(kani::any())),
        };
        let (opens, closed) = containers(&mut bags, 2, omitted, next);
        let left = match next {
            Some(Holder::In(2)) => 3,
            Some(Holder::In(1)) => 2,
            Some(Holder::In(0)) => 1,
            _ => 0,
        };
        assert!(opens == (omitted || left == 3));
        assert!(closed + left == 2 + usize::from(opens));
        assert!(bags.len() == left);
        let at: usize = kani::any();
        if at < left {
            assert!(usize::from(bags[at]) == at);
        }
        kani::cover!(omitted && left == 3);
        kani::cover!(!omitted && left == 3);
        kani::cover!(omitted && next.is_none() && closed == 3);
        kani::cover!(left == 2 && closed == 0);
        kani::cover!(left == 1 && closed == 1);
    }
}
