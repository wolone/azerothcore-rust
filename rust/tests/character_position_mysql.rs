use acore_world_spawns::characters::{load_character_position, CharacterPosition};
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
    for (account, guid) in [(11, 101), (10, 102), (10, 103), (10, 999)] {
        let result = load_character_position(&mut db, account, guid)
            .await
            .unwrap();
        assert!(result.is_none(), "unexpected location for {account}/{guid}");
    }

    #[cfg(feature = "wrath-wire")]
    {
        use acore_world_spawns::wrath::{resolve_character_entry, CharacterEntryError};
        use wow_world_messages::{
            wrath::{opcodes::ClientOpcodeMessage, ClientMessage, CMSG_PLAYER_LOGIN},
            Guid,
        };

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
