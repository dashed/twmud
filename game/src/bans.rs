//! From where nobody may come, or nobody new: the list of ban.c, and its file `ban.list`.

use crate::calendar::UnixTime;
use crate::commands::number;

/// `BANNED_SITE_LENGTH`
const LONGEST_SITE: usize = 50;
/// `MAX_NAME_LENGTH`
const LONGEST_NAME: usize = 15;

/// The newest first.
#[derive(Clone, Debug, Default)]
pub struct Bans(Vec<Ban>);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ban {
    /// A part of the names or the addresses that are meant.
    site: Vec<u8>,
    pub kind: Banned,
    /// 0 if nobody knows.
    pub since: UnixTime,
    /// The god who did it.
    by: Vec<u8>,
}

/// What a ban is for: `BAN_NEW` and those after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Banned {
    No,
    Newcomers,
    /// Whoever a god has let in may still play. The C++ server does not ask who that is.
    Select,
    Everybody,
}

impl Banned {
    /// `ban_types`
    pub fn name(self) -> &'static str {
        match self {
            Banned::No => "no",
            Banned::Newcomers => "new",
            Banned::Select => "select",
            Banned::Everybody => "all",
        }
    }

    /// The one with this name, but not `no`.
    pub fn called(name: &[u8]) -> Option<Banned> {
        let all = [Banned::Newcomers, Banned::Select, Banned::Everybody];
        all.into_iter().find(|kind| kind.name().as_bytes() == name)
    }
}

/// There is one for this site already.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IsBanned;

/// As much of it as the list has.
fn cut(text: &[u8], most: usize) -> &[u8] {
    text.get(..most).unwrap_or(text)
}

impl Ban {
    pub fn new(site: &[u8], kind: Banned, since: UnixTime, by: &[u8]) -> Ban {
        Ban {
            site: cut(site, LONGEST_SITE).to_vec(),
            kind,
            since,
            by: cut(by, LONGEST_NAME).to_vec(),
        }
    }

    pub fn site(&self) -> &[u8] {
        &self.site
    }

    pub fn by(&self) -> &[u8] {
        &self.by
    }

    fn is_for(&self, site: &[u8]) -> bool {
        self.site.eq_ignore_ascii_case(cut(site, LONGEST_SITE))
    }
}

impl Bans {
    /// `load_banned`: the kind, the site, when it was, and by whom, up to what is none.
    pub fn read(file: &[u8]) -> Bans {
        let words = file.split(u8::is_ascii_whitespace);
        let words: Vec<&[u8]> = words.filter(|word| !word.is_empty()).collect();
        let bans = words
            .as_chunks()
            .0
            .iter()
            .map_while(|[kind, site, since, by]| {
                let kind = Banned::called(kind).unwrap_or(Banned::No);
                let since = UnixTime(number(since)?.into());
                Some(Ban::new(site, kind, since, by))
            });
        let mut bans: Vec<Ban> = bans.collect();
        bans.reverse();
        Bans(bans)
    }

    /// `write_ban_list`
    pub fn write(&self) -> Vec<u8> {
        let mut file = Vec::new();
        for ban in self.0.iter().rev() {
            file.extend(ban.kind.name().bytes());
            file.push(b' ');
            file.extend(&ban.site);
            file.extend(format!(" {} ", ban.since.0).bytes());
            file.extend(&ban.by);
            file.push(b'\n');
        }
        file
    }

    pub fn all(&self) -> &[Ban] {
        &self.0
    }

    /// The worst that there is for a part of this host's name: `isbanned`.
    pub fn of(&self, host: &[u8]) -> Banned {
        let host = host.to_ascii_lowercase();
        let meant = |site: &[u8]| host.windows(site.len()).any(|part| part == site);
        let bans = self.0.iter().filter(|ban| meant(&ban.site));
        bans.map(|ban| ban.kind).max().unwrap_or(Banned::No)
    }

    pub fn add(&mut self, ban: Ban) -> Result<(), IsBanned> {
        if self.0.iter().any(|one| one.is_for(&ban.site)) {
            return Err(IsBanned);
        }
        self.0.insert(0, ban);
        Ok(())
    }

    pub fn remove(&mut self, site: &[u8]) -> Option<Ban> {
        let place = self.0.iter().position(|one| one.is_for(site))?;
        Some(self.0.remove(place))
    }
}
