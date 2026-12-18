use serde::{Deserialize, Serialize};
use serde_json::Value;

type Ring = Vec<[f64; 2]>;
type Polygon = Vec<Ring>;

#[derive(Deserialize, Serialize)]
pub(super) struct Shape(Vec<Polygon>);

impl Shape {
    pub(super) fn parse(value: &Value) -> Option<Self> {
        let coordinates = value["coordinates"].clone();
        let parts: Vec<Polygon> = match value["type"].as_str()? {
            "Polygon" => vec![serde_json::from_value(coordinates).ok()?],
            "MultiPolygon" => serde_json::from_value(coordinates).ok()?,
            _ => return None,
        };
        let mut count = 0;
        for polygon in &parts {
            if polygon.is_empty() {
                return None;
            }
            for ring in polygon {
                count += ring.len();
                if ring.len() < 4 || ring.first() != ring.last() || count > 50_000 {
                    return None;
                }
            }
        }
        Some(Self(parts))
    }

    pub(super) fn bounds(&self) -> Option<[f64; 4]> {
        let mut bounds = [180.0_f64, -180.0_f64, 90.0_f64, -90.0_f64];
        for &[x, y] in self.0.iter().flatten().flatten() {
            if !(-180.0..=180.0).contains(&x) || !(-85.0..=85.0).contains(&y) {
                return None;
            }
            bounds = [
                bounds[0].min(x),
                bounds[1].max(x),
                bounds[2].min(y),
                bounds[3].max(y),
            ];
        }
        (bounds[1] > bounds[0] && bounds[3] > bounds[2] && bounds[1] - bounds[0] < 180.0)
            .then_some(bounds)
    }

    pub(super) fn contains(&self, x: f64, y: f64) -> bool {
        let inside = |ring: &Ring| {
            ring.windows(2).fold(false, |hit, edge| {
                let [[a, b], [c, d]] = [edge[0], edge[1]];
                hit ^ ((b > y) != (d > y) && x < (c - a) * (y - b) / (d - b) + a)
            })
        };
        self.0.iter().any(|polygon| {
            polygon.first().is_some_and(inside) && !polygon.iter().skip(1).any(inside)
        })
    }

    pub(super) fn near_edge(&self, x: f64, y: f64, accuracy: Option<f64>) -> bool {
        let Some([margin_x, margin_y]) = edge_margin(y, accuracy) else {
            return true;
        };
        self.0.iter().flatten().any(|ring| {
            ring.windows(2).any(|edge| {
                let [[a, b], [c, d]] = [edge[0], edge[1]];
                if x < a.min(c) - margin_x
                    || x > a.max(c) + margin_x
                    || y < b.min(d) - margin_y
                    || y > b.max(d) + margin_y
                {
                    return false;
                }
                let ax = (a - x) / margin_x;
                let ay = (b - y) / margin_y;
                let dx = (c - a) / margin_x;
                let dy = (d - b) / margin_y;
                let length = dx * dx + dy * dy;
                let fraction = if length > 0.0 {
                    (-(ax * dx + ay * dy) / length).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                (ax + fraction * dx).hypot(ay + fraction * dy) <= 2.0_f64.sqrt()
            })
        })
    }
}

pub(super) fn edge_margin(y: f64, accuracy: Option<f64>) -> Option<[f64; 2]> {
    // A conservative radius for fixes that give no horizontal accuracy.
    let margin_y = accuracy.map_or(0.01, |meters| (meters / 110_000.0).max(0.0001));
    (y.abs() + margin_y < 85.0).then(|| {
        let margin_x = margin_y / (y.abs() + margin_y).to_radians().cos();
        [margin_x, margin_y]
    })
}
