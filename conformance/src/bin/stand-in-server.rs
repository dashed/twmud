//! Takes the place of the game server under a real `tw serve`, and ends, hangs or grows when
//! `supervisor-driver` tells it to. It takes the server's command line.
//!
//! In `DIR/logs/stand-in/`, a file named after its process ID says what it is doing, as
//! `RUN START STATE`, where RUN is `STAND_IN_RUN` from its environment. It obeys one word at a
//! time from `PID.do`, and exits when a file named `quit` appears, even when it is ignoring
//! SIGTERM.

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::exit;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::sleep;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

static TERMINATED: AtomicBool = AtomicBool::new(false);

extern "C" fn on_term(_: libc::c_int) {
    TERMINATED.store(true, Ordering::Relaxed);
}

fn main() {
    // SAFETY: the handler only stores to an atomic.
    unsafe {
        let handler = on_term as extern "C" fn(libc::c_int);
        libc::signal(libc::SIGTERM, handler as libc::sighandler_t);
    }
    let args: Vec<String> = std::env::args().collect();
    let lib = args
        .iter()
        .skip_while(|a| *a != "-d")
        .nth(1)
        .expect("-d LIB");
    let control = PathBuf::from(lib).with_file_name("logs").join("stand-in");
    let pid = std::process::id();
    // Not its parent's pid: that `tw` may be dead already.
    let run = std::env::var("STAND_IN_RUN").expect("STAND_IN_RUN");
    let start = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let say = |state: &str| {
        let new = control.join(format!("{pid}.new"));
        fs::write(&new, format!("{run} {start} {state}")).expect("write the state");
        fs::rename(new, control.join(pid.to_string())).expect("write the state");
    };
    let end = |state: &str, code| -> ! {
        say(&format!("Ended {state}"));
        exit(code)
    };

    // Compare the first save with an interruption beside a committed save.
    // Observe the next child's first view, before it can take any orders.
    const PLAYER: &str = "propwake";
    const KEPT: &str = "propkept";
    let save = |name: &str| machine::install::Place::of_player(std::path::Path::new(lib), name);
    let expected = control.join("interrupted");
    let committed = control.join("committed");
    if expected.try_exists().unwrap() {
        let file = save(PLAYER);
        let last = save(KEPT);
        if file.new.try_exists().unwrap()
            || fs::read(file.name).ok() != Some(fs::read(&expected).unwrap())
            || last.new.try_exists().unwrap()
            || fs::read(last.name).ok() != Some(fs::read(&committed).unwrap())
        {
            end("Refused", 0);
        }
        fs::rename(&expected, control.join("restored")).unwrap();
    }
    say("Booting");
    let orders = control.join(format!("{pid}.do"));
    let mut stuck = false;
    let mut ballast = Vec::new();
    loop {
        if !control.is_dir() || control.join("quit").exists() {
            exit(1);
        }
        // Before the game loop, the real server also notes a SIGTERM, and stops after booting.
        if TERMINATED.load(Ordering::Relaxed) && !stuck {
            end("Saved", 0);
        }
        if let Ok(order) = fs::read_to_string(&orders) {
            let _ = fs::remove_file(&orders);
            match order.as_str() {
                "ready" => {
                    println!("Entering game loop.");
                    std::io::stdout().flush().unwrap();
                    say("Up");
                }
                "crash" => end("Crashed", 1),
                "leave_tmp" => {
                    let bytes = conformance::playable::plain_character(PLAYER).encode();
                    let file = save(PLAYER);
                    assert!(!file.name.try_exists().unwrap());
                    fs::write(&expected, &bytes).unwrap();
                    fs::write(file.new, &bytes).unwrap();

                    let last = save(KEPT);
                    assert!(!last.name.try_exists().unwrap());
                    let mut player = conformance::playable::plain_character(KEPT);
                    player.points.gold = 41;
                    let current = player.encode();
                    fs::write(&committed, &current).unwrap();
                    fs::write(last.name, &current).unwrap();
                    player.points.gold += 1;
                    fs::write(last.new, player.encode()).unwrap();
                    end("Crashed", 1);
                }
                "refuse" => end("Refused", 0),
                "Saved" => end("Saved", 0),
                "Reboot" => end("Reboot", 52),
                "hang" => {
                    stuck = true;
                    say("Stuck");
                }
                // Not zeros: untouched pages would not count.
                "grow" => ballast.push(vec![1u8; 200 << 20]),
                other => panic!("no such order: {other}"),
            }
        }
        std::hint::black_box(&ballast);
        sleep(Duration::from_millis(3));
    }
}
