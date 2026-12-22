//! An independent codec for version 33 player saves, written from `write_player`,
//! `putobject` and `putaliases` in src/db.player.c and sharing no code with `tw::saves`.
//!
//! `tw::saves::check` only walks a file. This module also keeps every value, so a test can
//! build a save the server has never seen and compare what the server writes back.
//!
//! Every value is synthetic: nothing here is read from the repository's `lib/players.d`.

use ephyra::{BoxGen, GenExt, Source, gens};

pub const MAGIC: i32 = 0x1bad_c0de;
pub const VERSION: i32 = 33;
pub const MAX_CLASS: usize = 16;
pub const TALKS: usize = 21; // MAX_TONGUE + 1
pub const OBJ_AFFECTS: usize = 5;
pub const MAX_SKILLS: usize = 490;
pub const MAX_ALIASES: usize = 20;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Affect {
    pub kind: i16,
    pub duration: i16,
    pub modifier: i32,
    pub location: u8,
    pub bitvector: i32,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Object {
    pub vnum: i16,
    pub type_flag: u8,
    pub wear_flags: i32,
    pub value: [i32; 4],
    pub extra_flags: i32,
    pub weight: i32,
    pub timer: i32,
    pub cost_per_day: i32,
    pub level: i32,
    pub durability: i32,
    pub encumbrance: i32,
    pub no_loot: i32,
    pub name: Vec<u8>,
    pub short: Vec<u8>,
    pub description: Vec<u8>,
    pub action: Vec<u8>,
    pub position: i16,
    pub owner: i16,
    pub ident: i16,
    pub affects: [(i16, i32); OBJ_AFFECTS],
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Points {
    pub mana: i16,
    pub max_mana: i16,
    pub hit: i32,
    pub max_hit: i32,
    pub moves: i16,
    pub max_move: i16,
    pub armor: i16,
    pub gold: i32,
    pub bank: i32,
    pub exp: i32,
    pub hitroll: i16,
    pub damroll: i16,
    pub bhsize: i32,
    pub bhnum: i32,
    pub hero: i32,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Save {
    pub talks: Vec<u8>,
    pub rent_cost: i32,
    pub name: Vec<u8>,
    pub short_descr: Vec<u8>,
    pub description: Vec<u8>,
    pub title: Vec<u8>,
    pub password: Vec<u8>,
    pub birth: i32,
    pub played: i32,
    pub logon: i32,
    pub home: i32,
    pub in_room: i32,
    pub weight: u8,
    pub height: u8,
    pub sex: u8,
    pub class: i16,
    pub level: [u8; MAX_CLASS],
    pub max_level: [u8; MAX_CLASS],
    pub race: i16,
    pub abilities: [u8; 7],
    pub points: Points,
    pub alignment: i32,
    pub practices: u8,
    pub flags: i32,
    pub invis_level: u8,
    pub trust: u8,
    pub skills: Vec<(u8, u8)>,
    pub saving_throws: [i16; 5],
    pub conditions: [u8; 3],
    pub affects: Vec<Affect>,
    pub pmask: u8,
    pub poofin: Vec<u8>,
    pub poofout: Vec<u8>,
    pub delete_flag: i16,
    pub prompt: Vec<u8>,
    pub guild: u8,
    pub guild_level: u8,
    pub channels: i32,
    pub hostname: Vec<u8>,
    pub reserve: Option<(u8, u8, i32)>,
    pub wimpy: i16,
    pub mother: u8,
    pub father: u8,
    pub upbringing: i32,
    pub ages: [u8; 3],
    pub guild_info: [i32; 3],
    pub god_info: [i32; 2],
    pub log_flags: i32,
    pub pkill: [i32; 3],
    pub hpsystem: i32,
    pub drop_count: i16,
    pub objects: Vec<Object>,
    pub aliases: Vec<(Vec<u8>, Vec<u8>)>,
}

/// Where each field of an encoded save lies, so a test can corrupt exactly one.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub name: &'static str,
    pub start: usize,
    pub len: usize,
    /// How the reader uses the value: a value, a length or count, or a header offset.
    pub role: Role,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Value,
    /// Decides how many bytes follow, so a wrong value moves everything after it.
    Length,
    Header,
}

#[derive(Default)]
struct Out {
    bytes: Vec<u8>,
    fields: Vec<Field>,
}

impl Out {
    fn put(&mut self, name: &'static str, role: Role, raw: &[u8]) {
        self.fields.push(Field {
            name,
            start: self.bytes.len(),
            len: raw.len(),
            role,
        });
        self.bytes.extend_from_slice(raw);
    }
    fn b(&mut self, name: &'static str, v: u8) {
        self.put(name, Role::Value, &[v]);
    }
    fn w(&mut self, name: &'static str, v: i16) {
        self.put(name, Role::Value, &v.to_le_bytes());
    }
    fn d(&mut self, name: &'static str, v: i32) {
        self.put(name, Role::Value, &v.to_le_bytes());
    }
    /// `putstring`: one length byte.
    fn s(&mut self, name: &'static str, v: &[u8]) {
        let len = u8::try_from(v.len()).expect("putstring takes at most 255 bytes");
        self.put(name, Role::Length, &[len]);
        self.put(name, Role::Value, v);
    }
    /// `putsstring`: a length byte, or 255 and a 16-bit length.
    fn ss(&mut self, name: &'static str, v: &[u8]) {
        if v.len() >= 255 {
            let len = u16::try_from(v.len()).expect("putsstring takes at most 65535 bytes");
            self.put(name, Role::Length, &[255]);
            self.put(name, Role::Length, &len.to_le_bytes());
        } else {
            self.put(name, Role::Length, &[v.len() as u8]);
        }
        self.put(name, Role::Value, v);
    }
}

impl Save {
    pub fn encode(&self) -> Vec<u8> {
        self.encode_with_fields().0
    }

    pub fn encode_with_fields(&self) -> (Vec<u8>, Vec<Field>) {
        let mut o = Out::default();
        for (name, v) in [
            ("magic", MAGIC),
            ("version", VERSION),
            ("player_at", 0),
            ("objects_at", 0),
            ("aliases_at", 0),
        ] {
            o.put(name, Role::Header, &v.to_le_bytes());
        }
        let player_at = o.bytes.len();
        self.encode_player(&mut o);
        let objects_at = o.bytes.len();
        o.put(
            "object count",
            Role::Length,
            &(self.objects.len() as i16).to_le_bytes(),
        );
        for object in &self.objects {
            object.encode(&mut o);
        }
        let aliases_at = o.bytes.len();
        o.put("alias count", Role::Length, &[self.aliases.len() as u8]);
        for (pattern, alias) in &self.aliases {
            o.s("alias pattern", pattern);
            o.s("alias text", alias);
        }
        for (at, v) in [(8, player_at), (12, objects_at), (16, aliases_at)] {
            o.bytes[at..at + 4].copy_from_slice(&(v as i32).to_le_bytes());
        }
        (o.bytes, o.fields)
    }

    fn encode_player(&self, o: &mut Out) {
        o.put(
            "tongue count",
            Role::Length,
            &(self.talks.len() as i32).to_le_bytes(),
        );
        o.put("talks", Role::Value, &self.talks);
        o.d("rent_cost", self.rent_cost);
        o.ss("name", &self.name);
        o.ss("short_descr", &self.short_descr);
        o.ss("description", &self.description);
        o.ss("title", &self.title);
        o.s("password", &self.password);
        o.d("birth", self.birth);
        o.d("played", self.played);
        o.d("logon", self.logon);
        o.d("home", self.home);
        o.d("in_room", self.in_room);
        o.b("weight", self.weight);
        o.b("height", self.height);
        o.b("sex", self.sex);
        o.w("class", self.class);
        o.put("level", Role::Value, &self.level);
        o.put("max_level", Role::Value, &self.max_level);
        o.w("race", self.race);
        o.put("abilities", Role::Value, &self.abilities);
        let p = &self.points;
        o.w("mana", p.mana);
        o.w("max_mana", p.max_mana);
        o.d("hit", p.hit);
        o.d("max_hit", p.max_hit);
        o.w("move", p.moves);
        o.w("max_move", p.max_move);
        o.w("armor", p.armor);
        o.d("gold", p.gold);
        o.d("bank", p.bank);
        o.d("exp", p.exp);
        o.w("hitroll", p.hitroll);
        o.w("damroll", p.damroll);
        o.d("bhsize", p.bhsize);
        o.d("bhnum", p.bhnum);
        o.d("hero", p.hero);
        o.d("alignment", self.alignment);
        o.b("practices", self.practices);
        o.d("flags", self.flags);
        o.b("invis_level", self.invis_level);
        o.b("trust", self.trust);
        o.put(
            "skill count",
            Role::Length,
            &(self.skills.len() as i16).to_le_bytes(),
        );
        for &(learned, recognise) in &self.skills {
            o.put("skill", Role::Value, &[learned, recognise]);
        }
        for v in self.saving_throws {
            o.w("saving_throw", v);
        }
        o.put("conditions", Role::Value, &self.conditions);
        for a in &self.affects {
            o.put("affect marker", Role::Length, &[1]);
            o.w("affect type", a.kind);
            o.w("affect duration", a.duration);
            o.d("affect modifier", a.modifier);
            o.b("affect location", a.location);
            o.d("affect bitvector", a.bitvector);
        }
        o.put("affect end", Role::Length, &[0]);
        o.b("pmask", self.pmask);
        o.s("poofin", &self.poofin);
        o.s("poofout", &self.poofout);
        o.w("delete_flag", self.delete_flag);
        o.s("prompt", &self.prompt);
        o.b("guild", self.guild);
        o.b("guild_level", self.guild_level);
        o.d("channels", self.channels);
        o.s("hostname", &self.hostname);
        match self.reserve {
            None => o.put("reserve marker", Role::Length, &[0]),
            Some((class, level, exp)) => {
                o.put("reserve marker", Role::Length, &[1]);
                o.b("reserve class", class);
                o.b("reserve level", level);
                o.d("reserve exp", exp);
            }
        }
        o.w("wimpy", self.wimpy);
        o.b("mother", self.mother);
        o.b("father", self.father);
        o.d("upbringing", self.upbringing);
        o.put("ages", Role::Value, &self.ages);
        for v in self.guild_info {
            o.d("guild_info", v);
        }
        for v in self.god_info {
            o.d("god_info", v);
        }
        o.d("log_flags", self.log_flags);
        for v in self.pkill {
            o.d("pkill", v);
        }
        o.d("hpsystem", self.hpsystem);
        o.w("drop_count", self.drop_count);
    }

    /// Decode a save, or say which field could not be read. Lengths are trusted only as far
    /// as the bytes go.
    pub fn decode(bytes: &[u8]) -> Result<Save, String> {
        let mut r = In { bytes, at: 0 };
        let header: Vec<i32> = (0..5).map(|_| r.d("header")).collect::<Result<_, _>>()?;
        if header[0] != MAGIC || header[1] != VERSION {
            return Err("not a version 33 save".into());
        }
        let at = |i: usize| usize::try_from(header[i]).map_err(|_| "negative offset".to_owned());
        r.at = at(2)?;
        let mut save = r.player()?;
        if r.at != at(3)? {
            return Err(format!(
                "player section ends at {}, not {}",
                r.at, header[3]
            ));
        }
        // The server reads a negative count as none, but `putobjects` cannot write one.
        let count = r.w("object count")?;
        if count < 0 {
            return Err(format!("object count {count}"));
        }
        for _ in 0..count {
            save.objects.push(r.object()?);
        }
        if r.at != at(4)? {
            return Err(format!("objects end at {}, not {}", r.at, header[4]));
        }
        for _ in 0..r.b("alias count")? {
            save.aliases
                .push((r.s("alias pattern")?, r.s("alias text")?));
        }
        if r.at != bytes.len() {
            return Err(format!("{} trailing bytes", bytes.len() - r.at));
        }
        Ok(save)
    }
}

impl Object {
    fn encode(&self, o: &mut Out) {
        o.w("object vnum", self.vnum);
        o.b("object type", self.type_flag);
        o.d("object wear_flags", self.wear_flags);
        for v in self.value {
            o.d("object value", v);
        }
        o.d("object extra_flags", self.extra_flags);
        o.d("object weight", self.weight);
        o.d("object timer", self.timer);
        o.d("object cost", self.cost_per_day);
        o.d("object level", self.level);
        o.d("object durability", self.durability);
        o.d("object encumbrance", self.encumbrance);
        o.d("object no_loot", self.no_loot);
        o.ss("object name", &self.name);
        o.ss("object short", &self.short);
        o.ss("object description", &self.description);
        o.ss("object action", &self.action);
        o.w("object position", self.position);
        o.w("object owner", self.owner);
        o.w("object ident", self.ident);
        for (location, modifier) in self.affects {
            o.w("object affect location", location);
            o.d("object affect modifier", modifier);
        }
    }
}

struct In<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl In<'_> {
    fn raw(&mut self, what: &str, n: usize) -> Result<Vec<u8>, String> {
        let end = self.at.checked_add(n).filter(|&e| e <= self.bytes.len());
        let end = end.ok_or_else(|| format!("{what} runs past the end"))?;
        let raw = self.bytes[self.at..end].to_vec();
        self.at = end;
        Ok(raw)
    }
    fn array<const N: usize>(&mut self, what: &str) -> Result<[u8; N], String> {
        Ok(self.raw(what, N)?.try_into().expect("N bytes"))
    }
    fn b(&mut self, what: &str) -> Result<u8, String> {
        Ok(self.array::<1>(what)?[0])
    }
    fn w(&mut self, what: &str) -> Result<i16, String> {
        Ok(i16::from_le_bytes(self.array(what)?))
    }
    fn d(&mut self, what: &str) -> Result<i32, String> {
        Ok(i32::from_le_bytes(self.array(what)?))
    }
    fn s(&mut self, what: &str) -> Result<Vec<u8>, String> {
        let len = self.b(what)?;
        self.raw(what, len.into())
    }
    fn ss(&mut self, what: &str) -> Result<Vec<u8>, String> {
        let len = match self.b(what)? {
            255 => usize::from(self.w(what)? as u16),
            len => len.into(),
        };
        self.raw(what, len)
    }

    fn player(&mut self) -> Result<Save, String> {
        let mut s = Save::default();
        let tongues = usize::try_from(self.d("tongue count")?).map_err(|_| "tongue count")?;
        s.talks = self.raw("talks", tongues)?;
        s.rent_cost = self.d("rent_cost")?;
        s.name = self.ss("name")?;
        s.short_descr = self.ss("short_descr")?;
        s.description = self.ss("description")?;
        s.title = self.ss("title")?;
        s.password = self.s("password")?;
        s.birth = self.d("birth")?;
        s.played = self.d("played")?;
        s.logon = self.d("logon")?;
        s.home = self.d("home")?;
        s.in_room = self.d("in_room")?;
        s.weight = self.b("weight")?;
        s.height = self.b("height")?;
        s.sex = self.b("sex")?;
        s.class = self.w("class")?;
        s.level = self.array("level")?;
        s.max_level = self.array("max_level")?;
        s.race = self.w("race")?;
        s.abilities = self.array("abilities")?;
        s.points = Points {
            mana: self.w("mana")?,
            max_mana: self.w("max_mana")?,
            hit: self.d("hit")?,
            max_hit: self.d("max_hit")?,
            moves: self.w("move")?,
            max_move: self.w("max_move")?,
            armor: self.w("armor")?,
            gold: self.d("gold")?,
            bank: self.d("bank")?,
            exp: self.d("exp")?,
            hitroll: self.w("hitroll")?,
            damroll: self.w("damroll")?,
            bhsize: self.d("bhsize")?,
            bhnum: self.d("bhnum")?,
            hero: self.d("hero")?,
        };
        s.alignment = self.d("alignment")?;
        s.practices = self.b("practices")?;
        s.flags = self.d("flags")?;
        s.invis_level = self.b("invis_level")?;
        s.trust = self.b("trust")?;
        for _ in 0..self.w("skill count")? as u16 {
            s.skills.push((self.b("skill")?, self.b("skill")?));
        }
        for v in &mut s.saving_throws {
            *v = self.w("saving_throw")?;
        }
        s.conditions = self.array("conditions")?;
        while self.b("affect marker")? != 0 {
            s.affects.push(Affect {
                kind: self.w("affect type")?,
                duration: self.w("affect duration")?,
                modifier: self.d("affect modifier")?,
                location: self.b("affect location")?,
                bitvector: self.d("affect bitvector")?,
            });
        }
        s.pmask = self.b("pmask")?;
        s.poofin = self.s("poofin")?;
        s.poofout = self.s("poofout")?;
        s.delete_flag = self.w("delete_flag")?;
        s.prompt = self.s("prompt")?;
        s.guild = self.b("guild")?;
        s.guild_level = self.b("guild_level")?;
        s.channels = self.d("channels")?;
        s.hostname = self.s("hostname")?;
        if self.b("reserve marker")? != 0 {
            s.reserve = Some((
                self.b("reserve class")?,
                self.b("reserve level")?,
                self.d("reserve exp")?,
            ));
        }
        s.wimpy = self.w("wimpy")?;
        s.mother = self.b("mother")?;
        s.father = self.b("father")?;
        s.upbringing = self.d("upbringing")?;
        s.ages = self.array("ages")?;
        for v in &mut s.guild_info {
            *v = self.d("guild_info")?;
        }
        for v in &mut s.god_info {
            *v = self.d("god_info")?;
        }
        s.log_flags = self.d("log_flags")?;
        for v in &mut s.pkill {
            *v = self.d("pkill")?;
        }
        s.hpsystem = self.d("hpsystem")?;
        s.drop_count = self.w("drop_count")?;
        Ok(s)
    }

    fn object(&mut self) -> Result<Object, String> {
        let mut o = Object {
            vnum: self.w("object vnum")?,
            type_flag: self.b("object type")?,
            wear_flags: self.d("object wear_flags")?,
            ..Object::default()
        };
        for v in &mut o.value {
            *v = self.d("object value")?;
        }
        o.extra_flags = self.d("object extra_flags")?;
        o.weight = self.d("object weight")?;
        o.timer = self.d("object timer")?;
        o.cost_per_day = self.d("object cost")?;
        o.level = self.d("object level")?;
        o.durability = self.d("object durability")?;
        o.encumbrance = self.d("object encumbrance")?;
        o.no_loot = self.d("object no_loot")?;
        o.name = self.ss("object name")?;
        o.short = self.ss("object short")?;
        o.description = self.ss("object description")?;
        o.action = self.ss("object action")?;
        o.position = self.w("object position")?;
        o.owner = self.w("object owner")?;
        o.ident = self.w("object ident")?;
        for a in &mut o.affects {
            *a = (
                self.w("object affect location")?,
                self.d("object affect modifier")?,
            );
        }
        Ok(o)
    }
}

fn text(g: &mut Source, max: usize) -> Vec<u8> {
    // Lengths around the one-byte limit of putsstring matter more than the text does.
    let len = match g.int(0u8..=9) {
        0 => 0,
        1 => g.int(253usize..=257).min(max),
        2 => max,
        _ => g.int(0..=max.min(40)),
    };
    (0..len)
        .map(|_| {
            if g.bool_with(0.95) {
                g.int(b' '..=b'~')
            } else {
                g.int(1u8..=255)
            }
        })
        .collect()
}

/// `i32`s with the ends of the range and both signs well represented.
fn dword(g: &mut Source) -> i32 {
    match g.int(0u8..=7) {
        0 => 0,
        1 => -1,
        2 => i32::MIN,
        3 => i32::MAX,
        4 => g.int(-1000..=1000),
        _ => g.int(i32::MIN..=i32::MAX),
    }
}

fn word(g: &mut Source) -> i16 {
    match g.int(0u8..=5) {
        0 => 0,
        1 => i16::MIN,
        2 => i16::MAX,
        _ => g.int(i16::MIN..=i16::MAX),
    }
}

/// Any save the format can hold, whether or not the game would call its values sensible:
/// lengths within what `putstring` and `putsstring` can write, everything else free.
pub fn any_save(g: &mut Source) -> Save {
    let mut s = Save {
        talks: (0..TALKS).map(|_| g.int(0u8..=1)).collect(),
        rent_cost: dword(g),
        name: text(g, 20),
        short_descr: text(g, 40),
        description: text(g, 600),
        title: text(g, 300),
        password: text(g, 13),
        birth: dword(g),
        played: dword(g),
        logon: dword(g),
        home: dword(g),
        in_room: dword(g),
        weight: g.int(0u8..=255),
        height: g.int(0u8..=255),
        sex: g.int(0u8..=2),
        class: word(g),
        race: word(g),
        alignment: dword(g),
        practices: g.int(0u8..=255),
        flags: dword(g),
        invis_level: g.int(0u8..=255),
        trust: g.int(0u8..=9),
        pmask: g.int(0u8..=255),
        poofin: text(g, 150),
        poofout: text(g, 150),
        delete_flag: word(g),
        prompt: text(g, 128),
        guild: g.int(0u8..=255),
        guild_level: g.int(0u8..=255),
        channels: dword(g),
        hostname: text(g, 65),
        wimpy: word(g),
        mother: g.int(0u8..=255),
        father: g.int(0u8..=255),
        upbringing: dword(g),
        log_flags: dword(g),
        hpsystem: dword(g),
        drop_count: word(g),
        points: Points {
            mana: word(g),
            max_mana: word(g),
            hit: dword(g),
            max_hit: dword(g),
            moves: word(g),
            max_move: word(g),
            armor: word(g),
            gold: dword(g),
            bank: dword(g),
            exp: dword(g),
            hitroll: word(g),
            damroll: word(g),
            bhsize: dword(g),
            bhnum: dword(g),
            hero: dword(g),
        },
        ..Save::default()
    };
    for v in s
        .level
        .iter_mut()
        .chain(&mut s.max_level)
        .chain(&mut s.abilities)
    {
        *v = g.int(0u8..=255);
    }
    let skills = if g.int(0u8..=19) == 0 {
        MAX_SKILLS
    } else {
        g.int(0usize..=6)
    };
    s.skills = (0..skills)
        .map(|_| (g.int(0u8..=255), g.int(0u8..=255)))
        .collect();
    s.saving_throws = std::array::from_fn(|_| word(g));
    s.conditions = std::array::from_fn(|_| g.int(0u8..=255));
    s.affects = (0..g.int(0usize..=4))
        .map(|_| Affect {
            kind: word(g),
            duration: word(g),
            modifier: dword(g),
            location: g.int(0u8..=255),
            bitvector: dword(g),
        })
        .collect();
    s.reserve = g
        .bool()
        .then(|| (g.int(0u8..=255), g.int(0u8..=255), dword(g)));
    s.ages = std::array::from_fn(|_| g.int(0u8..=255));
    s.guild_info = std::array::from_fn(|_| dword(g));
    s.god_info = std::array::from_fn(|_| dword(g));
    s.pkill = std::array::from_fn(|_| dword(g));
    s.objects = (0..g.int(0usize..=6)).map(|_| any_object(g)).collect();
    s.aliases = (0..g.int(0..=MAX_ALIASES))
        .map(|_| (text(g, 20), text(g, 128)))
        .collect();
    s
}

fn any_object(g: &mut Source) -> Object {
    Object {
        vnum: word(g),
        type_flag: g.int(0u8..=255),
        wear_flags: dword(g),
        value: std::array::from_fn(|_| dword(g)),
        extra_flags: dword(g),
        weight: dword(g),
        timer: dword(g),
        cost_per_day: dword(g),
        level: dword(g),
        durability: dword(g),
        encumbrance: dword(g),
        no_loot: dword(g),
        name: text(g, 128),
        short: text(g, 256),
        description: text(g, 300),
        action: text(g, 300),
        position: word(g),
        owner: word(g),
        ident: word(g),
        affects: std::array::from_fn(|_| (word(g), dword(g))),
    }
}

/// The rough size of a save, which every shrink step must reduce.
pub fn size(s: &Save) -> u64 {
    let texts = [
        &s.name,
        &s.short_descr,
        &s.description,
        &s.title,
        &s.password,
        &s.poofin,
        &s.poofout,
        &s.prompt,
        &s.hostname,
    ];
    let mut n: usize = texts.iter().map(|t| t.len()).sum();
    n += s.skills.len() + 10 * s.affects.len() + usize::from(s.reserve.is_some());
    n += s
        .objects
        .iter()
        .map(|o| 20 + o.name.len() + o.short.len() + o.description.len() + o.action.len())
        .sum::<usize>();
    n += s
        .aliases
        .iter()
        .map(|(p, a)| 2 + p.len() + a.len())
        .sum::<usize>();
    n as u64
}

/// Drop whole lists and strings, then halve them, then drop single elements.
#[ephyra::shrinker]
pub fn shrink_save(s: &Save) -> Vec<Save> {
    let mut out = Vec::new();
    if !s.objects.is_empty() {
        out.push(Save {
            objects: Vec::new(),
            ..s.clone()
        });
        for i in 0..s.objects.len() {
            let mut objects = s.objects.clone();
            objects.remove(i);
            out.push(Save {
                objects,
                ..s.clone()
            });
        }
    }
    if !s.aliases.is_empty() {
        out.push(Save {
            aliases: Vec::new(),
            ..s.clone()
        });
        for i in 0..s.aliases.len() {
            let mut aliases = s.aliases.clone();
            aliases.remove(i);
            out.push(Save {
                aliases,
                ..s.clone()
            });
        }
    }
    if !s.affects.is_empty() {
        out.push(Save {
            affects: s.affects[1..].to_vec(),
            ..s.clone()
        });
    }
    if !s.skills.is_empty() {
        out.push(Save {
            skills: s.skills[..s.skills.len() / 2].to_vec(),
            ..s.clone()
        });
    }
    if s.reserve.is_some() {
        out.push(Save {
            reserve: None,
            ..s.clone()
        });
    }
    if !s.description.is_empty() {
        out.push(Save {
            description: s.description[..s.description.len() / 2].to_vec(),
            ..s.clone()
        });
    }
    if !s.title.is_empty() {
        out.push(Save {
            title: s.title[..s.title.len() / 2].to_vec(),
            ..s.clone()
        });
    }
    if !s.poofin.is_empty() {
        out.push(Save {
            poofin: Vec::new(),
            ..s.clone()
        });
    }
    if !s.poofout.is_empty() {
        out.push(Save {
            poofout: Vec::new(),
            ..s.clone()
        });
    }
    if !s.prompt.is_empty() {
        out.push(Save {
            prompt: Vec::new(),
            ..s.clone()
        });
    }
    if !s.hostname.is_empty() {
        out.push(Save {
            hostname: Vec::new(),
            ..s.clone()
        });
    }
    out
}

pub fn saves() -> BoxGen<Save> {
    any_save.with_shrink(shrink_save).boxed()
}

/// Lengths that fit the format; what `any_save` promises and its shrinker must keep.
pub fn encodable(s: &Save) -> bool {
    let short = |t: &Vec<u8>| t.len() <= 255;
    s.talks.len() == TALKS
        && [&s.password, &s.poofin, &s.poofout, &s.prompt, &s.hostname]
            .into_iter()
            .all(short)
        && s.skills.len() <= MAX_SKILLS
        && s.aliases.len() <= MAX_ALIASES
        && s.aliases.iter().all(|(p, a)| short(p) && short(a))
}

/// Which byte positions to cut a file at: every boundary near a field, and some at random.
pub fn cuts(len: usize) -> BoxGen<usize> {
    gens::int(0..=len.saturating_sub(1)).boxed()
}

impl Save {
    /// Every field in the file with its raw bytes, repeated ones numbered: "object value#2".
    /// The fields cover the whole file, so nothing can differ without a name.
    pub fn named_values(&self) -> std::collections::BTreeMap<String, Vec<u8>> {
        let (bytes, fields) = self.encode_with_fields();
        let mut seen = std::collections::BTreeMap::<&str, usize>::new();
        let mut out = std::collections::BTreeMap::new();
        for f in fields
            .iter()
            .filter(|f| f.role != Role::Header && f.len > 0)
        {
            let n = seen.entry(f.name).or_default();
            out.insert(
                format!("{}#{n}", f.name),
                bytes[f.start..f.start + f.len].to_vec(),
            );
            *n += 1;
        }
        out
    }

    /// The fields that differ, as (name, value here, value there).
    pub fn differences(&self, other: &Save) -> Vec<(String, Vec<u8>, Vec<u8>)> {
        let (a, b) = (self.named_values(), other.named_values());
        let names: std::collections::BTreeSet<_> = a.keys().chain(b.keys()).cloned().collect();
        names
            .into_iter()
            .filter(|n| a.get(n) != b.get(n))
            .map(|n| {
                let value = |m: &std::collections::BTreeMap<_, Vec<u8>>| {
                    m.get(&n).cloned().unwrap_or_default()
                };
                let (x, y) = (value(&a), value(&b));
                (n, x, y)
            })
            .collect()
    }
}

/// Items without their place in the file: each with what it contains, in a fixed order.
/// Loading puts every item in front of the ones before it, so the order in the file turns
/// round on each login, and the identity numbers with it.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub object: Object,
    pub contents: Vec<Item>,
}

impl Save {
    /// The items as a tree, or an error when an item names a container that is not there.
    pub fn items(&self) -> Result<Vec<Item>, String> {
        fn inside(owner: i16, objects: &[Object], used: &mut usize) -> Vec<Item> {
            let mut items: Vec<Item> = Vec::new();
            for o in objects.iter().filter(|o| o.owner == owner) {
                *used += 1;
                items.push(Item {
                    contents: if o.ident > owner {
                        inside(o.ident, objects, used)
                    } else {
                        Vec::new()
                    },
                    object: Object {
                        ident: 0,
                        owner: 0,
                        ..o.clone()
                    },
                });
            }
            items.sort_by_key(|item| format!("{item:?}"));
            items
        }
        let mut used = 0;
        let items = inside(0, &self.objects, &mut used);
        if used != self.objects.len() {
            return Err(format!(
                "{used} of {} items can be reached",
                self.objects.len()
            ));
        }
        Ok(items)
    }
}
