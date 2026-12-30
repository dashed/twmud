//! An interruption between two saves. The ordinary bytes of the giver
//! double as the receipt. Moving the receipt from draft to committed
//! decides the outcome. The caller holds the library lock throughout.

use std::io;
use std::path::Path;

use rules::install::Disk;
use rules::install::collection::{self, Owner, Unfinished};
use rules::install::handover::{Files, Pair};
use rules::name::FileName;

use super::link::{self, Candidate, unexpected};
use super::{OnDisk, Place, regular, remove};

mod corpse;
pub use corpse::{CORPSE, Completion, Owed};

const PREFIX: &str = ".giving-";

#[derive(Clone, Copy)]
pub enum Target {
    Player,
    Letters,
}

impl Target {
    // At staging and at recovery, another save must not undo either
    // publication. Mail never owns the reader's separate player file.
    fn unopposed(self, lib: &Path, from: &FileName, to: &FileName) -> io::Result<()> {
        super::rename::no_other_saves(lib, from, matches!(self, Self::Player).then_some(to))
    }
}

pub(super) struct Names {
    kind: Target,
    from: FileName,
    to: FileName,
    decided: bool,
}

impl Names {
    fn parse(bytes: &[u8]) -> io::Result<Self> {
        let mut words = bytes.split(|&b| b == b'-');
        let mut word = || words.next().ok_or_else(unexpected);
        let decided = match word()? {
            b"draft" => false,
            b"kept" => true,
            _ => return Err(unexpected()),
        };
        let kind = match word()? {
            b"save" => Target::Player,
            b"mail" => Target::Letters,
            _ => return Err(unexpected()),
        };
        let from = link::name(word()?)?;
        let to = link::name(word()?)?;
        if from == to || words.next().is_some() {
            return Err(unexpected());
        }
        Ok(Self {
            kind,
            from,
            to,
            decided,
        })
    }
}

pub(super) enum Order {
    Ordinary(Names),
    Corpse(corpse::Receipt),
}

pub(super) fn order_pending(lib: &Path) -> io::Result<Option<Order>> {
    let order = link::marker(lib, PREFIX, |bytes| {
        if bytes.starts_with(b"draft-") || bytes.starts_with(b"kept-") {
            Names::parse(bytes).map(Order::Ordinary)
        } else {
            corpse::Receipt::parse(bytes).map(Order::Corpse)
        }
    })?;
    corpse::check_aliases(lib, order.as_ref())?;
    Ok(order)
}

struct Hand<'a> {
    giver: Candidate,
    recipient: Candidate,
    draft: Place,
    target: Place,
    bytes: Option<(&'a [u8], &'a [u8])>,
}

impl<'a> Hand<'a> {
    fn new(
        lib: &Path,
        kind: Target,
        from: &FileName,
        to: &FileName,
        bytes: Option<(&'a [u8], &'a [u8])>,
    ) -> Self {
        let players = lib.join("players.d");
        let (tag, folder, primary) = match kind {
            Target::Player => ("save", players.clone(), Place::player(lib, to.leaf())),
            Target::Letters => (
                "mail",
                lib.join("mail"),
                Place::ordinary(lib.join(to.mail())),
            ),
        };
        let mark = |state: &str| {
            let mut leaf = std::ffi::OsString::from(format!("{PREFIX}{state}-{tag}-"));
            leaf.push(from.leaf());
            leaf.push("-");
            leaf.push(to.leaf());
            players.join(leaf)
        };
        let draft = Place {
            name: mark("draft"),
            new: players.join(".outgoing"),
            from: None,
        };
        let target = Place {
            name: folder.join(".incoming"),
            new: folder.join(".incoming.new"),
            from: None,
        };
        let giver = Candidate::new(Place::player(lib, from.leaf()), mark("kept"), "giving");
        let recipient = Candidate::new(primary, target.name.clone(), "giving");
        Self {
            giver,
            recipient,
            draft,
            target,
            bytes,
        }
    }

    fn available(
        &mut self,
        lib: &Path,
        kind: Target,
        from: &FileName,
        to: &FileName,
    ) -> io::Result<()> {
        if from == to {
            return Err(unexpected());
        }
        kind.unopposed(lib, from, to)?;
        self.giver.vacant()?;
        self.recipient.vacant()?;
        for file in [&self.giver.place.name, &self.recipient.place.name] {
            let _ = regular(file)?;
        }
        if regular(&self.draft.name)?.is_some() {
            return Err(unexpected());
        }
        Ok(())
    }
}

impl Files for Hand<'_> {
    type Error = io::Error;

    fn stage(&mut self) -> io::Result<()> {
        let (giving, getting) = self.bytes.take().ok_or_else(unexpected)?;
        // The draft identifies both names before either link can appear.
        // Prepare the actual links now so that unsupported hard links,
        // disjoint filesystems and missing folders never bind a decision.
        let _ = self.draft.install(giving)?;
        let _ = self.target.install(getting)?;
        self.giver.link_from(&self.draft.name)?;
        self.recipient.link_from(&self.target.name)
    }

    fn commit(&mut self) -> io::Result<()> {
        Place {
            new: self.draft.name.clone(),
            name: self.giver.place.new.clone(),
            from: None,
        }
        .swap()
    }

    fn committed(&mut self) -> io::Result<bool> {
        let kept = regular(&self.giver.place.new)?.is_some();
        if kept && regular(&self.draft.name)?.is_some() {
            return Err(unexpected());
        }
        self.giver.keep()?;
        Ok(kept)
    }

    fn giver_saved(&mut self) -> io::Result<bool> {
        self.giver.saved()
    }

    fn recipient(&mut self) -> io::Result<()> {
        self.recipient.publish()?;
        self.recipient.place.flush_folder()
    }

    fn giver(&mut self) -> io::Result<()> {
        self.giver.publish()?;
        self.giver.place.flush_folder()
    }

    fn forget_recipient(&mut self) -> io::Result<()> {
        remove(&self.target.new)?;
        self.recipient.retire()
    }

    fn forget_decision(&mut self) -> io::Result<()> {
        remove(&self.draft.new)?;
        // A retired draft must not leave the giver's link behind.
        self.giver.retire()?;
        remove(&self.draft.name).map(drop)
    }
}

