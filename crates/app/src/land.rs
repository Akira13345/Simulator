//! Cuts the land into triangles, for the chart and for the outside view.

use sim::{Area, Vec2};

/// Limits of a rectangle: south-west then north-east corner.
type Limits = [Vec2; 2];

/// Credit due wherever the coast is shown.
pub const CREDIT: &str = "© OpenStreetMap contributors";

/// Triangles that cover the land exactly, cut along the squares of the relief
/// grid. Inland, `merged` puts squares together by that power of two.
pub fn triangles(area: &Area, merged: u32) -> Vec<[Vec2; 3]> {
    let step = area.relief_step();
    let corner = area.limits[0];
    let size = area.limits[1] - corner;
    let mut side = step;
    while side < size.x.max(size.y) {
        side *= 2.0;
    }
    let whole = [corner, corner + Vec2::new(side, side)];
    let smallest = step * f64::from(1 << merged);
    let mut out = Vec::new();
    for outline in &area.land {
        divide(outline.clone(), whole, (step, smallest), &mut out);
    }
    out
}

/// Cuts a piece of land in four until it is simple enough.
fn divide(
    piece: Vec<Vec2>,
    limits: Limits,
    (step, smallest): (f64, f64),
    out: &mut Vec<[Vec2; 3]>,
) {
    if piece.len() < 3 || surface(&piece).abs() < 1.0 {
        return;
    }
    let [low, high] = limits;
    let side = high.x - low.x;
    let is_full = (surface(&piece) - side * side).abs() < 1.0;
    // Large pieces of coast have too many corners to be cut into triangles.
    let is_done = side <= smallest * 1.01 && (is_full || piece.len() < 40);
    if is_done || side <= step / 16.0 {
        if is_full {
            let (east, north) = (Vec2::new(high.x, low.y), Vec2::new(low.x, high.y));
            out.extend([[low, east, high], [low, high, north]]);
        } else {
            clip_ears(piece, out);
        }
        return;
    }
    let middle = (low + high) * 0.5;
    let halves = [
        (Vec2::new(0.0, 1.0), [low.x, middle.x]),
        (Vec2::new(0.0, -1.0), [middle.x, high.x]),
    ];
    for (up, x) in halves {
        for half in keep(&piece, middle, up) {
            let quarters = [
                (Vec2::new(-1.0, 0.0), [low.y, middle.y]),
                (Vec2::new(1.0, 0.0), [middle.y, high.y]),
            ];
            for (along, y) in quarters {
                let limits = [Vec2::new(x[0], y[0]), Vec2::new(x[1], y[1])];
                for quarter in keep(&half, middle, along) {
                    divide(quarter, limits, (step, smallest), out);
                }
            }
        }
    }
}

/// Parts of a polygon to the left of a line, given by a point and a direction.
fn keep(polygon: &[Vec2], origin: Vec2, along: Vec2) -> Vec<Vec<Vec2>> {
    let side = |p: Vec2| turn(origin, origin + along, p);
    let Some(first) = polygon.iter().position(|&p| side(p) <= 0.0) else {
        return vec![polygon.to_vec()];
    };
    // Pieces of the outline between two crossings of the line.
    let mut pieces: Vec<Vec<Vec2>> = Vec::new();
    let around = polygon.iter().cycle().skip(first);
    for (&a, &b) in around.clone().zip(around.skip(1)).take(polygon.len()) {
        let (from, to) = (side(a), side(b));
        let crossing = || a + (b - a) * (from / (from - to));
        if from <= 0.0 && to > 0.0 {
            pieces.push(vec![crossing()]);
        }
        if let Some(piece) = pieces.last_mut() {
            if to > 0.0 {
                piece.push(b);
            } else if from > 0.0 {
                piece.push(crossing());
            }
        }
    }
    // Each one is joined along the line to the next that starts there.
    let mut closed = Vec::new();
    while let Some(mut outline) = pieces.pop() {
        loop {
            let place = |p: Vec2| (p - origin).dot(along);
            let end = place(outline[outline.len() - 1]);
            let ahead = |start: Vec2| {
                let away = place(start) - end;
                if away < -1e-6 { f64::INFINITY } else { away }
            };
            let next = (0..pieces.len())
                .min_by(|&a, &b| ahead(pieces[a][0]).total_cmp(&ahead(pieces[b][0])));
            match next {
                Some(i) if ahead(pieces[i][0]) < ahead(outline[0]) => {
                    outline.extend(pieces.swap_remove(i));
                }
                _ => break,
            }
        }
        outline.dedup_by(|a, b| (*a - *b).length() < 1e-6);
        closed.push(outline);
    }
    closed
}

