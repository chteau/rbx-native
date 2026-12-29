//! The manifest and the resource table in the binary form Android reads
//! (`ResourceTypes.h` in its sources).

const NAMESPACE: &str = "http://schemas.android.com/apk/res/android";
const NONE: u32 = u32::MAX;
const PACKAGE: u32 = 0x7f;
/// The first entry of the first type in the package.
const ICON: u32 = PACKAGE << 24 | 1 << 16;
/// Vulkan 1.1 is on every phone from here (Android 9).
const MIN_SDK: u32 = 28;
/// What Google Play asks of new apps.
const TARGET_SDK: u32 = 36;

/// The attributes used, by the numbers Android knows them by. An element's
/// have to be in this order.
#[derive(Clone, Copy)]
#[repr(u32)]
enum Attr {
    Theme = 0x0101_0000,
    Label = 0x0101_0001,
    Icon = 0x0101_0002,
    Name = 0x0101_0003,
    HasCode = 0x0101_000c,
    Exported = 0x0101_0010,
    LaunchMode = 0x0101_001d,
    ScreenOrientation = 0x0101_001e,
    ConfigChanges = 0x0101_001f,
    Value = 0x0101_0024,
    MinSdkVersion = 0x0101_020c,
    VersionCode = 0x0101_021b,
    VersionName = 0x0101_021c,
    TargetSdkVersion = 0x0101_0270,
    AllowBackup = 0x0101_0280,
    Required = 0x0101_028e,
    IsGame = 0x0101_03f4,
    ExtractNativeLibs = 0x0101_04ea,
    AppCategory = 0x0101_0545,
    EnableOnBackInvokedCallback = 0x0101_066c,
}

const ATTRS: [(Attr, &str); 20] = [
    (Attr::Theme, "theme"),
    (Attr::Label, "label"),
    (Attr::Icon, "icon"),
    (Attr::Name, "name"),
    (Attr::HasCode, "hasCode"),
    (Attr::Exported, "exported"),
    (Attr::LaunchMode, "launchMode"),
    (Attr::ScreenOrientation, "screenOrientation"),
    (Attr::ConfigChanges, "configChanges"),
    (Attr::Value, "value"),
    (Attr::MinSdkVersion, "minSdkVersion"),
    (Attr::VersionCode, "versionCode"),
    (Attr::VersionName, "versionName"),
    (Attr::TargetSdkVersion, "targetSdkVersion"),
    (Attr::AllowBackup, "allowBackup"),
    (Attr::Required, "required"),
    (Attr::IsGame, "isGame"),
    (Attr::ExtractNativeLibs, "extractNativeLibs"),
    (Attr::AppCategory, "appCategory"),
    (
        Attr::EnableOnBackInvokedCallback,
        "enableOnBackInvokedCallback",
    ),
];

enum Value<'a> {
    Text(&'a str),
    Number(u32),
    Flags(u32),
    Is(bool),
    Resource(u32),
}
use Value::{Flags, Is, Number, Resource, Text};

