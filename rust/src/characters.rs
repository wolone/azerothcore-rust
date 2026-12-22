//! Read-only entry data from the AzerothCore character database.

use sqlx::{MySqlConnection, Row};

const CHARACTER_POSITION: &str = "
    SELECT map, position_x, position_y, position_z, orientation
    FROM characters AS c
    WHERE c.account = ? AND c.guid = ? AND c.deleteDate IS NULL AND c.deleteInfos_Name IS NULL
      AND NOT EXISTS (SELECT 1 FROM character_banned AS cb WHERE cb.guid = c.guid AND cb.active = 1)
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
/// Missing, foreign, soft-deleted, and actively banned characters return `None`.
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

pub const CHARACTER_EQUIPMENT_SLOTS: usize = 23;

fn equipment_items(cache: Option<&str>) -> [u32; CHARACTER_EQUIPMENT_SLOTS] {
    let mut items = [0; CHARACTER_EQUIPMENT_SLOTS];
    let tokens = cache.unwrap_or_default().split_whitespace().step_by(2);
    for (slot, token) in items.iter_mut().zip(tokens) {
        *slot = token.parse().unwrap_or(0);
    }
    items
}

const CHARACTER_ROSTER: &str = "
    SELECT c.guid, c.name, c.race, c.class, c.gender, c.skin, c.face, c.hairStyle,
           c.hairColor, c.facialStyle, c.level, c.zone, c.map,
           c.position_x, c.position_y, c.position_z, c.orientation, gm.guildid, c.at_login, c.playerFlags, c.equipmentCache,
           cp.entry AS pet_entry, cp.modelid AS pet_display_id, cp.level AS pet_level,
           CAST(EXISTS (
               SELECT 1 FROM character_banned AS cb WHERE cb.guid = c.guid AND cb.active = 1
           ) AS UNSIGNED) AS login_locked
    FROM characters AS c
    LEFT JOIN guild_member AS gm ON c.guid = gm.guid
    LEFT JOIN character_pet AS cp ON cp.id = (
        SELECT p.id FROM character_pet AS p WHERE p.owner = c.guid AND p.slot = 0 ORDER BY p.id LIMIT 1
    )
    WHERE c.account = ? AND c.deleteDate IS NULL AND c.deleteInfos_Name IS NULL
    ORDER BY COALESCE(c.`order`, c.guid), c.guid
";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CharacterPet {
    pub entry: u32,
    pub display_id: u32,
    pub level: u16,
}

#[derive(Debug, PartialEq)]
pub struct CharacterSummary {
    pub guid: u32,
    pub name: String,
    pub race: u8,
    pub class: u8,
    pub gender: u8,
    pub skin: u8,
    pub face: u8,
    pub hair_style: u8,
    pub hair_color: u8,
    pub facial_style: u8,
    pub level: u8,
    pub zone: u16,
    pub guild_id: u32,
    pub at_login: u16,
    pub player_flags: u32,
    pub equipment_items: [u32; CHARACTER_EQUIPMENT_SLOTS],
    pub pet: Option<CharacterPet>,
    pub login_locked: bool,
    pub position: CharacterPosition,
}

/// Reads the active character roster from an already-authenticated account.
/// Preserves saved list order, using the character GUID as a stable fallback.
pub async fn load_character_roster(
    db: &mut MySqlConnection,
    account_id: u32,
) -> Result<Vec<CharacterSummary>, sqlx::Error> {
    if account_id == 0 {
        return Ok(Vec::new());
    }
    let rows = sqlx::query(CHARACTER_ROSTER)
        .bind(account_id)
        .fetch_all(db)
        .await?;
    rows.into_iter()
        .map(|row| {
            let cache: Option<String> = row.try_get("equipmentCache")?;
            let pet_entry: Option<u32> = row.try_get("pet_entry")?;
            let pet = if let Some(entry) = pet_entry.filter(|entry| *entry != 0) {
                Some(CharacterPet {
                    entry,
                    display_id: row
                        .try_get::<Option<u32>, _>("pet_display_id")?
                        .unwrap_or(0),
                    level: row.try_get("pet_level")?,
                })
            } else {
                None
            };
            Ok(CharacterSummary {
                guid: row.try_get("guid")?,
                name: row.try_get("name")?,
                race: row.try_get("race")?,
                class: row.try_get("class")?,
                gender: row.try_get("gender")?,
                skin: row.try_get("skin")?,
                face: row.try_get("face")?,
                hair_style: row.try_get("hairStyle")?,
                hair_color: row.try_get("hairColor")?,
                facial_style: row.try_get("facialStyle")?,
                level: row.try_get("level")?,
                zone: row.try_get("zone")?,
                guild_id: row.try_get::<Option<u32>, _>("guildid")?.unwrap_or(0),
                at_login: row.try_get("at_login")?,
                player_flags: row.try_get("playerFlags")?,
                equipment_items: equipment_items(cache.as_deref()),
                pet,
                login_locked: row.try_get::<u64, _>("login_locked")? != 0,
                position: CharacterPosition {
                    map: row.try_get("map")?,
                    x: row.try_get("position_x")?,
                    y: row.try_get("position_y")?,
                    z: row.try_get("position_z")?,
                    orientation: row.try_get("orientation")?,
                },
            })
        })
        .collect()
}
