use crate::features::skeleton::{point as p, Points, POINTS, SEEN};
use crate::shared::geometry::Vec3;
use crate::shared::linear_algebra::{solve_linear, symmetric_eigen};

use super::camera_model::Camera;

/// The farthest a view may miss the point the others agree on, in metres at the point.
const LARGEST_MISS: f64 = 0.08;

/// What a view that cannot be used costs when the views of a pair are matched.
const MISSING: f64 = 0.1;

/// The left and right keypoints, by part of the body. A pose model can swap them in one view (a
/// person seen from behind looks much the same), so each view keeps or swaps each part as a whole,
/// whichever the other views agree with: a knee read as the other side's while its hip is not
/// would cross the legs.
const PARTS: [&[(usize, usize)]; 3] = [
    &[(p::LEFT_EYE, p::RIGHT_EYE), (p::LEFT_EAR, p::RIGHT_EAR)],
    &[
        (p::LEFT_SHOULDER, p::RIGHT_SHOULDER),
        (p::LEFT_ELBOW, p::RIGHT_ELBOW),
        (p::LEFT_WRIST, p::RIGHT_WRIST),
    ],
    &[
        (p::LEFT_HIP, p::RIGHT_HIP),
        (p::LEFT_KNEE, p::RIGHT_KNEE),
        (p::LEFT_ANKLE, p::RIGHT_ANKLE),
        (p::LEFT_BIG_TOE, p::RIGHT_BIG_TOE),
        (p::LEFT_SMALL_TOE, p::RIGHT_SMALL_TOE),
        (p::LEFT_HEEL, p::RIGHT_HEEL),
    ],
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
    read_views(cameras, views).0
}

/// The bones of the arms and the legs, parent first, in the order they are placed, each left bone
/// followed by its right one: a limb point is held at its bone's length from its parent.
pub const LIMBS: [(usize, usize); 14] = [
    (p::LEFT_HIP, p::LEFT_KNEE),
    (p::RIGHT_HIP, p::RIGHT_KNEE),
    (p::LEFT_KNEE, p::LEFT_ANKLE),
    (p::RIGHT_KNEE, p::RIGHT_ANKLE),
    (p::LEFT_ANKLE, p::LEFT_HEEL),
    (p::RIGHT_ANKLE, p::RIGHT_HEEL),
    (p::LEFT_ANKLE, p::LEFT_BIG_TOE),
    (p::RIGHT_ANKLE, p::RIGHT_BIG_TOE),
    (p::LEFT_ANKLE, p::LEFT_SMALL_TOE),
    (p::RIGHT_ANKLE, p::RIGHT_SMALL_TOE),
    (p::LEFT_SHOULDER, p::LEFT_ELBOW),
    (p::RIGHT_SHOULDER, p::RIGHT_ELBOW),
    (p::LEFT_ELBOW, p::LEFT_WRIST),
    (p::RIGHT_ELBOW, p::RIGHT_WRIST),
];

/// The 3D keypoints of one moment with the limbs held to their lengths.
///
/// The points are first placed as [`triangulate`] places them. Then, down each arm and leg, each
/// point that a view sees is placed again on the sphere around its parent whose radius is its
/// bone's length, from the views that agree there (one is enough): two views that stand close
/// together see a point along almost the same line, so they tell its depth badly, and the sphere
/// holds it. The line of sight meets the sphere twice, in front of the parent and behind it; the
/// place kept is the one where the bone turns least from the way the surest view's own lift
/// points it and jumps least from the point in `previous`. A point that no place on the sphere
/// fits is left out.
///
/// # Parameters
///
/// - `cameras`: the cameras, the first one at the world origin.
/// - `views`: the keypoints each camera saw at this moment (`None` when it saw no one).
/// - `shapes`: the lift of each camera's own view at this moment (its camera frame), when known.
/// - `lengths`: the length of each bone of [`LIMBS`] in metres.
/// - `previous`: the points placed at the moment before (all `None` for the first).
///
/// # Returns
///
/// The placed keypoints in the world frame.
pub fn triangulate_body(
    cameras: &[Camera],
    views: &[Option<Points>],
    shapes: &[Option<[Option<Vec3>; POINTS]>],
    lengths: &[f64; LIMBS.len()],
    previous: &[Option<Vec3>; POINTS],
) -> [Option<Placed>; POINTS] {
    let (mut placed, used) = read_views(cameras, views);
    for (&(parent, child), &length) in LIMBS.iter().zip(lengths) {
        let Some(base) = placed[parent] else {
            continue;
        };
        let free = placed[child].map(|point| point.at);
        // The view to leave out next: the one that misses the free place most, or the least
        // sure one when there is no free place.
        let off = |s: &Sighting| match free {
            Some(at) => miss(&cameras[s.camera], s, at),
            None => -s.score,
        };
        let mut views = used[child].clone();
        placed[child] = loop {
            if views.is_empty() {
                break None;
            }
            let hint = |camera: usize| {
                let shape = shapes.get(camera)?.as_ref()?;
                let bone = (shape[child]? - shape[parent]?).normalized()?;
                Some(cameras[camera].rotation.conjugate().rotate(bone))
            };
            let found = on_sphere(cameras, &views, base.at, length, previous[child], &hint);
            if found.is_some() || views.len() < 2 {
                break found;
            }
            let worst = (0..views.len())
                .max_by(|&a, &b| off(&views[a]).total_cmp(&off(&views[b])))
                .unwrap_or(0);
            views.remove(worst);
        };
    }
    placed
}

