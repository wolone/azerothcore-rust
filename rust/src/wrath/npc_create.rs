use crate::{CreatureModel, Spawn};
use wow_world_messages::{
    wrath::{
        MovementBlock, MovementBlock_MovementFlags, MovementBlock_UpdateFlag,
        MovementBlock_UpdateFlag_Living, Object, ObjectType, UpdateMask, UpdateUnit, Vector3d,
        SMSG_UPDATE_OBJECT,
    },
    Guid,
};

pub struct NpcMovementSpeeds {
    pub walk: f32,
    pub run: f32,
    pub run_back: f32,
    pub swim: f32,
    pub swim_back: f32,
    pub flight: f32,
    pub flight_back: f32,
    pub turn_rate: f32,
    pub pitch_rate: f32,
}

pub struct NpcInitialState {
    pub health: u32,
    pub max_health: u32,
    pub level: u8,
    pub faction_template: u32,
    pub timestamp: u32,
    pub speeds: NpcMovementSpeeds,
}

#[derive(Debug, PartialEq, Eq)]
pub enum InvalidNpcCreate {
    Identifier,
    Position,
    ModelScale,
    UnitState,
}

/// Builds a Wrath create block for an existing NPC becoming visible to a viewer.
///
/// The runtime GUID, selected appearance, and initial unit state come from the caller.
/// No spawn ID conversion, model selection, or live network send is performed.
pub fn npc_create_update(
    spawn: &Spawn,
    runtime_guid: Guid,
    model: &CreatureModel,
    state: &NpcInitialState,
) -> Result<SMSG_UPDATE_OBJECT, InvalidNpcCreate> {
    Ok(SMSG_UPDATE_OBJECT {
        objects: vec![npc_create_object(spawn, runtime_guid, model, state)?],
    })
}

