//! What a finger on a touchscreen does: tap, scroll or drag. See
//! `docs/design/08-scrolling-and-settings.md`.
//!
//! The platform only says where the finger is. What it does depends on what is under it, so that is
//! decided here, the same for every platform.

use crate::event::{PointerButton, ScrollPhase, ScrollSource, TouchPhase};
use crate::geometry::PointF;
use crate::tree::with_doc;
use crate::ui::{Drag, Ui, can_scroll};

/// Logical pixels a finger may move and still tap. More than for a mouse: fingers aren't as still.
const TAP_SLOP: f32 = 8.0;

/// The finger that is down.
pub(crate) struct Touch {
    start: PointF,
    last: PointF,
    does: Does,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Does {
    /// It hasn't moved far: a tap, unless it does.
    Press,
    /// What it pressed goes with it, as with a mouse.
    Drag,
    Scroll,
}

impl Ui {
    pub(crate) fn touch(&mut self, p: PointF, phase: TouchPhase, time: u32) {
        match phase {
            TouchPhase::Began => self.touch_began(p, time),
            TouchPhase::Moved => self.touch_moved(p, time),
            TouchPhase::Ended => self.touch_ended(p, time),
            TouchPhase::Cancelled => self.touch_cancelled(time),
        }
    }

    fn touch_began(&mut self, p: PointF, time: u32) {
        // A mouse is holding something, which goes on.
        if self.press.is_some() {
            return;
        }
        self.end_scroll_gesture();
        self.pointer_still = false;
        self.pointer_moved(p);
        self.pointer_down(p, PointerButton::Primary, time);
        let at_once = self.press.as_ref().is_some_and(|press| {
            matches!(press.drag, Drag::Scrollbar(..))
                || press.gesture.as_ref().is_some_and(|g| g.is_immediate())
        });
        self.touch = Some(Touch {
            start: p,
            last: p,
            does: if at_once { Does::Drag } else { Does::Press },
        });
    }

    fn touch_moved(&mut self, p: PointF, time: u32) {
        let Some(touch) = &mut self.touch else {
            return;
        };
        let (start, last, does) = (touch.start, touch.last, touch.does);
        match does {
            Does::Press => {
                let slop = with_doc(|d| d.scale.pxf(TAP_SLOP));
                if start.distance(p) < slop {
                    return;
                }
                let drags = self.touch_drags(start, p);
                let Some(touch) = &mut self.touch else {
                    return;
                };
                touch.last = p;
                if drags {
                    touch.does = Does::Drag;
                    self.pointer_moved(p);
                    return;
                }
                touch.does = Does::Scroll;
                // It wasn't a tap after all, nor the first of two.
                self.cancel_press();
                self.last_click = None;
                self.touch_left();
                self.touch_scroll(start, p, ScrollPhase::Began, time);
            }
            Does::Drag => {
                touch.last = p;
                self.pointer_moved(p);
            }
            Does::Scroll => {
                touch.last = p;
                if last != p {
                    self.touch_scroll(last, p, ScrollPhase::Moved, time);
                }
            }
        }
    }

    fn touch_ended(&mut self, p: PointF, time: u32) {
        let Some(touch) = self.touch.take() else {
            return;
        };
        match touch.does {
            // Where it was put down is what was meant, not where it rolled to.
            Does::Press => self.pointer_up(touch.start, PointerButton::Primary),
            Does::Drag => self.pointer_up(p, PointerButton::Primary),
            Does::Scroll => {
                self.touch_scroll(p, p, ScrollPhase::Lifted { fling: true }, time);
                return;
            }
        }
        self.touch_left();
    }

    /// The system took the finger for something of its own: nothing was tapped or dropped.
    fn touch_cancelled(&mut self, time: u32) {
        let Some(touch) = self.touch.take() else {
            return;
        };
        if touch.does == Does::Scroll {
            let p = touch.last;
            self.touch_scroll(p, p, ScrollPhase::Lifted { fling: false }, time);
            self.end_scroll_gesture();
            return;
        }
        self.cancel_gesture_for_focus();
        self.cancel_press();
        self.last_click = None;
        self.touch_left();
    }

    /// Whether a finger that moved from `start` to `p` takes what it pressed along, and doesn't
    /// scroll. What is grabbed is there to be moved. What can be dragged elsewhere, like the cards
    /// of a list, only goes where the finger couldn't scroll.
    fn touch_drags(&mut self, start: PointF, p: PointF) -> bool {
        let draggable = match &self.press {
            Some(press) => match &press.gesture {
                Some(g) if !g.carries_data() => return true,
                Some(_) => true,
                None => matches!(press.drag, Drag::SelectedText(..)),
            },
            None => false,
        };
        if !draggable {
            return false;
        }
        // Only the way it mostly goes counts: no finger moves exactly along an axis.
        let (dx, dy) = (start.x - p.x, start.y - p.y);
        let (dx, dy) = if dx.abs() > dy.abs() {
            (dx, 0.0)
        } else {
            (0.0, dy)
        };
        let chain = self.gesture_chain(start).unwrap_or_default();
        !with_doc(|d| chain.iter().any(|&id| can_scroll(d, id, dx, dy)))
    }

    fn touch_scroll(&mut self, from: PointF, to: PointF, phase: ScrollPhase, time: u32) {
        let (dx, dy) = (from.x - to.x, from.y - to.y);
        // What is under the finger when it starts to move is what was under it all along.
        let p = if phase == ScrollPhase::Began {
            from
        } else {
            to
        };
        self.scroll(p, dx, dy, ScrollSource::Touch, phase, time);
    }

    /// There is no pointer without a finger, and nothing it is over.
    fn touch_left(&mut self) {
        self.pointer = None;
        self.set_hovered(Vec::new());
    }
}
