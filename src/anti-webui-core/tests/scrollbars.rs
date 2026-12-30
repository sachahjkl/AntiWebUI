//! Dragging the thumb of a scrollbar: it stays under the pointer, and reaches both ends.

use anti_webui_core::Ui;
use anti_webui_core::event::{Modifiers, PointerButton, WindowEvent};
use anti_webui_core::geometry::{PointF, RectI, Scale, SizeI};
use anti_webui_core::prelude::*;
use anti_webui_core::scene::Primitive;
use anti_webui_core::time::Instant;

const BAR: Color = rgb(0x12_34_56);

struct Bar {
    ui: Ui,
    scroller: NodeRef,
    long: Signal<f32>,
    vertical: bool,
}

impl Bar {
    /// A scroller of 400 by 300 which begins at 10, 20.
    fn new(long: f32, vertical: bool, scale: Scale) -> Self {
        let (scroller, long) = (node_ref(), signal(long));
        let mut ui = Ui::new(move || {
            let content = div().flex_none().dyn_style(move |s| match vertical {
                true => s.h(long.get()).w(10.0_f32),
                false => s.w(long.get()).h(10.0_f32),
            });
            let scroller = div()
                .absolute()
                .left(10.0_f32)
                .top(20.0_f32)
                .w(400.0_f32)
                .h(300.0_f32)
                .scrollbar_color(BAR)
                .node_ref(scroller)
                .child(content);
            match vertical {
                true => scroller.overflow_y_scroll(),
                false => scroller.overflow_x_scroll(),
            }
        });
        ui.handle_event(WindowEvent::Resized {
            size: SizeI::new(scale.px(500.0), scale.px(400.0)),
            scale,
        });
        ui.update();
        Self {
            ui,
            scroller,
            long,
            vertical,
        }
    }

    /// Where the thumb is painted.
    fn thumb(&mut self) -> RectI {
        let scene = self.ui.paint(Instant::now());
        let bar = scene.primitives.iter().find_map(|p| match p {
            Primitive::Quad(q) if q.background == BAR => Some(q.rect),
            _ => None,
        });
        bar.expect("a thumb")
    }

    fn at(&mut self) -> f32 {
        self.ui.update();
        let at = self.scroller.scroll_offset();
        if self.vertical { at.y } else { at.x }
    }

    /// Along the bar.
    fn point(&mut self, along: f32, pressed: Option<bool>) {
        let thumb = self.thumb();
        let position = match self.vertical {
            true => PointF::new(thumb.x as f32 + 2.0, along),
            false => PointF::new(along, thumb.y as f32 + 2.0),
        };
        let modifiers = Modifiers::default();
        self.ui.handle_event(WindowEvent::PointerMoved {
            position,
            modifiers,
        });
        if let Some(pressed) = pressed {
            self.ui.handle_event(WindowEvent::PointerButton {
                position,
                button: PointerButton::Primary,
                pressed,
                modifiers,
                time: 0,
            });
        }
        self.ui.update();
    }

    /// The start of the thumb and its end.
    fn ends(&mut self) -> (f32, f32) {
        let thumb = self.thumb();
        match self.vertical {
            true => (thumb.y as f32, thumb.bottom() as f32),
            false => (thumb.x as f32, thumb.right() as f32),
        }
    }
}

/// With very long content, the thumb is longer than its share.
#[test]
fn the_thumb_stays_under_the_pointer_up_to_both_ends() {
    for vertical in [true, false] {
        for long in [900.0, 20_000.0, 1_000_000.0] {
            for scale in [Scale(120), Scale(210)] {
                let mut bar = Bar::new(long, vertical, scale);
                let view = if vertical { 300.0 } else { 400.0 };
                let (from, to) = match vertical {
                    true => (scale.px(20.0), scale.px(320.0)),
                    false => (scale.px(10.0), scale.px(410.0)),
                };
                let (start, end) = bar.ends();
                // Near its end, as far from its start as it gets.
                let grab = end - start - 3.0;
                bar.point(start + grab, Some(true));
                assert_eq!(bar.at(), 0.0, "pressing it moves nothing");
                let half = (from + to) as f32 / 2.0;
                bar.point(half, None);
                assert!((bar.ends().0 + grab - half).abs() <= 1.0);
                // The pointer does not have to leave the box.
                bar.point(to as f32, None);
                let last = bar.at();
                assert!((last - (long - view)).abs() < 1.0, "{last} of {long}");
                bar.point(half, None);
                assert!((bar.ends().0 + grab - half).abs() <= 1.0);
                bar.point(from as f32, Some(false));
                assert_eq!(bar.at(), 0.0);
            }
        }
    }
}

/// As with a list that finds out how tall its rows are.
#[test]
fn the_thumb_stays_under_the_pointer_when_the_content_grows() {
    let mut bar = Bar::new(5000.0, true, Scale(120));
    let (start, _) = bar.ends();
    bar.point(start + 5.0, Some(true));
    bar.point(150.0, None);
    bar.long.set(9000.0);
    bar.ui.update();
    bar.point(200.0, None);
    assert!((bar.ends().0 + 5.0 - 200.0).abs() <= 1.0);
}
