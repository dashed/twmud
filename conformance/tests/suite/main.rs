//! One test program, so that tests waiting for a server and tests that compute run side by
//! side.

mod calendar;
mod effects;
mod game;
mod gmcp;
mod inventory;
mod login;
mod passwords;
mod patch;
mod play;
mod position;
mod replay;
mod roundtrip;
mod runtime;
mod save_trace;
mod saves;
mod supervisor;
mod sweep;
mod telnet;
mod timeline;

/// Run each job on its own thread. The number of servers is limited elsewhere.
pub fn side_by_side<'a, T: Send>(jobs: Vec<Box<dyn FnOnce() -> T + Send + 'a>>) -> Vec<T> {
    std::thread::scope(|scope| {
        let running: Vec<_> = jobs.into_iter().map(|job| scope.spawn(job)).collect();
        running
            .into_iter()
            .map(|job| job.join().expect("a run failed"))
            .collect()
    })
}
