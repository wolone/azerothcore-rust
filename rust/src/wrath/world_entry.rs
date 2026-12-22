use super::{visibility_update, BoundMovementView, NpcCreateData, VisibilityUpdateError};
use crate::{
    characters::{load_character_position, CharacterPosition},
    load_creature_models, load_spawns,
    npc_stats::{load_npc_minimum_stats, NpcMinimumStats},
    CreatureModel, Spawn, ViewArea,
};
use sqlx::MySqlConnection;
use std::collections::HashMap;
use wow_world_messages::{
    wrath::{Map, Vector3d, CMSG_PLAYER_LOGIN, SMSG_LOGIN_VERIFY_WORLD, SMSG_UPDATE_OBJECT},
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

#[derive(Debug)]
pub enum CharacterEntryError {
    InvalidAccount,
    InvalidPlayerGuid,
    Database(sqlx::Error),
}

pub struct CharacterEntry {
    pub mover: Guid,
    pub location: WorldEntryLocation,
}

/// Resolves a requested character using the account identity of an existing authenticated session.
/// No account identity is accepted from the client packet itself.
pub async fn resolve_character_entry(
    db: &mut MySqlConnection,
    session_account_id: u32,
    request: &CMSG_PLAYER_LOGIN,
) -> Result<Option<CharacterEntry>, CharacterEntryError> {
    if session_account_id == 0 {
        return Err(CharacterEntryError::InvalidAccount);
    }
    let character_guid =
        u32::try_from(request.guid.guid()).map_err(|_| CharacterEntryError::InvalidPlayerGuid)?;
    if character_guid == 0 {
        return Err(CharacterEntryError::InvalidPlayerGuid);
    }

    let position = load_character_position(db, session_account_id, character_guid)
        .await
        .map_err(CharacterEntryError::Database)?;
    Ok(position.map(|position| CharacterEntry {
        mover: request.guid,
        location: position.into(),
    }))
}

pub struct CharacterWorldSnapshot {
    pub character: CharacterEntry,
    pub spawns: Vec<Spawn>,
    pub models: HashMap<u32, Vec<CreatureModel>>,
    pub minimum_stats: HashMap<u32, NpcMinimumStats>,
}

#[derive(Debug)]
pub enum CharacterWorldError {
    Character(CharacterEntryError),
    WorldData(sqlx::Error),
}

/// Looks up the authenticated session's selected character before reading its map data.
/// Both inputs are read-only database connections; no update is sent to a client.
pub async fn load_character_world_snapshot(
    characters_db: &mut MySqlConnection,
    world_db: &mut MySqlConnection,
    session_account_id: u32,
    request: &CMSG_PLAYER_LOGIN,
) -> Result<Option<CharacterWorldSnapshot>, CharacterWorldError> {
    let character = resolve_character_entry(characters_db, session_account_id, request)
        .await
        .map_err(CharacterWorldError::Character)?;
    let Some(character) = character else {
        return Ok(None);
    };
    let map = character.location.map;
    let spawns = load_spawns(world_db, map)
        .await
        .map_err(CharacterWorldError::WorldData)?;
    let models = load_creature_models(world_db, map)
        .await
        .map_err(CharacterWorldError::WorldData)?;
    let minimum_stats = load_npc_minimum_stats(world_db, map)
        .await
        .map_err(CharacterWorldError::WorldData)?;
    Ok(Some(CharacterWorldSnapshot {
        character,
        spawns,
        models,
        minimum_stats,
    }))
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
