use crate::shared::geometry::{Quat, Vec3};
use crate::shared::linear_algebra::{solve_dense, solve_linear};

use super::camera_model::Camera;

/// Pixels of miss at which a view counts half (misses beyond are mostly a wrong reading).
const SOFT_MISS: f64 = 10.0;

/// How many steps the adjustment takes at most.
const STEPS: usize = 30;

/// The free settings of one camera: a small turn (3), a shift (3) and the log of the focal length.
const FREE: usize = 7;

/// One point seen by several cameras: where it is, and each view of it (the camera, the pixel and
/// how sure the pose model was).
#[derive(Debug, Clone)]
pub struct Track3 {
    pub at: Vec3,
    pub seen: Vec<(usize, f64, f64, f64)>,
}

/// The camera with its turn changed by the small rotation `params[0..3]`, its shift by
/// `params[3..6]` and its focal length by the factor `exp(params[6])`.
pub fn moved(camera: &Camera, params: &[f64]) -> Camera {
    let spin = Vec3::new(params[0], params[1], params[2]);
    let turn = match spin.normalized() {
        Some(axis) => Quat::from_axis_angle(axis, spin.length()) * camera.rotation,
        None => camera.rotation,
    };
    Camera {
        rotation: turn.normalized(),
        offset: camera.offset + Vec3::new(params[3], params[4], params[5]),
        focal: camera.focal * params[6].exp(),
        centre: camera.centre,
    }
}

/// The miss in pixels of one view, or `None` behind the camera.
fn residual(camera: &Camera, at: Vec3, x: f64, y: f64) -> Option<[f64; 2]> {
    camera.project(at).map(|(u, v, _)| [u - x, v - y])
}

/// The weighted squared misses of every view.
fn cost(cameras: &[Camera], tracks: &[Track3], weights: &[Vec<f64>]) -> f64 {
    tracks
        .iter()
        .zip(weights)
        .flat_map(|(track, weights)| {
            track.seen.iter().zip(weights).map(|(&(k, x, y, _), w)| {
                residual(&cameras[k], track.at, x, y).map_or(1e6, |[a, b]| w * (a * a + b * b))
            })
        })
        .sum()
}

