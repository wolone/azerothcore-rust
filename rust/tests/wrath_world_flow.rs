#![cfg(feature = "wrath-wire")]

use acore_world_spawns::{
    wrath::{
        prepare_initial_world_view, NpcCreateData, NpcInitialState, NpcMovementSpeeds,
        WorldEntryLocation,
    },
    CreatureModel, Spawn,
};
use std::io::Cursor;
use wow_world_messages::{
    wrath::{
        opcodes::{ClientOpcodeMessage, ServerOpcodeMessage},
        ClientMessage, Map, Object, ServerMessage, MSG_MOVE_HEARTBEAT,
    },
    Guid,
};

#[test]
fn initial_map_and_movement_exchange_produce_consistent_object_updates() {
    let spawns = [
        Spawn::from((10, 7, 0, "Starting guard".into(), 1.0, 0.0, 2.0, 0.0)),
        Spawn::from((20, 8, 0, "Destination guard".into(), 12.0, 0.0, 2.0, 0.0)),
        Spawn::from((30, 9, 1, "Other map".into(), 1.0, 0.0, 2.0, 0.0)),
    ];
    let model = CreatureModel {
        index: 0,
        display_id: 777,
        scale: 1.25,
        weight: 1.0,
    };
    let state = NpcInitialState {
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
    };
    let runtime_guid = |spawn_id| Guid::new(40_000 + u64::from(spawn_id));
    let resolve = |id| {
        spawns
            .iter()
            .find(|spawn| spawn.guid == id)
            .map(|spawn| NpcCreateData {
                spawn,
                guid: runtime_guid(id),
                model: &model,
                state: &state,
            })
    };
    let mover = Guid::new(42);
    let location = WorldEntryLocation {
        map: 0,
        x: 0.0,
        y: 0.0,
        z: 2.0,
        orientation: 0.0,
    };
    let mut initial = prepare_initial_world_view(location, mover, 4.0, &spawns, resolve).unwrap();

    let mut outbound = Vec::new();
    initial
        .location
        .write_unencrypted_server(&mut outbound)
        .unwrap();
    initial
        .nearby
        .take()
        .unwrap()
        .write_unencrypted_server(&mut outbound)
        .unwrap();

    let mut movement = MSG_MOVE_HEARTBEAT {
        guid: mover,
        ..Default::default()
    };
    movement.info.position.x = 12.0;
    movement.info.position.z = 2.0;
    let mut inbound = Vec::new();
    movement.write_unencrypted_client(&mut inbound).unwrap();
    let input = ClientOpcodeMessage::read_unencrypted(inbound.as_slice()).unwrap();
    let ClientOpcodeMessage::MSG_MOVE_HEARTBEAT(input) = input else {
        panic!("expected a Wrath heartbeat");
    };

    initial
        .movement
        .build_heartbeat_update(&input, &spawns, |id| Some(runtime_guid(id)), resolve)
        .unwrap()
        .unwrap()
        .write_unencrypted_server(&mut outbound)
        .unwrap();
    let duplicate = initial
        .movement
        .build_heartbeat_update(&input, &spawns, |_| unreachable!(), |_| unreachable!())
        .unwrap();
    assert!(duplicate.is_none());

    let mut wire = Cursor::new(outbound);
    let packet = ServerOpcodeMessage::read_unencrypted(&mut wire).unwrap();
    let ServerOpcodeMessage::SMSG_LOGIN_VERIFY_WORLD(entry) = packet else {
        panic!("initial map packet must precede object updates");
    };
    assert_eq!(entry.map, Map::EasternKingdoms);
    assert_eq!(entry.position.z, 2.0);

    let packet = ServerOpcodeMessage::read_unencrypted(&mut wire).unwrap();
    let ServerOpcodeMessage::SMSG_UPDATE_OBJECT(initial_objects) = packet else {
        panic!("expected initial object update");
    };
    assert!(matches!(
        initial_objects.objects.as_slice(),
        [Object::CreateObject { guid3, .. }] if *guid3 == runtime_guid(10)
    ));

    let packet = ServerOpcodeMessage::read_unencrypted(&mut wire).unwrap();
    let ServerOpcodeMessage::SMSG_UPDATE_OBJECT(next_objects) = packet else {
        panic!("expected movement object update");
    };
    let [Object::OutOfRangeObjects { guids }, Object::CreateObject { guid3, .. }] =
        next_objects.objects.as_slice()
    else {
        panic!("expected one removal followed by one creation");
    };
    assert_eq!(guids, &[runtime_guid(10)]);
    assert_eq!(*guid3, runtime_guid(20));
    assert_eq!(wire.position() as usize, wire.get_ref().len());
}