type Cause = Unfinished<io::Error, io::Error>;
type Failures = collection::Failures<io::Error, io::Error>;

#[derive(Debug)]
pub struct Finished {
    pub owner: Owner,
    pub prepared: Option<io::Error>,
    pub first: Option<Cause>,
}

#[derive(Debug)]
pub struct Pending {
    pub prepared: Option<io::Error>,
    pub failures: Failures,
}

/// No transfer or new save can be acknowledged on either path. Keep
/// the reservation until restart resolves the interruption.
#[derive(Debug)]
pub enum Blocked {
    Checking(io::Error),
    Pending(Pending),
}

impl From<io::Error> for Blocked {
    fn from(why: io::Error) -> Self {
        Self::Checking(why)
    }
}

/// A refusal before a decision has no effect on either primary. A
/// pending pair holds both names until recovery under the library lock.
pub fn deliver(
    lib: &Path,
    kind: Target,
    from: &FileName,
    to: &FileName,
    giving: &[u8],
    getting: &[u8],
) -> Result<Finished, Blocked> {
    // An unsettled receipt may still own either file, even when neither
    // player has a competing ordinary save. A failed check is never a
    // refusal that would authorize two independent writes.
    super::ready(lib)?;
    let mut disk = Pair(Hand::new(lib, kind, from, to, Some((giving, getting))));
    let allowed = disk.0.available(lib, kind, from, to);
    attempt(&mut disk, allowed).map_err(Blocked::Pending)
}

/// A death transfers items from the player to the copy. A pickup
/// transfers them in the other direction, possibly leaving some behind.
pub enum Body<'a> {
    Death(&'a [u8]),
    Loot {
        previous: &'a [u8],
        remaining: Option<&'a [u8]>,
    },
    /// A pickup and delivery to the same player, in one save.
    Collecting {
        previous: &'a [u8],
        remaining: Option<&'a [u8]>,
        letters: &'a [u8],
    },
}

/// Both images come from one save under the library lock. Pending
/// keeps both names reserved until the launcher can settle the pair.
pub fn save_with_corpse(
    lib: &Path,
    player: &FileName,
    player_bytes: &[u8],
    body: Body<'_>,
) -> Result<Completion, Blocked> {
    corpse::save(lib, player, player_bytes, body)
}

fn attempt<T: Files<Error = io::Error>>(
    disk: &mut Pair<T>,
    allowed: io::Result<()>,
) -> Result<Finished, Pending> {
    if let Err(why) = allowed {
        return Ok(Finished {
            owner: Owner::Previous,
            prepared: Some(why),
            first: None,
        });
    }
    let prepared = collection::publish(disk).err();
    settle(disk, prepared)
}

/// A new transfer and a continuation have the same retry boundary.
fn settle<T: Files<Error = io::Error>>(
    disk: &mut Pair<T>,
    prepared: Option<io::Error>,
) -> Result<Finished, Pending> {
    match collection::settle(disk, prepared.is_none()) {
        Ok((owner, first)) => Ok(Finished {
            owner,
            prepared,
            first,
        }),
        Err(failures) => Err(Pending { prepared, failures }),
    }
}

fn explain(failures: Failures) -> io::Error {
    let (first, again) = failures.into_causes();
    io::Error::other(format!("{first:?}, then {again:?}"))
}

/// Before any ordinary recovery. No price, contents or other decision
/// from the original command has to be reconstructed at startup.
pub fn resume_delivery(
    lib: &Path,
    check: impl Fn(&FileName, &Path, Option<&Path>) -> io::Result<()>,
    check_letter: impl FnOnce(&FileName, &FileName, &Path, Option<&Path>) -> io::Result<()>,
    check_mail: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<()> {
    let Some(names) = order_pending(lib)? else {
        return Ok(());
    };
    super::rename::no_pending_move(lib)?;
    if super::collection::pending(lib)?.is_some() {
        return Err(unexpected());
    }
    let names = match names {
        Order::Ordinary(names) => names,
        Order::Corpse(receipt) => return receipt.resume(lib, check, check_mail),
    };
    super::collection::no_pin(lib)?;
    let mut disk = Pair(Hand::new(lib, names.kind, &names.from, &names.to, None));
    if names.decided {
        names.kind.unopposed(lib, &names.from, &names.to)?;
        // Validate both images before publishing either. A draft can
        // still be incomplete and must never be treated as a decision.
        let given = disk.0.giver.linked_or_saved()?;
        let primary = disk.0.recipient.place.name.clone();
        let getting = disk.0.recipient.delivery_image(given)?;
        check(&names.from, &disk.0.giver.place.new, None)?;
        match names.kind {
            Target::Player => {
                check(&names.to, getting, None)?;
            }
            Target::Letters => {
                // The old mailbox, if any, survives only until the recipient swap.
                let previous = (getting != primary.as_path()).then_some(primary.as_path());
                check_letter(&names.from, &names.to, getting, previous)?;
            }
        }
    }
    collection::settle(&mut disk, names.decided)
        .map(drop)
        .map_err(explain)
}
