//! GUI at run time: StarterGui into PlayerGui, layout, buttons and text
//! boxes taking the mouse and keyboard before the game.

use rbx_dom::{Variant, WeakDom};
use rbx_sim::{conformance, Input, Session};

/// A bare place with a ScreenGui in StarterGui holding a 200x80 button at
/// (100, 100) and a text box at (100, 250), and `source` as a LocalScript
/// in the ScreenGui.
fn place(source: &str) -> WeakDom {
    let mut dom = conformance::bare_place();
    let starter = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == "StarterGui"))
        .unwrap_or_else(|| dom.new_instance("StarterGui", "StarterGui", None));
    let screen = dom.new_instance("ScreenGui", "Screen", Some(starter));
    let _ = dom.set_property(screen, "IgnoreGuiInset", Variant::Bool(true));
    let udim2 = |x: i32, y: i32| {
        Variant::UDim2(rbx_dom::UDim2 {
            x: rbx_dom::UDim {
                scale: 0.0,
                offset: x,
            },
            y: rbx_dom::UDim {
                scale: 0.0,
                offset: y,
            },
        })
    };
    let button = dom.new_instance("TextButton", "Button", Some(screen));
    let _ = dom.set_property(button, "Position", udim2(100, 100));
    let _ = dom.set_property(button, "Size", udim2(200, 80));
    let text_box = dom.new_instance("TextBox", "Box", Some(screen));
    let _ = dom.set_property(text_box, "Position", udim2(100, 250));
    let _ = dom.set_property(text_box, "Size", udim2(200, 50));
    let script = dom.new_instance("LocalScript", "Probe", Some(screen));
    let _ = dom.set_property(script, "Source", Variant::String(source.into()));
    dom.take_changes();
    dom
}

fn playing(source: &str) -> Session {
    let mut session = Session::new(place(source)).expect("the place runs");
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(1.0);
    session
}

fn click(session: &mut Session, x: f32, y: f32) {
    for input in [
        Input::Move {
            position: [x, y],
            delta: [0.0, 0.0],
        },
        Input::Button {
            button: 1,
            down: true,
        },
        Input::Button {
            button: 1,
            down: false,
        },
    ] {
        session.input(0, input);
        session.step();
    }
}

fn key(session: &mut Session, code: &str) {
    for down in [true, false] {
        session.input(
            0,
            Input::Key {
                code: code.into(),
                down,
            },
        );
        session.step();
    }
}

fn output(session: &mut Session) -> Vec<String> {
    session.clients[0].sim.take_output().lines().to_vec()
}

const WATCH: &str = r#"
local UserInputService = game:GetService("UserInputService")
local screen = script.Parent
local function name(input)
    if input.KeyCode ~= Enum.KeyCode.Unknown then
        return input.KeyCode.Name
    end
    return input.UserInputType.Name
end
task.wait()
print("pos", screen.Button.AbsolutePosition, screen.Button.AbsoluteSize)
screen.Button.MouseButton1Down:Connect(function() print("down") end)
screen.Button.Activated:Connect(function(input, n) print("activated", name(input), n) end)
screen.Button.InputBegan:Connect(function(input) print("button.began", name(input)) end)
UserInputService.InputBegan:Connect(function(input, processed)
    print("uis.began", name(input), processed)
end)
screen.Box.FocusLost:Connect(function(enter, input)
    print("lost", enter, input and name(input), screen.Box.Text)
end)
"#;

#[test]
fn a_click_on_a_button_is_the_gui_s_and_typing_goes_into_a_box() {
    let mut session = playing(WATCH);
    let first = output(&mut session);
    assert!(
        first.iter().any(|l| l.contains("pos 100, 42 200, 80")),
        "{first:?}"
    );
    click(&mut session, 200.0, 140.0);
    let lines = output(&mut session);
    let expected = [
        "down",
        "button.began MouseButton1",
        "uis.began MouseButton1 true",
        "activated MouseButton1 0",
    ];
    for want in expected {
        assert!(lines.iter().any(|l| l.ends_with(want)), "{want}: {lines:?}");
    }
    click(&mut session, 200.0, 275.0);
    key(&mut session, "H");
    key(&mut session, "I");
    key(&mut session, "Return");
    let lines = output(&mut session);
    assert!(
        lines.iter().any(|l| l.ends_with("uis.began H true")),
        "{lines:?}"
    );
    assert!(
        lines.iter().any(|l| l.ends_with("lost true Return hi")),
        "{lines:?}"
    );
}

/// The editor sends what an AZERTY key typed (`a` on the key at Q, `é`),
/// ahead of the key itself, and pasted text: the box gets those, not the
/// US character of the key.
#[test]
fn a_box_takes_the_layout_s_characters_and_a_paste() {
    let mut session = playing(WATCH);
    output(&mut session);
    click(&mut session, 200.0, 275.0);
    for (code, text) in [("Q", "a"), ("Two", "\u{e9}")] {
        session.input(0, Input::Text { text: text.into() });
        session.input(
            0,
            Input::Key {
                code: code.into(),
                down: true,
            },
        );
        session.input(
            0,
            Input::Key {
                code: code.into(),
                down: false,
            },
        );
        session.step();
    }
    session.input(
        0,
        Input::Text {
            text: " coll\u{e9}\n".into(),
        },
    );
    session.step();
    key(&mut session, "Return");
    let lines = output(&mut session);
    assert!(
        lines
            .iter()
            .any(|l| l.ends_with("lost true Return a\u{e9} coll\u{e9}")),
        "{lines:?}"
    );
}

