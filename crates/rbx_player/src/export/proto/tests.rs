use super::*;

pub(in crate::export) const ID: &str = "rbxnative.placeholder.app";

fn attribute(name: &str, value: &str, id: u64, item: Vec<u8>) -> Vec<u8> {
    let all = [
        field(2, name.as_bytes()),
        field(3, value.as_bytes()),
        number(5, id),
        field(6, &item),
    ];
    field(4, &all.concat())
}

/// A text as an `Item`.
fn string(text: &str) -> Vec<u8> {
    field(2, &field(1, text.as_bytes()))
}

fn node(name: &str, parts: &[Vec<u8>]) -> Vec<u8> {
    let element = [field(3, name.as_bytes()), parts.concat()].concat();
    // Where it was in the source follows, as aapt2 writes it.
    [field(1, &element), field(3, &number(1, 12))].concat()
}

fn permission(name: &str) -> Vec<u8> {
    field(
        5,
        &node(
            "uses-permission",
            &[attribute("name", name, 0x0101_0003, string(name))],
        ),
    )
}

/// A manifest like the template's.
pub(in crate::export) fn template() -> Vec<u8> {
    let package = [field(2, b"package"), field(3, ID.as_bytes())].concat();
    let provider = format!("{ID}.mobileadsinitprovider");
    node(
        "manifest",
        &[
            attribute("versionCode", "1", VERSION_CODE, code(1)),
            attribute(
                "versionName",
                "RBXNATIVE_VERSION",
                0x0101_021c,
                string("RBXNATIVE_VERSION"),
            ),
            field(4, &package),
            permission("android.permission.INTERNET"),
            permission("com.android.vending.BILLING"),
            field(
                5,
                &node(
                    "provider",
                    &[attribute(
                        "authorities",
                        &provider,
                        0x0101_0018,
                        string(&provider),
                    )],
                ),
            ),
        ],
    )
}

pub(in crate::export) fn names(network: bool) -> Names<'static> {
    Names {
        id: "com.example.game",
        title: "Caf\u{e9} Tycoon",
        version: "1.2",
        code: 300,
        admob: "ca-app-pub-1~2",
        network,
    }
}

/// `template` with everything in it written out.
fn expected(network: bool) -> Vec<u8> {
    let provider = "com.example.game.mobileadsinitprovider";
    let package = [field(2, b"package"), field(3, b"com.example.game")].concat();
    let mut parts = vec![
        attribute("versionCode", "300", VERSION_CODE, code(300)),
        attribute("versionName", "1.2", 0x0101_021c, string("1.2")),
        field(4, &package),
    ];
    if network {
        parts.push(permission("android.permission.INTERNET"));
    }
    parts.push(permission("com.android.vending.BILLING"));
    let authorities = attribute("authorities", provider, 0x0101_0018, string(provider));
    parts.push(field(5, &node("provider", &[authorities])));
    node("manifest", &parts)
}

#[test]
fn a_game_has_its_own_names_and_nothing_else_changes() {
    for network in [true, false] {
        let manifest = manifest(&template(), &names(network)).unwrap();
        assert_eq!(manifest, expected(network), "{network}");
    }
}

#[test]
fn the_table_is_called_like_the_app() {
    let table = |name: &str| {
        let package = [
            field(1, &number(1, 0x7f)),
            field(2, name.as_bytes()),
            field(3, b"types"),
        ];
        [field(1, b"pool"), field(2, &package.concat())].concat()
    };
    assert_eq!(
        resources(&table(ID), &names(true)).unwrap(),
        table("com.example.game")
    );
}

#[test]
fn what_cant_be_read_is_no_manifest() {
    let whole = template();
    // Cut anywhere but between two fields.
    let cut = whole.len() - 1;
    assert!(manifest(&whole[..cut], &names(true)).is_none());
    assert!(manifest(&[0xff; 12], &names(true)).is_none());
    assert!(manifest(&[0x0b], &names(true)).is_none());
}

/// Worked out by hand from `files.proto` and `targeting.proto`.
#[test]
fn each_processor_has_its_folder() {
    let mut expected = vec![0x0a, 21, 0x0a, 13];
    expected.extend(b"lib/arm64-v8a");
    expected.extend([0x12, 4, 0x0a, 2, 0x08, 3]);
    assert_eq!(native(&["arm64-v8a"]), expected);
    assert!(native(&["arm64-v8a", "x86_64"]).starts_with(&expected));
}

#[test]
fn numbers_take_as_many_bytes_as_they_need() {
    assert_eq!(varint(0), [0]);
    assert_eq!(varint(300), [0xac, 0x02]);
    assert_eq!(Reader(&varint(u64::MAX)).varint(), Some(u64::MAX));
}
