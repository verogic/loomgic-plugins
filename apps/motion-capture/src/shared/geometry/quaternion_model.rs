use std::ops::Mul;

use super::vector_model::Vec3;

/// A rotation, as a unit quaternion.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quat {
    pub w: f64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Default for Quat {
    fn default() -> Quat {
        Quat::IDENTITY
    }
}

impl Quat {
    /// No rotation.
    pub const IDENTITY: Quat = Quat {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    /// The rotation whose matrix has the columns `x`, `y` and `z` (an orthonormal, right-handed
    /// frame).
    pub fn from_columns(x: Vec3, y: Vec3, z: Vec3) -> Quat {
        let (m00, m11, m22) = (x.x, y.y, z.z);
        let trace = m00 + m11 + m22;
        let q = if trace > 0.0 {
            let s = (trace + 1.0).sqrt() * 2.0;
            Quat {
                w: 0.25 * s,
                x: (y.z - z.y) / s,
                y: (z.x - x.z) / s,
                z: (x.y - y.x) / s,
            }
        } else if m00 > m11 && m00 > m22 {
            let s = (1.0 + m00 - m11 - m22).sqrt() * 2.0;
            Quat {
                w: (y.z - z.y) / s,
                x: 0.25 * s,
                y: (y.x + x.y) / s,
                z: (z.x + x.z) / s,
            }
        } else if m11 > m22 {
            let s = (1.0 + m11 - m00 - m22).sqrt() * 2.0;
            Quat {
                w: (z.x - x.z) / s,
                x: (y.x + x.y) / s,
                y: 0.25 * s,
                z: (z.y + y.z) / s,
            }
        } else {
            let s = (1.0 + m22 - m00 - m11).sqrt() * 2.0;
            Quat {
                w: (x.y - y.x) / s,
                x: (z.x + x.z) / s,
                y: (z.y + y.z) / s,
                z: 0.25 * s,
            }
        };
        q.normalized()
    }

    /// The rotation that turns the frame (`primary`, `secondary`) of the rest pose into the frame
    /// (`primary_now`, `secondary_now`): the primary axes match exactly and the secondary ones as
    /// closely as they can. A secondary hint along the primary axis falls back to `fallback`.
    pub fn between_frames(
        primary: Vec3,
        secondary: Vec3,
        primary_now: Vec3,
        secondary_now: Vec3,
        fallback: Vec3,
    ) -> Quat {
        let rest = frame(primary, secondary, fallback);
        let now = frame(primary_now, secondary_now, fallback);
        match (rest, now) {
            (Some(rest), Some(now)) => now * rest.conjugate(),
            _ => Quat::IDENTITY,
        }
    }

    /// The rotation of `angle` radians about the unit vector `axis` (right-handed).
    pub fn from_axis_angle(axis: Vec3, angle: f64) -> Quat {
        let (sin, cos) = (angle / 2.0).sin_cos();
        Quat {
            w: cos,
            x: axis.x * sin,
            y: axis.y * sin,
            z: axis.z * sin,
        }
    }

    /// The rotation split into a swing and a twist about the unit vector `axis`, so that
    /// `swing * twist` is the rotation: the twist turns about `axis` only, and the swing turns
    /// about a line at right angles to it.
    ///
    /// # Returns
    ///
    /// `(swing, twist_angle)`, the angle in radians from -π to π.
    pub fn swing_twist(self, axis: Vec3) -> (Quat, f64) {
        let q = if self.w < 0.0 { self * -1.0 } else { self };
        let along = Vec3::new(q.x, q.y, q.z).dot(axis);
        let twist_angle = if along.abs() < 1e-12 && q.w.abs() < 1e-12 {
            0.0
        } else {
            2.0 * along.atan2(q.w)
        };
        let twist_angle = if twist_angle > std::f64::consts::PI {
            twist_angle - std::f64::consts::TAU
        } else {
            twist_angle
        };
        let twist = Quat::from_axis_angle(axis, twist_angle);
        ((q * twist.conjugate()).normalized(), twist_angle)
    }

    /// The angle of the rotation in radians (0 to π) and its unit axis (any axis for no rotation).
    pub fn angle_axis(self) -> (f64, Vec3) {
        let q = if self.w < 0.0 { self * -1.0 } else { self };
        let v = Vec3::new(q.x, q.y, q.z);
        let angle = 2.0 * v.length().atan2(q.w);
        (angle, v.normalized().unwrap_or(Vec3::new(1.0, 0.0, 0.0)))
    }

    /// The inverse rotation.
    pub fn conjugate(self) -> Quat {
        Quat {
            w: self.w,
            x: -self.x,
            y: -self.y,
            z: -self.z,
        }
    }

    /// The same rotation with length 1.
    pub fn normalized(self) -> Quat {
        let length = (self.w * self.w + self.x * self.x + self.y * self.y + self.z * self.z).sqrt();
        if length < 1e-12 {
            return Quat::IDENTITY;
        }
        Quat {
            w: self.w / length,
            x: self.x / length,
            y: self.y / length,
            z: self.z / length,
        }
    }

    /// `v` turned by this rotation.
    pub fn rotate(self, v: Vec3) -> Vec3 {
        let u = Vec3::new(self.x, self.y, self.z);
        let t = u.cross(v) * 2.0;
        v + t * self.w + u.cross(t)
    }

    /// The rotation at `share` of the way from `self` to `other`, along the shortest arc.
    pub fn slerp(self, other: Quat, share: f64) -> Quat {
        let mut dot = self.w * other.w + self.x * other.x + self.y * other.y + self.z * other.z;
        let other = if dot < 0.0 {
            dot = -dot;
            Quat {
                w: -other.w,
                x: -other.x,
                y: -other.y,
                z: -other.z,
            }
        } else {
            other
        };
        let (a, b) = if dot > 0.9995 {
            (1.0 - share, share)
        } else {
            let angle = dot.acos();
            let sin = angle.sin();
            (
                ((1.0 - share) * angle).sin() / sin,
                (share * angle).sin() / sin,
            )
        };
        Quat {
            w: a * self.w + b * other.w,
            x: a * self.x + b * other.x,
            y: a * self.y + b * other.y,
            z: a * self.z + b * other.z,
        }
        .normalized()
    }

    /// The same rotation as Euler angles in degrees for the BVH order `Zrotation Xrotation
    /// Yrotation` (the matrix is `Rz * Rx * Ry`): `(z, x, y)`.
    pub fn to_euler_zxy(self) -> (f64, f64, f64) {
        let c0 = self.rotate(Vec3::new(1.0, 0.0, 0.0));
        let c1 = self.rotate(Vec3::new(0.0, 1.0, 0.0));
        let c2 = self.rotate(Vec3::new(0.0, 0.0, 1.0));
        // R = Rz Rx Ry: R[2][1] = sin(x), R[2][0] = -cos(x) sin(y), R[2][2] = cos(x) cos(y),
        // R[0][1] = -sin(z) cos(x), R[1][1] = cos(z) cos(x).
        let x = c1.z.clamp(-1.0, 1.0).asin();
        let (z, y) = if c1.z.abs() < 0.999_999 {
            ((-c1.x).atan2(c1.y), (-c0.z).atan2(c2.z))
        } else {
            (c0.y.atan2(c0.x), 0.0)
        };
        (z.to_degrees(), x.to_degrees(), y.to_degrees())
    }
}

/// The rotation from the standard axes to the orthonormal frame whose first axis is `primary`,
/// second axis is `secondary` made perpendicular to it, and third axis their cross product.
fn frame(primary: Vec3, secondary: Vec3, fallback: Vec3) -> Option<Quat> {
    let p = primary.normalized()?;
    let s = secondary
        .without(p)
        .normalized()
        .or_else(|| fallback.without(p).normalized())
        .or_else(|| Vec3::new(0.0, 0.0, 1.0).without(p).normalized())
        .or_else(|| Vec3::new(1.0, 0.0, 0.0).without(p).normalized())?;
    let t = p.cross(s);
    Some(Quat::from_columns(p, s, t))
}

impl Mul for Quat {
    type Output = Quat;
    fn mul(self, o: Quat) -> Quat {
        Quat {
            w: self.w * o.w - self.x * o.x - self.y * o.y - self.z * o.z,
            x: self.w * o.x + self.x * o.w + self.y * o.z - self.z * o.y,
            y: self.w * o.y - self.x * o.z + self.y * o.w + self.z * o.x,
            z: self.w * o.z + self.x * o.y - self.y * o.x + self.z * o.w,
        }
    }
}

impl Mul<f64> for Quat {
    type Output = Quat;
    fn mul(self, factor: f64) -> Quat {
        Quat {
            w: self.w * factor,
            x: self.x * factor,
            y: self.y * factor,
            z: self.z * factor,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-9
    }

    #[test]
    fn a_frame_rotation_maps_the_rest_axes_onto_the_new_ones() {
        let q = Quat::between_frames(
            Vec3::new(0.0, -1.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.3),
            Vec3::new(0.0, 0.0, 1.0),
        );
        assert!(close(
            q.rotate(Vec3::new(0.0, -1.0, 0.0)),
            Vec3::new(1.0, 0.0, 0.0)
        ));
        let s = q.rotate(Vec3::new(0.0, 0.0, 1.0));
        assert!(close(s, Vec3::new(0.0, 1.0, 0.3).normalized().unwrap()));
    }

    #[test]
    fn swing_and_twist_rebuild_the_rotation() {
        let axis = Vec3::new(0.0, -1.0, 0.0);
        let twist = Quat::from_axis_angle(axis, 0.7);
        let swing = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), 0.4);
        let (found_swing, angle) = (swing * twist).swing_twist(axis);
        assert!((angle - 0.7).abs() < 1e-9, "{angle}");
        let probe = Vec3::new(0.3, 0.2, -0.5);
        assert!(close(found_swing.rotate(probe), swing.rotate(probe)));
        let (swing_angle, swing_axis) = found_swing.angle_axis();
        assert!((swing_angle - 0.4).abs() < 1e-9);
        assert!(close(swing_axis, Vec3::new(1.0, 0.0, 0.0)));
    }

    #[test]
    fn euler_angles_rebuild_the_same_rotation() {
        let q = Quat::between_frames(
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(0.3, 0.8, 0.2),
            Vec3::new(0.1, -0.2, 0.9),
            Vec3::new(0.0, 0.0, 1.0),
        );
        let (z, x, y) = q.to_euler_zxy();
        let axis = |v: Vec3, degrees: f64| {
            let half = degrees.to_radians() / 2.0;
            Quat {
                w: half.cos(),
                x: v.x * half.sin(),
                y: v.y * half.sin(),
                z: v.z * half.sin(),
            }
        };
        let rebuilt = axis(Vec3::new(0.0, 0.0, 1.0), z)
            * axis(Vec3::new(1.0, 0.0, 0.0), x)
            * axis(Vec3::new(0.0, 1.0, 0.0), y);
        let probe = Vec3::new(0.2, 0.5, -0.7);
        assert!(close(rebuilt.rotate(probe), q.rotate(probe)));
    }
}
