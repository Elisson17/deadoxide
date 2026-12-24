//! org.joml.Quaternionf (JOML, bundled in the game's jar): the part the vehicles reach. `Math.fma(a, b, c)` is
//! `a * b + c` (see `matrix4f`).
use super::matrix3f::Matrix3f;
use super::matrix4f::{cos_from_sin, sin};
use super::vector3f::Vector3f;
use crate::java_fdlibm;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quaternionf {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

impl Default for Quaternionf {
    fn default() -> Self {
        Quaternionf::new(0.0, 0.0, 0.0, 1.0)
    }
}

/// org.joml.Math.atan2(float, float)
fn atan2(y: f32, x: f32) -> f32 {
    java_fdlibm::atan2(f64::from(y), f64::from(x)) as f32
}

/// org.joml.Math.safeAsin(float)
fn safe_asin(r: f32) -> f32 {
    if r <= -1.0 {
        -std::f32::consts::FRAC_PI_2
    } else if r >= 1.0 {
        std::f32::consts::FRAC_PI_2
    } else {
        java_fdlibm::asin(f64::from(r)) as f32
    }
}

/// org.joml.Math.invsqrt(float)
fn invsqrt(r: f32) -> f32 {
    1.0 / java_fdlibm::sqrt(f64::from(r)) as f32
}

fn sqrt(r: f32) -> f32 {
    java_fdlibm::sqrt(f64::from(r)) as f32
}

impl Quaternionf {
    pub fn new(x: f32, y: f32, z: f32, w: f32) -> Self {
        Quaternionf { x, y, z, w }
    }
    pub fn to_array(self) -> [f32; 4] {
        [self.x, self.y, self.z, self.w]
    }
    pub fn from_array([x, y, z, w]: [f32; 4]) -> Self {
        Quaternionf { x, y, z, w }
    }
    /// org.joml.Quaternionf.setAngleAxis(float, float, float, float)
    pub fn set_angle_axis(&mut self, angle: f32, x: f32, y: f32, z: f32) {
        let s = sin(angle * 0.5);
        self.x = x * s;
        self.y = y * s;
        self.z = z * s;
        self.w = cos_from_sin(s, angle * 0.5);
    }
    /// org.joml.Quaternionf.rotationXYZ
    pub fn rotation_xyz(angle_x: f32, angle_y: f32, angle_z: f32) -> Self {
        let sx = sin(angle_x * 0.5);
        let cx = cos_from_sin(sx, angle_x * 0.5);
        let sy = sin(angle_y * 0.5);
        let cy = cos_from_sin(sy, angle_y * 0.5);
        let sz = sin(angle_z * 0.5);
        let cz = cos_from_sin(sz, angle_z * 0.5);
        let (cycz, sysz, sycz, cysz) = (cy * cz, sy * sz, sy * cz, cy * sz);
        Quaternionf {
            w: cx * cycz - sx * sysz,
            x: sx * cycz + cx * sysz,
            y: cx * sycz - sx * cysz,
            z: cx * cysz + sx * sycz,
        }
    }
    /// org.joml.Quaternionf.getEulerAnglesXYZ
    pub fn get_euler_angles_xyz(&self) -> Vector3f {
        let Quaternionf { x, y, z, w } = *self;
        Vector3f::new(
            atan2(2.0 * (x * w - y * z), 1.0 - 2.0 * (x * x + y * y)),
            safe_asin(2.0 * (x * z + y * w)),
            atan2(2.0 * (z * w - x * y), 1.0 - 2.0 * (y * y + z * z)),
        )
    }
    /// org.joml.Quaternionf.mul(Quaternionfc)
    pub fn mul(&self, q: &Quaternionf) -> Quaternionf {
        let Quaternionf { x, y, z, w } = *self;
        Quaternionf {
            x: w * q.x + (x * q.w + (y * q.z + -z * q.y)),
            y: w * q.y + (-x * q.z + (y * q.w + z * q.x)),
            z: w * q.z + (x * q.y + (-y * q.x + z * q.w)),
            w: w * q.w + (-x * q.x + (-y * q.y + -z * q.z)),
        }
    }
    /// org.joml.Quaternionf.setFromUnnormalized(Matrix3fc), what Matrix3f.getUnnormalizedRotation gives.
    pub fn from_unnormalized(m: &Matrix3f) -> Quaternionf {
        let mut n = m.0;
        for c in &mut n {
            let len = invsqrt(c[0] * c[0] + c[1] * c[1] + c[2] * c[2]);
            for v in c {
                *v *= len;
            }
        }
        // setFromNormalized
        let [[m00, m01, m02], [m10, m11, m12], [m20, m21, m22]] = n;
        let tr = m00 + m11 + m22;
        if tr >= 0.0 {
            let mut t = sqrt(tr + 1.0);
            let w = t * 0.5;
            t = 0.5 / t;
            Quaternionf::new((m12 - m21) * t, (m20 - m02) * t, (m01 - m10) * t, w)
        } else if m00 >= m11 && m00 >= m22 {
            let mut t = sqrt(m00 - (m11 + m22) + 1.0);
            let x = t * 0.5;
            t = 0.5 / t;
            Quaternionf::new(x, (m10 + m01) * t, (m02 + m20) * t, (m12 - m21) * t)
        } else if m11 > m22 {
            let mut t = sqrt(m11 - (m22 + m00) + 1.0);
            let y = t * 0.5;
            t = 0.5 / t;
            Quaternionf::new((m10 + m01) * t, y, (m21 + m12) * t, (m20 - m02) * t)
        } else {
            let mut t = sqrt(m22 - (m00 + m11) + 1.0);
            let z = t * 0.5;
            t = 0.5 / t;
            Quaternionf::new((m02 + m20) * t, (m21 + m12) * t, z, (m01 - m10) * t)
        }
    }
}
