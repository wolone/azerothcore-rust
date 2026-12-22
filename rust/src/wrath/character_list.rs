use crate::characters::CharacterSummary;
use wow_world_messages::{
    wrath::{Area, Character, Class, Gender, Map, Race, Vector3d, SMSG_CHAR_ENUM},
    Guid,
};

// AzerothCore Player.h: AT_LOGIN_FIRST.
const AT_LOGIN_FIRST: u16 = 0x20;

#[derive(Debug, PartialEq, Eq)]
pub enum InvalidCharacterList {
    TooManyCharacters,
    InvalidField { guid: u32, field: &'static str },
}

/// Builds a Wrath character-list preview from trusted account-scoped summaries.
/// Equipment, pet, and remaining character/recustomization flags are not populated yet.
pub fn character_list_preview(
    roster: &[CharacterSummary],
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
            if ![p.x, p.y, p.z].into_iter().all(f32::is_finite) {
                return Err(invalid("position"));
            }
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
                first_login,
                map: Map::from_int(u32::from(p.map)).map_err(|_| invalid("map"))?,
                position: Vector3d {
                    x: p.x,
                    y: p.y,
                    z: p.z,
                },
                ..Default::default()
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
