//! `on_visible_part` tells which part of a node shows, and `hold_in_place` keeps a node where it
//! shows. See `docs/design/29-content-visibility.md`.

use anti_webui_core::Ui;
use anti_webui_core::event::{Modifiers, ScrollPhase, ScrollSource, WindowEvent};
use anti_webui_core::geometry::{PointF, Scale, SizeI};
use anti_webui_core::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

type Told = Rc<RefCell<Vec<(f32, f32)>>>;

fn resize(ui: &mut Ui, height: i32, scale: Scale) {
    let size = SizeI::new(400, height);
    ui.handle_event(WindowEvent::Resized { size, scale });
    ui.update();
}

fn mount<V: IntoView>(f: impl FnOnce() -> V) -> Ui {
    let mut ui = Ui::new(f);
    resize(&mut ui, 300, Scale(120));
    ui
}

fn told(all: &Told) -> Vec<(f32, f32)> {
    std::mem::take(&mut all.borrow_mut())
}

/// A box of `height` that notes from where on it shows, and how much of it.
fn long(height: f32, all: &Told) -> Div {
    let all = all.clone();
    div()
        .h(height)
        .flex_none()
        .on_visible_part(move |r| all.borrow_mut().push((r.y, r.height)))
}

#[test]
fn a_node_is_told_the_part_that_shows() {
    let all = Told::default();
    let (outer, above) = (node_ref(), signal(50.0f32));
    let mut ui = mount({
        let all = all.clone();
        move || {
            div()
                .size_full()
                .overflow_y_scroll()
                .node_ref(outer)
                .child(div().dyn_style(move |s| s.h(above.get())))
                .child(long(1000.0, &all))
        }
    });
    assert_eq!(told(&all), [(0.0, 250.0)]);
    ui.update();
    assert_eq!(told(&all), [], "nothing changed");

    outer.scroll_to(0.0, 150.0);
    ui.update();
    assert_eq!(told(&all), [(100.0, 300.0)]);

    // Something else moves it.
    above.set(120.0);
    ui.update();
    assert_eq!(told(&all), [(30.0, 300.0)]);

    resize(&mut ui, 200, Scale(120));
    assert_eq!(told(&all), [(30.0, 200.0)]);
}

#[test]
fn what_is_clipped_by_two_scrollers_shows_in_both() {
    let all = Told::default();
    let (outer, inner) = (node_ref(), node_ref());
    let mut ui = mount({
        let all = all.clone();
        move || {
            let inner = div()
                .h(200.0)
                .overflow_y_scroll()
                .node_ref(inner)
                .child(long(1000.0, &all));
            div()
                .size_full()
                .overflow_y_scroll()
                .node_ref(outer)
                .child(div().h(200.0))
                .child(inner)
                .child(div().h(1000.0))
        }
    });
    assert_eq!(told(&all), [(0.0, 100.0)]);
    inner.scroll_to(0.0, 500.0);
    ui.update();
    assert_eq!(told(&all), [(500.0, 100.0)]);
    outer.scroll_to(0.0, 250.0);
    ui.update();
    assert_eq!(told(&all), [(550.0, 150.0)]);
    outer.scroll_to(0.0, 1000.0);
    ui.update();
    assert_eq!(told(&all), [(0.0, 0.0)], "out of sight");
}

#[test]
fn a_part_is_in_the_size_of_the_node_itself() {
    let all = Told::default();
    let shown = signal(true);
    let mut ui = Ui::new({
        let all = all.clone();
        move || {
            div()
                .size_full()
                .overflow_y_scroll()
                .dyn_style(move |s| if shown.get() { s } else { s.hidden() })
                .child(long(1000.0, &all))
        }
    });
    resize(&mut ui, 300, Scale(180));
    assert_eq!(told(&all), [(0.0, 200.0)], "300 pixels at 1.5");
    shown.set(false);
    ui.update();
    assert_eq!(told(&all), [(0.0, 0.0)]);
    shown.set(true);
    ui.update();
    assert_eq!(told(&all), [(0.0, 200.0)]);
}

