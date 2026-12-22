use acore_world_spawns::characters::{
    load_character_position, load_character_roster, CharacterPosition,
};
use sqlx::{mysql::MySqlConnectOptions, ConnectOptions};

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires the isolated MySQL characters fixture"]
async fn character_position_is_scoped_to_active_characters_of_the_account() {
    let url = std::env::var("ACORE_TEST_CHARACTERS_URL").expect("set the disposable fixture URL");
    let mut db = url
        .parse::<MySqlConnectOptions>()
        .unwrap()
        .connect()
        .await
        .unwrap();
    let found = load_character_position(&mut db, 10, 101).await.unwrap();
    assert_eq!(
        found,
        Some(CharacterPosition {
            map: 0,
            x: -8949.0,
            y: 524.0,
            z: 63.0,
            orientation: 0.5,
        })
    );
    for (account, guid) in [(11, 101), (10, 102), (10, 103), (10, 105), (10, 999)] {
        let result = load_character_position(&mut db, account, guid)
            .await
            .unwrap();
        assert!(result.is_none(), "unexpected location for {account}/{guid}");
    }

    let roster = load_character_roster(&mut db, 10).await.unwrap();
    let guids: Vec<_> = roster.iter().map(|character| character.guid).collect();
    assert_eq!(guids, [104, 101]);
    assert_eq!(roster[0].name, "Second");
    assert_eq!(roster[0].position.map, 1);
    assert_eq!(load_character_roster(&mut db, 11).await.unwrap().len(), 1);
    assert!(load_character_roster(&mut db, 0).await.unwrap().is_empty());

    let locks = load_character_roster(&mut db, 12).await.unwrap();
    assert_eq!(locks.len(), 2);
    assert!(locks[0].login_locked);
    assert!(!locks[1].login_locked);
    let blocked = load_character_position(&mut db, 12, 106).await.unwrap();
    let allowed = load_character_position(&mut db, 12, 107).await.unwrap();
    assert!(blocked.is_none());
    assert!(allowed.is_some());

    #[cfg(feature = "wrath-wire")]
    {
        use acore_world_spawns::wrath::{
            character_list_preview, resolve_character_entry, CharacterEntryError,
        };
        use wow_world_messages::{
            wrath::{
                opcodes::{ClientOpcodeMessage, ServerOpcodeMessage},
                ClientMessage, ServerMessage, CMSG_PLAYER_LOGIN,
            },
            Guid,
        };

        let preview = character_list_preview(&roster).unwrap();
        let mut roster_frame = Vec::new();
        preview.write_unencrypted_server(&mut roster_frame).unwrap();
        let packet = ServerOpcodeMessage::read_unencrypted(roster_frame.as_slice()).unwrap();
        let ServerOpcodeMessage::SMSG_CHAR_ENUM(packet) = packet else {
            panic!("expected a Wrath roster");
        };
        assert_eq!(packet.characters[0].name, "Second");
        assert_eq!(packet.characters[1].name, "First");
        assert!(packet.characters[0].first_login);
        assert_eq!(packet.characters[0].area.as_int(), 0);
        assert_eq!(packet.characters[0].guild_id, 0);
        assert_eq!(packet.characters[1].guild_id, 44);
        assert_eq!(packet.characters[0].flags, 0x2000);
        assert_eq!(packet.characters[0].recustomization_flags, 0x0010_0000);
        assert_eq!(packet.characters[1].flags, 0x4c00);
        assert_eq!(packet.characters[1].recustomization_flags, 0x0000_0001);
        let locked = character_list_preview(&locks).unwrap();
        assert_eq!(locked.characters[0].flags, 0x0100_0000);
        assert_eq!(locked.characters[1].flags, 0);

        let request = CMSG_PLAYER_LOGIN {
            guid: Guid::new(101),
        };
        let mut bytes = Vec::new();
        request.write_unencrypted_client(&mut bytes).unwrap();
        let incoming = ClientOpcodeMessage::read_unencrypted(bytes.as_slice()).unwrap();
        let ClientOpcodeMessage::CMSG_PLAYER_LOGIN(request) = incoming else {
            panic!("expected a Wrath character entry request");
        };
        let entry = resolve_character_entry(&mut db, 10, &request)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(entry.mover, request.guid);
        assert_eq!(entry.location.map, 0);
        assert_eq!(entry.location.z, 63.0);

        let other_account = resolve_character_entry(&mut db, 11, &request)
            .await
            .unwrap();
        assert!(other_account.is_none());
        let no_account = resolve_character_entry(&mut db, 0, &request).await;
        assert!(matches!(
            no_account,
            Err(CharacterEntryError::InvalidAccount)
        ));

        for guid in [Guid::zero(), Guid::new((1_u64 << 32) | 101)] {
            let invalid = resolve_character_entry(&mut db, 10, &CMSG_PLAYER_LOGIN { guid }).await;
            assert!(matches!(
                invalid,
                Err(CharacterEntryError::InvalidPlayerGuid)
            ));
        }
    }
}

