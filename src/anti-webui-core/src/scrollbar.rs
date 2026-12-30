//! Where the thumb of a scrollbar is: painting it and dragging it go by the same.

use crate::geometry::{RectI, Scale};
use crate::tree::Node;
use anti_webui_style::Overflow;

/// Width of thumbs in logical pixels.
const WIDTH: f32 = 6.0;
/// Between a thumb and the edges of what it scrolls.
const INSET: f32 = 2.0;
/// However long the content is, the thumb can be grabbed.
const SHORTEST: f32 = 24.0;

/// A thumb along one axis, in the coordinates of the node.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Thumb {
    pub rect: RectI,
    /// Where it is when the node is scrolled to its start.
    start: i32,
    /// How far it can go from there.
    room: i32,
    /// How far the node can scroll.
    max: i32,
}

impl Thumb {
    /// That of a node which has more than fits along the axis.
    pub fn of(node: &Node, vertical: bool, scale: Scale) -> Option<Self> {
        let pad = node.padding_abs();
        let (from, view, content, scroll, overflow) = if vertical {
            let content = node.content_size.height;
            let overflow = node.computed.overflow_y;
            (pad.y, pad.height, content, node.scroll.y, overflow)
        } else {
            let content = node.content_size.width;
            let overflow = node.computed.overflow_x;
            (pad.x, pad.width, content, node.scroll.x, overflow)
        };
        if overflow != Overflow::Scroll || content <= view || view <= 0 {
            return None;
        }
        let (width, inset) = (scale.px_min1(WIDTH), scale.px(INSET));
        let track = view - inset * 2;
        let length = (i64::from(track) * i64::from(view) / i64::from(content)) as i32;
        let length = length.max(scale.px(SHORTEST)).min(track);
        let (start, room, max) = (from + inset, track - length, content - view);
        let at = start + (i64::from(room) * i64::from(scroll) / i64::from(max)) as i32;
        let rect = if vertical {
            RectI::new(pad.right() - width - inset, at, width, length)
        } else {
            RectI::new(at, pad.bottom() - width - inset, length, width)
        };
        Some(Self {
            rect,
            start,
            room,
            max,
        })
    }

    /// How far the node is scrolled with the thumb starting at `at`.
    pub fn scroll_at(&self, at: f32) -> i32 {
        if self.room <= 0 {
            return 0;
        }
        let along = f64::from(at - self.start as f32) / f64::from(self.room);
        (along.clamp(0.0, 1.0) * f64::from(self.max)).round() as i32
    }
}