/// The manifest of `app`, whose library is called `library`.
pub(super) fn manifest(app: &super::App, library: &str) -> Vec<u8> {
    /// `@android:style/Theme.NoTitleBar.Fullscreen`.
    const FULLSCREEN: u32 = 0x0103_0007;
    /// `sensorLandscape`: either way up.
    const LANDSCAPE: u32 = 6;
    const SINGLE_TASK: u32 = 2;
    /// Everything Android would otherwise restart the app for.
    const HANDLED: u32 = 0x4000_3fff;
    /// Games stay the way they lie, on a big screen too.
    const GAME: u32 = 0;
    let mut xml = Xml::default();
    xml.open_with(
        "manifest",
        &[
            (Attr::VersionCode, Number(app.code)),
            (Attr::VersionName, Text(app.version)),
        ],
        &[("package", app.id)],
    );
    xml.leaf(
        "uses-sdk",
        &[
            (Attr::MinSdkVersion, Number(MIN_SDK)),
            (Attr::TargetSdkVersion, Number(TARGET_SDK)),
        ],
    );
    if app.network {
        for name in [
            "android.permission.INTERNET",
            // iroh moves to another network when the phone does.
            "android.permission.ACCESS_NETWORK_STATE",
        ] {
            xml.leaf("uses-permission", &[(Attr::Name, Text(name))]);
        }
    }
    // Without this a device with no touchscreen isn't offered the game.
    xml.leaf(
        "uses-feature",
        &[
            (Attr::Name, Text("android.hardware.touchscreen")),
            (Attr::Required, Is(false)),
        ],
    );
    // Without this Android says there are no voices: `speech/system/android.rs`.
    xml.open("queries", &[]);
    xml.open("intent", &[]);
    let voices = "android.intent.action.TTS_SERVICE";
    xml.leaf("action", &[(Attr::Name, Text(voices))]);
    xml.close();
    xml.close();
    let mut application = vec![(Attr::Label, Text(app.title))];
    if !app.icon.is_empty() {
        application.push((Attr::Icon, Resource(ICON)));
    }
    application.extend([
        (Attr::HasCode, Is(false)),
        (Attr::AllowBackup, Is(true)),
        (Attr::IsGame, Is(true)),
        (Attr::ExtractNativeLibs, Is(false)),
        (Attr::AppCategory, Number(GAME)),
        // Back is a key the game hears, as it was before Android 16.
        (Attr::EnableOnBackInvokedCallback, Is(false)),
    ]);
    xml.open("application", &application);
    xml.open(
        "activity",
        &[
            (Attr::Theme, Resource(FULLSCREEN)),
            (Attr::Name, Text("android.app.NativeActivity")),
            (Attr::Exported, Is(true)),
            (Attr::LaunchMode, Number(SINGLE_TASK)),
            (Attr::ScreenOrientation, Number(LANDSCAPE)),
            (Attr::ConfigChanges, Flags(HANDLED)),
        ],
    );
    xml.leaf(
        "meta-data",
        &[
            (Attr::Name, Text("android.app.lib_name")),
            (Attr::Value, Text(library)),
        ],
    );
    xml.open("intent-filter", &[]);
    for (element, name) in [
        ("action", "android.intent.action.MAIN"),
        ("category", "android.intent.category.LAUNCHER"),
    ] {
        xml.leaf(element, &[(Attr::Name, Text(name))]);
    }
    xml.finish()
}

/// A table with the one resource there is: the icon, in the file at `path`.
pub(super) fn resources(id: &str, path: &str) -> Vec<u8> {
    /// Drawn for the sharpest screens; the launcher makes it smaller.
    const DENSITY: u16 = 640;
    const CONFIG: usize = 64;
    let types = strings(&["mipmap".to_owned()]);
    let keys = strings(&["icon".to_owned()]);

    let mut package = numbers(&[PACKAGE]);
    package.extend(package_name(id));
    let head = 288;
    package.extend(numbers(&[head, 0, head + types.len() as u32, 0, 0]));
    let mut contents = [types, keys].concat();
    // One type with one entry, the same for every configuration.
    contents.extend(chunk(0x0202, &numbers(&[1, 1]), &numbers(&[0])));
    let mut head = numbers(&[1, 1, 20 + CONFIG as u32 + 4]);
    let mut config = [0; CONFIG];
    config[..4].copy_from_slice(&(CONFIG as u32).to_le_bytes());
    config[14..16].copy_from_slice(&DENSITY.to_le_bytes());
    head.extend(config);
    // Its offset; its size and flags, its key, its value: a string.
    let entry = numbers(&[0, 8, 0, 8 | 3 << 24, 0]);
    contents.extend(chunk(0x0201, &head, &entry));

    let mut table = strings(&[path.to_owned()]);
    table.extend(chunk(0x0200, &package, &contents));
    chunk(0x0002, &numbers(&[1]), &table)
}

/// A package's name, in the room a table has for it.
pub(super) fn package_name(id: &str) -> Vec<u8> {
    let mut name: Vec<u16> = id.encode_utf16().take(127).collect();
    name.resize(128, 0);
    name.iter().flat_map(|unit| unit.to_le_bytes()).collect()
}

#[derive(Default)]
struct Xml {
    /// Past the attributes' names, which come first.
    strings: Vec<String>,
    nodes: Vec<u8>,
    open: Vec<u32>,
}

impl Xml {
    fn string(&mut self, text: &str) -> u32 {
        let at = self.strings.iter().position(|known| known == text);
        let at = at.unwrap_or_else(|| {
            self.strings.push(text.to_owned());
            self.strings.len() - 1
        });
        (ATTRS.len() + at) as u32
    }

