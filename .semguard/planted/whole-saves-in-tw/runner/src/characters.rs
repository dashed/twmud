fn planted_bytes(mut at: Place, save: &[u8]) { let _ = at.install(save); } //~ whole-saves-in-tw
