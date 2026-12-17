use crate::shared::geometry::{Quat, Vec3};

/// One still camera: where it stands and points, and how it makes a picture.
///
/// A point `p` of the world (the frame of the first camera: x to the right, y down, z away, in
/// metres) is `rotation.rotate(p) + offset` in the frame of this camera, and is seen at pixel
/// `centre + focal · (x / z, y / z)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    /// The turn from the world frame into the frame of this camera.
    pub rotation: Quat,
    /// The world origin in the frame of this camera, in metres.
    pub offset: Vec3,
    /// The focal length in pixels.
    pub focal: f64,
    /// The pixel the camera looks straight through (the middle of the picture).
    pub centre: (f64, f64),
}

impl Camera {
    /// The first camera of a picture `size` pixels big, focal length `focal`: the world frame.
    pub fn at_origin(size: (u32, u32), focal: f64) -> Camera {
        Camera {
            rotation: Quat::IDENTITY,
            offset: Vec3::default(),
            focal,
            centre: (f64::from(size.0) / 2.0, f64::from(size.1) / 2.0),
        }
    }

    /// The world point `p` in the frame of this camera.
    pub fn to_camera(self, p: Vec3) -> Vec3 {
        self.rotation.rotate(p) + self.offset
    }

    /// The pixel where the world point `p` is seen, with its depth; `None` behind the camera.
    pub fn project(&self, p: Vec3) -> Option<(f64, f64, f64)> {
        let c = self.to_camera(p);
        (c.z > 1e-3).then(|| {
            (
                self.centre.0 + self.focal * c.x / c.z,
                self.centre.1 + self.focal * c.y / c.z,
                c.z,
            )
        })
    }

    /// Where the camera stands, in the world frame.
    pub fn position(&self) -> Vec3 {
        -self.rotation.conjugate().rotate(self.offset)
    }

    /// The rows of the rotation matrix (world to camera).
    pub fn rows(&self) -> [Vec3; 3] {
        let x = self.rotation.rotate(Vec3::new(1.0, 0.0, 0.0));
        let y = self.rotation.rotate(Vec3::new(0.0, 1.0, 0.0));
        let z = self.rotation.rotate(Vec3::new(0.0, 0.0, 1.0));
        [
            Vec3::new(x.x, y.x, z.x),
            Vec3::new(x.y, y.y, z.y),
            Vec3::new(x.z, y.z, z.z),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_camera_turned_to_face_the_first_one_sees_a_point_between_them() {
        let first = Camera::at_origin((640, 480), 500.0);
        assert_eq!(
            first.project(Vec3::new(0.0, 0.0, 2.0)),
            Some((320.0, 240.0, 2.0))
        );
        let turn = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), std::f64::consts::PI);
        let facing = Camera {
            rotation: turn,
            offset: Vec3::new(0.0, 0.0, 4.0),
            ..first
        };
        let position = facing.position();
        assert!((position - Vec3::new(0.0, 0.0, 4.0)).length() < 1e-9);
        let (u, _, z) = facing.project(Vec3::new(0.5, 0.0, 2.0)).unwrap();
        assert!((z - 2.0).abs() < 1e-9 && (u - (320.0 - 125.0)).abs() < 1e-9);
        assert!(facing.project(Vec3::new(0.0, 0.0, 5.0)).is_none());
    }
}
