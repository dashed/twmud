fn outside_completion(files: &mut Exchange<'_>, pending: &Pending) {
    let _ = files.witnesses();
    let _ = rules::install::handover::retain_pickup(files, &pending.failures, true); //~ one-collection
}