const PAINT: &str = r#"
local image = game:GetService("AssetService"):CreateEditableImage({ Size = Vector2.new(4, 4) })
local label = Instance.new("ImageLabel")
label.Name = "Canvas"
label.ImageContent = Content.fromObject(image)
label.Parent = script.Parent
image:DrawRectangle(Vector2.zero, image.Size, Color3.new(1, 0, 0), 0, Enum.ImageCombineType.Overwrite)
task.wait(2)
image:DrawRectangle(Vector2.zero, Vector2.new(2, 2), Color3.new(0, 0, 1), 0, Enum.ImageCombineType.Overwrite)
"#;

/// The pixels the viewer draws the `Canvas` label with: the
/// `Content::Object` its `ImageContent` holds, looked up in
/// `rbx_dom::editable`.
fn canvas(session: &Session) -> rbx_dom::editable::Pixels {
    let dom = session.clients[0].sim.dom();
    let mut stack = dom.root_refs().to_vec();
    while let Some(at) = stack.pop() {
        let instance = dom.get(at).expect("listed");
        if instance.name() == "Canvas" {
            let Some(Variant::Content(rbx_dom::Content::Object(object))) =
                instance.properties().get("ImageContent")
            else {
                panic!("ImageContent holds the image");
            };
            let Some(rbx_dom::editable::Editable::Image(pixels)) = rbx_dom::editable::get(*object)
            else {
                panic!("the image is published");
            };
            let pixels = rbx_dom::editable::lock(&pixels).clone();
            return pixels;
        }
        stack.extend(instance.children());
    }
    panic!("the label is in the player's GUI");
}

#[test]
fn an_editable_image_a_script_paints_reaches_the_label_it_is_bound_to() {
    let mut session = playing(PAINT);
    let red = canvas(&session);
    assert_eq!((red.width, red.height), (4, 4));
    assert_eq!(&red.rgba[..4], &[255, 0, 0, 255]);
    session.run_for(2.0);
    let painted = canvas(&session);
    assert!(painted.version > red.version);
    assert_eq!(&painted.rgba[..4], &[0, 0, 255, 255]);
    assert_eq!(&painted.rgba[60..], &[255, 0, 0, 255]);
}

/// A `UIPadding` under the `ScreenGui` itself pads the screen's canvas, as
/// one under a frame pads the frame (live: a game's HUD with 2% bottom
/// padding sits that much higher).
#[test]
fn a_ui_padding_under_the_screen_gui_pads_its_children() {
    let mut session = playing(
        r#"
local pad = Instance.new("UIPadding")
pad.PaddingLeft = UDim.new(0, 30)
pad.PaddingTop = UDim.new(0, 10)
pad.Parent = script.Parent
task.wait()
print("pos", script.Parent.Button.AbsolutePosition)
"#,
    );
    let lines = output(&mut session);
    assert!(lines.iter().any(|l| l.contains("pos 130, 52")), "{lines:?}");
}

/// `TopbarSafeInsets` makes the screen the top bar's free strip
/// (`GuiService.TopbarInset`), even with `IgnoreGuiInset` on, as TopbarPlus
/// sets both; `AbsolutePosition` counts from under the top bar, so it reads
/// 58 px up.
#[test]
fn a_topbar_safe_screen_lays_out_in_the_top_bar() {
    let mut session = playing(
        r#"
local screen = script.Parent
screen.IgnoreGuiInset = true
screen.ScreenInsets = Enum.ScreenInsets.TopbarSafeInsets
screen.Button.Position = UDim2.new(0, 0, 1, -44)
screen.Button.Size = UDim2.fromOffset(44, 44)
task.wait()
local inset = game:GetService("GuiService").TopbarInset
print("pos", screen.Button.AbsolutePosition, inset.Min.X, inset.Height)
"#,
    );
    let lines = output(&mut session);
    assert!(
        lines.iter().any(|l| l.contains("pos 168, -44 168 58")),
        "{lines:?}"
    );
}

/// A box focused from a script (the Command Bar's `CaptureFocus`) and
/// typed into: `FocusLost` already sees the typed `Text`, and
/// `ContentText` with it.
#[test]
fn focus_lost_sees_what_was_typed() {
    let mut session = playing(
        r#"
local box = script.Parent.Box
box.ClearTextOnFocus = false
box.Focused:Connect(function() print("focused") end)
box.FocusLost:Connect(function(enter)
    print("lost", enter, "[" .. box.Text .. "]", "[" .. box.ContentText .. "]")
end)
"#,
    );
    output(&mut session);
    session.act(
        rbx_sim::Peer::Client(0),
        rbx_sim::replay::Action::Command(
            "game.Players.LocalPlayer.PlayerGui.Screen.Box:CaptureFocus()".into(),
        ),
    );
    session.step();
    session.step();
    for (code, text) in [("Two", "\u{e9}"), ("Zero", "\u{e0}")] {
        session.input(0, Input::Text { text: text.into() });
        key(&mut session, code);
    }
    key(&mut session, "Return");
    let lines = output(&mut session);
    assert!(lines.iter().any(|l| l.ends_with("focused")), "{lines:?}");
    assert!(
        lines
            .iter()
            .any(|l| l.ends_with("lost true [\u{e9}\u{e0}] [\u{e9}\u{e0}]")),
        "{lines:?}"
    );
}

