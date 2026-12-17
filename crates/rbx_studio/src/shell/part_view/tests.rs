use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::{
    canvas, div, px, AppContext, Context, Entity, IntoElement, ParentElement, Pixels, Render,
    StyleRefinement, Styled, TestAppContext, VisualTestContext, Window,
};

/// What a dock reads its content from: not a view, and observed by nobody.
struct State;

/// Stands in for the viewport: a view of its own that repaints every frame.
struct Frame;

impl Render for Frame {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_4()
    }
}

/// Stands in for a dock: renders from `State` without observing it.
struct Dock {
    state: Entity<State>,
    renders: Rc<Cell<u32>>,
}

impl Render for Dock {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.state.read(cx);
        self.renders.set(self.renders.get() + 1);
        div().size_4()
    }
}

struct Root {
    dock: Entity<Dock>,
    frame: Entity<Frame>,
    /// Read by the root first, as the shell reads its own state before the
    /// docks render from it.
    state: Entity<State>,
}

impl Render for Root {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.state.read(cx);
        div()
            .size_full()
            .child(
                self.dock
                    .clone()
                    .cached(StyleRefinement::default().size_4()),
            )
            .child(self.frame.clone())
    }
}

/// The rule the docks stand on: a frame of the viewport redraws the window
/// without rebuilding a cached dock, and a change to anything the dock read
/// rebuilds it on the very next frame, though nothing observes it and the
/// root had read it first.
#[gpui_kit::test]
fn a_cached_view_sits_out_other_views_frames_but_not_a_change_to_what_it_read(
    cx: &mut TestAppContext,
) {
    let renders = Rc::new(Cell::new(0));
    let state = cx.new(|_| State);
    let (root, cx) = cx.add_window_view({
        let (renders, state) = (renders.clone(), state.clone());
        move |_, cx| Root {
            dock: cx.new(|_| Dock {
                state: state.clone(),
                renders,
            }),
            frame: cx.new(|_| Frame),
            state,
        }
    });
    let draw = |cx: &mut VisualTestContext| cx.update(|window, cx| window.draw(cx).clear(cx));
    draw(cx);
    let first = renders.get();
    assert!(first >= 1);

    let frame = root.read_with(cx, |root, _| root.frame.clone());
    for _ in 0..3 {
        frame.update(cx, |_, cx| cx.notify());
        draw(cx);
    }
    assert_eq!(renders.get(), first, "a viewport frame rebuilt the dock");

    state.update(cx, |_, cx| cx.notify());
    draw(cx);
    assert_eq!(renders.get(), first + 1, "a change to what it read did not");
}

/// Stands in for a dock with a text field: `gpui-component`'s `Input`
/// notifies the window's root every time it renders.
struct Field {
    state: Entity<State>,
    renders: Rc<Cell<u32>>,
}

impl Render for Field {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.state.update(cx, |_, cx| cx.notify());
        self.renders.set(self.renders.get() + 1);
        div().size_4()
    }
}

struct FieldRoot {
    field: Entity<Field>,
    frame: Entity<Frame>,
}

impl Render for FieldRoot {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .child(
                self.field
                    .clone()
                    .cached(StyleRefinement::default().size_4()),
            )
            .child(self.frame.clone())
    }
}

/// A notify the dock makes while it renders is not a change for the next
/// frame: counted, every viewport frame rebuilt every dock with a text field.
#[gpui_kit::test]
fn a_notify_made_while_drawing_does_not_rebuild_the_view_next_frame(cx: &mut TestAppContext) {
    let renders = Rc::new(Cell::new(0));
    let state = cx.new(|_| State);
    let (root, cx) = cx.add_window_view({
        let (renders, state) = (renders.clone(), state.clone());
        move |_, cx| FieldRoot {
            field: cx.new(|_| Field { state, renders }),
            frame: cx.new(|_| Frame),
        }
    });
    let draw = |cx: &mut VisualTestContext| cx.update(|window, cx| window.draw(cx).clear(cx));
    draw(cx);
    let first = renders.get();

    let frame = root.read_with(cx, |root, _| root.frame.clone());
    for _ in 0..3 {
        frame.update(cx, |_, cx| cx.notify());
        draw(cx);
    }
    assert_eq!(renders.get(), first, "its own notify rebuilt the dock");

    state.update(cx, |_, cx| cx.notify());
    draw(cx);
    assert_eq!(renders.get(), first + 1, "a notify from outside did not");
}

/// A bar as tall as its rows, which live in `Rows`.
struct Rows(usize);

struct Bar {
    rows: Entity<Rows>,
    renders: Rc<Cell<u32>>,
}

impl Render for Bar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.renders.set(self.renders.get() + 1);
        let rows = self.rows.read(cx).0;
        div()
            .flex()
            .flex_col()
            .children((0..rows).map(|_| div().h(px(10.)).w_full()))
    }
}

struct Column {
    bar: Entity<Bar>,
    frame: Entity<Frame>,
    /// Where whatever sits under the bar starts.
    below: Rc<Cell<Pixels>>,
}

impl Render for Column {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let below = self.below.clone();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                self.bar
                    .clone()
                    .cached_to_content(StyleRefinement::default().w_full().flex_none()),
            )
            .child(self.frame.clone())
            .child(
                canvas(
                    move |bounds, _, _| below.set(bounds.origin.y),
                    |_, _, _, _| {},
                )
                .size_4(),
            )
    }
}

/// The top and bottom regions are as tall as what they hold: reused, a bar
/// keeps the height it had, and grows with its rows on the frame they change.
#[gpui_kit::test]
fn a_content_sized_cached_view_keeps_its_height_and_follows_its_rows(cx: &mut TestAppContext) {
    let renders = Rc::new(Cell::new(0));
    let below = Rc::new(Cell::new(px(-1.)));
    let rows = cx.new(|_| Rows(2));
    let (column, cx) = cx.add_window_view({
        let (renders, below, rows) = (renders.clone(), below.clone(), rows.clone());
        move |_, cx| Column {
            bar: cx.new(|_| Bar { rows, renders }),
            frame: cx.new(|_| Frame),
            below,
        }
    });
    let draw = |cx: &mut VisualTestContext| cx.update(|window, cx| window.draw(cx).clear(cx));
    draw(cx);
    assert_eq!(below.get(), px(20.) + px(16.), "two rows, then the frame");
    let first = renders.get();

    let frame = column.read_with(cx, |column, _| column.frame.clone());
    for _ in 0..3 {
        frame.update(cx, |_, cx| cx.notify());
        draw(cx);
        assert_eq!(below.get(), px(36.), "a reused bar lost its height");
    }
    assert_eq!(renders.get(), first, "a viewport frame rebuilt the bar");

    rows.update(cx, |rows, cx| {
        rows.0 = 5;
        cx.notify();
    });
    draw(cx);
    assert_eq!(
        below.get(),
        px(50.) + px(16.),
        "the bar did not grow with its rows"
    );
    assert_eq!(renders.get(), first + 1);
}
