use crate::features::skeleton::{point as p, Points, POINTS, SEEN};
use crate::shared::geometry::Vec3;
use crate::shared::linear_algebra::{solve_linear, symmetric_eigen};

use super::camera_model::Camera;

/// The farthest a view may miss the point the others agree on, in metres at the point.
const LARGEST_MISS: f64 = 0.08;

/// What a view that cannot be used costs when the views of a pair are matched.
const MISSING: f64 = 0.1;

/// The left and right keypoints. A pose model can swap them in one view (a person seen from
/// behind looks much the same), so each view keeps or swaps each pair, whichever the other views
/// agree with.
const PAIRS: [(usize, usize); 11] = [
    (p::LEFT_EYE, p::RIGHT_EYE),
    (p::LEFT_EAR, p::RIGHT_EAR),
    (p::LEFT_SHOULDER, p::RIGHT_SHOULDER),
    (p::LEFT_ELBOW, p::RIGHT_ELBOW),
    (p::LEFT_WRIST, p::RIGHT_WRIST),
    (p::LEFT_HIP, p::RIGHT_HIP),
    (p::LEFT_KNEE, p::RIGHT_KNEE),
    (p::LEFT_ANKLE, p::RIGHT_ANKLE),
    (p::LEFT_BIG_TOE, p::RIGHT_BIG_TOE),
    (p::LEFT_SMALL_TOE, p::RIGHT_SMALL_TOE),
    (p::LEFT_HEEL, p::RIGHT_HEEL),
];

/// The keypoints with no partner.
const SINGLE: [usize; 4] = [p::NOSE, p::HEAD_TOP, p::NECK, p::MID_HIP];

/// One view of a point: the camera, the pixel and how sure the pose model was.
#[derive(Debug, Clone, Copy)]
pub struct Sighting {
    pub camera: usize,
    pub x: f64,
    pub y: f64,
    pub score: f64,
}

/// A point placed from its views: where it is, how far the views miss it on average (metres at
/// the point) and how many views placed it.
#[derive(Debug, Clone, Copy)]
pub struct Placed {
    pub at: Vec3,
    pub miss: f64,
    pub views: usize,
}

/// The point that the views agree on, or `None` when fewer than two views see it or they do not
/// agree.
///
/// The point is first found by the direct linear method (each view weighted by its score), then
/// moved to where the misses in pixels are smallest. A view that misses by more than 8 cm is left
/// out when three or more remain.
///
/// # Parameters
///
/// - `cameras`: all the cameras.
/// - `sightings`: the views of the point.
///
/// # Returns
///
/// The placed point.
pub fn place_point(cameras: &[Camera], sightings: &[Sighting]) -> Option<Placed> {
    let mut used: Vec<Sighting> = sightings.to_vec();
    loop {
        if used.len() < 2 {
            return None;
        }
        let at = refine(cameras, &used, direct(cameras, &used)?);
        let misses: Vec<f64> = used
            .iter()
            .map(|s| miss(&cameras[s.camera], s, at))
            .collect();
        let (worst, &largest) = misses
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))?;
        if largest <= LARGEST_MISS {
            return Some(Placed {
                at,
                miss: misses.iter().sum::<f64>() / misses.len() as f64,
                views: used.len(),
            });
        }
        if used.len() < 3 {
            return None;
        }
        used.remove(worst);
    }
}

/// How far the view `s` misses the point `at`, in metres at the point (infinite behind the
/// camera).
fn miss(camera: &Camera, s: &Sighting, at: Vec3) -> f64 {
    match camera.project(at) {
        Some((u, v, depth)) => {
            ((u - s.x).powi(2) + (v - s.y).powi(2)).sqrt() * depth / camera.focal
        }
        None => f64::INFINITY,
    }
}

/// The direct linear method: the point whose rays fit the views best in the least-squares sense.
fn direct(cameras: &[Camera], sightings: &[Sighting]) -> Option<Vec3> {
    let mut m = [[0.0; 4]; 4];
    for s in sightings {
        let camera = &cameras[s.camera];
        let rows = camera.rows();
        let t = camera.offset;
        let x = (s.x - camera.centre.0) / camera.focal;
        let y = (s.y - camera.centre.1) / camera.focal;
        for (along, row, shift) in [(x, rows[0], t.x), (y, rows[1], t.y)] {
            let r = rows[2] * along - row;
            let line = [r.x, r.y, r.z, t.z * along - shift];
            for i in 0..4 {
                for j in 0..4 {
                    m[i][j] += s.score * line[i] * line[j];
                }
            }
        }
    }
    let (_, vectors) = symmetric_eigen(m);
    let h = vectors[3];
    (h[3].abs() > 1e-12).then(|| Vec3::new(h[0] / h[3], h[1] / h[3], h[2] / h[3]))
}

