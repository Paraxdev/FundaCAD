use super::*;

#[test]
fn a_secret_round_trips_and_a_missing_one_is_none() {
    keyring::set_default_credential_builder(keyring::mock::default_credential_builder());
    // The mock keeps a value per Entry, not per name, so one Entry is reused.
    let e = entry("FundaCAD.Onshape", SECRET).unwrap();
    assert_eq!(get(&e).unwrap(), None);
    set(&e, "not-a-real-secret").unwrap();
    assert_eq!(get(&e).unwrap().as_deref(), Some("not-a-real-secret"));
    delete(&e).unwrap();
    assert_eq!(get(&e).unwrap(), None);
    delete(&e).unwrap();
    assert!(set(&e, "").is_err());
    assert!(set(&e, &"x".repeat(MAX_LEN + 1)).is_err());
}