    fn node(&mut self, kind: u16, body: &[u8]) {
        // The line it was on, and its comment.
        self.nodes.extend(chunk(kind, &numbers(&[1, NONE]), body));
    }

    fn open(&mut self, name: &str, attrs: &[(Attr, Value)]) {
        self.open_with(name, attrs, &[]);
    }

    /// An element, with `plain` attributes that aren't Android's.
    fn open_with(&mut self, name: &str, attrs: &[(Attr, Value)], plain: &[(&str, &str)]) {
        debug_assert!(attrs.is_sorted_by_key(|(attr, _)| *attr as u32));
        let name = self.string(name);
        let namespace = self.string(NAMESPACE);
        let count = (attrs.len() + plain.len()) as u32;
        // Attributes start 20 bytes in and are 20 bytes each.
        let mut body = numbers(&[NONE, name, 20 | 20 << 16, count, 0]);
        for (attr, value) in attrs {
            let known = ATTRS.iter().position(|(a, _)| *a as u32 == *attr as u32);
            let (raw, kind, data) = match value {
                Text(text) => {
                    let text = self.string(text);
                    (text, 0x03, text)
                }
                Resource(id) => (NONE, 0x01, *id),
                Number(number) => (NONE, 0x10, *number),
                Flags(flags) => (NONE, 0x11, *flags),
                Is(is) => (NONE, 0x12, if *is { u32::MAX } else { 0 }),
            };
            let known = known.unwrap_or_default() as u32;
            body.extend(numbers(&[namespace, known, raw, 8 | kind << 24, data]));
        }
        for (key, value) in plain {
            let (key, value) = (self.string(key), self.string(value));
            body.extend(numbers(&[NONE, key, value, 8 | 0x03 << 24, value]));
        }
        self.node(0x0102, &body);
        self.open.push(name);
    }

    fn close(&mut self) {
        if let Some(name) = self.open.pop() {
            self.node(0x0103, &numbers(&[NONE, name]));
        }
    }

    fn leaf(&mut self, name: &str, attrs: &[(Attr, Value)]) {
        self.open(name, attrs);
        self.close();
    }

    fn finish(mut self) -> Vec<u8> {
        while !self.open.is_empty() {
            self.close();
        }
        let names = numbers(&[self.string("android"), self.string(NAMESPACE)]);
        let nodes = std::mem::take(&mut self.nodes);
        self.node(0x0100, &names);
        self.nodes.extend(nodes);
        self.node(0x0101, &names);

        let known = ATTRS.iter().map(|(_, name)| (*name).to_owned());
        let all: Vec<String> = known.chain(self.strings).collect();
        let ids: Vec<u32> = ATTRS.iter().map(|(attr, _)| *attr as u32).collect();
        let mut body = strings(&all);
        body.extend(chunk(0x0180, &[], &numbers(&ids)));
        body.extend(self.nodes);
        chunk(0x0003, &[], &body)
    }
}

pub(super) fn numbers(numbers: &[u32]) -> Vec<u8> {
    numbers.iter().flat_map(|n| n.to_le_bytes()).collect()
}

/// A piece of the file: its kind, how long its `head` and all of it are.
pub(super) fn chunk(kind: u16, head: &[u8], body: &[u8]) -> Vec<u8> {
    let head_size = 8 + head.len() as u16;
    let size = usize::from(head_size) + body.len();
    let mut out = kind.to_le_bytes().to_vec();
    out.extend(head_size.to_le_bytes());
    out.extend((size as u32).to_le_bytes());
    out.extend(head);
    out.extend(body);
    out
}

/// A string pool, in UTF-16.
pub(super) fn strings(strings: &[String]) -> Vec<u8> {
    let (mut offsets, mut data) = (Vec::new(), Vec::new());
    for text in strings {
        offsets.extend((data.len() as u32).to_le_bytes());
        let units: Vec<u16> = text.encode_utf16().take(0x7fff).collect();
        data.extend((units.len() as u16).to_le_bytes());
        data.extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
        data.extend([0, 0]);
    }
    data.resize(data.len().next_multiple_of(4), 0);
    let start = 28 + offsets.len() as u32;
    let head = numbers(&[strings.len() as u32, 0, 0, start, 0]);
    offsets.extend(data);
    chunk(0x0001, &head, &offsets)
}
