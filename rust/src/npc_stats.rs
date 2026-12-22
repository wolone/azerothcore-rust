//! Read-only creature template stats at their minimum level for static map previews.

use sqlx::{MySqlConnection, Row};
use std::collections::HashMap;

const MINIMUM_STATS: &str = "
    SELECT t.entry, t.minlevel, t.maxlevel, t.exp, t.faction, t.rank,
           t.HealthModifier, t.speed_walk, t.speed_run, t.speed_swim, t.speed_flight,
           b.basehp0, b.basehp1, b.basehp2
    FROM creature_template AS t
    INNER JOIN (SELECT DISTINCT id FROM creature WHERE map = ?) AS c ON c.id = t.entry
    LEFT JOIN creature_classlevelstats AS b ON b.level = t.minlevel AND b.class = t.unit_class
    ORDER BY t.entry
";

#[derive(Debug, PartialEq)]
pub struct NpcMinimumStats {
    pub level: u8,
    pub max_level: u8,
    pub expansion: i16,
    pub faction: u16,
    pub rank: u8,
    pub health_modifier: f32,
    pub base_health: Option<[u32; 3]>,
    pub walk_multiplier: f32,
    pub run_multiplier: f32,
    pub swim_multiplier: f32,
    pub flight_multiplier: f32,
}

impl NpcMinimumStats {
    /// Computes base health according to the expansion and template modifier.
    /// Rank-specific world configuration is supplied explicitly by the caller.
    /// No missing stat or invalid modifier is silently replaced with a dummy value.
    pub fn health(&self, rank_rate: f32) -> Option<u32> {
        if self.level == 0
            || self.max_level < self.level
            || !self.health_modifier.is_finite()
            || self.health_modifier <= 0.0
            || !rank_rate.is_finite()
            || rank_rate <= 0.0
        {
            return None;
        }
        let index = usize::try_from(self.expansion).ok()?;
        let base = *self.base_health?.get(index)?;
        let modified = (base as f32 * self.health_modifier).ceil().max(1.0);
        let health = (modified * rank_rate).trunc();
        if !health.is_finite() || health < 1.0 || f64::from(health) > f64::from(i32::MAX) {
            return None;
        }
        Some(health as u32)
    }
}

/// Retrieves one row per primary template. Missing class-level rows remain visible as None.
/// This is not the live creature level selection or difficulty substitution policy.
pub async fn load_npc_minimum_stats(
    db: &mut MySqlConnection,
    map: u16,
) -> Result<HashMap<u32, NpcMinimumStats>, sqlx::Error> {
    let rows = sqlx::query(MINIMUM_STATS).bind(map).fetch_all(db).await?;
    rows.into_iter()
        .map(|row| {
            let base_health = match (
                row.try_get::<Option<u32>, _>("basehp0")?,
                row.try_get::<Option<u32>, _>("basehp1")?,
                row.try_get::<Option<u32>, _>("basehp2")?,
            ) {
                (Some(a), Some(b), Some(c)) => Some([a, b, c]),
                _ => None,
            };
            Ok((
                row.try_get("entry")?,
                NpcMinimumStats {
                    level: row.try_get("minlevel")?,
                    max_level: row.try_get("maxlevel")?,
                    expansion: row.try_get("exp")?,
                    faction: row.try_get("faction")?,
                    rank: row.try_get("rank")?,
                    health_modifier: row.try_get("HealthModifier")?,
                    base_health,
                    walk_multiplier: row.try_get("speed_walk")?,
                    run_multiplier: row.try_get("speed_run")?,
                    swim_multiplier: row.try_get("speed_swim")?,
                    flight_multiplier: row.try_get("speed_flight")?,
                },
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn health_uses_expansion_ceil_and_explicit_rank_rate() {
        let mut stats = NpcMinimumStats {
            level: 2,
            max_level: 4,
            expansion: 1,
            faction: 35,
            rank: 0,
            health_modifier: 1.25,
            base_health: Some([40, 65, 100]),
            walk_multiplier: 1.0,
            run_multiplier: 1.0,
            swim_multiplier: 1.0,
            flight_multiplier: 1.0,
        };
        assert_eq!(stats.health(1.5), Some(123));
        stats.expansion = 2;
        assert_eq!(stats.health(1.0), Some(125));
        stats.expansion = 3;
        assert_eq!(stats.health(1.0), None);
        stats.expansion = 0;
        assert_eq!(stats.health(f32::NAN), None);
        stats.base_health = None;
        assert_eq!(stats.health(1.0), None);
    }
}
