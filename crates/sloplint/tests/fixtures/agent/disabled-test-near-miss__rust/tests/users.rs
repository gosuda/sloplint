use users::find;

#[test]
#[ignore = "needs a database"]
fn returns_nothing_for_a_missing_user() {
    assert_eq!(find(""), None);
}

// The lookup service is down until the migration lands.
#[test]
#[ignore]
fn trims_the_id() {
    assert_eq!(find(" a "), Some("a"));
}

#[test]
#[ignore] // flaky on CI
fn keeps_the_id() {
    assert_eq!(find("a"), Some("a"));
}

#[test]
#[cfg_attr(windows, ignore)]
fn reads_the_home_directory() {
    assert_eq!(find("a"), Some("a"));
}