/// Moves the point to where the misses in pixels (weighted by score) are smallest: a few steps of
/// the Gauss-Newton method.
fn refine(cameras: &[Camera], sightings: &[Sighting], start: Vec3) -> Vec3 {
    let mut at = start;
    for _ in 0..5 {
        let mut normal = [[0.0; 3]; 3];
        let mut rhs = [0.0; 3];
        for s in sightings {
            let camera = &cameras[s.camera];
            let c = camera.to_camera(at);
            if c.z <= 1e-3 {
                return at;
            }
            let rows = camera.rows();
            let f = camera.focal;
            let u = camera.centre.0 + f * c.x / c.z;
            let v = camera.centre.1 + f * c.y / c.z;
            let du = (rows[0] * (1.0 / c.z) - rows[2] * (c.x / (c.z * c.z))) * f;
            let dv = (rows[1] * (1.0 / c.z) - rows[2] * (c.y / (c.z * c.z))) * f;
            for (d, e) in [(du, s.x - u), (dv, s.y - v)] {
                let g = [d.x, d.y, d.z];
                for i in 0..3 {
                    for j in 0..3 {
                        normal[i][j] += s.score * g[i] * g[j];
                    }
                    rhs[i] += s.score * g[i] * e;
                }
            }
        }
        let Some(step) = solve_linear(normal, rhs) else {
            return at;
        };
        let step = Vec3::new(step[0], step[1], step[2]);
        at = at + step;
        if step.length() < 1e-6 {
            break;
        }
    }
    at
}

/// The views of keypoint `j` in every view that sees it, with the keypoint `swapped` read in the
/// views whose bit is set in `swap` (bit `k - 1` for view `k`; the first view is never swapped).
fn sightings(views: &[Option<Points>], j: usize, swapped: usize, swap: usize) -> Vec<Sighting> {
    views
        .iter()
        .enumerate()
        .filter_map(|(camera, view)| {
            let points = view.as_ref()?;
            let read = if camera > 0 && swap & (1 << (camera - 1)) != 0 {
                swapped
            } else {
                j
            };
            let point = points[read];
            (point.score >= SEEN).then_some(Sighting {
                camera,
                x: point.x,
                y: point.y,
                score: point.score,
            })
        })
        .collect()
}

/// The 3D keypoints of one moment, from the views of every camera.
///
/// Each left and right pair is read as it is or swapped in each view after the first, whichever
/// the views agree on best; a point seen by one view only, or by views that do not agree, is
/// left out.
///
/// # Parameters
///
/// - `cameras`: the cameras, the first one at the world origin.
/// - `views`: the keypoints each camera saw at this moment (`None` when it saw no one).
///
/// # Returns
///
/// The placed keypoints in the world frame.
pub fn triangulate(cameras: &[Camera], views: &[Option<Points>]) -> [Option<Placed>; POINTS] {
    let mut placed = [None; POINTS];
    for j in SINGLE {
        placed[j] = place_point(cameras, &sightings(views, j, j, 0));
    }
    let choices = 1usize << views.len().saturating_sub(1);
    for (left, right) in PAIRS {
        let mut best = (f64::INFINITY, None, None);
        for swap in 0..choices {
            let l = place_point(cameras, &sightings(views, left, right, swap));
            let r = place_point(cameras, &sightings(views, right, left, swap));
            let cost = |placed: &Option<Placed>| match placed {
                Some(point) => point.miss - 0.01 * point.views as f64,
                None => MISSING,
            };
            let total = cost(&l) + cost(&r);
            if total < best.0 {
                best = (total, l, r);
            }
        }
        placed[left] = best.1;
        placed[right] = best.2;
    }
    placed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::skeleton::Point2;
    use crate::shared::geometry::Quat;

    fn cameras() -> Vec<Camera> {
        let first = Camera::at_origin((640, 480), 600.0);
        let side = Camera {
            rotation: Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), -1.2),
            offset: Vec3::new(0.3, 0.1, 3.5),
            focal: 450.0,
            ..first
        };
        vec![first, side]
    }

    fn seen(cameras: &[Camera], points: &[Vec3; POINTS]) -> Vec<Option<Points>> {
        cameras
            .iter()
            .map(|camera| {
                Some(std::array::from_fn(|j| {
                    let (x, y, _) = camera.project(points[j]).unwrap();
                    Point2 { x, y, score: 0.9 }
                }))
            })
            .collect()
    }

    #[test]
    fn a_point_seen_by_two_cameras_is_placed_where_it_is() {
        let cameras = cameras();
        let truth = Vec3::new(0.2, -0.4, 3.1);
        let sightings: Vec<Sighting> = cameras
            .iter()
            .enumerate()
            .map(|(camera, c)| {
                let (x, y, _) = c.project(truth).unwrap();
                Sighting {
                    camera,
                    x: x + 0.5,
                    y,
                    score: 0.9,
                }
            })
            .collect();
        let placed = place_point(&cameras, &sightings).unwrap();
        assert!((placed.at - truth).length() < 0.01, "{:?}", placed.at);
        assert!(place_point(&cameras, &sightings[..1]).is_none());
    }

    #[test]
    fn a_left_and_right_swapped_in_one_view_is_put_back() {
        let cameras = cameras();
        let points: [Vec3; POINTS] = std::array::from_fn(|j| {
            Vec3::new(
                0.1 * (j % 5) as f64 - 0.2,
                0.07 * j as f64 - 0.9,
                3.0 + 0.03 * (j % 3) as f64,
            )
        });
        let mut views = seen(&cameras, &points);
        let second = views[1].as_mut().unwrap();
        second.swap(p::LEFT_WRIST, p::RIGHT_WRIST);
        let placed = triangulate(&cameras, &views);
        for j in [p::LEFT_WRIST, p::RIGHT_WRIST, p::NECK, p::LEFT_KNEE] {
            assert!((placed[j].unwrap().at - points[j]).length() < 0.01, "{j}");
        }
    }
}
