//! What a finger on a touchscreen does with what is under it.

use anti_webui_core::Ui;
use anti_webui_core::event::*;
use anti_webui_core::geometry::{PointF, Scale, SizeI};
use anti_webui_core::prelude::*;
use anti_webui_core::settings::Settings;
use anti_webui_core::tree::with_doc;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

type Log = Rc<RefCell<Vec<String>>>;

fn mount<V: IntoView>(scale: u32, f: impl FnOnce() -> V) -> Ui {
    update_settings(|s| *s = Settings::default());
    let mut ui = Ui::new(f);
    ui.handle_event(WindowEvent::Resized {
        size: SizeI::new(600, 400),
        scale: Scale(scale),
    });
    ui.handle_event(WindowEvent::Focused(true));
    ui.update();
    ui
}

fn touch(ui: &mut Ui, x: f32, y: f32, phase: TouchPhase, time: u32) {
    ui.handle_event(WindowEvent::Touch {
        position: PointF::new(x, y),
        phase,
        modifiers: Modifiers::default(),
        time,
    });
    ui.update();
}

fn scroll_y(r: NodeRef) -> i32 {
    with_doc(|d| d.get(r.get().unwrap()).unwrap().scroll.y)
}

fn taken(log: &Log) -> Vec<String> {
    std::mem::take(&mut *log.borrow_mut())
}

/// A box that says what happens to it.
fn told(log: &Log) -> Div {
    let say = |what: &'static str| {
        let log = log.clone();
        move || log.borrow_mut().push(what.to_owned())
    };
    let (down, up, click) = (say("down"), say("up"), say("click"));
    let (over, out) = (say("over"), say("out"));
    div()
        .h(200.0)
        .on_pointer_down(move |_| down())
        .on_pointer_up(move |_| up())
        .on_click(move |_| click())
        .on_hover(move |on| if on { over() } else { out() })
}

/// [`told`] at the top of something that scrolls.
fn scroller(log: &Log, scale: u32) -> (Ui, NodeRef) {
    let view = node_ref();
    let first = told(log);
    let ui = mount(scale, move || {
        div()
            .h(pct(100.0))
            .overflow_y_scroll()
            .node_ref(view)
            .child(first)
            .child(div().h(5000.0))
    });
    (ui, view)
}

#[test]
fn a_tap_clicks_and_leaves_nothing_hovered() {
    let log = Log::default();
    let (mut ui, view) = scroller(&log, 120);
    touch(&mut ui, 100.0, 100.0, TouchPhase::Began, 0);
    // Fingers roll a little.
    touch(&mut ui, 103.0, 105.0, TouchPhase::Moved, 20);
    touch(&mut ui, 103.0, 105.0, TouchPhase::Ended, 40);
    assert_eq!(taken(&log), ["over", "down", "up", "click", "out"]);
    assert_eq!(scroll_y(view), 0);
    ui.update();
    assert!(with_doc(|d| d.state.hovered.is_empty()));
}

#[test]
fn a_swipe_scrolls_with_the_finger_and_does_not_click() {
    for scale in [120, 180, 240] {
        let log = Log::default();
        let (mut ui, view) = scroller(&log, scale);
        touch(&mut ui, 100.0, 150.0, TouchPhase::Began, 0);
        touch(&mut ui, 100.0, 130.0, TouchPhase::Moved, 10);
        assert_eq!(scroll_y(view), 20, "all of the way so far, at {scale}");
        assert_eq!(taken(&log), ["over", "down", "up", "out"]);
        touch(&mut ui, 100.0, 100.0, TouchPhase::Moved, 20);
        assert_eq!(scroll_y(view), 50);
        // Resting before it leaves, it flings nothing.
        touch(&mut ui, 100.0, 100.0, TouchPhase::Ended, 2000);
        assert!(!ui.animating());
        assert_eq!(taken(&log), [""; 0], "nothing under it lights up");
    }
}

#[test]
fn a_flick_goes_on_at_the_speed_of_the_finger() {
    let log = Log::default();
    let (mut ui, view) = scroller(&log, 120);
    touch(&mut ui, 100.0, 390.0, TouchPhase::Began, 0);
    for i in 1..=10 {
        touch(
            &mut ui,
            100.0,
            390.0 - 20.0 * i as f32,
            TouchPhase::Moved,
            i * 10,
        );
    }
    let at = scroll_y(view);
    assert_eq!(at, 200);
    touch(&mut ui, 100.0, 190.0, TouchPhase::Ended, 100);
    let start = Instant::now();
    ui.animate(start + Duration::from_millis(16));
    ui.update();
    // 2000 pixels per second are 32 in this time, and it only slows down from there.
    let moved = scroll_y(view) - at;
    assert!((24..=34).contains(&moved), "it went {moved}");
    // Touching it stops it.
    touch(&mut ui, 100.0, 300.0, TouchPhase::Began, 200);
    let at = scroll_y(view);
    ui.animate(start + Duration::from_millis(200));
    ui.update();
    assert_eq!(scroll_y(view), at);
}

