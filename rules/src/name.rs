//! The canonical spelling used by saves, mail and their recovery.

const LETTERS: usize = 16;

/// One to sixteen lower-case ASCII letters. The unused bytes stay zero.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct FileName {
    letters: [u8; LETTERS],
    used: usize,
}

impl FileName {
    pub const LONGEST: usize = LETTERS;
    pub const MAIL_LENGTH: usize = Self::LONGEST + 12;

    pub fn of(spelling: &[u8]) -> Option<Self> {
        if spelling.is_empty() || spelling.len() > Self::LONGEST {
            return None;
        }
        let mut letters = [0; Self::LONGEST];
        let mut at = 0;
        while at < spelling.len() {
            let byte = spelling[at];
            letters[at] = match byte {
                b'A'..=b'Z' => byte + (b'a' - b'A'),
                b'a'..=b'z' => byte,
                _ => return None,
            };
            at += 1;
        }
        Some(Self {
            letters,
            used: spelling.len(),
        })
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.letters[..self.used]
    }

    pub fn letter(&self) -> &[u8] {
        &self.letters[..1]
    }

    pub fn mailbox<'a>(&self, path: &'a mut [u8; Self::MAIL_LENGTH]) -> &'a [u8] {
        let spelling = self.as_bytes();
        let end = 7 + spelling.len();
        path[..5].copy_from_slice(b"mail/");
        path[5..6].copy_from_slice(self.letter());
        path[6] = b'/';
        path[7..end].copy_from_slice(spelling);
        path[end..end + 5].copy_from_slice(b".mail");
        &path[..end + 5]
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    fn letter(byte: u8) -> bool {
        matches!(byte, b'A'..=b'Z' | b'a'..=b'z')
    }

    /// Every invalid spelling has an out-of-range length or at least one
    /// non-letter. Choose any such position. All other bytes are arbitrary.
    #[kani::proof]
    #[kani::unwind(18)]
    fn a_bad_spelling_gets_no_file() {
        let input: [u8; 17] = kani::any();
        let size = usize::from(kani::any::<u8>());
        let bad = usize::from(kani::any::<u8>() & 15);
        kani::assume(size <= 17);
        kani::assume(size == 0 || size == 17 || (bad < size && !letter(input[bad])));
        assert!(FileName::of(&input[..size]).is_none());
        kani::cover!(size == 0);
        kani::cover!(size == 17 && input == [b'A'; 17]);
        kani::cover!(size == 16 && bad == 15 && input[15] == 255 && input[..15] == [b'A'; 15]);
    }

    /// Every spelling of one to sixteen letters, before conversion to a string.
    #[kani::proof]
    #[kani::unwind(18)]
    fn every_good_name_is_lowercase() {
        let mut input: [u8; 16] = kani::any();
        let mut i = 0;
        while i < 16 {
            input[i] &= 127;
            kani::assume(letter(input[i]));
            i += 1;
        }
        let size = usize::from(kani::any::<u8>() & 15) + 1;
        let file = FileName::of(&input[..size]).unwrap();
        let spelling = file.as_bytes();
        assert_eq!(spelling.len(), size);
        let at = usize::from(kani::any::<u8>() & 15);
        if at < size {
            let saved = spelling[at];
            assert_eq!(saved, input[at] | 32);
            assert!(saved.is_ascii_lowercase());
        } else {
            assert_eq!(file.letters[at], 0);
        }
        kani::cover!(size == 1 && at == 15);
        kani::cover!(size == 16 && at == 15 && input[15] == b'Q');
        kani::cover!(size == 1 && input[0] == b'A');
        kani::cover!(size == 16 && input[15] == b'Z');
    }

    /// Every byte of the mailbox. Only UTF-8 conversion is left to the standard library.
    #[kani::proof]
    #[kani::unwind(18)]
    fn the_letters_and_their_folder() {
        let input: [u8; 16] = kani::any();
        let size = usize::from(kani::any::<u8>() & 15) + 1;
        let mut buffer = [0; FileName::MAIL_LENGTH];
        // The layout is independent of case and padding, even for arbitrary bytes.
        let file = FileName {
            letters: input,
            used: size,
        };
        let path = file.mailbox(&mut buffer);
        let used = path.len();
        assert_eq!(used, size + 12);
        assert_eq!(&path[..5], b"mail/");
        assert_eq!(path[5], input[0]);
        assert_eq!(path[6], b'/');
        assert_eq!(&path[7 + size..used], b".mail");
        let at = usize::from(kani::any::<u8>() & 15);
        kani::assume(at < size);
        assert_eq!(path[7 + at], input[at]);
        kani::cover!(size == 1 && input[0] == b'a');
        kani::cover!(size == 16 && input[0] != input[15] && at == 15);

        let name = FileName::of(b"QaZ").unwrap();
        assert_eq!(name.as_bytes(), b"qaz");
        assert_eq!(name.letter(), b"q");
        assert_eq!(name.mailbox(&mut buffer), b"mail/q/qaz.mail");
    }
}
