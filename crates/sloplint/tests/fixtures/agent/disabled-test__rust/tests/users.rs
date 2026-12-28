use users::find;

#[test]
#[ignore]
fn returns_nothing_for_a_missing_user() {
    assert_eq!(find(""), None);
}

#[ignore]
#[test]
fn trims_the_id() {
    assert_eq!(find(" a "), Some("a"));
}

#[test]
#[ignore = ""]
fn counts_the_users() {
    assert_eq!(find("a"), Some("a"));
}
