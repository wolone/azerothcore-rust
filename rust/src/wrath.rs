//! Adapter for already-decoded Wrath movement messages.

use crate::ViewArea;
use wow_world_messages::wrath::MSG_MOVE_HEARTBEAT;

/// Converts a decoded 3.3.5a heartbeat position to an XY view area.
///
/// Use only after the caller has validated the mover and movement in a live session.
/// This helper does not authenticate the client or make its position authoritative.
pub fn heartbeat_view_area(message: &MSG_MOVE_HEARTBEAT, radius: f32) -> Option<ViewArea> {
    let position = &message.info.position;
    if !position.z.is_finite() || !message.info.orientation.is_finite() {
        return None;
    }
    ViewArea::new(position.x, position.y, radius)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Spawn, VisibilityDelta, VisibilityTracker};
    use wow_world_messages::wrath::opcodes::ClientOpcodeMessage;

    // Synthetic in-memory client frame: packed GUID 42 and movement at [15, 0, 1.5].
    const HEARTBEAT_FRAME: &[u8] = &[
        // Client size and opcode.
        0x00, 0x24, 0xee, 0x00, 0x00, 0x00,
        // Packed GUID.
        0x01, 0x2a,
        // Movement flags, extra flags, and timestamp.
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x7b, 0x00, 0x00, 0x00,
        // X, Y, Z, and orientation.
        0x00, 0x00, 0x70, 0x41, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xc0, 0x3f, 0x00, 0x00, 0x00,
        0x3f,
        // Fall time.
        0x00, 0x00, 0x00, 0x00,
    ];

    #[test]
    fn decoded_heartbeat_updates_the_single_map_view() {
        let packet = ClientOpcodeMessage::read_unencrypted(HEARTBEAT_FRAME).unwrap();
        let ClientOpcodeMessage::MSG_MOVE_HEARTBEAT(message) = packet else {
            panic!("expected a Wrath movement heartbeat");
        };
        assert_eq!(message.info.timestamp, 123);
        let spawns = [
            Spawn::from((1, 5, 0, "First".into(), 1.0, 0.0, 0.0, 0.0)),
            Spawn::from((2, 5, 0, "Second".into(), 16.0, 0.0, 0.0, 0.0)),
        ];
        let mut tracker = VisibilityTracker::new(0);
        tracker.update(ViewArea::new(0.0, 0.0, 3.0).unwrap(), &spawns);
        let area = heartbeat_view_area(&message, 3.0).unwrap();
        assert_eq!(
            tracker.update(area, &spawns),
            VisibilityDelta {
                entered: vec![2],
                left: vec![1],
            }
        );
    }

    #[test]
    fn rejects_truncated_frames_and_non_finite_coordinates() {
        let truncated = &HEARTBEAT_FRAME[..HEARTBEAT_FRAME.len() - 1];
        assert!(ClientOpcodeMessage::read_unencrypted(truncated).is_err());

        let mut message = MSG_MOVE_HEARTBEAT::default();
        message.info.position.z = f32::NAN;
        assert!(heartbeat_view_area(&message, 3.0).is_none());
        message.info.position.z = 0.0;
        message.info.orientation = f32::INFINITY;
        assert!(heartbeat_view_area(&message, 3.0).is_none());
    }
}
