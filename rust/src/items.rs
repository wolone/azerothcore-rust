//! Basic item appearance data from the AzerothCore world database.

use sqlx::{MySql, MySqlConnection, QueryBuilder};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemDisplay {
    pub display_id: u32,
    pub inventory_type: u8,
}

/// Reads display metadata for nonzero item template IDs using bound parameters.
pub async fn load_item_displays(
    db: &mut MySqlConnection,
    item_ids: &[u32],
) -> Result<HashMap<u32, ItemDisplay>, sqlx::Error> {
    let mut ids: Vec<_> = item_ids.iter().copied().filter(|id| *id != 0).collect();
    ids.sort_unstable();
    ids.dedup();

    let mut items = HashMap::new();
    for chunk in ids.chunks(1_000) {
        let mut query = QueryBuilder::<MySql>::new(
            "SELECT entry, displayid, InventoryType FROM item_template WHERE entry IN (",
        );
        let mut params = query.separated(", ");
        for &id in chunk {
            params.push_bind(id);
        }
        params.push_unseparated(")");
        let rows = query
            .build_query_as::<(u32, u32, u8)>()
            .fetch_all(&mut *db)
            .await?;
        for (entry, display_id, inventory_type) in rows {
            items.insert(
                entry,
                ItemDisplay {
                    display_id,
                    inventory_type,
                },
            );
        }
    }
    Ok(items)
}
