//! Copy and paste against what Studio 0.750 wrote and read (see the module
//! docs for how it was measured).

use super::*;

fn db() -> ReflectionDatabase {
    ReflectionDatabase::embedded()
}

fn object(text: &str) -> Map<String, Value> {
    match serde_json::from_str(text) {
        Ok(Value::Object(object)) => object,
        other => panic!("not an object: {other:?}"),
    }
}

/// A new `class` with `members` pasted onto it.
fn pasted(dom: &mut WeakDom, class: &str, members: &str) -> Ref {
    let reference = dom.new_instance(class, class, None);
    apply(dom, &db(), reference, &object(members));
    reference
}

fn attribute(dom: &WeakDom, reference: Ref, name: &str) -> Option<Variant> {
    let props = dom.get(reference).expect("instance").properties();
    attributes::decode(props.get(ATTRIBUTES_PROPERTY))
        .into_iter()
        .find_map(|(key, value)| (key == name).then_some(value))
}

fn tags(dom: &WeakDom, reference: Ref) -> Vec<String> {
    let props = dom.get(reference).expect("instance").properties();
    attributes::tags(props.get(TAGS_PROPERTY))
        .into_iter()
        .map(str::to_owned)
        .collect()
}

#[test]
fn one_part_copies_as_studio_spells_its_values() {
    let mut dom = WeakDom::new();
    let part = pasted(
        &mut dom,
        "Part",
        r#"{"Name":"P1","Size":"2, 3, 4","Anchored":"true","Material":"Wood",
            "CFrame":"1, 2, 3, 0.87758255, 0, 0.47942555, 0, 1, 0, -0.47942555, 0, 0.87758255",
            "Transparency":"0.100000001","Reflectance":"0.333333343","Shape":"Ball",
            "Color":"1, 0, 0.0392157","CustomPhysicalProperties":"1, 0.5, 0.5, 1, 1, 1",
            "$Health":5.0,"$Tag":"x","$Neg":-0.0,"$Big":1e20,".Enemy":true}"#,
    );
    let text = copy_text(&dom, &db(), &[part]).expect("copied");
    assert!(
        text.starts_with("{\n    \"ClassName\": \"Part\",\n    \"Name\": \"P1\",\n"),
        "{text}"
    );
    assert!(!text.ends_with('\n'));
    for line in [
        r#""Size": "2, 3, 4""#,
        r#""Anchored": "true""#,
        r#""Material": "Wood""#,
        r#""Shape": "Ball""#,
        r#""CFrame": "1, 2, 3, 0.87758255, 0, 0.47942555, 0, 1, 0, -0.47942555, 0, 0.87758255""#,
        r#""Transparency": "0.100000001""#,
        r#""Reflectance": "0.333333343""#,
        r#""Color": "1, 0, 0.0392157""#,
        r#""CustomPhysicalProperties": "1, 0.5, 0.5, 1, 1, 1""#,
        r#""$Health":5"#,
        r#""$Tag": "x""#,
        r#""$Neg":-0"#,
        r#""$Big":100000000000000000000"#,
        r#"".Enemy": true"#,
    ] {
        assert!(text.contains(line), "missing {line} in\n{text}");
    }
}

