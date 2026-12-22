use crate::{
    characters::{load_character_roster, CharacterSummary},
    items::{load_item_displays, ItemDisplay},
    pets::load_pet_families,
};
use sqlx::MySqlConnection;
use std::collections::HashMap;
use wow_world_messages::{
    wrath::{
        Area, Character, CharacterGear, Class, CreatureFamily, Gender, InventoryType, Map, Race,
        Vector3d, SMSG_CHAR_ENUM,
    },
    Guid,
};

// Matches the supported preview fields in AzerothCore Player::BuildEnumData.
const AT_LOGIN_RENAME: u16 = 0x01;
const AT_LOGIN_CUSTOMIZE: u16 = 0x08;
const AT_LOGIN_FIRST: u16 = 0x20;
const AT_LOGIN_CHANGE_FACTION: u16 = 0x40;
const AT_LOGIN_CHANGE_RACE: u16 = 0x80;
const AT_LOGIN_RESURRECT: u16 = 0x800;

const PLAYER_GHOST: u32 = 0x10;
const HIDE_HELM: u32 = 0x0400;
const HIDE_CLOAK: u32 = 0x0800;
const CHARACTER_GHOST: u32 = 0x2000;
const CHARACTER_RENAME: u32 = 0x4000;
const CHARACTER_LOCKED: u32 = 0x0100_0000;

fn preview_flags(row: &CharacterSummary) -> (u32, u32) {
    let mut flags = row.player_flags & (HIDE_HELM | HIDE_CLOAK);
    if row.player_flags & PLAYER_GHOST != 0 && row.at_login & AT_LOGIN_RESURRECT == 0 {
        flags |= CHARACTER_GHOST;
    }
    if row.at_login & AT_LOGIN_RENAME != 0 {
        flags |= CHARACTER_RENAME;
    }
    if row.login_locked {
        flags |= CHARACTER_LOCKED;
    }
    let customization = if row.at_login & AT_LOGIN_CUSTOMIZE != 0 {
        0x0000_0001
    } else if row.at_login & AT_LOGIN_CHANGE_FACTION != 0 {
        0x0001_0000
    } else if row.at_login & AT_LOGIN_CHANGE_RACE != 0 {
        0x0010_0000
    } else {
        0
    };
    (flags, customization)
}

