//! Observe one offline name. Identify whole images by the independent save codec.
//! A model label never serves as the observation of a result or a file.

use std::{fmt, io};

use conformance::disk::{Fault, Files};
use conformance::mail::save_of;
use game::player::{NotInstalled, ToWrite, away};
use game::save::{FileName, InFile, Installed, Why};
use game::session::Change;
use game::world::live::World;
use rules::install::Step;
use rules::install::authority::FileVersion;
use serde_json::{Value, json};
use spock_trace::{CoverageSuite, Spec, Trace};

const MODEL: Spec<'static> = Spec::new(
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../spec/offline_authority.spock"
    ),
    Some("trace_offline"),
);

pub(super) fn reply<E: fmt::Debug>(result: &Result<Installed, NotInstalled<E>>) -> &'static str {
    let Err(failure) = result else {
        return "Installed";
    };
    match (&failure.why, failure.file) {
        (Why::Pending, InFile::Last) => "Refused",
        (Why::Disk(f), InFile::Last) if f.step == Step::Create => "Unchanged",
        (Why::Disk(f), InFile::This) if f.step == Step::FlushFolder => "Published",
        (Why::Disk(f), InFile::Unknown) if f.step == Step::Swap => "Uncertain",
        _ => panic!("unexpected offline failure {failure:?}"),
    }
}

#[derive(Clone)]
pub(super) struct History<'a> {
    name: &'a FileName,
    images: &'a [Vec<u8>; 3],
    highest: usize,
    regressed: bool,
    rows: Vec<(&'static str, Value)>,
}

impl<'a> History<'a> {
    pub(super) fn new(name: &'a FileName, images: &'a [Vec<u8>; 3]) -> Self {
        Self {
            name,
            images,
            highest: 0,
            regressed: false,
            rows: Vec::new(),
        }
    }

    pub(super) fn record(
        &mut self,
        action: &'static str,
        world: &World,
        readback: io::Result<Vec<u8>>,
        reply: &str,
        kept: Option<&ToWrite>,
    ) {
        let disk = match readback {
            Ok(bytes) => {
                let index = self
                    .images
                    .iter()
                    .position(|v| *v == bytes)
                    .expect("unknown player image");
                self.regressed |= index + 1 < self.highest;
                self.highest = self.highest.max(index + 1);
                ["V1", "V2", "V3"][index]
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => "Absent",
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => "Unreadable",
            Err(e) => panic!("reading back {action} failed: {e}"),
        };
        let current = world.file_save_version(self.name);
        // Every held V2 -> V3 draft started in a fresh world at Absent(0).
        let retry = match kept {
            None => "NoRetry",
            Some(draft) => {
                assert_eq!(draft.to_bytes().unwrap(), self.images[2]);
                let revision = draft.offline_version().expect("offline retry");
                if revision != current {
                    "RetiredV2"
                } else if revision == FileVersion::Absent(0) {
                    "SameV2"
                } else {
                    "ReturnedV3"
                }
            }
        };
        self.rows.push((
            action,
            json!({
                "disk": disk,
                "highest": self.highest,
                "cached": matches!(current, FileVersion::Revision(_)),
                "regressed": self.regressed,
                "reply": reply,
                "retry": retry,
            }),
        ));
    }

    fn trace(&self) -> Trace {
        let trace = Trace::new();
        assert_eq!(self.rows[0].0, "init");
        trace.init(&self.rows[0].1);
        for (action, state) in &self.rows[1..] {
            trace.step(action, (), state);
        }
        trace
    }

    pub(super) fn check(&self, suite: &mut CoverageSuite) {
        suite.record(&MODEL.assert_conforms(&self.trace()));
    }

    /// Keep the real prefix and change one observation. Require that line to fail.
    pub(super) fn rejects(&self, action: &str, change: Value) {
        let mut bad = self.clone();
        let at = bad
            .rows
            .iter()
            .rposition(|(step, _)| *step == action)
            .unwrap();
        for (field, value) in change.as_object().unwrap() {
            bad.rows[at].1[field] = value.clone();
        }
        let rejected = MODEL.assert_diverges(&bad.trace());
        assert_eq!(rejected.line, Some(at as u32 + 1), "{action}: {rejected}");
    }

    /// Fork from the real V2 readback. Only the disk is simulated here so a
    /// failed swap can be unobservable to the writer in either outcome.
    pub(super) fn faults(&self, suite: &mut CoverageSuite, fresh: impl Fn() -> World, v2: &[u8]) {
        let path = save_of(self.name.as_str());
        for (action, fault) in [
            ("fail_before", Fault::Fails(path.clone())),
            ("fail_after", Fault::IsNotFlushed(path.clone())),
            ("uncertain_old", Fault::SwapUnchecked(path.clone(), false)),
            ("uncertain_new", Fault::SwapUnchecked(path.clone(), true)),
        ] {
            let mut history = self.clone();
            let mut world = fresh();
            let mut disk = Files::default();
            disk.all.insert(path.clone(), v2.to_vec());
            history.record("reopen", &world, Ok(disk.all[&path].clone()), "Idle", None);
            let source = game::save::read(v2).unwrap().exact().unwrap();
            let draft = away::change(&world, source, Change::Description(b"version 3\n")).unwrap();
            assert_eq!(draft.offline_version(), Some(FileVersion::Absent(0)));
            disk.fault = Some(fault);
            let result = draft.install(&mut world, &mut disk);
            let observed = reply(&result);
            let failure = result.unwrap_err();
            disk.fault = None;
            disk.unreadable.clear();
            history.record(
                action,
                &world,
                Ok(disk.all[&path].clone()),
                observed,
                Some(&failure.save),
            );

            let returned = failure.save.offline_version();
            let result = failure.save.install(&mut world, &mut disk);
            history.record(
                "retry",
                &world,
                Ok(disk.all[&path].clone()),
                reply(&result),
                None,
            );
            if failure.file == InFile::Unknown {
                assert_eq!(
                    reply(&result),
                    "Refused",
                    "an uncertain offline retry must be refused ({action})"
                );
                assert_eq!(returned, Some(FileVersion::Absent(0)));
                assert_eq!(world.file_save_version(self.name), FileVersion::Revision(1));
            } else {
                assert_eq!(
                    reply(&result),
                    "Installed",
                    "returned offline save must still be usable ({action})"
                );
                assert_eq!(result.unwrap().of(), self.name);
            }
            history.check(suite);
            history.rejects(action, json!({"retry": "NoRetry"}));
        }
    }
}