#[test]
fn values_and_sequences_copy_like_studio() {
    let mut dom = WeakDom::new();
    let number = pasted(&mut dom, "NumberValue", r#"{"Value":"0.1"}"#);
    let int = pasted(&mut dom, "IntValue", r#"{"Value":"1099511627776"}"#);
    let label = pasted(
        &mut dom,
        "TextLabel",
        r#"{"Position":"{0, 5}, {0, 6}","AnchorPoint":"0.5, 0.5","Text":"a\"b\\c\nd\té",
            "TextColor3":"0.0392157, 0.0784314, 0.117647"}"#,
    );
    let emitter = pasted(
        &mut dom,
        "ParticleEmitter",
        r#"{"Size":"0 1 0.5 1 2 0 ","Color":"0 1 0 0 0 1 0 0 1 0 ","Lifetime":"2 3 "}"#,
    );
    let text = copy_text(&dom, &db(), &[number, int, label, emitter]).expect("copied");
    assert!(
        text.starts_with("[\n{\n\t\"ClassName\": \"NumberValue\",\n\t"),
        "{text}"
    );
    assert!(text.ends_with("\n}\n]"), "{text}");
    for line in [
        r#""Value": "0.10000000000000000555""#,
        r#""Value": "1099511627776""#,
        r#""Position": "{0, 5}, {0, 6}""#,
        r#""AnchorPoint": "0.5, 0.5""#,
        r#""TextColor3": "0.0392157, 0.0784314, 0.117647""#,
        r#""Text": "a\"b\\c\nd\té""#,
        r#""Size": "0 1 0.5 1 2 0 ""#,
        r#""Color": "0 1 0 0 0 1 0 0 1 0 ""#,
        r#""Lifetime": "2 3 ""#,
    ] {
        assert!(text.contains(line), "missing {line} in\n{text}");
    }
}

#[test]
fn a_ref_is_left_out() {
    let mut dom = WeakDom::new();
    let part = dom.new_instance("Part", "Part", None);
    let value = dom.new_instance("ObjectValue", "Ref", None);
    let _ = dom.set_property(value, "Value", Variant::Ref(part));
    let text = copy_text(&dom, &db(), &[value]).expect("copied");
    assert_eq!(
        text,
        "{\n    \"ClassName\": \"ObjectValue\",\n    \"Name\": \"Ref\"\n}"
    );
}

#[test]
fn nothing_copied_is_no_text() {
    assert_eq!(copy_text(&WeakDom::new(), &db(), &[]), None);
}

/// Studio's own paste of `{"ClassName":"Part","Name":"Pasted1",...}`.
#[test]
fn pasting_a_part_sets_what_studio_set_and_skips_the_rest() {
    let text = r#"{"ClassName":"Part","Name":"Pasted1","Anchored":true,"Size":"1, 2, 3","Transparency":0.5,"Color":"1, 0, 0","$A":1,"$B":"s","$C":true,"$D":"1, 2, 3",".T":true,".F":false,"Bogus":"x","Parent":"x"}"#;
    let Ok(Paste::Create(objects)) = read(&db(), text, &[]) else {
        panic!("a part with no selection is made new");
    };
    let mut dom = WeakDom::new();
    let part = dom.new_instance("Part", "Part", None);
    apply(&mut dom, &db(), part, &objects[0].1);
    let instance = dom.get(part).expect("part");
    assert_eq!(instance.name(), "Pasted1");
    assert_eq!(dom.parent(part), None, "Parent is skipped");
    let copied = copy_text(&dom, &db(), &[part]).expect("copied");
    for line in [
        r#""Anchored": "true""#,
        r#""Size": "1, 2, 3""#,
        r#""Transparency": "0.5""#,
        r#""Color": "1, 0, 0""#,
    ] {
        assert!(copied.contains(line), "missing {line} in\n{copied}");
    }
    assert_eq!(
        attribute(&dom, part, "A"),
        None,
        "a JSON integer is skipped"
    );
    assert_eq!(
        attribute(&dom, part, "B"),
        Some(Variant::String("s".into()))
    );
    assert_eq!(attribute(&dom, part, "C"), Some(Variant::Bool(true)));
    assert_eq!(
        attribute(&dom, part, "D"),
        Some(Variant::String("1, 2, 3".into()))
    );
    assert_eq!(tags(&dom, part), ["T"]);
}

#[test]
fn a_false_tag_removes_it() {
    let mut dom = WeakDom::new();
    let part = pasted(&mut dom, "Part", r#"{".A":true,".B":true}"#);
    apply(&mut dom, &db(), part, &object(r#"{".A":false}"#));
    assert_eq!(tags(&dom, part), ["B"]);
}

#[test]
fn a_position_moves_the_part_unless_a_cframe_comes_with_it() {
    let mut dom = WeakDom::new();
    let moved = pasted(&mut dom, "Part", r#"{"Position":"5, 6, 7"}"#);
    let framed = pasted(
        &mut dom,
        "Part",
        r#"{"Position":"5, 6, 7","CFrame":"1, 1, 1, 1, 0, 0, 0, 1, 0, 0, 0, 1"}"#,
    );
    let text = copy_text(&dom, &db(), &[moved, framed]).expect("copied");
    assert!(
        text.contains(r#""CFrame": "5, 6, 7, 1, 0, 0, 0, 1, 0, 0, 0, 1""#),
        "{text}"
    );
    assert!(
        text.contains(r#""CFrame": "1, 1, 1, 1, 0, 0, 0, 1, 0, 0, 0, 1""#),
        "{text}"
    );
}

#[test]
fn reading_fails_with_studios_output_lines() {
    let db = db();
    let error = |text: &str| read(&db, text, &[]).expect_err(text);
    assert_eq!(error("not json"), "Clipboard text is not valid JSON");
    assert_eq!(error("5"), "Clipboard text is not valid JSON");
    assert_eq!(
        error(r#"[{"ClassName":"Part"},{"Name":"Pasted4"}]"#),
        "Each object in a pasted JSON array needs a ClassName"
    );
    assert_eq!(
        error(r#"[{"ClassName":"Nope"},{"ClassName":"Workspace"}]"#),
        "Unknown ClassName in pasted JSON: Nope"
    );
    assert_eq!(
        error(r#"{"ClassName":"Workspace"}"#),
        "Cannot create a service from pasted JSON: Workspace"
    );
}

#[test]
fn one_object_overrides_a_selection_of_its_class_or_with_no_class() {
    let db = db();
    let value = r#"{"ClassName":"NumberValue","Value":"7"}"#;
    assert!(matches!(
        read(&db, value, &["NumberValue"]),
        Ok(Paste::Override(_))
    ));
    assert!(matches!(
        read(&db, value, &["NumberValue", "Part"]),
        Ok(Paste::Create(_))
    ));
    assert!(matches!(read(&db, value, &[]), Ok(Paste::Create(_))));
    assert!(matches!(
        read(&db, r#"{"Name":"x"}"#, &["Part"]),
        Ok(Paste::Override(_))
    ));
    let Ok(Paste::Create(made)) = read(
        &db,
        r#"[{"ClassName":"Folder"},{"ClassName":"Part"}]"#,
        &["Folder"],
    ) else {
        panic!("an array always makes new instances");
    };
    let classes: Vec<_> = made.iter().map(|(class, _)| class.as_str()).collect();
    assert_eq!(classes, ["Folder", "Part"]);
}

/// What our Copy writes, pasted back, gives the same instance.
#[test]
fn a_copy_pastes_back_to_the_same_text() {
    let mut dom = WeakDom::new();
    let original = pasted(
        &mut dom,
        "Part",
        r#"{"Name":"Round","Size":"2, 3, 4","Color":"0.1, 0.2, 0.3","Material":"Neon",
            "CFrame":"1, 2, 3, 0.87758255, 0, 0.47942555, 0, 1, 0, -0.47942555, 0, 0.87758255",
            "$S":"str","$N":1.5,"$B":false,".Tagged":true}"#,
    );
    let text = copy_text(&dom, &db(), &[original]).expect("copied");
    let Ok(Paste::Create(objects)) = read(&db(), &text, &[]) else {
        panic!("our own copy reads back");
    };
    let copy = dom.new_instance(&objects[0].0, &objects[0].0, None);
    apply(&mut dom, &db(), copy, &objects[0].1);
    assert_eq!(
        copy_text(&dom, &db(), &[copy]).as_deref(),
        Some(text.as_str())
    );
}
