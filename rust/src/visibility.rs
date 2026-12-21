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
}
