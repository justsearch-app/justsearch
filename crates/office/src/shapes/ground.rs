//! Shapes that are a window to what lies behind the slide.
use super::place::Place;
use super::rounded;
use serde_json::{Value, json};

/// The part of a slide's ground that is seen through a shape.
pub(crate) fn behind((ground, (wide, high)): &(Value, (f64, f64)), place: &Place) -> Value {
    let (w, h) = place.size;
    let (x, y) = (place.middle.0 - w / 2.0, place.middle.1 - h / 2.0);
    if !(w > 0.0 && h > 0.0 && *wide > 0.0 && *high > 0.0) || !ground["drawing"].is_null() {
        return Value::Null;
    }
    let mut seen = ground.clone();
    let n = |v: &Value| v.as_f64().unwrap_or(0.0);
    if let Some([l, t, r, b]) = ground["cut"]
        .as_array()
        .and_then(|c| <&[Value; 4]>::try_from(&c[..]).ok())
        && ground["tile"] != json!(true)
    {
        let (l, t, r, b) = (n(l), n(t), n(r), n(b));
        let (across, down) = ((1.0 - l - r) / wide, (1.0 - t - b) / high);
        seen["cut"] = json!([
            rounded(l + x * across),
            rounded(t + y * down),
            rounded(r + (wide - x - w) * across),
            rounded(b + (high - y - h) * down),
        ]);
    }
    // A blend goes over the slide, not over the shape.
    let turn = n(&ground["angle"]).rem_euclid(360.0);
    if let Some(stops) = ground["blend"].as_array()
        && ground["round"].is_null()
        && turn % 90.0 == 0.0
        && !stops.is_empty()
    {
        let (from, over) = match turn as u32 {
            0 => (x / wide, w / wide),
            90 => (y / high, h / high),
            180 => ((wide - x - w) / wide, w / wide),
            _ => ((high - y - h) / high, h / high),
        };
        let at = |i: usize| (n(&stops[i][0]) / 100.0 - from) / over;
        let part = |a: usize, b: usize, share: f64| -> Vec<Value> {
            let of = |i: usize, k: usize| n(&stops[i][1][k]);
            (0..4)
                .map(|k| json!((of(a, k) + (of(b, k) - of(a, k)) * share).round() as u32))
                .collect()
        };
        let color = |t: f64| match (0..stops.len()).find(|&i| at(i) >= t) {
            None => part(stops.len() - 1, stops.len() - 1, 0.0),
            Some(0) => part(0, 0, 0.0),
            Some(i) => part(i - 1, i, (t - at(i - 1)) / (at(i) - at(i - 1)).max(1e-9)),
        };
        let mut all = vec![json!([0.0, color(0.0)])];
        all.extend(
            (0..stops.len())
                .filter(|&i| at(i) > 0.0 && at(i) < 1.0)
                .map(|i| json!([rounded(at(i) * 100.0), stops[i][1]])),
        );
        all.push(json!([100.0, color(1.0)]));
        seen["blend"] = json!(all);
    }
    seen
}