/// The place on the sphere of radius `length` around `centre` where the `sightings` fit best.
fn on_sphere(
    cameras: &[Camera],
    sightings: &[Sighting],
    centre: Vec3,
    length: f64,
    previous: Option<Vec3>,
    hint: &dyn Fn(usize) -> Option<Vec3>,
) -> Option<Placed> {
    let best = sightings
        .iter()
        .max_by(|a, b| a.score.total_cmp(&b.score))?;
    let camera = &cameras[best.camera];
    let from = camera.position();
    let ray = camera
        .rotation
        .conjugate()
        .rotate(Vec3::new(
            (best.x - camera.centre.0) / camera.focal,
            (best.y - camera.centre.1) / camera.focal,
            1.0,
        ))
        .normalized()?;
    // Where the ray of the surest view meets the sphere: two places, or the nearest one.
    let along = (centre - from).dot(ray);
    let reach = length * length - (from + ray * along - centre).length().powi(2);
    let starts: Vec<Vec3> = if reach > 0.0 {
        vec![
            from + ray * (along - reach.sqrt()),
            from + ray * (along + reach.sqrt()),
        ]
    } else {
        vec![centre + ((from + ray * along) - centre).normalized()? * length]
    };
    let found: Vec<Placed> = starts
        .into_iter()
        .filter_map(|start| {
            let at = refine_on_sphere(cameras, sightings, centre, length, start)?;
            let misses: Vec<f64> = sightings
                .iter()
                .map(|s| miss(&cameras[s.camera], s, at))
                .collect();
            (misses.iter().all(|&m| m <= LARGEST_MISS)).then(|| Placed {
                at,
                miss: misses.iter().sum::<f64>() / misses.len() as f64,
                views: sightings.len(),
            })
        })
        .collect();
    let (&a, &b) = match (found.first(), found.get(1)) {
        (Some(a), Some(b)) => (a, b),
        _ => return found.first().copied(),
    };
    // Each place costs how far its bone turns from the lift's (1 - cosine, up to 2) and how far
    // it lies from the point before (in bone lengths), so that it neither flips nor drifts.
    let way = hint(best.camera);
    let cost = |point: Placed| {
        let turn = way.map_or(0.0, |way| 1.0 - (point.at - centre).dot(way) / length);
        let jump = previous.map_or(0.0, |last| (point.at - last).length() / length);
        turn + jump
    };
    Some(if cost(a) <= cost(b) { a } else { b })
}

/// Moves the point `start` over the sphere of radius `length` around `centre` to where the misses
/// in pixels (weighted by score) are smallest: Gauss-Newton steps along the sphere's surface.
fn refine_on_sphere(
    cameras: &[Camera],
    sightings: &[Sighting],
    centre: Vec3,
    length: f64,
    start: Vec3,
) -> Option<Vec3> {
    let mut at = centre + (start - centre).normalized()? * length;
    for _ in 0..10 {
        let out = (at - centre).normalized()?;
        let side = if out.x.abs() < 0.9 {
            Vec3::new(1.0, 0.0, 0.0)
        } else {
            Vec3::new(0.0, 1.0, 0.0)
        };
        let across = out.cross(side).normalized()?;
        let other = out.cross(across);
        let mut normal = [[0.0; 2]; 2];
        let mut rhs = [0.0; 2];
        for s in sightings {
            let camera = &cameras[s.camera];
            let c = camera.to_camera(at);
            if c.z <= 1e-3 {
                return None;
            }
            let rows = camera.rows();
            let f = camera.focal;
            let u = camera.centre.0 + f * c.x / c.z;
            let v = camera.centre.1 + f * c.y / c.z;
            let du = (rows[0] * (1.0 / c.z) - rows[2] * (c.x / (c.z * c.z))) * f;
            let dv = (rows[1] * (1.0 / c.z) - rows[2] * (c.y / (c.z * c.z))) * f;
            for (d, e) in [(du, s.x - u), (dv, s.y - v)] {
                let g = [d.dot(across), d.dot(other)];
                for i in 0..2 {
                    for j in 0..2 {
                        normal[i][j] += s.score * g[i] * g[j];
                    }
                    rhs[i] += s.score * g[i] * e;
                }
            }
        }
        // A single view leaves the step along its line of sight free: a little damping holds it.
        let damp = 1e-6 * (normal[0][0] + normal[1][1]).max(1e-9);
        let (a, b, c) = (normal[0][0] + damp, normal[0][1], normal[1][1] + damp);
        let det = a * c - b * b;
        if det.abs() < 1e-18 {
            break;
        }
        let step = (rhs[0] * c - rhs[1] * b) / det;
        let step2 = (rhs[1] * a - rhs[0] * b) / det;
        let moved = at + across * step + other * step2;
        at = centre + (moved - centre).normalized()? * length;
        if (step * step + step2 * step2).sqrt() < 1e-7 {
            break;
        }
    }
    Some(at)
}

