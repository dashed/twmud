fn planted_forgets(typed: Vec<u8>) { std::mem::forget(typed); } //~ typed-is-not-ours
