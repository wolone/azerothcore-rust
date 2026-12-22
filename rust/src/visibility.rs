use crate::Spawn;
use std::collections::BTreeSet;

/// A circular area on a map's XY plane. Height and other game rules are not considered.
#[derive(Clone, Copy, Debug)]
pub struct ViewArea {
    x: f64,
    y: f64,
    radius_squared: f64,
}

impl ViewArea {
    pub fn new(x: f32, y: f32, radius: f32) -> Option<Self> {
        if !x.is_finite() || !y.is_finite() || !radius.is_finite() || radius < 0.0 {
            return None;
        }

        let radius = f64::from(radius);
        Some(Self {
            x: f64::from(x),
            y: f64::from(y),
            radius_squared: radius * radius,
        })
    }

    /// Includes points exactly on the boundary.
    pub fn contains(self, x: f32, y: f32) -> bool {
        let dx = f64::from(x) - self.x;
        let dy = f64::from(y) - self.y;
        dx * dx + dy * dy <= self.radius_squared
    }
}

/// Spawn GUIDs added to or removed from a single map view, in ascending order.
#[derive(Debug, PartialEq, Eq)]
pub struct VisibilityDelta {
    pub entered: Vec<u32>,
    pub left: Vec<u32>,
}

/// Keeps the previous XY-distance result for one viewer on one map.
#[derive(Clone)]
pub struct VisibilityTracker {
    map: u16,
    visible: BTreeSet<u32>,
}

impl VisibilityTracker {
    pub fn new(map: u16) -> Self {
        Self {
            map,
            visible: BTreeSet::new(),
        }
    }

    pub fn map(&self) -> u16 {
        self.map
    }

    pub fn update(&mut self, area: ViewArea, spawns: &[Spawn]) -> VisibilityDelta {
        let next: BTreeSet<_> = spawns
            .iter()
            .filter(|spawn| spawn.map == self.map && area.contains(spawn.x, spawn.y))
            .map(|spawn| spawn.guid)
            .collect();
        let delta = VisibilityDelta {
            entered: next.difference(&self.visible).copied().collect(),
            left: self.visible.difference(&next).copied().collect(),
        };
        self.visible = next;
        delta
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circle_includes_boundary_but_not_square_corner() {
        let area = ViewArea::new(10.0, -10.0, 5.0).unwrap();
        assert!(area.contains(13.0, -6.0));
        assert!(!area.contains(15.0, -5.0));
        assert!(!area.contains(f32::NAN, -10.0));

        let point = ViewArea::new(10.0, -10.0, 0.0).unwrap();
        assert!(point.contains(10.0, -10.0));
        assert!(!point.contains(10.0, -9.0));
    }

    #[test]
    fn invalid_input_and_large_finite_coordinates() {
        assert!(ViewArea::new(f32::INFINITY, 0.0, 1.0).is_none());
        assert!(ViewArea::new(0.0, f32::NAN, 1.0).is_none());
        assert!(ViewArea::new(0.0, 0.0, -1.0).is_none());
        assert!(ViewArea::new(0.0, 0.0, f32::INFINITY).is_none());

        let area = ViewArea::new(f32::MAX, 0.0, f32::MAX).unwrap();
        assert!(area.contains(0.0, 0.0));
        assert!(!area.contains(-f32::MAX, 0.0));
    }

    #[test]
    fn reports_entered_and_left_guids_as_a_viewer_moves() {
        let spawns = [
            Spawn::from((30, 1, 1, "Third".into(), 20.0, 0.0, 0.0, 0.0)),
            Spawn::from((10, 1, 1, "First".into(), 0.0, 0.0, 0.0, 0.0)),
            Spawn::from((20, 1, 1, "Second".into(), 10.0, 0.0, 0.0, 0.0)),
            Spawn::from((5, 1, 2, "Other map".into(), 0.0, 0.0, 0.0, 0.0)),
            Spawn::from((4, 1, 1, "Nearer".into(), 2.0, 0.0, 0.0, 0.0)),
        ];
        let mut tracker = VisibilityTracker::new(1);
        let start = ViewArea::new(0.0, 0.0, 10.0).unwrap();
        let moved = ViewArea::new(15.0, 0.0, 6.0).unwrap();
        let empty = ViewArea::new(100.0, 0.0, 1.0).unwrap();

        assert_eq!(
            tracker.update(start, &spawns),
            VisibilityDelta {
                entered: vec![4, 10, 20],
                left: vec![],
            }
        );
        assert_eq!(
            tracker.update(moved, &spawns),
            VisibilityDelta {
                entered: vec![30],
                left: vec![4, 10],
            }
        );
        assert_eq!(
            tracker.update(moved, &spawns),
            VisibilityDelta {
                entered: vec![],
                left: vec![],
            }
        );
        assert_eq!(
            tracker.update(empty, &spawns),
            VisibilityDelta {
                entered: vec![],
                left: vec![20, 30],
            }
        );
    }
}
