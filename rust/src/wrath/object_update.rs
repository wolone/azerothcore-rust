use super::npc_create::{npc_create_object, InvalidNpcCreate, NpcInitialState};
use crate::{CreatureModel, Spawn, VisibilityDelta};
use wow_world_messages::{
    wrath::{Object, SMSG_UPDATE_OBJECT},
    Guid,
};

/// A left spawn for which the caller did not supply a nonzero runtime GUID.
#[derive(Debug, PartialEq, Eq)]
pub struct MissingRuntimeGuid(pub u32);

/// Builds a Wrath out-of-range block for NPCs leaving the viewer's range.
///
/// Resolve the GUIDs from the live object registry, not from database spawn identifiers.
/// Entered NPCs are intentionally not encoded here.
pub fn out_of_range_update(
    delta: &VisibilityDelta,
    mut resolve_guid: impl FnMut(u32) -> Option<Guid>,
) -> Result<Option<SMSG_UPDATE_OBJECT>, MissingRuntimeGuid> {
    if delta.left.is_empty() {
        return Ok(None);
    }
    let guids = delta
        .left
        .iter()
        .map(|&spawn_id| {
            resolve_guid(spawn_id)
                .filter(|guid| !guid.is_zero())
                .ok_or(MissingRuntimeGuid(spawn_id))
        })
        .collect::<Result<Vec<_>, _>>()?;

    Ok(Some(SMSG_UPDATE_OBJECT {
        objects: vec![Object::OutOfRangeObjects { guids }],
    }))
}

pub struct NpcCreateData<'a> {
    pub spawn: &'a Spawn,
    pub guid: Guid,
    pub model: &'a CreatureModel,
    pub state: &'a NpcInitialState,
}

#[derive(Debug, PartialEq, Eq)]
pub enum VisibilityUpdateError {
    MissingRemovalGuid(MissingRuntimeGuid),
    MissingCreateData(u32),
    MismatchedCreateSpawn(u32),
    InvalidCreate {
        spawn_id: u32,
        error: InvalidNpcCreate,
    },
}

/// Builds one Wrath update from a visibility delta, with removals before creations.
/// No partial update is returned if any required runtime data is missing.
pub fn visibility_update<'a>(
    delta: &VisibilityDelta,
    resolve_left: impl FnMut(u32) -> Option<Guid>,
    mut resolve_entered: impl FnMut(u32) -> Option<NpcCreateData<'a>>,
) -> Result<Option<SMSG_UPDATE_OBJECT>, VisibilityUpdateError> {
    let mut objects = out_of_range_update(delta, resolve_left)
        .map_err(VisibilityUpdateError::MissingRemovalGuid)?
        .map_or_else(Vec::new, |packet| packet.objects);
    for &spawn_id in &delta.entered {
        let Some(data) = resolve_entered(spawn_id) else {
            return Err(VisibilityUpdateError::MissingCreateData(spawn_id));
        };
        if data.spawn.guid != spawn_id {
            return Err(VisibilityUpdateError::MismatchedCreateSpawn(spawn_id));
        }
        let object = npc_create_object(data.spawn, data.guid, data.model, data.state)
            .map_err(|error| VisibilityUpdateError::InvalidCreate { spawn_id, error })?;
        objects.push(object);
    }
    if objects.is_empty() {
        return Ok(None);
    }
    Ok(Some(SMSG_UPDATE_OBJECT { objects }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use wow_world_messages::wrath::{opcodes::ServerOpcodeMessage, ServerMessage};

    #[test]
    fn serializes_only_left_objects_using_their_runtime_guids() {
        let delta = VisibilityDelta {
            entered: vec![10],
            left: vec![2, 7],
        };
        let packet = out_of_range_update(&delta, |id| Some(Guid::new(100 + u64::from(id))))
            .unwrap()
            .unwrap();
        let mut frame = Vec::new();
        packet.write_unencrypted_server(&mut frame).unwrap();

        let decoded = ServerOpcodeMessage::read_unencrypted(frame.as_slice()).unwrap();
        let ServerOpcodeMessage::SMSG_UPDATE_OBJECT(decoded) = decoded else {
            panic!("expected a Wrath update object packet");
        };
        assert_eq!(
            decoded.objects,
            vec![Object::OutOfRangeObjects {
                guids: vec![Guid::new(102), Guid::new(107)],
            }]
        );
    }

    #[test]
    fn skips_empty_updates_and_rejects_missing_or_zero_runtime_guids() {
        let delta = VisibilityDelta {
            entered: vec![1],
            left: vec![],
        };
        assert!(out_of_range_update(&delta, |_| unreachable!())
            .unwrap()
            .is_none());

        let delta = VisibilityDelta {
            entered: vec![],
            left: vec![5, 7],
        };
        assert_eq!(
            out_of_range_update(&delta, |id| (id == 5).then_some(Guid::new(500))).unwrap_err(),
            MissingRuntimeGuid(7)
        );
        assert_eq!(
            out_of_range_update(&delta, |_| Some(Guid::zero())).unwrap_err(),
            MissingRuntimeGuid(5)
        );
    }
}