/// Twice the surface of a triangle, positive when it turns anticlockwise.
fn turn(a: Vec2, b: Vec2, c: Vec2) -> f64 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

fn surface(polygon: &[Vec2]) -> f64 {
    let origin = polygon[0];
    let sides = polygon.windows(2);
    sides.map(|s| turn(origin, s[0], s[1])).sum::<f64>() / 2.0
}

/// Cuts a polygon into triangles by removing one corner after the other.
fn clip_ears(mut polygon: Vec<Vec2>, out: &mut Vec<[Vec2; 3]>) {
    while polygon.len() > 3 {
        let count = polygon.len();
        let corner = |i: usize| {
            let (before, after) = ((i + count - 1) % count, (i + 1) % count);
            [polygon[before], polygon[i], polygon[after]]
        };
        let is_ear = |i: &usize| {
            let [a, b, c] = corner(*i);
            let is_inside =
                |p: &Vec2| turn(a, b, *p) > 1e-6 && turn(b, c, *p) > 1e-6 && turn(c, a, *p) > 1e-6;
            // A side may cross the triangle with both ends on its border.
            let sides = polygon.iter().zip(polygon.iter().cycle().skip(1));
            let mut crossings =
                sides.flat_map(|(&p, &q)| [0.0, 0.001, 0.5, 0.999].map(|part| p + (q - p) * part));
            turn(a, b, c) >= 0.0 && !crossings.any(|p| is_inside(&p))
        };
        // The flattest corner is the least harmful when none is an ear.
        let flattest = || {
            let size = |i: &usize| {
                let [a, b, c] = corner(*i);
                turn(a, b, c).abs()
            };
            (0..count).min_by(|a, b| size(a).total_cmp(&size(b)))
        };
        let Some(ear) = (0..count).find(is_ear).or_else(flattest) else {
            return;
        };
        let triangle = corner(ear);
        if turn(triangle[0], triangle[1], triangle[2]) > 1e-3 {
            out.push(triangle);
        }
        polygon.remove(ear);
    }
    if let [a, b, c] = polygon[..] {
        out.push([a, b, c]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::AreaKind;

    #[test]
    fn triangles_cover_the_land_and_nothing_else() {
        let area = AreaKind::DoverStrait.area();
        let land: f64 = area.land.iter().map(|outline| surface(outline)).sum();
        for (merged, most) in [(0, 90_000), (4, 12_000)] {
            let triangles = triangles(area, merged);
            assert!(triangles.len() < most, "{merged}: {}", triangles.len());
            let covered: f64 = triangles.iter().map(|&[a, b, c]| turn(a, b, c) / 2.0).sum();
            assert!((covered / land - 1.0).abs() < 1e-4, "{covered} {land}");
            let at_sea = |t: &&[Vec2; 3]| {
                let middle = (t[0] + t[1] + t[2]) * (1.0 / 3.0);
                // Small cells make the shore a little rough.
                turn(t[0], t[1], t[2]) > 80_000.0 && !area.is_near_land(middle, 50.0)
            };
            assert_eq!(triangles.iter().filter(at_sea).count(), 0);
        }
    }
}
