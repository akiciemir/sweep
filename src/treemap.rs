//! Squarified treemap (Bruls, Huizing, van Wijk): each value gets a rectangle with an area
//! in proportion to it, kept as close to square as the row allows.

use egui::{Pos2, Rect, pos2};

/// `values` must be sorted largest first; zero values get an empty rectangle.
pub fn layout(values: &[u64], area: Rect) -> Vec<Rect> {
    let mut out = vec![Rect::NOTHING; values.len()];
    let total: f64 = values.iter().map(|&v| v as f64).sum();
    if total <= 0.0 || area.width() <= 0.0 || area.height() <= 0.0 {
        return out;
    }
    let scale = f64::from(area.width()) * f64::from(area.height()) / total;
    let areas: Vec<f64> = values.iter().map(|&v| v as f64 * scale).collect();
    let mut free = area;
    let mut start = 0;
    while start < areas.len() && areas[start] > 0.0 {
        let side = f64::from(free.width().min(free.height()));
        let mut end = start + 1;
        while end < areas.len()
            && areas[end] > 0.0
            && worst(&areas[start..=end], side) <= worst(&areas[start..end], side)
        {
            end += 1;
        }
        free = place(&areas[start..end], free, &mut out[start..end]);
        start = end;
    }
    out
}

/// The worst aspect ratio of a row laid along a side of this length.
fn worst(row: &[f64], side: f64) -> f64 {
    let sum: f64 = row.iter().sum();
    let (min, max) = row
        .iter()
        .fold((f64::MAX, 0.0f64), |(lo, hi), &a| (lo.min(a), hi.max(a)));
    let s2 = side * side;
    (s2 * max / (sum * sum)).max(sum * sum / (s2 * min))
}

/// Lays a row along the shorter side of `free` and returns what is left.
fn place(row: &[f64], free: Rect, out: &mut [Rect]) -> Rect {
    let sum: f64 = row.iter().sum();
    if free.width() >= free.height() {
        let w = (sum / f64::from(free.height())) as f32;
        let mut y = free.min.y;
        for (a, r) in row.iter().zip(out.iter_mut()) {
            let h = (*a / f64::from(w)) as f32;
            *r = Rect::from_min_max(pos2(free.min.x, y), pos2(free.min.x + w, y + h));
            y += h;
        }
        Rect::from_min_max(pos2(free.min.x + w, free.min.y), free.max)
    } else {
        let h = (sum / f64::from(free.width())) as f32;
        let mut x = free.min.x;
        for (a, r) in row.iter().zip(out.iter_mut()) {
            let w = (*a / f64::from(h)) as f32;
            *r = Rect::from_min_max(pos2(x, free.min.y), pos2(x + w, free.min.y + h));
            x += w;
        }
        Rect::from_min_max(Pos2::new(free.min.x, free.min.y + h), free.max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn areas_fill_without_overlap() {
        let area = Rect::from_min_max(pos2(10.0, 20.0), pos2(610.0, 420.0));
        let values = [500, 300, 120, 50, 20, 6, 3, 1, 0];
        let rects = layout(&values, area);
        let total: u64 = values.iter().sum();
        for (v, r) in values.iter().zip(&rects) {
            if *v == 0 {
                assert!(!r.is_positive());
                continue;
            }
            let want = area.area() * *v as f32 / total as f32;
            assert!(
                (r.area() - want).abs() < want * 0.01 + 0.5,
                "{v}: {} vs {want}",
                r.area()
            );
            assert!(area.expand(0.01).contains_rect(*r), "{r:?}");
        }
        for i in 0..rects.len() {
            for j in i + 1..rects.len() {
                let o = rects[i].intersect(rects[j]);
                assert!(!o.is_positive() || o.area() < 0.01, "{i} {j}");
            }
        }
        // The largest value should not be a sliver.
        let r = rects[0];
        assert!(r.width().max(r.height()) / r.width().min(r.height()) < 3.0);
    }

    #[test]
    fn empty_inputs() {
        let area = Rect::from_min_max(pos2(0.0, 0.0), pos2(10.0, 10.0));
        assert!(layout(&[], area).is_empty());
        assert!(layout(&[0, 0], area).iter().all(|r| !r.is_positive()));
    }
}