/// An input method's commit and the Return that ends the box land in the
/// same frame (the platform hands both over before the game's next step):
/// `FocusLost` already sees the committed text, a value starting with an
/// accented letter printed on its own too.
#[test]
fn a_commit_and_return_in_one_frame_reach_focus_lost_in_order() {
    let mut session = playing(
        r#"
local box = script.Parent.Box
box.ClearTextOnFocus = false
box.FocusLost:Connect(function(enter) print("TB:", box.Text, enter) end)
"#,
    );
    session.act(
        rbx_sim::Peer::Client(0),
        rbx_sim::replay::Action::Command(
            "game.Players.LocalPlayer.PlayerGui.Screen.Box:CaptureFocus()".into(),
        ),
    );
    session.step();
    session.step();
    output(&mut session);
    session.input(
        0,
        Input::Text {
            text: "\u{e9}\u{e0} coll\u{e9}-\u{e9}\u{e0}".into(),
        },
    );
    for down in [true, false] {
        session.input(
            0,
            Input::Key {
                code: "Return".into(),
                down,
            },
        );
    }
    session.step();
    let lines = output(&mut session);
    assert!(
        lines
            .iter()
            .any(|l| l.ends_with("TB: \u{e9}\u{e0} coll\u{e9}-\u{e9}\u{e0} true")),
        "{lines:?}"
    );
}

/// `script.Parent.Text` in a FocusLost handler reads what the player typed,
/// not the Text the box had when the script loaded: `script` is DOM-backed,
/// so Luau must not cache the import chain rooted at it.
#[test]
fn focus_lost_reads_the_typed_text_through_script_parent() {
    let mut dom = place("");
    let starter = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == "StarterGui"))
        .unwrap();
    let screen = dom.get(starter).unwrap().children()[0];
    let tb = dom
        .get(screen)
        .unwrap()
        .children()
        .iter()
        .copied()
        .find(|c| dom.get(*c).unwrap().name() == "Box")
        .unwrap();
    let _ = dom.set_property(tb, "Text", Variant::String("start".into()));
    let _ = dom.set_property(tb, "ClearTextOnFocus", Variant::Bool(false));
    let script = dom.new_instance("LocalScript", "LS", Some(tb));
    let _ = dom.set_property(
        script,
        "Source",
        Variant::String(
            "print('loaded', script.Parent.Text)\n\
             script.Parent.FocusLost:Connect(function(enter) print('TB:', script.Parent.Text, enter) end)"
                .into(),
        ),
    );
    dom.take_changes();
    let mut session = Session::new(dom).expect("runs");
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(1.0);
    output(&mut session);
    click(&mut session, 150.0, 275.0);
    session.input(
        0,
        Input::Text {
            text: " typed".into(),
        },
    );
    session.step();
    key(&mut session, "Return");
    session.step();
    let lines = output(&mut session);
    assert!(
        lines.iter().any(|l| l.ends_with("TB: start typed true")),
        "{lines:?}"
    );
}

/// A `PlayerGui` nothing touches is laid out once, not on every frame; a
/// label moved, added or put back is, and a colour isn't.
#[test]
fn only_a_changed_gui_is_laid_out_again() {
    let mut session = playing(
        r#"
        local button = script.Parent.Button
        task.wait(2)
        button.BackgroundColor3 = Color3.new(1, 0, 0)
        button.BackgroundTransparency = 0.5
        task.wait(1)
        button.Position = UDim2.fromOffset(10, 100)
        task.wait(1)
        print("moved", button.AbsolutePosition)
        local made = Instance.new("Frame")
        made.Size = UDim2.fromOffset(30, 40)
        made.Parent = button
        task.wait(1)
        print("made", made.AbsoluteSize)
        made.Parent = nil
        made.Size = UDim2.fromOffset(50, 60)
        made.Parent = script.Parent
        task.wait(1)
        print("back", made.AbsoluteSize)
        "#,
    );
    session.run_for(0.5);
    let settled = session.clients[0].sim.gui_layouts();
    session.run_for(1.0);
    assert_eq!(session.clients[0].sim.gui_layouts(), settled);
    session.run_for(5.0);
    let laid = session.clients[0].sim.gui_layouts() - settled;
    assert!((3..=12).contains(&laid), "{laid} layouts");
    let lines = output(&mut session);
    for want in ["moved 10, 42", "made 30, 40", "back 50, 60"] {
        assert!(lines.iter().any(|l| l.ends_with(want)), "{want}: {lines:?}");
    }
}
