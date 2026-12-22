//! Read-only entry data from the AzerothCore character database.

use sqlx::MySqlConnection;

const CHARACTER_POSITION: &str = "
    SELECT map, position_x, position_y, position_z, orientation
    FROM characters
    WHERE account = ? AND guid = ? AND deleteDate IS NULL
";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CharacterPosition {
    pub map: u16,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub orientation: f32,
}

/// Looks up an active character for an already-authenticated account.
/// A mismatched account, missing character, or soft-deleted row returns `None`.
pub async fn load_character_position(
    db: &mut MySqlConnection,
    account_id: u32,
    character_guid: u32,
) -> Result<Option<CharacterPosition>, sqlx::Error> {
    let row = sqlx::query_as::<_, (u16, f32, f32, f32, f32)>(CHARACTER_POSITION)
        .bind(account_id)
        .bind(character_guid)
        .fetch_optional(db)
        .await?;
    Ok(row.map(|(map, x, y, z, orientation)| CharacterPosition {
        map,
        x,
        y,
        z,
        orientation,
    }))
}
