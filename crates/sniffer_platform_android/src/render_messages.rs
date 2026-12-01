//! Platform-agnostic render-thread message decoding and redraw coalescing.
//!
//! Keeping this module free of Android types lets the message contract and the
//! coalescing rules be unit-tested on the host toolchain; only the EGL/GL
//! actions live in `app::render_thread`.

use crossbeam_channel::{Receiver, Sender};

/// Messages sent from the Android main thread to the render thread.
#[derive(Debug)]
pub enum RenderMessage {
    InitWindow(usize, f32, f32),
    WindowResized(usize, f32, f32),
    TerminateWindow(Option<Sender<()>>),
    LowMemory,
    Destroy,
    RequestRedraw,
}

/// Decoded message carrying only the payload the render thread acts on.
#[derive(Debug)]
pub enum RenderMessageKind {
    InitWindow(usize),
    WindowResized,
    TerminateWindow(Option<Sender<()>>),
    LowMemory,
    Destroy,
    RequestRedraw,
}

/// Decodes a [`RenderMessage`] once, in one place.
#[must_use]
pub fn classify(msg: RenderMessage) -> RenderMessageKind {
    match msg {
        RenderMessage::InitWindow(ptr, _w, _h) => RenderMessageKind::InitWindow(ptr),
        RenderMessage::WindowResized(_ptr, _w, _h) => RenderMessageKind::WindowResized,
        RenderMessage::TerminateWindow(ack) => RenderMessageKind::TerminateWindow(ack),
        RenderMessage::LowMemory => RenderMessageKind::LowMemory,
        RenderMessage::Destroy => RenderMessageKind::Destroy,
        RenderMessage::RequestRedraw => RenderMessageKind::RequestRedraw,
    }
}

/// Drains consecutive `RequestRedraw` tokens and returns the first message that
/// is not a redraw, leaving it for the caller to handle.
///
/// The previous inline loop consumed (and therefore dropped) that first
/// non-redraw message, so a `Destroy`/`TerminateWindow` queued behind redraws
/// could be lost.
pub fn next_non_redraw(rx: &Receiver<RenderMessage>) -> Option<RenderMessage> {
    loop {
        match rx.try_recv() {
            Ok(RenderMessage::RequestRedraw) => {}
            Ok(other) => return Some(other),
            Err(_) => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_unwraps_init_window_pointer() {
        match classify(RenderMessage::InitWindow(0x1234, 100.0, 200.0)) {
            RenderMessageKind::InitWindow(ptr) => assert_eq!(ptr, 0x1234),
            other => panic!("unexpected kind: {other:?}"),
        }
    }

    #[test]
    fn classify_maps_every_message() {
        assert!(matches!(
            classify(RenderMessage::WindowResized(0, 1.0, 2.0)),
            RenderMessageKind::WindowResized
        ));
        assert!(matches!(
            classify(RenderMessage::LowMemory),
            RenderMessageKind::LowMemory
        ));
        assert!(matches!(
            classify(RenderMessage::Destroy),
            RenderMessageKind::Destroy
        ));
        assert!(matches!(
            classify(RenderMessage::RequestRedraw),
            RenderMessageKind::RequestRedraw
        ));

        let (tx, _rx) = crossbeam_channel::bounded(1);
        assert!(matches!(
            classify(RenderMessage::TerminateWindow(Some(tx))),
            RenderMessageKind::TerminateWindow(Some(_))
        ));
    }

    #[test]
    fn next_non_redraw_drains_redraws_and_preserves_the_next_message() {
        let (tx, rx) = crossbeam_channel::bounded(8);
        tx.send(RenderMessage::RequestRedraw).unwrap();
        tx.send(RenderMessage::RequestRedraw).unwrap();
        tx.send(RenderMessage::LowMemory).unwrap();
        tx.send(RenderMessage::RequestRedraw).unwrap();

        match next_non_redraw(&rx) {
            Some(RenderMessage::LowMemory) => {}
            other => panic!("expected LowMemory, got {other:?}"),
        }

        // The redraw queued after LowMemory is still there for the next pass.
        assert!(matches!(rx.try_recv(), Ok(RenderMessage::RequestRedraw)));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn next_non_redraw_returns_none_when_only_redraws_are_queued() {
        let (tx, rx) = crossbeam_channel::bounded(4);
        tx.send(RenderMessage::RequestRedraw).unwrap();
        tx.send(RenderMessage::RequestRedraw).unwrap();

        assert!(next_non_redraw(&rx).is_none());
        assert!(rx.is_empty());
    }
}
