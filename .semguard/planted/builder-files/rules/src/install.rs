fn planted_partial<D: Disk>(disk: &mut D) {
    let _ = stage(disk, b"words"); //~ builder-files
    let _ = finish(disk); //~ builder-files
    let _ = install(disk, b"words");
}
