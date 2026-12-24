//! What Rust's own functions do, for small cases: see External.lean.

/// A number whose copy is one more, and that cannot be copied when it is 5.
struct More(u32);

impl Clone for More {
    fn clone(&self) -> Self {
        assert_ne!(self.0, 5);
        Self(self.0 + 1)
    }
}

/// An option as Lean writes it.
fn said(option: Option<u32>) -> String {
    option.map_or("none".into(), |x| format!("some {x}"))
}

fn main() {
    std::panic::set_hook(Box::new(|_| ()));
    println!("Vec::default of numbers: {:?}", Vec::<u32>::default());
    println!("Vec::default of texts: {:?}", Vec::<String>::default());
    println!(
        "Option::default of a number: {}",
        said(Option::<u32>::default())
    );
    println!(
        "Option::default of a text: {}",
        Option::<String>::default().map_or("none".into(), |x| format!("some {x:?}"))
    );
    for x in std::iter::once(None).chain((0..8).map(Some)) {
        let copy = std::panic::catch_unwind(|| x.map(More).clone().map(|copy| copy.0));
        println!(
            "Option::clone of {}: {}",
            said(x),
            copy.map_or("a panic".into(), said)
        );
    }
}