pub(super) fn npc_create_object(
    spawn: &Spawn,
    runtime_guid: Guid,
    model: &CreatureModel,
    state: &NpcInitialState,
) -> Result<Object, InvalidNpcCreate> {
    let entry = i32::try_from(spawn.entry).map_err(|_| InvalidNpcCreate::Identifier)?;
    let display = i32::try_from(model.display_id).map_err(|_| InvalidNpcCreate::Identifier)?;
    if runtime_guid.is_zero() || entry == 0 || display == 0 {
        return Err(InvalidNpcCreate::Identifier);
    }
    if ![spawn.x, spawn.y, spawn.z, spawn.orientation]
        .into_iter()
        .all(f32::is_finite)
    {
        return Err(InvalidNpcCreate::Position);
    }
    if !model.scale.is_finite() || model.scale <= 0.0 {
        return Err(InvalidNpcCreate::ModelScale);
    }

    let health = i32::try_from(state.health).map_err(|_| InvalidNpcCreate::UnitState)?;
    let max_health = i32::try_from(state.max_health).map_err(|_| InvalidNpcCreate::UnitState)?;
    let faction = i32::try_from(state.faction_template).map_err(|_| InvalidNpcCreate::UnitState)?;
    let speeds = &state.speeds;
    if health == 0
        || max_health < health
        || state.level == 0
        || ![
            speeds.walk,
            speeds.run,
            speeds.run_back,
            speeds.swim,
            speeds.swim_back,
            speeds.flight,
            speeds.flight_back,
            speeds.turn_rate,
            speeds.pitch_rate,
        ]
        .into_iter()
        .all(|speed| speed.is_finite() && speed >= 0.0)
    {
        return Err(InvalidNpcCreate::UnitState);
    }

    let movement = MovementBlock {
        update_flag: MovementBlock_UpdateFlag::empty().set_living(
            MovementBlock_UpdateFlag_Living::Living {
                backwards_flight_speed: speeds.flight_back,
                backwards_running_speed: speeds.run_back,
                backwards_swimming_speed: speeds.swim_back,
                fall_time: 0.0,
                flags: MovementBlock_MovementFlags::empty(),
                flight_speed: speeds.flight,
                orientation: spawn.orientation,
                pitch_rate: speeds.pitch_rate,
                position: Vector3d {
                    x: spawn.x,
                    y: spawn.y,
                    z: spawn.z,
                },
                running_speed: speeds.run,
                swimming_speed: speeds.swim,
                timestamp: state.timestamp,
                turn_rate: speeds.turn_rate,
                walking_speed: speeds.walk,
            },
        ),
    };
    let unit = UpdateUnit::builder()
        .set_object_guid(runtime_guid)
        .set_object_entry(entry)
        .set_object_scale_x(model.scale)
        .set_unit_displayid(display)
        .set_unit_nativedisplayid(display)
        .set_unit_factiontemplate(faction)
        .set_unit_health(health)
        .set_unit_maxhealth(max_health)
        .set_unit_level(i32::from(state.level))
        .finalize();
    Ok(Object::CreateObject {
        guid3: runtime_guid,
        mask2: UpdateMask::Unit(unit),
        movement2: movement,
        object_type: ObjectType::Unit,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        wrath::{out_of_range_update, visibility_update, NpcCreateData, VisibilityUpdateError},
        ViewArea, VisibilityDelta, VisibilityTracker,
    };
    use wow_world_messages::wrath::{opcodes::ServerOpcodeMessage, ServerMessage};

    fn initial_state() -> NpcInitialState {
        NpcInitialState {
            health: 30,
            max_health: 40,
            level: 2,
            faction_template: 35,
            timestamp: 123,
            speeds: NpcMovementSpeeds {
                walk: 2.5,
                run: 7.0,
                run_back: 4.5,
                swim: 0.0,
                swim_back: 0.0,
                flight: 0.0,
                flight_back: 0.0,
                turn_rate: std::f32::consts::PI,
                pitch_rate: std::f32::consts::PI,
            },
        }
    }

    fn decode(update: &SMSG_UPDATE_OBJECT) -> Box<SMSG_UPDATE_OBJECT> {
        let mut frame = Vec::new();
        update.write_unencrypted_server(&mut frame).unwrap();
        let decoded = ServerOpcodeMessage::read_unencrypted(frame.as_slice()).unwrap();
        let ServerOpcodeMessage::SMSG_UPDATE_OBJECT(decoded) = decoded else {
            panic!("expected a Wrath object update");
        };
        decoded
    }

    #[test]
    fn create_and_out_of_range_use_the_same_runtime_guid() {
        let spawns = [Spawn::from((7, 3, 0, "Guard".into(), 4.0, 5.0, 6.0, 0.5))];
        let model = CreatureModel {
            index: 1,
            display_id: 200,
            scale: 1.25,
            weight: 1.0,
        };
        let guid = Guid::new(3007);
        let mut tracker = VisibilityTracker::new(0);
        let near = ViewArea::new(4.0, 5.0, 2.0).unwrap();
        let far = ViewArea::new(40.0, 50.0, 2.0).unwrap();
        assert_eq!(tracker.update(near, &spawns).entered, vec![7]);

        let update = npc_create_update(&spawns[0], guid, &model, &initial_state()).unwrap();
        let decoded = decode(&update);
        let [Object::CreateObject {
            guid3,
            mask2: UpdateMask::Unit(unit),
            object_type: ObjectType::Unit,
            ..
        }] = decoded.objects.as_slice()
        else {
            panic!("expected one creature create block");
        };
        assert_eq!(*guid3, guid);
        assert_eq!(unit.object_entry(), Some(3));
        assert_eq!(unit.unit_displayid(), Some(200));
        assert_eq!(unit.object_scale_x(), Some(1.25));
        assert_eq!(decoded.as_ref(), &update);

        let left = tracker.update(far, &spawns);
        let remove = out_of_range_update(&left, |id| (id == 7).then_some(guid))
            .unwrap()
            .unwrap();
        assert_eq!(
            decode(&remove).objects,
            vec![Object::OutOfRangeObjects { guids: vec![guid] }]
        );
    }

    #[test]
    fn rejects_invalid_create_inputs() {
        let mut spawn = Spawn::from((7, 3, 0, "Guard".into(), 4.0, 5.0, 6.0, 0.5));
        let mut model = CreatureModel {
            index: 1,
            display_id: 200,
            scale: 1.25,
            weight: 1.0,
        };
        let guid = Guid::new(3007);
        let mut state = initial_state();
        assert_eq!(
            npc_create_update(&spawn, Guid::zero(), &model, &state).unwrap_err(),
            InvalidNpcCreate::Identifier
        );
        spawn.x = f32::NAN;
        assert_eq!(
            npc_create_update(&spawn, guid, &model, &state).unwrap_err(),
            InvalidNpcCreate::Position
        );
        spawn.x = 4.0;
        model.scale = 0.0;
        assert_eq!(
            npc_create_update(&spawn, guid, &model, &state).unwrap_err(),
            InvalidNpcCreate::ModelScale
        );
        model.scale = 1.0;
        state.max_health = 10;
        assert_eq!(
            npc_create_update(&spawn, guid, &model, &state).unwrap_err(),
            InvalidNpcCreate::UnitState
        );
    }

    #[test]
    fn a_single_visibility_update_contains_removal_then_creation() {
        let spawn = Spawn::from((7, 3, 0, "Guard".into(), 4.0, 5.0, 6.0, 0.5));
        let model = CreatureModel {
            index: 1,
            display_id: 200,
            scale: 1.25,
            weight: 1.0,
        };
        let state = initial_state();
        let delta = VisibilityDelta {
            entered: vec![7],
            left: vec![8],
        };
        let dropped = Guid::new(3008);
        let added = Guid::new(3007);
        let output = visibility_update(
            &delta,
            |id| (id == 8).then_some(dropped),
            |id| {
                (id == 7).then_some(NpcCreateData {
                    spawn: &spawn,
                    guid: added,
                    model: &model,
                    state: &state,
                })
            },
        )
        .unwrap()
        .unwrap();
        let result = decode(&output);
        let [Object::OutOfRangeObjects { guids }, Object::CreateObject { guid3, .. }] =
            result.objects.as_slice()
        else {
            panic!("expected removal and then NPC creation");
        };
        assert_eq!(guids, &[dropped]);
        assert_eq!(*guid3, added);

        assert_eq!(
            visibility_update(&delta, |_| Some(dropped), |_| None).unwrap_err(),
            VisibilityUpdateError::MissingCreateData(7)
        );
        let empty = VisibilityDelta {
            entered: vec![],
            left: vec![],
        };
        let unchanged = visibility_update(&empty, |_| unreachable!(), |_| unreachable!()).unwrap();
        assert!(unchanged.is_none());
    }

    #[test]
    fn missing_runtime_data_does_not_commit_the_movement_view() {
        use crate::wrath::{BoundMovementView, MovementUpdateError};
        use wow_world_messages::wrath::MSG_MOVE_HEARTBEAT;

        let spawns = [Spawn::from((7, 3, 0, "Guard".into(), 4.0, 5.0, 6.0, 0.5))];
        let model = CreatureModel {
            index: 1,
            display_id: 200,
            scale: 1.25,
            weight: 1.0,
        };
        let state = initial_state();
        let guid = Guid::new(3007);
        let mover = Guid::new(23);
        let mut heartbeat = MSG_MOVE_HEARTBEAT {
            guid: mover,
            ..Default::default()
        };
        heartbeat.info.position.x = 4.0;
        heartbeat.info.position.y = 5.0;
        let mut view = BoundMovementView::new(mover, 0, 3.0).unwrap();

        let failure = view
            .build_heartbeat_update(&heartbeat, &spawns, |_| unreachable!(), |_| None)
            .unwrap_err();
        assert_eq!(
            failure,
            MovementUpdateError::UnresolvedVisibility(VisibilityUpdateError::MissingCreateData(7))
        );

        let retry = view
            .build_heartbeat_update(
                &heartbeat,
                &spawns,
                |_| unreachable!(),
                |_| {
                    Some(NpcCreateData {
                        spawn: &spawns[0],
                        guid,
                        model: &model,
                        state: &state,
                    })
                },
            )
            .unwrap()
            .unwrap();
        assert!(matches!(
            retry.objects.as_slice(),
            [Object::CreateObject { guid3, .. }] if *guid3 == guid
        ));

        let unchanged = view
            .build_heartbeat_update(&heartbeat, &spawns, |_| unreachable!(), |_| unreachable!())
            .unwrap();
        assert!(unchanged.is_none());
    }

    #[test]
    fn initial_world_view_seeds_npcs_before_the_first_heartbeat() {
        use crate::wrath::{prepare_initial_world_view, WorldEntryLocation};
        use wow_world_messages::wrath::MSG_MOVE_HEARTBEAT;

        let spawns = [Spawn::from((7, 3, 0, "Guard".into(), 4.0, 5.0, 6.0, 0.5))];
        let model = CreatureModel {
            index: 1,
            display_id: 200,
            scale: 1.25,
            weight: 1.0,
        };
        let guid = Guid::new(3007);
        let mover = Guid::new(42);
        let state = initial_state();
        let location = WorldEntryLocation {
            map: 0,
            x: 4.0,
            y: 5.0,
            z: 6.0,
            orientation: 0.5,
        };
        let mut initial = prepare_initial_world_view(location, mover, 5.0, &spawns, |id| {
            (id == 7).then_some(NpcCreateData {
                spawn: &spawns[0],
                guid,
                model: &model,
                state: &state,
            })
        })
        .unwrap();
        assert!(matches!(
            initial.nearby.take().unwrap().objects.as_slice(),
            [Object::CreateObject { guid3, .. }] if *guid3 == guid
        ));

        let mut heartbeat = MSG_MOVE_HEARTBEAT {
            guid: mover,
            ..Default::default()
        };
        heartbeat.info.position.x = location.x;
        heartbeat.info.position.y = location.y;
        let same_position = initial
            .movement
            .build_heartbeat_update(&heartbeat, &spawns, |_| unreachable!(), |_| unreachable!())
            .unwrap();
        assert!(same_position.is_none());
    }
}