#[cfg(feature = "wrath-wire")]
#[tokio::test(flavor = "current_thread")]
#[ignore = "requires the isolated MySQL characters and world fixtures"]
async fn character_world_snapshot_loads_only_the_saved_map_after_ownership_check() {
    use acore_world_spawns::wrath::{
        load_character_list_preview, load_character_world_snapshot, prepare_initial_world_view,
        NpcCreateData, NpcInitialState, NpcMovementSpeeds, WorldRequest, WorldRequestRejected,
        WorldSession, WorldSessionError,
    };
    use std::num::NonZeroU32;
    use wow_world_messages::{
        wrath::{
            opcodes::{ClientOpcodeMessage, ServerOpcodeMessage},
            Object, ServerMessage, CMSG_PLAYER_LOGIN, MSG_MOVE_HEARTBEAT,
        },
        Guid,
    };

    let characters_url = std::env::var("ACORE_TEST_CHARACTERS_URL").unwrap();
    let world_url = std::env::var("ACORE_TEST_WORLD_URL").unwrap();
    let mut characters = characters_url
        .parse::<MySqlConnectOptions>()
        .unwrap()
        .connect()
        .await
        .unwrap();
    let mut world = world_url
        .parse::<MySqlConnectOptions>()
        .unwrap()
        .connect()
        .await
        .unwrap();
    let request = CMSG_PLAYER_LOGIN {
        guid: Guid::new(104),
    };

    let mut session = WorldSession::for_authenticated_account(NonZeroU32::new(10).unwrap());
    assert!(matches!(
        session.route(ClientOpcodeMessage::CMSG_CHAR_ENUM),
        Ok(WorldRequest::CharacterList)
    ));
    let snapshot = session
        .select(&mut characters, &mut world, &request)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        session
            .route(ClientOpcodeMessage::CMSG_CHAR_ENUM)
            .unwrap_err(),
        WorldRequestRejected::WrongStage
    );
    assert_eq!(snapshot.character.location.map, 1);
    let guids: Vec<_> = snapshot.spawns.iter().map(|spawn| spawn.guid).collect();
    assert_eq!(guids, [10, 11, 14]);
    assert_eq!(snapshot.models[&7][0].display_id, 100);
    assert!(!snapshot.models.contains_key(&9));
    assert_eq!(snapshot.minimum_stats[&7].health(1.0), Some(82));
    assert_eq!(snapshot.minimum_stats[&7].level, 2);
    assert_eq!(snapshot.minimum_stats[&8].base_health, None);
    assert!(!snapshot.minimum_stats.contains_key(&9));

    let npc_guid = Guid::new(40_010);
    let npc_state = NpcInitialState {
        health: 30,
        max_health: 40,
        level: 2,
        faction_template: 35,
        timestamp: 0,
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
    let entry = prepare_initial_world_view(
        snapshot.character.location,
        snapshot.character.mover,
        0.0,
        &snapshot.spawns,
        |id| {
            let spawn = snapshot.spawns.iter().find(|spawn| spawn.guid == id)?;
            Some(NpcCreateData {
                spawn,
                guid: npc_guid,
                model: snapshot.models.get(&spawn.entry)?.first()?,
                state: &npc_state,
            })
        },
    )
    .unwrap();
    let wrong = prepare_initial_world_view(
        snapshot.character.location,
        Guid::new(999),
        0.0,
        &[],
        |_| unreachable!(),
    )
    .unwrap();
    assert!(matches!(
        session.enter_world(wrong),
        Err(WorldSessionError::InitialViewMismatch)
    ));
    let (_, initial_npcs) = session.enter_world(entry).unwrap();
    assert!(matches!(
        initial_npcs.unwrap().objects.as_slice(),
        [Object::CreateObject { guid3, .. }] if *guid3 == npc_guid
    ));

    let preview = load_character_list_preview(&mut characters, &mut world, 10)
        .await
        .unwrap();
    let mut bytes = Vec::new();
    preview.write_unencrypted_server(&mut bytes).unwrap();
    let packet = ServerOpcodeMessage::read_unencrypted(bytes.as_slice()).unwrap();
    let ServerOpcodeMessage::SMSG_CHAR_ENUM(packet) = packet else {
        panic!("expected a Wrath character list");
    };
    let equipment = &packet.characters[1].equipment;
    assert_eq!(equipment[0].equipment_display_id, 9_000);
    assert_eq!(equipment[0].inventory_type.as_int(), 1);
    assert_eq!(equipment[0].enchantment, 0);
    assert_eq!(equipment[1].equipment_display_id, 0);
    assert_eq!(equipment[2].equipment_display_id, 9_001);
    assert_eq!(equipment[3].equipment_display_id, 0);
    assert_eq!(packet.characters[0].pet_display_id, 0);
    assert_eq!(packet.characters[1].pet_display_id, 900);
    assert_eq!(packet.characters[1].pet_level.as_int(), 7);
    assert_eq!(packet.characters[1].pet_family.as_int(), 1);

    let mut heartbeat = MSG_MOVE_HEARTBEAT {
        guid: snapshot.character.mover,
        ..Default::default()
    };
    heartbeat.info.position.x = snapshot.character.location.x;
    heartbeat.info.position.y = snapshot.character.location.y;
    heartbeat.info.position.z = snapshot.character.location.z;
    assert!(matches!(
        session.route(heartbeat.clone().into()),
        Ok(WorldRequest::Movement(_))
    ));
    let unchanged = session
        .movement_update(
            &heartbeat,
            &snapshot.spawns,
            |_| unreachable!(),
            |_| unreachable!(),
        )
        .unwrap();
    assert!(unchanged.is_none());

    let rejected = load_character_world_snapshot(&mut characters, &mut world, 11, &request)
        .await
        .unwrap();
    assert!(rejected.is_none());
}