/// What the listener adds is laid out before the frame.
#[test]
fn what_comes_in_answer_is_there_in_the_same_frame() {
    let (scroller, filled, first) = (node_ref(), node_ref(), signal(0));
    let mut ui = mount(move || {
        let row = move || div().h(20.0).node_ref(filled);
        div()
            .size_full()
            .overflow_y_scroll()
            .node_ref(scroller)
            .child(
                div()
                    .h(10_000.0)
                    .relative()
                    .on_visible_part(move |r| first.set_if_changed(r.y as i32))
                    .child(
                        div()
                            .absolute()
                            .dyn_style(move |s| s.top(first.get() as f32))
                            .child(row()),
                    ),
            )
    });
    scroller.scroll_to(0.0, 4000.0);
    ui.update();
    assert_eq!(filled.rect().unwrap().y, 0);
}

#[test]
fn what_is_held_stays_unless_scrolled_to_the_start() {
    let (scroller, held, above) = (node_ref(), node_ref(), signal(100.0f32));
    let mut ui = mount(move || {
        div()
            .size_full()
            .overflow_y_scroll()
            .node_ref(scroller)
            .child(div().flex_none().dyn_style(move |s| s.h(above.get())))
            .child(div().h(50.0).node_ref(held))
            .child(div().h(1000.0))
    });
    let mut grow = |to: f32| {
        held.hold_in_place();
        above.set(to);
        ui.update();
        held.rect().unwrap().y
    };
    assert_eq!(grow(140.0), 140, "at the start, what is new shows");
    scroller.scroll_to(0.0, 60.0);
    assert_eq!(grow(400.0), 80);
    assert_eq!(grow(200.0), 80);
}

/// Scrolls by `dy`, as the user does.
fn scroll(ui: &mut Ui, dy: f32) {
    ui.handle_event(WindowEvent::Scroll {
        position: PointF::new(200.0, 100.0),
        delta_x: 0.0,
        delta_y: dy,
        modifiers: Modifiers::default(),
        source: ScrollSource::Unknown,
        phase: ScrollPhase::Single,
        time: 0,
    });
    ui.update();
}

#[test]
fn what_stays_at_its_end_does_until_it_is_scrolled_up() {
    for scale in [Scale(120), Scale(210)] {
        let (scroller, last) = (node_ref(), node_ref());
        let (above, below) = (signal(1000.0f32), signal(50.0f32));
        let mut ui = Ui::new(move || {
            let part = |h: Signal<f32>| div().flex_none().dyn_style(move |s| s.h(h.get()));
            div()
                .size_full()
                .border(3.0_f32)
                .p(10.0_f32)
                .overflow_y_scroll()
                .stay_at_end()
                .node_ref(scroller)
                .child(part(above))
                .child(part(below).node_ref(last))
        });
        resize(&mut ui, 300, scale);
        // The end of the last one is where the padding begins.
        let from_end = || {
            let height = scroller.rect().unwrap().height;
            let rect = last.rect().unwrap();
            height - scale.px(13.0) - rect.bottom()
        };
        assert_eq!(from_end(), 0, "it starts there");
        below.set(120.0);
        ui.update();
        assert_eq!(from_end(), 0);
        above.set(400.0);
        ui.update();
        assert_eq!(from_end(), 0);
        resize(&mut ui, 180, scale);
        assert_eq!(from_end(), 0);
        resize(&mut ui, 300, scale);
        assert_eq!(from_end(), 0);

        scroll(&mut ui, -40.0);
        let at = scroller.scroll_offset().y;
        below.set(500.0);
        ui.update();
        assert_eq!(scroller.scroll_offset().y, at, "someone reads there");
        scroll(&mut ui, 1e6);
        assert_eq!(from_end(), 0);
        below.set(700.0);
        ui.update();
        assert_eq!(from_end(), 0);

        // With little in it there is nothing to scroll, and then there is.
        above.set(10.0);
        below.set(10.0);
        ui.update();
        assert_eq!(scroller.scroll_offset().y, 0.0);
        below.set(2000.0);
        ui.update();
        assert_eq!(from_end(), 0);
    }
}
