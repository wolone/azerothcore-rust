use super::{visibility_update, BoundMovementView, NpcCreateData, VisibilityUpdateError};
use crate::{characters::CharacterPosition, Spawn, ViewArea};
use wow_world_messages::{
    wrath::{Map, Vector3d, SMSG_LOGIN_VERIFY_WORLD, SMSG_UPDATE_OBJECT},
    Guid,
};

#[derive(Clone, Copy)]
pub struct WorldEntryLocation {
    pub map: u16,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub orientation: f32,
}

impl From<CharacterPosition> for WorldEntryLocation {
    fn from(position: CharacterPosition) -> Self {
        Self {
            map: position.map,
            x: position.x,
            y: position.y,
            z: position.z,
            orientation: position.orientation,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum WorldEntryError {
    UnknownMap(u16),
    InvalidLocation,
    InvalidMover,
    InvalidRadius,
    UnresolvedVisibility(VisibilityUpdateError),
}

pub struct InitialWorldView {
    pub location: SMSG_LOGIN_VERIFY_WORLD,
    pub nearby: Option<SMSG_UPDATE_OBJECT>,
    pub movement: BoundMovementView,
}

/// Prepares the initial location and NPC view for an already-authorized character.
///
/// These two packet values are not a complete login sequence and do not send any data.
pub fn prepare_initial_world_view<'a>(
    location: WorldEntryLocation,
    mover: Guid,
    radius: f32,
    spawns: &[Spawn],
    resolve_entered: impl FnMut(u32) -> Option<NpcCreateData<'a>>,
) -> Result<InitialWorldView, WorldEntryError> {
    let map = Map::from_int(u32::from(location.map))
        .map_err(|_| WorldEntryError::UnknownMap(location.map))?;
    if ![location.x, location.y, location.z, location.orientation]
        .into_iter()
        .all(f32::is_finite)
    {
        return Err(WorldEntryError::InvalidLocation);
    }
    if mover.is_zero() {
        return Err(WorldEntryError::InvalidMover);
    }
    let area =
        ViewArea::new(location.x, location.y, radius).ok_or(WorldEntryError::InvalidRadius)?;
    let mut movement = BoundMovementView::new(mover, location.map, radius)
        .ok_or(WorldEntryError::InvalidRadius)?;
    let delta = movement.tracker.update(area, spawns);
    let nearby = visibility_update(&delta, |_| None, resolve_entered)
        .map_err(WorldEntryError::UnresolvedVisibility)?;
    Ok(InitialWorldView {
        location: SMSG_LOGIN_VERIFY_WORLD {
            map,
            position: Vector3d {
                x: location.x,
                y: location.y,
                z: location.z,
            },
            orientation: location.orientation,
        },
        nearby,
        movement,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use wow_world_messages::wrath::{opcodes::ServerOpcodeMessage, ServerMessage};

    fn entry() -> WorldEntryLocation {
        WorldEntryLocation {
            map: 0,
            x: -8949.0,
            y: 524.0,
            z: 63.0,
            orientation: 0.5,
        }
    }

    #[test]
    fn encodes_an_initial_world_location_even_without_nearby_objects() {
        let initial =
            prepare_initial_world_view(entry(), Guid::new(42), 5.0, &[], |_| unreachable!())
                .unwrap();
        assert!(initial.nearby.is_none());

        let mut bytes = Vec::new();
        initial
            .location
            .write_unencrypted_server(&mut bytes)
            .unwrap();
        let message = ServerOpcodeMessage::read_unencrypted(bytes.as_slice()).unwrap();
        let ServerOpcodeMessage::SMSG_LOGIN_VERIFY_WORLD(message) = message else {
            panic!("expected a Wrath initial world location");
        };
        assert_eq!(message.map, Map::EasternKingdoms);
        assert_eq!(message.position.x, -8949.0);
        assert_eq!(message.position.y, 524.0);
        assert_eq!(message.position.z, 63.0);
        assert_eq!(message.orientation, 0.5);
    }

    #[test]
    fn rejects_unknown_maps_and_non_finite_locations() {
        let mut location = entry();
        location.map = u16::MAX;
        let bad_map = prepare_initial_world_view(location, Guid::new(42), 5.0, &[], |_| None);
        assert!(matches!(
            bad_map,
            Err(WorldEntryError::UnknownMap(u16::MAX))
        ));
        location = entry();
        location.z = f32::NAN;
        let bad_location = prepare_initial_world_view(location, Guid::new(42), 5.0, &[], |_| None);
        assert!(matches!(
            bad_location,
            Err(WorldEntryError::InvalidLocation)
        ));
    }
}