#[cfg(feature = "wrath-wire")]
#[tokio::test(flavor = "current_thread")]
#[ignore = "requires the isolated MySQL characters and world fixtures"]
async fn authenticated_connection_serves_roster_entry_and_movement_in_order() {
    use acore_world_spawns::wrath::{
        serve_world_session, NpcInitialState, NpcMovementSpeeds, RuntimeNpc, WorldAuthChallenge,
    };
    use acore_world_spawns::CreatureModel;
    use std::num::NonZeroU32;
    use tokio::sync::mpsc;
    use wow_srp::{normalized_string::NormalizedString, wrath_header::ProofSeed};
    use wow_world_messages::{
        wrath::{
            opcodes::{ClientOpcodeMessage, ServerOpcodeMessage},
            Object, CMSG_AUTH_SESSION, CMSG_PLAYER_LOGIN, MSG_MOVE_HEARTBEAT,
        },
        Guid,
    };

    let mut characters = std::env::var("ACORE_TEST_CHARACTERS_URL")
        .unwrap()
        .parse::<MySqlConnectOptions>()
        .unwrap()
        .connect()
        .await
        .unwrap();
    let mut world = std::env::var("ACORE_TEST_WORLD_URL")
        .unwrap()
        .parse::<MySqlConnectOptions>()
        .unwrap()
        .connect()
        .await
        .unwrap();
    let (requests, input) = mpsc::channel(1);
    let (output, mut responses) = mpsc::channel(1);
    let challenge = WorldAuthChallenge::new(NonZeroU32::new(1).unwrap());
    let username = NormalizedString::new("FIXTURE").unwrap();
    let fixture_key = [42; 40];
    let client_seed = ProofSeed::new();
    let seed = client_seed.seed();
    let (client_proof, _) =
        client_seed.into_client_header_crypto(&username, fixture_key, challenge.seed());
    let request = CMSG_AUTH_SESSION {
        username: "FIXTURE".into(),
        client_build: 12340,
        realm_id: 1,
        client_seed: seed,
        client_proof,
        ..Default::default()
    };
    let mut auth = std::env::var("ACORE_TEST_AUTH_URL")
        .unwrap()
        .parse::<MySqlConnectOptions>()
        .unwrap()
        .connect()
        .await
        .unwrap();
    let (session, _) = challenge
        .verify_from_database(
            &mut auth,
            "127.0.0.1".parse().unwrap(),
            NonZeroU32::new(600).unwrap(),
            &request,
        )
        .await
        .unwrap()
        .into_parts();
    let runtime_guid = |id: u32| Guid::new(40_000 + u64::from(id));
    let server = serve_world_session(
        session,
        &mut characters,
        &mut world,
        input,
        output,
        0.0,
        |snapshot| {
            snapshot
                .spawns
                .iter()
                .filter_map(|spawn| {
                    let model = snapshot.models.get(&spawn.entry)?.first()?;
                    let stats = snapshot.minimum_stats.get(&spawn.entry)?;
                    let health = stats.health(1.0)?;
                    Some((
                        spawn.guid,
                        RuntimeNpc {
                            guid: runtime_guid(spawn.guid),
                            model: CreatureModel {
                                index: model.index,
                                display_id: model.display_id,
                                scale: model.scale,
                                weight: model.weight,
                            },
                            state: NpcInitialState {
                                health,
                                max_health: health,
                                level: stats.level,
                                faction_template: u32::from(stats.faction),
                                timestamp: 0,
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
                            },
                        },
                    ))
                })
                .collect()
        },
    );
    let client = async move {
        requests
            .send(ClientOpcodeMessage::CMSG_CHAR_ENUM)
            .await
            .unwrap();
        let Some(ServerOpcodeMessage::SMSG_CHAR_ENUM(roster)) = responses.recv().await else {
            panic!("expected roster");
        };
        assert_eq!(roster.characters.len(), 2);
        requests
            .send(
                CMSG_PLAYER_LOGIN {
                    guid: Guid::new(104),
                }
                .into(),
            )
            .await
            .unwrap();
        let Some(ServerOpcodeMessage::SMSG_LOGIN_VERIFY_WORLD(entry)) = responses.recv().await
        else {
            panic!("expected map entry");
        };
        assert_eq!(entry.map.as_int(), 1);
        let Some(ServerOpcodeMessage::SMSG_UPDATE_OBJECT(initial)) = responses.recv().await else {
            panic!("expected starting NPC");
        };
        assert!(matches!(
            initial.objects.as_slice(),
            [Object::CreateObject { guid3, mask2: wow_world_messages::wrath::UpdateMask::Unit(unit), .. }]
                if *guid3 == runtime_guid(10) && unit.unit_health() == Some(82)
        ));

        let mut movement = MSG_MOVE_HEARTBEAT {
            guid: Guid::new(104),
            ..Default::default()
        };
        movement.info.position.x = -1.5;
        movement.info.position.y = 2.0;
        movement.info.position.z = 3.0;
        requests.send(movement.clone().into()).await.unwrap();
        let Some(ServerOpcodeMessage::SMSG_UPDATE_OBJECT(delta)) = responses.recv().await else {
            panic!("expected NPC delta");
        };
        assert!(matches!(
            delta.objects.as_slice(),
            [Object::OutOfRangeObjects { guids }, Object::CreateObject { guid3, .. }]
                if guids == &[runtime_guid(10)] && *guid3 == runtime_guid(11)
        ));
        requests.send(movement.into()).await.unwrap();
        drop(requests);
        assert!(responses.recv().await.is_none());
    };
    let (result, ()) = tokio::join!(server, client);
    result.unwrap();
}

