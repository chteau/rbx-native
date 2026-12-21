//! Drawing the view again without saying it changed.
//!
//! The docks are cached views (see `shell::part_view`): one is rebuilt when
//! something it read while it rendered is notified. Several read this view,
//! the Viewport dock its frame rate and quality level among them, so a
//! notify of the view for every picture off the render thread rebuilt them
//! for every picture too, and laid out the Viewport dock's quality dropdown
//! with them. A new picture changes nothing any dock shows. So it notifies
//! this instead, an entity only the view itself reads: the window draws
//! again, the view with it since it is not cached, and the docks sit the
//! frame out.

use gpui_kit::{App, AppContext as _, Entity};

pub(crate) struct Repaint(Entity<Picture>);

/// Stands for the picture on screen. Holds nothing: it only has an identity
/// to notify.
struct Picture;

impl Repaint {
    pub(crate) fn new(cx: &mut App) -> Self {
        Repaint(cx.new(|_| Picture))
    }

    /// Called by the view while it renders, which is what ties a
    /// [`Repaint::request`] to the window it is drawn in.
    pub(crate) fn track(&self, cx: &App) {
        self.0.read(cx);
    }

    /// Has the window draw again, the view included, with nothing that read
    /// the view any the wiser.
    pub(crate) fn request(&self, cx: &mut App) {
        self.0.update(cx, |_, cx| cx.notify());
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui_kit::{
        div, AppContext, Context, Entity, IntoElement, ParentElement, Render, StyleRefinement,
        Styled, TestAppContext, VisualTestContext, Window,
    };

    use super::Repaint;

    /// Stands in for the viewport: drawn uncached, repainting on request.
    struct View {
        repaint: Repaint,
        renders: Rc<Cell<u32>>,
    }

    impl Render for View {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.repaint.track(cx);
            self.renders.set(self.renders.get() + 1);
            div().size_4()
        }
    }

    /// Stands in for the Viewport dock: cached, and reading the view.
    struct Dock {
        view: Entity<View>,
        renders: Rc<Cell<u32>>,
    }

    impl Render for Dock {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.view.read(cx);
            self.renders.set(self.renders.get() + 1);
            div().size_4()
        }
    }

    struct Root {
        dock: Entity<Dock>,
        view: Entity<View>,
    }

    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .child(
                    self.dock
                        .clone()
                        .cached(StyleRefinement::default().size_4()),
                )
                .child(self.view.clone())
        }
    }

    #[gpui_kit::test]
    fn a_new_picture_redraws_the_view_and_leaves_a_dock_that_reads_it_alone(
        cx: &mut TestAppContext,
    ) {
        let (views, docks) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let (root, cx) = cx.add_window_view({
            let (views, docks) = (views.clone(), docks.clone());
            move |_, cx| {
                let view = cx.new(|cx| View {
                    repaint: Repaint::new(cx),
                    renders: views,
                });
                Root {
                    dock: cx.new(|_| Dock {
                        view: view.clone(),
                        renders: docks,
                    }),
                    view,
                }
            }
        });
        let draw = |cx: &mut VisualTestContext| cx.update(|window, cx| window.draw(cx).clear(cx));
        draw(cx);
        let (first_view, first_dock) = (views.get(), docks.get());

        let view = root.read_with(cx, |root, _| root.view.clone());
        // The window may draw by itself once a notify has made it dirty, so
        // a picture is one render of the view or more, never none.
        let mut drawn = first_view;
        for _ in 0..3 {
            view.update(cx, |view, cx| view.repaint.request(cx));
            draw(cx);
            assert!(views.get() > drawn, "the view sat a picture out");
            drawn = views.get();
        }
        assert_eq!(docks.get(), first_dock, "a picture rebuilt the dock");

        // What the dock does show changing still rebuilds it, as before.
        view.update(cx, |_, cx| cx.notify());
        draw(cx);
        assert!(docks.get() > first_dock);
    }
}
