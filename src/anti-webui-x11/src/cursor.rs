//! Pointer cursors from the Xcursor theme.

use anti_webui_core::platform::CursorIcon;
use anti_webui_core::window::ResizeEdge;
use std::collections::HashMap;
use x11rb::NONE;
use x11rb::connection::Connection;
use x11rb::cursor::Handle;
use x11rb::protocol::xproto::{ConnectionExt as _, Cursor, Window};
use x11rb::resource_manager::Database;

/// Names to look for, the CSS one first and then older ones of themes that don't have it.
pub(crate) fn names(icon: CursorIcon) -> &'static [&'static str] {
    match icon {
        CursorIcon::Default => &["default", "left_ptr"],
        CursorIcon::Pointer => &["pointer", "hand2", "hand1"],
        CursorIcon::Text => &["text", "xterm"],
        CursorIcon::NotAllowed => &["not-allowed", "crossed_circle", "circle"],
        CursorIcon::Grab => &["grab", "openhand", "hand1"],
        CursorIcon::Grabbing => &["grabbing", "closedhand", "fleur"],
        CursorIcon::Move => &["move", "fleur"],
        CursorIcon::EwResize => &["ew-resize", "sb_h_double_arrow", "h_double_arrow"],
        CursorIcon::NsResize => &["ns-resize", "sb_v_double_arrow", "v_double_arrow"],
        CursorIcon::NwseResize => &["nwse-resize", "size_fdiag", "bd_double_arrow"],
        CursorIcon::NeswResize => &["nesw-resize", "size_bdiag", "fd_double_arrow"],
        CursorIcon::Crosshair => &["crosshair", "cross"],
        CursorIcon::Copy => &["copy", "dnd-copy"],
        CursorIcon::None => &[],
    }
}

/// The cursors for the edges of a window with a frame of its own.
pub(crate) fn edge_names(edge: ResizeEdge) -> &'static [&'static str] {
    match edge {
        ResizeEdge::Top => &["n-resize", "top_side"],
        ResizeEdge::Bottom => &["s-resize", "bottom_side"],
        ResizeEdge::Left => &["w-resize", "left_side"],
        ResizeEdge::Right => &["e-resize", "right_side"],
        ResizeEdge::TopLeft => &["nw-resize", "top_left_corner"],
        ResizeEdge::TopRight => &["ne-resize", "top_right_corner"],
        ResizeEdge::BottomLeft => &["sw-resize", "bottom_left_corner"],
        ResizeEdge::BottomRight => &["se-resize", "bottom_right_corner"],
    }
}

/// Cursors made so far, which stay until the connection closes.
pub(crate) struct Cursors {
    handle: Option<Handle>,
    made: HashMap<CursorIcon, Cursor>,
    edges: HashMap<ResizeEdge, Cursor>,
}

impl Cursors {
    pub fn new(conn: &impl Connection, screen: usize, db: &Database) -> Self {
        let handle = Handle::new(conn, screen, db)
            .ok()
            .and_then(|cookie| cookie.reply().ok());
        Self {
            handle,
            made: HashMap::new(),
            edges: HashMap::new(),
        }
    }

    /// Shows what pressing on an edge of `window` does.
    pub fn set_edge(&mut self, conn: &impl Connection, window: Window, edge: ResizeEdge) {
        let cursor = match self.edges.get(&edge) {
            Some(&c) => c,
            None => {
                let c = self.load(conn, edge_names(edge));
                self.edges.insert(edge, c);
                c
            }
        };
        let aux = x11rb::protocol::xproto::ChangeWindowAttributesAux::new().cursor(cursor);
        let _ = conn.change_window_attributes(window, &aux);
    }

    fn load(&self, conn: &impl Connection, names: &[&str]) -> Cursor {
        let Some(handle) = &self.handle else {
            return NONE;
        };
        names
            .iter()
            .find_map(|name| handle.load_cursor(conn, name).ok().filter(|&c| c != NONE))
            .unwrap_or(NONE)
    }

    /// Shows `icon` over `window`.
    pub fn set(&mut self, conn: &impl Connection, window: Window, icon: CursorIcon) {
        let cursor = match self.made.get(&icon) {
            Some(&c) => c,
            None => {
                let c = self.make(conn, window, icon);
                self.made.insert(icon, c);
                c
            }
        };
        let aux = x11rb::protocol::xproto::ChangeWindowAttributesAux::new().cursor(cursor);
        let _ = conn.change_window_attributes(window, &aux);
    }

    fn make(&self, conn: &impl Connection, window: Window, icon: CursorIcon) -> Cursor {
        if icon == CursorIcon::None {
            return invisible(conn, window).unwrap_or(NONE);
        }
        self.load(conn, names(icon))
    }
}

/// A cursor of one clear pixel.
fn invisible(conn: &impl Connection, window: Window) -> Option<Cursor> {
    let pixmap = conn.generate_id().ok()?;
    conn.create_pixmap(1, pixmap, window, 1, 1).ok()?;
    let cursor = conn.generate_id().ok()?;
    conn.create_cursor(cursor, pixmap, pixmap, 0, 0, 0, 0, 0, 0, 0, 0)
        .ok()?;
    conn.free_pixmap(pixmap).ok()?;
    Some(cursor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn css_names_come_first_and_every_shown_icon_has_some() {
        for icon in [
            CursorIcon::Default,
            CursorIcon::Pointer,
            CursorIcon::Text,
            CursorIcon::NotAllowed,
            CursorIcon::Grab,
            CursorIcon::Grabbing,
            CursorIcon::Move,
            CursorIcon::EwResize,
            CursorIcon::NsResize,
            CursorIcon::NwseResize,
            CursorIcon::NeswResize,
            CursorIcon::Crosshair,
            CursorIcon::Copy,
        ] {
            assert!(names(icon).len() >= 2, "{icon:?} has a fallback");
        }
        assert_eq!(names(CursorIcon::Pointer)[0], "pointer");
    }
}