#[cfg(feature = "wrath-wire")]
#[tokio::test(flavor = "current_thread")]
#[ignore = "requires the isolated MySQL auth fixture"]
async fn database_handoff_denies_unavailable_accounts_and_realms() {
    use acore_world_spawns::wrath::{AuthDatabaseError, WorldAuthChallenge};
    use std::num::NonZeroU32;
    use wow_world_messages::wrath::CMSG_AUTH_SESSION;

    let mut auth = std::env::var("ACORE_TEST_AUTH_URL")
        .unwrap()
        .parse::<MySqlConnectOptions>()
        .unwrap()
        .connect()
        .await
        .unwrap();
    for (name, realm, peer) in [
        ("UNKNOWN", 1, "127.0.0.1"),
        ("BANNED", 1, "127.0.0.1"),
        ("EXPIRED", 1, "127.0.0.1"),
        ("NOKEY", 1, "127.0.0.1"),
        ("ONLINE", 1, "127.0.0.1"),
        ("COUNTRY", 1, "127.0.0.1"),
        ("IPBAN", 1, "127.0.0.2"),
        ("FIXTURE", 1, "127.0.0.9"),
        ("FIXTURE", 2, "127.0.0.1"),
        ("FIXTURE", 3, "127.0.0.1"),
    ] {
        let challenge = WorldAuthChallenge::new(NonZeroU32::new(realm).unwrap());
        let request = CMSG_AUTH_SESSION {
            username: name.into(),
            client_build: 12340,
            realm_id: realm,
            ..Default::default()
        };
        let result = challenge
            .verify_from_database(
                &mut auth,
                peer.parse().unwrap(),
                NonZeroU32::new(600).unwrap(),
                &request,
            )
            .await;
        assert!(matches!(result, Err(AuthDatabaseError::Unavailable)));
    }
}