#[test]
fn what_the_system_takes_is_not_a_tap() {
    let log = Log::default();
    let (mut ui, view) = scroller(&log, 120);
    touch(&mut ui, 100.0, 100.0, TouchPhase::Began, 0);
    touch(&mut ui, 100.0, 100.0, TouchPhase::Cancelled, 10);
    assert_eq!(taken(&log), ["over", "down", "up", "out"]);
    // The end of it, should it come, is nothing.
    touch(&mut ui, 100.0, 100.0, TouchPhase::Ended, 20);
    assert_eq!(taken(&log), [""; 0]);
    // A scroll stops where it is.
    touch(&mut ui, 100.0, 150.0, TouchPhase::Began, 100);
    touch(&mut ui, 100.0, 120.0, TouchPhase::Moved, 110);
    touch(&mut ui, 100.0, 120.0, TouchPhase::Cancelled, 111);
    assert!(!ui.animating());
    assert_eq!(scroll_y(view), 30);
}

/// Something grabbed in something that scrolls, and what it was told.
fn grabbed(threshold: Option<f32>) -> (Ui, NodeRef, Log) {
    let (view, log) = (node_ref(), Log::default());
    let says = log.clone();
    let ui = mount(120, move || {
        let mut grip = div().h(100.0).on_grab(move |g| {
            says.borrow_mut()
                .push(format!("{:?} {}", g.phase, g.total.y))
        });
        if let Some(t) = threshold {
            grip = grip.grab_threshold(t);
        }
        div()
            .h(pct(100.0))
            .overflow_y_scroll()
            .node_ref(view)
            .child(grip)
            .child(div().h(5000.0))
    });
    (ui, view, log)
}

#[test]
fn what_is_grabbed_goes_with_the_finger() {
    // Like a slider, from when it is pressed.
    let (mut ui, view, log) = grabbed(Some(0.0));
    touch(&mut ui, 100.0, 80.0, TouchPhase::Began, 0);
    touch(&mut ui, 100.0, 77.0, TouchPhase::Moved, 10);
    touch(&mut ui, 100.0, 40.0, TouchPhase::Moved, 20);
    touch(&mut ui, 100.0, 40.0, TouchPhase::Ended, 30);
    assert_eq!(taken(&log), ["Start 0", "Move -3", "Move -40", "End -40"]);
    assert_eq!(scroll_y(view), 0);

    // Like what is sorted, once it isn't a tap.
    let (mut ui, view, log) = grabbed(None);
    touch(&mut ui, 100.0, 80.0, TouchPhase::Began, 0);
    touch(&mut ui, 100.0, 75.0, TouchPhase::Moved, 10);
    assert_eq!(taken(&log), [""; 0]);
    touch(&mut ui, 100.0, 60.0, TouchPhase::Moved, 20);
    assert_eq!(taken(&log), ["Start 0", "Move -20"]);
    touch(&mut ui, 100.0, 60.0, TouchPhase::Cancelled, 30);
    assert_eq!(taken(&log), ["Cancel -20"]);
    assert_eq!(scroll_y(view), 0);
}

#[test]
fn what_can_be_dragged_scrolls_where_the_finger_can_scroll() {
    let (view, log) = (node_ref(), Log::default());
    let says = log.clone();
    let mut ui = mount(120, move || {
        div()
            .h(pct(100.0))
            .overflow_y_scroll()
            .node_ref(view)
            .child(div().h(100.0).draggable(|| 7i32))
            .child(
                div()
                    .h(5000.0)
                    .drop_target(move |n: &i32, _| says.borrow_mut().push(format!("dropped {n}"))),
            )
    });
    // Up scrolls.
    touch(&mut ui, 100.0, 80.0, TouchPhase::Began, 0);
    touch(&mut ui, 103.0, 60.0, TouchPhase::Moved, 10);
    assert!(dragged::<i32>().is_none());
    assert_eq!(scroll_y(view), 20);
    touch(&mut ui, 103.0, 80.0, TouchPhase::Moved, 20);
    touch(&mut ui, 103.0, 80.0, TouchPhase::Ended, 2000);
    assert_eq!(scroll_y(view), 0);
    // Sideways there is nowhere to scroll to.
    touch(&mut ui, 100.0, 80.0, TouchPhase::Began, 3000);
    touch(&mut ui, 120.0, 83.0, TouchPhase::Moved, 3010);
    assert_eq!(dragged::<i32>(), Some(7));
    touch(&mut ui, 120.0, 300.0, TouchPhase::Moved, 3020);
    touch(&mut ui, 120.0, 300.0, TouchPhase::Ended, 3030);
    assert_eq!(taken(&log), ["dropped 7"]);
    assert_eq!(scroll_y(view), 0);
}
