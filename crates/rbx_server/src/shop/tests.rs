use super::*;

#[test]
fn dates_are_counted_right() {
    assert_eq!(days(1970, 1, 1), 0);
    assert_eq!(days(2000, 2, 29), 11_016);
    assert_eq!(days(2000, 3, 1), 11_017);
    // `date -u -d 2026-10-15T01:23:45 +%s`
    assert_eq!(stamp("2026-10-15T01:23:45Z"), Some(1_792_027_425));
    assert_eq!(stamp("2026-10-15T01:23:45.678Z"), Some(1_792_027_425));
    for wrong in ["2026-10-15", "2026-13-15T01:23:45Z", "x-1-1T1:1:1Z", ""] {
        assert_eq!(stamp(wrong), None, "{wrong}");
    }
}

#[test]
fn a_receipt_is_one_rooms_at_a_time() {
    let folder = tempfile::tempdir().unwrap();
    let sold = Sold {
        products: Products::read("[[product]]\nproduct = 5\n").unwrap(),
        test: true,
    };
    let log = Arc::new(Log::open(folder.path()).unwrap());
    let config = config::Shop::default();
    let open = |sold: &Sold| {
        Shop::open(
            sold,
            "com.example.game",
            &config,
            folder.path(),
            folder.path(),
            &log,
        )
    };
    let shop = open(&sold).unwrap().unwrap();
    assert!(shop.take("a", 1) && shop.take("a", 1));
    assert!(!shop.take("a", 2));
    shop.let_go("a");
    // Its script may still be at it.
    assert!(!shop.take("a", 2));
    shop.given("a");
    assert!(shop.take("a", 2));
    assert!(open(&Sold::default()).unwrap().is_none());
}

#[test]
fn a_shop_that_cant_work_is_said_before_the_server_starts() {
    let folder = tempfile::tempdir().unwrap();
    let account = folder.path().join("account.json");
    std::fs::write(&account, "{\"private_key\": \"hunter2\"}").unwrap();
    std::fs::write(folder.path().join("purchases.json"), "[").unwrap();
    let config = config::Shop {
        google_account: Some("account.json".into()),
        ..Default::default()
    };
    let wrong = check(&config, folder.path(), folder.path());
    assert_eq!(wrong.len(), 2, "{wrong:?}");
    assert!(!wrong.concat().contains("hunter2"));
}