#[derive(Debug, PartialEq, Eq)]
pub enum InvalidCharacterList {
    TooManyCharacters,
    InvalidField { guid: u32, field: &'static str },
}

#[derive(Debug)]
pub enum CharacterListLoadError {
    Database(sqlx::Error),
    InvalidRoster(InvalidCharacterList),
}

/// Loads a character-list preview for the authenticated session account from read-only databases.
pub async fn load_character_list_preview(
    characters_db: &mut MySqlConnection,
    world_db: &mut MySqlConnection,
    session_account_id: u32,
) -> Result<SMSG_CHAR_ENUM, CharacterListLoadError> {
    let roster = load_character_roster(characters_db, session_account_id)
        .await
        .map_err(CharacterListLoadError::Database)?;
    let item_ids: Vec<_> = roster.iter().flat_map(|row| row.equipment_items).collect();
    let items = load_item_displays(world_db, &item_ids)
        .await
        .map_err(CharacterListLoadError::Database)?;
    let pet_entries: Vec<_> = roster
        .iter()
        .filter_map(|row| row.pet.map(|pet| pet.entry))
        .collect();
    let families = load_pet_families(world_db, &pet_entries)
        .await
        .map_err(CharacterListLoadError::Database)?;
    character_list_with_appearance(&roster, &items, &families)
        .map_err(CharacterListLoadError::InvalidRoster)
}

/// Builds a Wrath character-list preview from trusted account-scoped summaries.
/// This variant does not look up equipment; use the version with resolved appearances to do so.
pub fn character_list_preview(
    roster: &[CharacterSummary],
) -> Result<SMSG_CHAR_ENUM, InvalidCharacterList> {
    character_list_with_equipment(roster, &HashMap::new())
}

/// Uses resolved item appearances from the world database without pet preview data.
pub fn character_list_with_equipment(
    roster: &[CharacterSummary],
    items: &HashMap<u32, ItemDisplay>,
) -> Result<SMSG_CHAR_ENUM, InvalidCharacterList> {
    character_list_with_appearance(roster, items, &HashMap::new())
}

/// Adds equipment and eligible active Hunter/Warlock pets to the list.
/// Enchant visuals, Death Knight pet rules, and server-policy flags remain out of scope.
pub fn character_list_with_appearance(
    roster: &[CharacterSummary],
    items: &HashMap<u32, ItemDisplay>,
    pet_families: &HashMap<u32, u8>,
) -> Result<SMSG_CHAR_ENUM, InvalidCharacterList> {
    if roster.len() > usize::from(u8::MAX) {
        return Err(InvalidCharacterList::TooManyCharacters);
    }

    let characters = roster
        .iter()
        .map(|row| {
            let invalid = |field| InvalidCharacterList::InvalidField {
                guid: row.guid,
                field,
            };
            if row.guid == 0 {
                return Err(invalid("guid"));
            }
            if row.name.is_empty() || row.name.contains('\0') {
                return Err(invalid("name"));
            }
            if row.level == 0 {
                return Err(invalid("level"));
            }
            if row.gender > 1 {
                return Err(invalid("gender"));
            }
            let p = row.position;
            let first_login = row.at_login & AT_LOGIN_FIRST != 0;
            let zone = if first_login { 0 } else { row.zone };
            let (flags, recustomization_flags) = preview_flags(row);
            if ![p.x, p.y, p.z].into_iter().all(f32::is_finite) {
                return Err(invalid("position"));
            }
            let equipment = row.equipment_items.map(|entry| {
                let Some(item) = items.get(&entry) else {
                    return CharacterGear::default();
                };
                let Ok(inventory_type) = InventoryType::from_int(item.inventory_type) else {
                    return CharacterGear::default();
                };
                CharacterGear {
                    equipment_display_id: item.display_id,
                    inventory_type,
                    enchantment: 0,
                }
            });
            let pet = row.pet.and_then(|pet| {
                if !matches!(row.class, 3 | 9) || flags & CHARACTER_GHOST != 0 {
                    return None;
                }
                let family = CreatureFamily::from_int(*pet_families.get(&pet.entry)?).ok()?;
                let level = u8::try_from(pet.level).ok()?;
                Some((pet.display_id, level, family))
            });
            let (pet_display_id, pet_level, pet_family) = pet.unwrap_or_default();
            Ok(Character {
                guid: Guid::new(u64::from(row.guid)),
                name: row.name.clone(),
                race: Race::from_int(row.race).map_err(|_| invalid("race"))?,
                class: Class::from_int(row.class).map_err(|_| invalid("class"))?,
                gender: Gender::from_int(row.gender).map_err(|_| invalid("gender"))?,
                skin: row.skin,
                face: row.face,
                hair_style: row.hair_style,
                hair_color: row.hair_color,
                facial_hair: row.facial_style,
                level: row.level.into(),
                area: Area::from_int(u32::from(zone)).map_err(|_| invalid("zone"))?,
                guild_id: row.guild_id,
                flags,
                recustomization_flags,
                first_login,
                map: Map::from_int(u32::from(p.map)).map_err(|_| invalid("map"))?,
                position: Vector3d {
                    x: p.x,
                    y: p.y,
                    z: p.z,
                },
                equipment,
                pet_display_id,
                pet_level: pet_level.into(),
                pet_family,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(SMSG_CHAR_ENUM { characters })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::characters::CharacterPosition;
    use wow_world_messages::wrath::{opcodes::ServerOpcodeMessage, ServerMessage};

    fn summary(guid: u32, name: &str) -> CharacterSummary {
        CharacterSummary {
            guid,
            name: name.into(),
            race: 1,
            class: 1,
            gender: 0,
            skin: 1,
            face: 2,
            hair_style: 3,
            hair_color: 4,
            facial_style: 5,
            level: 14,
            zone: 12,
            guild_id: 0,
            at_login: 0,
            player_flags: 0,
            equipment_items: [0; crate::characters::CHARACTER_EQUIPMENT_SLOTS],
            pet: None,
            login_locked: false,
            position: CharacterPosition {
                map: 0,
                x: -8949.0,
                y: 524.0,
                z: 63.0,
                orientation: 0.5,
            },
        }
    }

    #[test]
    fn preview_encodes_character_order_and_customization() {
        let mut first_login = summary(9, "Guard");
        first_login.at_login = AT_LOGIN_FIRST | 1;
        first_login.guild_id = 45;
        let update = character_list_preview(&[first_login, summary(2, "Scout")]).unwrap();
        let mut bytes = Vec::new();
        update.write_unencrypted_server(&mut bytes).unwrap();
        let packet = ServerOpcodeMessage::read_unencrypted(bytes.as_slice()).unwrap();
        let ServerOpcodeMessage::SMSG_CHAR_ENUM(decoded) = packet else {
            panic!("expected a Wrath character list");
        };
        assert_eq!(decoded.characters, update.characters);
        assert_eq!(decoded.characters[0].guid, Guid::new(9));
        assert_eq!(decoded.characters[1].name, "Scout");
        assert_eq!(decoded.characters[0].hair_style, 3);
        assert!(decoded.characters[0].first_login);
        assert_eq!(decoded.characters[0].area.as_int(), 0);
        assert_eq!(decoded.characters[0].guild_id, 45);
        assert!(!decoded.characters[1].first_login);
        assert_eq!(decoded.characters[1].area.as_int(), 12);
    }

    #[test]
    fn maps_visual_and_customization_flags_without_leaking_other_player_flags() {
        let mut row = summary(9, "Guard");
        row.player_flags = HIDE_HELM | HIDE_CLOAK | PLAYER_GHOST | 0x1;
        row.at_login = AT_LOGIN_RENAME | AT_LOGIN_CHANGE_FACTION | AT_LOGIN_CHANGE_RACE;
        assert_eq!(
            preview_flags(&row),
            (
                HIDE_HELM | HIDE_CLOAK | CHARACTER_GHOST | CHARACTER_RENAME,
                0x0001_0000
            )
        );
        row.at_login |= AT_LOGIN_CUSTOMIZE | AT_LOGIN_RESURRECT;
        assert_eq!(
            preview_flags(&row),
            (HIDE_HELM | HIDE_CLOAK | CHARACTER_RENAME, 0x0000_0001)
        );
        row.at_login = AT_LOGIN_CHANGE_RACE;
        assert_eq!(preview_flags(&row).1, 0x0010_0000);
    }

    #[test]
    fn malformed_character_rows_do_not_produce_a_partial_list() {
        let mut invalid = summary(9, "Guard");
        invalid.position.z = f32::NAN;
        assert_eq!(
            character_list_preview(&[summary(2, "Scout"), invalid]).unwrap_err(),
            InvalidCharacterList::InvalidField {
                guid: 9,
                field: "position"
            }
        );
        assert!(character_list_preview(&[]).unwrap().characters.is_empty());
    }
}
