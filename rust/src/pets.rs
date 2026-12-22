//! Creature families used by the character-list pet preview.

use sqlx::{MySql, MySqlConnection, QueryBuilder};
use std::collections::HashMap;

/// Reads nonnegative creature families for the supplied pet template entries.
pub async fn load_pet_families(
    db: &mut MySqlConnection,
    entries: &[u32],
) -> Result<HashMap<u32, u8>, sqlx::Error> {
    let mut entries: Vec<_> = entries
        .iter()
        .copied()
        .filter(|entry| *entry != 0)
        .collect();
    entries.sort_unstable();
    entries.dedup();

    let mut families = HashMap::new();
    for chunk in entries.chunks(1_000) {
        let mut query = QueryBuilder::<MySql>::new(
            "SELECT entry, family FROM creature_template WHERE entry IN (",
        );
        let mut params = query.separated(", ");
        for &entry in chunk {
            params.push_bind(entry);
        }
        params.push_unseparated(")");
        let rows = query
            .build_query_as::<(u32, i8)>()
            .fetch_all(&mut *db)
            .await?;
        for (entry, family) in rows {
            if let Ok(family) = u8::try_from(family) {
                families.insert(entry, family);
            }
        }
    }
    Ok(families)
}
