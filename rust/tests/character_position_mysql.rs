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
        let entry: acore_world_spawns::wrath::WorldEntryLocation = found.unwrap().into();
        assert_eq!(entry.map, 0);
        assert_eq!(entry.z, 63.0);
    }
}
