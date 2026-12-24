//! What others hear of a spell.

use crate::skills::Skill;

/// Instead of what is on the left, whoever casts says what is on the right.
const SOUNDS: [(&str, &str); 50] = [
    (" ", " "),
    ("ar", "abra"),
    ("au", "kada"),
    ("bless", "fido"),
    ("blind", "nose"),
    ("bur", "mosa"),
    ("cu", "judi"),
    ("ca", "jedi"),
    ("de", "oculo"),
    ("en", "unso"),
    ("light", "dies"),
    ("lo", "hi"),
    ("mor", "zak"),
    ("move", "sido"),
    ("ness", "lacri"),
    ("ning", "illa"),
    ("per", "duda"),
    ("ra", "gru"),
    ("re", "candus"),
    ("son", "sabru"),
    ("se", "or"),
    ("tect", "infra"),
    ("tri", "cula"),
    ("ven", "nofo"),
    ("a", "a"),
    ("b", "b"),
    ("c", "q"),
    ("d", "e"),
    ("e", "z"),
    ("f", "y"),
    ("g", "o"),
    ("h", "p"),
    ("i", "u"),
    ("j", "y"),
    ("k", "t"),
    ("l", "r"),
    ("m", "w"),
    ("n", "i"),
    ("o", "a"),
    ("p", "s"),
    ("q", "d"),
    ("r", "f"),
    ("s", "g"),
    ("t", "h"),
    ("u", "j"),
    ("v", "z"),
    ("w", "x"),
    ("x", "n"),
    ("y", "l"),
    ("z", "k"),
];

impl Skill {
    /// The magic words of a spell, which hide its name from whoever is not of the same class:
    /// `say_spell` in spell_parser.c.
    ///
    /// The table is gone through from its first line to its last, and from there again until
    /// nothing is left. So the same letters can sound different: what comes of them depends on the
    /// line that the search has reached.
    pub fn magic_words(self) -> String {
        let mut words = String::new();
        let mut rest = self.terms().name;
        while !rest.is_empty() {
            for (letters, sound) in SOUNDS {
                if let Some(after) = rest.strip_prefix(letters) {
                    words.push_str(sound);
                    rest = after;
                }
            }
            // No spell has them. The server would never come to an end.
            rest = rest.trim_start_matches(|c: char| !c.is_ascii_lowercase() && c != ' ');
        }
        words
    }
}
