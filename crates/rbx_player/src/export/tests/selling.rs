//! Apps for the stores, up to where only a phone could tell.

use super::*;
use crate::ads::Ads;
use crate::shop::products::Products;
use crate::shop::Shop;

fn shop(test: bool) -> Stores {
    let list = "[[product]]\nproduct = 1\napple = \"coins\"\ngoogle = \"coins\"\n";
    Stores {
        shop: Shop {
            products: Products::read(list).unwrap(),
            test,
        },
        ..Stores::default()
    }
}

#[test]
fn an_iphone_app_with_ads_has_what_google_and_apple_ask_for() {
    let mut setup = Setup::new();
    let beside = setup.dir.path();
    std::fs::write(beside.join("player-ads"), apple_program(2)).unwrap();
    let framework = beside.join("Frameworks/GoogleMobileAds.framework");
    std::fs::create_dir_all(&framework).unwrap();
    std::fs::write(framework.join("GoogleMobileAds"), "Google's").unwrap();
    setup.stores = Stores {
        ads: Ads::test(),
        version: Version {
            name: "2.1".to_owned(),
            code: 34,
        },
        ..shop(false)
    };
    let (app, _) = setup.export(&apple_program(2), Target::Ios).unwrap();
    let ipa = std::fs::read(&app).unwrap();
    let has = |what: &str| ipa.windows(what.len()).any(|part| part == what.as_bytes());
    for what in [
        "Payload/My_ Game.app/PrivacyInfo.xcprivacy",
        "Payload/My_ Game.app/Frameworks/GoogleMobileAds.framework/GoogleMobileAds",
        "<key>GADApplicationIdentifier</key><string>ca-app-pub-",
        "<string>cstr6suwn9.skadnetwork</string>",
        "<key>MinimumOSVersion</key><string>15.0</string>",
        "<key>CFBundleShortVersionString</key><string>2.1</string>",
        "<key>CFBundleVersion</key><string>34</string>",
    ] {
        assert!(has(what), "{what}");
    }
}

#[test]
fn an_app_without_ads_has_nothing_of_them() {
    let mut setup = Setup::new();
    // The made-up store needs none of Apple's code.
    setup.stores = shop(true);
    let (app, _) = setup.export(&apple_program(2), Target::Ios).unwrap();
    let ipa = std::fs::read(&app).unwrap();
    let has = |what: &str| ipa.windows(what.len()).any(|part| part == what.as_bytes());
    assert!(!has("GADApplicationIdentifier") && !has("skadnetwork") && !has("Frameworks/"));
    assert!(has("<string>14.0</string>"));
    // The real one does, and says which player has it.
    let mut setup = Setup::new();
    setup.stores = shop(false);
    let why = setup.export(&apple_program(2), Target::Ios).unwrap_err();
    assert!(why.to_string().contains("player-shop"), "{why}");
}

/// Everything that is missing is said before an earlier export goes.
#[test]
fn an_android_app_that_sells_needs_its_template() {
    let mut library = b"\x7fELF\x02\x01\x01".to_vec();
    library.resize(64, 0);
    library[16..20].copy_from_slice(&[3, 0, 0xb7, 0]);
    let mut setup = Setup::new();
    let (app, _) = setup.export(&library, Target::Android).unwrap();
    setup.replace = true;
    setup.stores = shop(false);
    let why = setup.export(&library, Target::Android).unwrap_err();
    let said = |why: String| why.replace('\\', "/");
    assert!(said(why.to_string()).contains("templates/shop"), "{why}");
    setup.stores.ads = Ads::test();
    let why = setup.export(&library, Target::Android).unwrap_err();
    assert!(said(why.to_string()).contains("templates/ads"), "{why}");
    assert!(app.is_file());

    // The key made for an app isn't one Google Play takes.
    setup.stores = Stores {
        format: Format::Aab,
        ..Stores::default()
    };
    let why = setup.export(&library, Target::Android).unwrap_err();
    assert!(why.to_string().contains("RSA"), "{why}");
    assert!(app.is_file());
}

#[test]
fn the_shop_is_in_the_players_file_and_the_servers() {
    let mut setup = Setup::new();
    setup.stores = shop(false);
    let key = setup.dir.path().join("server.key");
    let play = play(Mode::Server, &[], &key);
    let (app, _) = setup
        .export_for(b"\x7fELF player", Target::Linux, Some(&play))
        .unwrap();
    let players = Bundle::open(&app).unwrap();
    assert_eq!(players.meta.shop, setup.stores.shop);
    let folder = app.parent().unwrap().with_file_name("My_ Game server");
    let server = server_bundle(&folder).unwrap();
    assert_eq!(server.meta.shop, setup.stores.shop);
}
