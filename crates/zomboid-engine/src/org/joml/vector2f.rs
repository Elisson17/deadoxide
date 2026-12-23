//! org.joml.Vector2f (JOML, bundled in the game's jar; not decompiled): the two fields and the setters the vehicle
//! scripts use.

/// org.joml.Vector2f
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vector2f {
    pub x: f32,
    pub y: f32,
}

impl Vector2f {
    /// org.joml.Vector2f.<init>(float, float)
    pub fn new(x: f32, y: f32) -> Vector2f {
        Vector2f { x, y }
    }

    /// org.joml.Vector2f.mul(float): each component times the scalar.
    pub fn mul(&mut self, scalar: f32) {
        self.x *= scalar;
        self.y *= scalar;
    }

    /// org.joml.Vector2f.normalize(): `invLength = 1.0F / (float) Math.sqrt(x*x + y*y); x *= invLength; y *= invLength`.
    pub fn normalize(&mut self) {
        let inv_length = 1.0f32 / f64::from(self.x * self.x + self.y * self.y).sqrt() as f32;
        self.x *= inv_length;
        self.y *= inv_length;
    }

    /// org.joml.Vector2f.add(Vector2fc)
    pub fn add(&mut self, other: Vector2f) {
        self.x += other.x;
        self.y += other.y;
    }

    /// org.joml.Vector2f.length(): `(float) Math.sqrt(x*x + y*y)`.
    pub fn length(&self) -> f32 {
        f64::from(self.x * self.x + self.y * self.y).sqrt() as f32
    }
}
