//! Read-only world data for the AzerothCore 3.3.5a schema.

use serde::{Deserialize, Serialize};
use sqlx::MySqlConnection;
use std::collections::HashMap;

pub mod characters;
pub mod items;
pub mod npc_stats;
pub mod pets;
mod visibility;
pub use visibility::{ViewArea, VisibilityDelta, VisibilityTracker};

#[cfg(feature = "wrath-wire")]
pub mod wrath;

const SPAWNS: &str = "
    SELECT c.guid, c.id, c.map, t.name, c.position_x, c.position_y, c.position_z, c.orientation
    FROM creature AS c
    INNER JOIN creature_template AS t ON t.entry = c.id
    WHERE c.map = ?
    ORDER BY c.guid
";

const CHOICES: &str = "
    SELECT c.guid, s.entry, s.Probability
    FROM creature AS c
    INNER JOIN creature_template AS primary_template ON primary_template.entry = c.id
    INNER JOIN spawn_entry AS s ON s.spawnType = 0 AND s.spawnId = c.guid
    WHERE c.map = ?
    ORDER BY c.guid, s.Idx
";

const MODELS: &str = "
    SELECT m.CreatureID, m.Idx, m.CreatureDisplayID, m.DisplayScale, m.Probability
    FROM creature_template_model AS m
    INNER JOIN creature_template AS t ON t.entry = m.CreatureID
    INNER JOIN (SELECT DISTINCT id FROM creature WHERE map = ?) AS c ON c.id = m.CreatureID
    ORDER BY m.CreatureID, m.Idx
";

type SpawnRow = (u32, u32, u16, String, f32, f32, f32, f32);

#[derive(Debug, Deserialize, Serialize)]
pub struct Spawn {
    pub guid: u32,
    pub entry: u32,
    pub map: u16,
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub orientation: f32,
}

impl From<SpawnRow> for Spawn {
    fn from((guid, entry, map, name, x, y, z, orientation): SpawnRow) -> Self {
        Self {
            guid,
            entry,
            map,
            name,
            x,
            y,
            z,
            orientation,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct SpawnChoice {
    pub entry: u32,
    pub weight: f32,
}

#[derive(Debug, Serialize)]
pub struct CreatureModel {
    pub index: u16,
    pub display_id: u32,
    pub scale: f32,
    pub weight: f32,
}

/// Returns raw models for the primary creature templates on one map, ordered by model index.
/// No fallback model, DBC lookup, or weighted model selection is performed.
pub async fn load_creature_models(
    db: &mut MySqlConnection,
    map: u16,
) -> Result<HashMap<u32, Vec<CreatureModel>>, sqlx::Error> {
    let rows = sqlx::query_as::<_, (u32, u16, u32, f32, f32)>(MODELS)
        .bind(map)
        .fetch_all(db)
        .await?;
    let mut groups: HashMap<u32, Vec<CreatureModel>> = HashMap::new();
    for (entry, index, display_id, scale, weight) in rows {
        groups.entry(entry).or_default().push(CreatureModel {
            index,
            display_id,
            scale,
            weight,
        });
    }
    Ok(groups)
}

/// Returns primary-template NPC spawn records for one map, ordered by spawn GUID.
pub async fn load_spawns(db: &mut MySqlConnection, map: u16) -> Result<Vec<Spawn>, sqlx::Error> {
    let rows = sqlx::query_as::<_, SpawnRow>(SPAWNS)
        .bind(map)
        .fetch_all(db)
        .await?;
    Ok(rows.into_iter().map(Spawn::from).collect())
}

/// Returns raw creature spawn choices grouped by GUID and ordered by database index.
/// No random selection, fallback injection, or runtime template validation is performed.
pub async fn load_spawn_choices(
    db: &mut MySqlConnection,
    map: u16,
) -> Result<HashMap<u32, Vec<SpawnChoice>>, sqlx::Error> {
    let rows = sqlx::query_as::<_, (u32, u32, f32)>(CHOICES)
        .bind(map)
        .fetch_all(db)
        .await?;

    let mut groups: HashMap<u32, Vec<SpawnChoice>> = HashMap::new();
    for (guid, entry, weight) in rows {
        groups
            .entry(guid)
            .or_default()
            .push(SpawnChoice { entry, weight });
    }
    Ok(groups)
}
