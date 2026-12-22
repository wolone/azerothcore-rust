//! Adapter for already-decoded Wrath movement messages.

use crate::{Spawn, ViewArea, VisibilityDelta, VisibilityTracker};
use wow_world_messages::{
    wrath::{MSG_MOVE_HEARTBEAT, SMSG_UPDATE_OBJECT},
    Guid,
};

mod authentication;
mod character_list;
mod connection;
mod npc_create;
mod object_update;
mod request_router;
mod session;
mod world_entry;
pub use authentication::{
    AuthDatabaseError, TrustedWorldAccount, VerifiedWorldSession, WorldAuthChallenge,
    WorldAuthRejected,
};
pub use character_list::{
    character_list_preview, character_list_with_appearance, character_list_with_equipment,
    load_character_list_preview, CharacterListLoadError, InvalidCharacterList,
};
pub use connection::{serve_world_session, RuntimeNpc, WorldConnectionError};
pub use npc_create::{npc_create_update, InvalidNpcCreate, NpcInitialState, NpcMovementSpeeds};
pub use object_update::{
    out_of_range_update, visibility_update, MissingRuntimeGuid, NpcCreateData,
    VisibilityUpdateError,
};
pub use request_router::{route_world_request, WorldRequest, WorldRequestRejected, WorldStage};
pub use session::{WorldSession, WorldSessionError};
pub use world_entry::{
    load_character_world_snapshot, prepare_initial_world_view, resolve_character_entry,
    CharacterEntry, CharacterEntryError, CharacterWorldError, CharacterWorldSnapshot,
    InitialWorldView, WorldEntryError, WorldEntryLocation,
};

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

/// A rejected heartbeat leaves the current view unchanged.
#[derive(Debug, PartialEq, Eq)]
pub enum HeartbeatRejected {
    WrongMover,
    InvalidPosition,
}

#[derive(Debug, PartialEq, Eq)]
pub enum MovementUpdateError {
    RejectedHeartbeat(HeartbeatRejected),
    UnresolvedVisibility(VisibilityUpdateError),
}

/// An offline or post-validation view bound to one server-selected mover and map.
///
/// This does not authenticate a user session or validate movement speed or terrain.
pub struct BoundMovementView {
    mover: Guid,
    radius: f32,
    tracker: VisibilityTracker,
}

impl BoundMovementView {
    pub fn new(mover: Guid, map: u16, radius: f32) -> Option<Self> {
        if mover.is_zero() {
            return None;
        }
        ViewArea::new(0.0, 0.0, radius)?;
        Some(Self {
            mover,
            radius,
            tracker: VisibilityTracker::new(map),
        })
    }

    pub fn apply_heartbeat(
        &mut self,
        message: &MSG_MOVE_HEARTBEAT,
        spawns: &[Spawn],
    ) -> Result<VisibilityDelta, HeartbeatRejected> {
        let area = self.accepted_area(message)?;
        Ok(self.tracker.update(area, spawns))
    }

    /// Commits the view only after all required runtime objects have been resolved.
    /// The caller still owns network delivery and session validation.
    pub fn build_heartbeat_update<'a>(
        &mut self,
        message: &MSG_MOVE_HEARTBEAT,
        spawns: &[Spawn],
        resolve_left: impl FnMut(u32) -> Option<Guid>,
        resolve_entered: impl FnMut(u32) -> Option<NpcCreateData<'a>>,
    ) -> Result<Option<SMSG_UPDATE_OBJECT>, MovementUpdateError> {
        let area = self
            .accepted_area(message)
            .map_err(MovementUpdateError::RejectedHeartbeat)?;
        let mut pending = self.tracker.clone();
        let delta = pending.update(area, spawns);
        let packet = visibility_update(&delta, resolve_left, resolve_entered)
            .map_err(MovementUpdateError::UnresolvedVisibility)?;
        self.tracker = pending;
        Ok(packet)
    }

    fn accepted_area(&self, message: &MSG_MOVE_HEARTBEAT) -> Result<ViewArea, HeartbeatRejected> {
        if message.guid != self.mover {
            return Err(HeartbeatRejected::WrongMover);
        }
        heartbeat_view_area(message, self.radius).ok_or(HeartbeatRejected::InvalidPosition)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wow_world_messages::wrath::opcodes::ClientOpcodeMessage;

    // Synthetic in-memory client frame: packed GUID 42 and movement at [15, 0, 1.5].
    const HEARTBEAT_FRAME: &[u8] = &[
        // Client size and opcode.
        0x00, 0x24, 0xee, 0x00, 0x00, 0x00, // Next: packed GUID.
        0x01, 0x2a, // Next: movement flags, extra flags, and timestamp.
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x7b, 0x00, 0x00, 0x00,
        // X, Y, Z, and orientation.
        0x00, 0x00, 0x70, 0x41, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xc0, 0x3f, 0x00, 0x00, 0x00,
        0x3f, // Next: fall time.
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

    #[test]
    fn a_rejected_mover_or_position_does_not_change_the_view() {
        let mut view = BoundMovementView::new(Guid::new(42), 0, 3.0).unwrap();
        assert!(BoundMovementView::new(Guid::zero(), 0, 3.0).is_none());
        assert!(BoundMovementView::new(Guid::new(42), 0, -1.0).is_none());
        let spawns = [
            Spawn::from((1, 5, 0, "Near origin".into(), 1.0, 0.0, 0.0, 0.0)),
            Spawn::from((2, 5, 0, "Near second point".into(), 16.0, 0.0, 0.0, 0.0)),
        ];
        let original = MSG_MOVE_HEARTBEAT {
            guid: Guid::new(42),
            ..Default::default()
        };
        assert_eq!(
            view.apply_heartbeat(&original, &spawns).unwrap().entered,
            vec![1]
        );

        let mut wrong_mover = original.clone();
        wrong_mover.guid = Guid::new(43);
        wrong_mover.info.position.x = 15.0;
        assert_eq!(
            view.apply_heartbeat(&wrong_mover, &spawns),
            Err(HeartbeatRejected::WrongMover)
        );

        let mut invalid_position = original.clone();
        invalid_position.info.position.x = f32::NAN;
        assert_eq!(
            view.apply_heartbeat(&invalid_position, &spawns),
            Err(HeartbeatRejected::InvalidPosition)
        );

        let unchanged = view.apply_heartbeat(&original, &spawns).unwrap();
        assert!(unchanged.entered.is_empty());
        assert!(unchanged.left.is_empty());
        let mut valid_move = original;
        valid_move.info.position.x = 15.0;
        assert_eq!(
            view.apply_heartbeat(&valid_move, &spawns),
            Ok(VisibilityDelta {
                entered: vec![2],
                left: vec![1],
            })
        );
    }
}
