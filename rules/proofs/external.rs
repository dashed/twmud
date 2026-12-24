//! What Rust's own functions do, for small cases: see External.lean.

fn main() {
    std::panic::set_hook(Box::new(|_| ()));
    for length in 0..8 {
        for index in 0..length + 3 {
            let mut all: Vec<usize> = (0..length).collect();
            let gone = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| all.remove(index)));
            let what = match gone {
                Ok(value) => format!("{value} of {all:?}"),
                Err(_) => "a panic".into(),
            };
            println!("Vec::remove {length} {index}: {what}");
        }
    }
}
