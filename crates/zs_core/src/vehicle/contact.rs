//! Where two convex shapes on the ground touch, for vehicles against walls, posts and each other.

use crate::math::Vec2;

/// Corners this close to the foremost one count as the same flat side, in metres.
const FLAT: f32 = 0.04;

#[derive(Debug, Clone, Copy)]
pub(super) struct Contact {
    /// From the second shape toward the first.
    pub normal: Vec2,
    pub depth: f32,
    pub point: Vec2,
}

/// The least of `shape` along `axis`, and the stretch along `side` of the corners there.
fn face(shape: &[Vec2], axis: Vec2, side: Vec2) -> (f32, f32, f32) {
    let least = shape.iter().map(|p| p.dot(axis)).fold(f32::INFINITY, f32::min);
    let (low, high) = shape
        .iter()
        .filter(|p| p.dot(axis) < least + FLAT)
        .map(|p| p.dot(side))
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), s| (low.min(s), high.max(s)));
    (least, low, high)
}

/// The shortest way to push `a` out of `b`, or `None` if they are apart. Both are lists of corners
/// in order, and the second half of each mirrors the first, so only half the sides are tried.
pub(super) fn touch(a: &[Vec2], b: &[Vec2]) -> Option<Contact> {
    let mut best = (f32::INFINITY, Vec2::ZERO);
    for shape in [a, b] {
        for i in 0..shape.len() / 2 {
            let edge = shape[i + 1] - shape[i];
            let axis = Vec2::new(edge.y, -edge.x).normalized_or_zero();
            for axis in [axis, -axis] {
                let near = a.iter().map(|p| p.dot(axis)).fold(f32::INFINITY, f32::min);
                let far = b.iter().map(|p| p.dot(axis)).fold(f32::NEG_INFINITY, f32::max);
                if far <= near {
                    return None;
                }
                if far - near < best.0 {
                    best = (far - near, axis);
                }
            }
        }
    }
    let (depth, normal) = best;
    let side = Vec2::new(-normal.y, normal.x);
    let (least, low_a, high_a) = face(a, normal, side);
    let (_, low_b, high_b) = face(b, -normal, side);
    let middle = (low_a.max(low_b) + high_a.min(high_b)) / 2.0;
    Some(Contact { normal, depth, point: normal * (least + depth / 2.0) + side * middle })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x: f32, y: f32, half: f32) -> [Vec2; 4] {
        [(-half, -half), (half, -half), (half, half), (-half, half)].map(|(dx, dy)| Vec2::new(x + dx, y + dy))
    }

    #[test]
    fn a_post_is_met_where_it_stands_and_apart_is_apart() {
        let hit = touch(&square(0.0, 0.0, 1.0), &square(1.05, 0.6, 0.1)).expect("touching");
        assert!((hit.normal.x + 1.0).abs() < 1e-5 && (hit.depth - 0.05).abs() < 1e-5, "{hit:?}");
        assert!((hit.point.y - 0.6).abs() < 1e-5, "{hit:?}");
        assert!(touch(&square(0.0, 0.0, 1.0), &square(1.2, 0.6, 0.1)).is_none());
    }
}