/// Moves the cameras and the points together to where the views miss least (a bundle
/// adjustment: the Levenberg-Marquardt method, with each point solved out of the camera system by
/// the Schur complement). Views that miss by much count less. The first camera keeps its place
/// and only its focal length moves; the size of the world is left free (it is set afterwards).
///
/// # Parameters
///
/// - `cameras`: the cameras, moved in place.
/// - `tracks`: the points and their views, moved in place.
pub fn adjust_bundle(cameras: &mut [Camera], tracks: &mut [Track3]) {
    let size = cameras.len() * FREE;
    let mut damping = 1e-3;
    for _ in 0..STEPS {
        let weights: Vec<Vec<f64>> = tracks
            .iter()
            .map(|track| {
                track
                    .seen
                    .iter()
                    .map(|&(k, x, y, score)| {
                        let miss = residual(&cameras[k], track.at, x, y)
                            .map_or(1e3, |[a, b]| (a * a + b * b).sqrt());
                        score / (1.0 + (miss / SOFT_MISS).powi(2))
                    })
                    .collect()
            })
            .collect();
        let before = cost(cameras, tracks, &weights);
        // The blocks of the normal equations: each camera's own, each point's own, and the links.
        let mut cams = vec![vec![0.0; size]; size];
        let mut cam_rhs = vec![0.0; size];
        let mut points = Vec::with_capacity(tracks.len());
        for (track, weights) in tracks.iter().zip(&weights) {
            let mut own = [[0.0; 3]; 3];
            let mut own_rhs = [0.0; 3];
            let mut links: Vec<(usize, [[f64; 3]; FREE])> = Vec::new();
            for (&(k, x, y, _), &w) in track.seen.iter().zip(weights) {
                let camera = &cameras[k];
                let Some(r) = residual(camera, track.at, x, y) else {
                    continue;
                };
                let mut jc = [[0.0; FREE]; 2];
                for i in 0..FREE {
                    if k == 0 && i < 6 {
                        continue;
                    }
                    let mut params = [0.0; FREE];
                    params[i] = 1e-6;
                    if let Some(ahead) = residual(&moved(camera, &params), track.at, x, y) {
                        jc[0][i] = (ahead[0] - r[0]) / 1e-6;
                        jc[1][i] = (ahead[1] - r[1]) / 1e-6;
                    }
                }
                let c = camera.to_camera(track.at);
                let rows = camera.rows();
                let f = camera.focal;
                let du = (rows[0] * (1.0 / c.z) - rows[2] * (c.x / (c.z * c.z))) * f;
                let dv = (rows[1] * (1.0 / c.z) - rows[2] * (c.y / (c.z * c.z))) * f;
                let jp = [[du.x, du.y, du.z], [dv.x, dv.y, dv.z]];
                let mut link = [[0.0; 3]; FREE];
                for row in 0..2 {
                    for i in 0..FREE {
                        for j in 0..FREE {
                            cams[k * FREE + i][k * FREE + j] += w * jc[row][i] * jc[row][j];
                        }
                        cam_rhs[k * FREE + i] -= w * jc[row][i] * r[row];
                        for j in 0..3 {
                            link[i][j] += w * jc[row][i] * jp[row][j];
                        }
                    }
                    for i in 0..3 {
                        for j in 0..3 {
                            own[i][j] += w * jp[row][i] * jp[row][j];
                        }
                        own_rhs[i] -= w * jp[row][i] * r[row];
                    }
                }
                links.push((k, link));
            }
            points.push((own, own_rhs, links));
        }
        let mut improved = false;
        for _ in 0..6 {
            let mut reduced = cams.clone();
            let mut reduced_rhs = cam_rhs.clone();
            for (i, row) in reduced.iter_mut().enumerate() {
                row[i] = row[i] * (1.0 + damping) + 1e-9;
            }
            let mut solved_points = Vec::with_capacity(points.len());
            for (own, own_rhs, links) in &points {
                let mut own = *own;
                for (i, row) in own.iter_mut().enumerate() {
                    row[i] = row[i] * (1.0 + damping) + 1e-9;
                }
                // own⁻¹ · own_rhs and own⁻¹ · linkᵀ for each linked camera.
                let Some(inv_rhs) = solve_linear(own, *own_rhs) else {
                    solved_points.push(None);
                    continue;
                };
                let mut inv_links = Vec::with_capacity(links.len());
                for (k, link) in links {
                    let mut columns = [[0.0; 3]; FREE];
                    for i in 0..FREE {
                        columns[i] = solve_linear(own, link[i]).unwrap_or([0.0; 3]);
                    }
                    inv_links.push((*k, columns));
                }
                for (k, link) in links {
                    for i in 0..FREE {
                        let dot: f64 = (0..3).map(|j| link[i][j] * inv_rhs[j]).sum();
                        reduced_rhs[k * FREE + i] -= dot;
                    }
                    for (k2, columns) in &inv_links {
                        for i in 0..FREE {
                            for j in 0..FREE {
                                let dot: f64 = (0..3).map(|m| link[i][m] * columns[j][m]).sum();
                                reduced[k * FREE + i][k2 * FREE + j] -= dot;
                            }
                        }
                    }
                }
                solved_points.push(Some((inv_rhs, inv_links)));
            }
            for i in 0..6 {
                for row in reduced.iter_mut() {
                    row[i] = 0.0;
                }
                reduced[i] = vec![0.0; size];
                reduced[i][i] = 1.0;
                reduced_rhs[i] = 0.0;
            }
            let Some(step) = solve_dense(reduced, reduced_rhs) else {
                damping *= 10.0;
                continue;
            };
            let next_cameras: Vec<Camera> = cameras
                .iter()
                .enumerate()
                .map(|(k, camera)| moved(camera, &step[k * FREE..(k + 1) * FREE]))
                .collect();
            let next_tracks: Vec<Track3> = tracks
                .iter()
                .zip(&solved_points)
                .map(|(track, solved)| {
                    let Some((inv_rhs, inv_links)) = solved else {
                        return track.clone();
                    };
                    let mut shift = *inv_rhs;
                    for (k, columns) in inv_links {
                        for i in 0..FREE {
                            for (j, value) in shift.iter_mut().enumerate() {
                                *value -= columns[i][j] * step[k * FREE + i];
                            }
                        }
                    }
                    Track3 {
                        at: track.at + Vec3::new(shift[0], shift[1], shift[2]),
                        seen: track.seen.clone(),
                    }
                })
                .collect();
            if cost(&next_cameras, &next_tracks, &weights) < before {
                cameras.copy_from_slice(&next_cameras);
                tracks.clone_from_slice(&next_tracks);
                damping = (damping / 3.0).max(1e-8);
                improved = true;
                break;
            }
            damping *= 10.0;
        }
        if !improved {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cameras_and_points_moved_off_are_brought_back_together() {
        let first = Camera::at_origin((640, 480), 500.0);
        let second = Camera {
            rotation: Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), -1.0),
            offset: Vec3::new(0.2, 0.0, 3.0),
            focal: 450.0,
            ..first
        };
        let truth = [first, second];
        let mut tracks: Vec<Track3> = (0..300)
            .map(|i| {
                let i = f64::from(i);
                let at = Vec3::new(
                    (i * 0.37).sin() * 0.6,
                    (i * 0.53).cos() * 0.8,
                    3.0 + (i * 0.71).sin() * 0.4,
                );
                let seen = truth
                    .iter()
                    .enumerate()
                    .map(|(k, camera)| {
                        let (x, y, _) = camera.project(at).unwrap();
                        (k, x, y, 0.9)
                    })
                    .collect();
                Track3 {
                    at: at + Vec3::new(0.03, -0.02, 0.05),
                    seen,
                }
            })
            .collect();
        let mut cameras = [
            Camera {
                focal: 520.0,
                ..first
            },
            moved(&second, &[0.03, -0.02, 0.02, 0.05, 0.0, -0.05, 0.04]),
        ];
        adjust_bundle(&mut cameras, &mut tracks);
        let misses: f64 = tracks
            .iter()
            .flat_map(|track| {
                track.seen.iter().map(|&(k, x, y, _)| {
                    let [a, b] = residual(&cameras[k], track.at, x, y).unwrap();
                    (a * a + b * b).sqrt()
                })
            })
            .sum::<f64>()
            / 600.0;
        assert!(misses < 0.05, "{misses} px");
        assert!(
            (cameras[0].focal - 500.0).abs() < 2.0,
            "{}",
            cameras[0].focal
        );
    }
}