/// The keypoints placed from the views, with the views each one was placed from.
fn read_views(
    cameras: &[Camera],
    views: &[Option<Points>],
) -> ([Option<Placed>; POINTS], [Vec<Sighting>; POINTS]) {
    let mut placed = [None; POINTS];
    let mut used: [Vec<Sighting>; POINTS] = std::array::from_fn(|_| Vec::new());
    for j in SINGLE {
        used[j] = sightings(views, j, j, 0);
        placed[j] = place_point(cameras, &used[j]);
    }
    let choices = 1usize << views.len().saturating_sub(1);
    let cost = |placed: &Option<Placed>| match placed {
        Some(point) => point.miss - 0.01 * point.views as f64,
        None => MISSING,
    };
    for part in PARTS {
        let read = |swap: usize| -> Vec<(Option<Placed>, Option<Placed>)> {
            part.iter()
                .map(|&(left, right)| {
                    (
                        place_point(cameras, &sightings(views, left, right, swap)),
                        place_point(cameras, &sightings(views, right, left, swap)),
                    )
                })
                .collect()
        };
        let total = |found: &[(Option<Placed>, Option<Placed>)]| -> f64 {
            found.iter().map(|(l, r)| cost(l) + cost(r)).sum()
        };
        let (swap, found) = (0..choices)
            .map(|swap| (swap, read(swap)))
            .min_by(|a, b| total(&a.1).total_cmp(&total(&b.1)))
            .unwrap_or_default();
        for (&(left, right), (l, r)) in part.iter().zip(found) {
            placed[left] = l;
            placed[right] = r;
            used[left] = sightings(views, left, right, swap);
            used[right] = sightings(views, right, left, swap);
        }
    }
    (placed, used)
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

    #[test]
    fn two_close_cameras_hold_a_knee_at_its_thigh_length_on_the_side_the_lift_shows() {
        let first = Camera::at_origin((640, 480), 600.0);
        let beside = Camera {
            offset: Vec3::new(-0.6, 0.0, 0.0),
            ..first
        };
        let cameras = vec![first, beside];
        let mut body = [Vec3::new(0.0, -0.5, 6.0); POINTS];
        body[p::LEFT_SHOULDER] = Vec3::new(0.2, -0.5, 6.0);
        body[p::RIGHT_SHOULDER] = Vec3::new(-0.2, -0.5, 6.0);
        body[p::LEFT_HIP] = Vec3::new(0.1, 0.0, 6.0);
        body[p::RIGHT_HIP] = Vec3::new(-0.1, 0.0, 6.0);
        // The left leg steps towards the cameras, the right one stays under the hip.
        body[p::LEFT_KNEE] = Vec3::new(0.1, 0.36, 5.78);
        body[p::RIGHT_KNEE] = Vec3::new(-0.1, 0.42, 6.0);
        let mut views = seen(&cameras, &body);
        // Two pixels of error in one view move the free knee far along the line of sight.
        views[1].as_mut().unwrap()[p::LEFT_KNEE].x += 2.0;
        let free = triangulate(&cameras, &views)[p::LEFT_KNEE].unwrap().at;
        assert!((free - body[p::LEFT_KNEE]).length() > 0.1, "{free:?}");
        let shapes: Vec<Option<[Option<Vec3>; POINTS]>> = cameras
            .iter()
            .map(|camera| Some(body.map(|point| Some(camera.to_camera(point)))))
            .collect();
        let mut lengths = [f64::INFINITY; LIMBS.len()];
        lengths[0] = 0.42;
        lengths[1] = 0.42;
        let held = triangulate_body(&cameras, &views, &shapes, &lengths, &[None; POINTS]);
        let knee = held[p::LEFT_KNEE].unwrap().at;
        assert!(((knee - body[p::LEFT_HIP]).length() - 0.42).abs() < 1e-6);
        assert!((knee - body[p::LEFT_KNEE]).length() < 0.05, "{knee:?}");
    }
}
