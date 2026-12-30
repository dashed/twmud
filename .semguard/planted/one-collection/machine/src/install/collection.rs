fn skip_settlement(disk: &mut Receipt, first: &Cause) {
    let _ = rules::install::collection::finish(disk, true); //~ one-collection
    let _ = rules::install::collection::retry(disk, false, first); //~ one-collection
}
