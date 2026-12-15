//! 3D math, rotation/angle interpolation, AABB wireframe & quad geometry,
//! ballistic trajectory solver, and Horizon NDC -> GUI screen projection utilities.

use std::f64::consts::PI;

/// 12 edge index pairs connecting the 8 corners of an AABB.
pub const BOX_EDGES: [(usize, usize); 12] = [
    (0, 1), (1, 2), (2, 3), (3, 0),
    (4, 5), (5, 6), (6, 7), (7, 4),
    (0, 4), (1, 5), (2, 6), (3, 7),
];

/// 6 quad face index quads for solid/translucent 3D box fills (Chams / block ESP).
pub const BOX_FACES: [[usize; 4]; 6] = [
    [0, 1, 2, 3], // bottom (-Y)
    [4, 7, 6, 5], // top (+Y)
    [0, 4, 5, 1], // north (-Z)
    [2, 6, 7, 3], // south (+Z)
    [0, 3, 7, 4], // west (-X)
    [1, 5, 6, 2], // east (+X)
];

/// Double-precision 3D vector.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec3d {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3d {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0, z: 0.0 };

    #[inline]
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    #[inline]
    pub const fn from_arr(a: [f64; 3]) -> Self {
        Self { x: a[0], y: a[1], z: a[2] }
    }

    #[inline]
    pub const fn to_arr(self) -> [f64; 3] {
        [self.x, self.y, self.z]
    }

    #[inline]
    pub fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }

    #[inline]
    pub fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }

    #[inline]
    pub fn scale(self, factor: f64) -> Self {
        Self::new(self.x * factor, self.y * factor, self.z * factor)
    }

    #[inline]
    pub fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    #[inline]
    pub fn length_squared(self) -> f64 {
        self.dot(self)
    }

    #[inline]
    pub fn length(self) -> f64 {
        self.length_squared().sqrt()
    }

    #[inline]
    pub fn distance_to(self, other: Self) -> f64 {
        self.sub(other).length()
    }

    #[inline]
    pub fn horizontal_distance_to(self, other: Self) -> f64 {
        let dx = self.x - other.x;
        let dz = self.z - other.z;
        (dx * dx + dz * dz).sqrt()
    }

    #[inline]
    pub fn normalized(self) -> Self {
        let len = self.length();
        if len <= 1e-9 {
            Self::ZERO
        } else {
            self.scale(1.0 / len)
        }
    }

    #[inline]
    pub fn lerp(self, other: Self, t: f64) -> Self {
        let clamped = t.clamp(0.0, 1.0);
        Self::new(
            self.x + (other.x - self.x) * clamped,
            self.y + (other.y - self.y) * clamped,
            self.z + (other.z - self.z) * clamped,
        )
    }

    /// Computes normalized horizontal movement vector `(vx, vz)` from Minecraft/Horizon `yaw_deg`
    /// and W/A/S/D `forward` (+W / -S) and `strafe` (+A / -D) inputs.
    pub fn movement_vector(yaw_deg: f32, forward: f64, strafe: f64, speed: f64) -> (f64, f64) {
        if forward.abs() < 1e-6 && strafe.abs() < 1e-6 {
            return (0.0, 0.0);
        }
        let mut yaw = yaw_deg as f64;
        if forward < -1e-6 {
            yaw += 180.0;
        }
        let turn = if forward.abs() > 1e-6 {
            45.0 * forward.signum()
        } else {
            90.0
        };
        if strafe > 1e-6 {
            yaw -= turn;
        } else if strafe < -1e-6 {
            yaw += turn;
        }
        let rad = (yaw + 90.0) * (PI / 180.0);
        (speed * rad.cos(), speed * rad.sin())
    }

    /// Unit forward vector from Minecraft/Horizon `(yaw_deg, pitch_deg)`.
    pub fn forward_from_angles(yaw_deg: f32, pitch_deg: f32) -> Self {
        let yaw_rad = (yaw_deg as f64) * (PI / 180.0);
        let pitch_rad = (pitch_deg as f64) * (PI / 180.0);
        let cp = pitch_rad.cos();
        Self::new(-yaw_rad.sin() * cp, -pitch_rad.sin(), yaw_rad.cos() * cp).normalized()
    }

    /// Computes `(yaw_deg, pitch_deg)` looking from `eye` toward `target`.
    pub fn look_angles_to(eye: Self, target: Self) -> (f32, f32) {
        let dx = target.x - eye.x;
        let dy = target.y - eye.y;
        let dz = target.z - eye.z;
        let horiz = (dx * dx + dz * dz).sqrt();
        let yaw = (dz.atan2(dx) * (180.0 / PI) - 90.0) as f32;
        let pitch = (-(dy.atan2(horiz) * (180.0 / PI))).clamp(-90.0, 90.0) as f32;
        (wrap_degrees(yaw), pitch)
    }
}

/// Wraps an angle in degrees into `[-180.0, 180.0)`.
#[inline]
pub fn wrap_degrees(mut deg: f32) -> f32 {
    deg %= 360.0;
    if deg >= 180.0 {
        deg -= 360.0;
    }
    if deg < -180.0 {
        deg += 360.0;
    }
    deg
}

/// Shortest signed angular delta from `from` to `to` in degrees (`[-180.0, 180.0)`).
#[inline]
pub fn angle_diff(from: f32, to: f32) -> f32 {
    wrap_degrees(to - from)
}

/// Smoothly interpolates an angle in degrees by `factor` in `[0.0, 1.0]`.
#[inline]
pub fn lerp_angle(from: f32, to: f32, factor: f32) -> f32 {
    wrap_degrees(from + angle_diff(from, to) * factor.clamp(0.0, 1.0))
}

/// Combined angular distance (degrees) between current camera angles and target angles.
#[inline]
pub fn fov_angle_to(cam_yaw: f32, cam_pitch: f32, target_yaw: f32, target_pitch: f32) -> f32 {
    let dy = angle_diff(cam_yaw, target_yaw);
    let dp = target_pitch - cam_pitch;
    (dy * dy + dp * dp).sqrt()
}

/// Ballistic aim solver for bow/crossbow: leads moving target and compensates gravity.
/// `projectile_speed` is blocks/tick (full bow ~3.0), `gravity` is blocks/tick^2 (~0.05).
pub fn lead_projectile(
    eye: Vec3d,
    target_pos: Vec3d,
    target_vel: Vec3d,
    projectile_speed: f64,
    gravity: f64,
) -> (f32, f32) {
    let speed = projectile_speed.max(0.5);
    let dist = eye.distance_to(target_pos);
    let flight_ticks = (dist / speed).clamp(0.0, 60.0);
    let predicted = Vec3d::new(
        target_pos.x + target_vel.x * flight_ticks,
        target_pos.y + target_vel.y * flight_ticks + 0.5 * gravity * flight_ticks * flight_ticks,
        target_pos.z + target_vel.z * flight_ticks,
    );
    Vec3d::look_angles_to(eye, predicted)
}

/// Converts Horizon `ClientHost::project` NDC `[nx, ny, rev_z]` into 2D GUI pixel coordinates.
/// Returns `None` when the point is behind the camera (`rev_z <= 0.0`) or non-finite.
#[inline]
pub fn ndc_to_screen(ndc: [f32; 3], screen_w: f32, screen_h: f32) -> Option<[f32; 2]> {
    let [nx, ny, nz] = ndc;
    if !nx.is_finite() || !ny.is_finite() || !nz.is_finite() || nz <= 0.0 {
        return None;
    }
    let sx = (nx + 1.0) * 0.5 * screen_w;
    let sy = (1.0 - ny) * 0.5 * screen_h;
    Some([sx, sy])
}

/// Returns the 8 corner world positions of an AABB `[[min_x, min_y, min_z], [max_x, max_y, max_z]]`.
#[inline]
pub fn aabb_corners(bounds: [[f64; 3]; 2]) -> [[f64; 3]; 8] {
    let min_x = bounds[0][0].min(bounds[1][0]);
    let min_y = bounds[0][1].min(bounds[1][1]);
    let min_z = bounds[0][2].min(bounds[1][2]);
    let max_x = bounds[0][0].max(bounds[1][0]);
    let max_y = bounds[0][1].max(bounds[1][1]);
    let max_z = bounds[0][2].max(bounds[1][2]);
    [
        [min_x, min_y, min_z],
        [max_x, min_y, min_z],
        [max_x, min_y, max_z],
        [min_x, min_y, max_z],
        [min_x, max_y, min_z],
        [max_x, max_y, min_z],
        [max_x, max_y, max_z],
        [min_x, max_y, max_z],
    ]
}

/// Cardinal compass label (`N`, `NE`, `E`, `SE`, `S`, `SW`, `W`, `NW`) from Horizon/MC yaw.
pub fn facing_direction(yaw_deg: f32) -> &'static str {
    // MC yaw: 0 = South (+Z), 90 = West (-X), 180/-180 = North (-Z), -90 = East (+X)
    let mut y = yaw_deg % 360.0;
    if y < 0.0 {
        y += 360.0;
    }
    match ((y + 22.5) / 45.0).floor() as i32 % 8 {
        0 => "S (+Z)",
        1 => "SW",
        2 => "W (-X)",
        3 => "NW",
        4 => "N (-Z)",
        5 => "NE",
        6 => "E (+X)",
        _ => "SE",
    }
}

/// Axis-aligned 3D bounding box helper.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb {
    pub min: Vec3d,
    pub max: Vec3d,
}

impl Aabb {
    pub fn new(min: Vec3d, max: Vec3d) -> Self {
        Self {
            min: Vec3d::new(min.x.min(max.x), min.y.min(max.y), min.z.min(max.z)),
            max: Vec3d::new(min.x.max(max.x), min.y.max(max.y), min.z.max(max.z)),
        }
    }

    pub fn from_bounds(bounds: [[f64; 3]; 2]) -> Self {
        Self::new(Vec3d::from_arr(bounds[0]), Vec3d::from_arr(bounds[1]))
    }

    pub fn from_block(pos: [i32; 3]) -> Self {
        Self::new(
            Vec3d::new(pos[0] as f64, pos[1] as f64, pos[2] as f64),
            Vec3d::new(pos[0] as f64 + 1.0, pos[1] as f64 + 1.0, pos[2] as f64 + 1.0),
        )
    }

    pub fn center(self) -> Vec3d {
        Vec3d::new(
            (self.min.x + self.max.x) * 0.5,
            (self.min.y + self.max.y) * 0.5,
            (self.min.z + self.max.z) * 0.5,
        )
    }

    pub fn to_bounds(self) -> [[f64; 3]; 2] {
        [self.min.to_arr(), self.max.to_arr()]
    }

    pub fn corners(self) -> [[f64; 3]; 8] {
        aabb_corners(self.to_bounds())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_movement_vector_zero_and_forward() {
        assert_eq!(Vec3d::movement_vector(0.0, 0.0, 0.0, 0.5), (0.0, 0.0));
        let (vx, vz) = Vec3d::movement_vector(0.0, 1.0, 0.0, 1.0);
        assert!(vx.abs() < 1e-6);
        assert!((vz - 1.0).abs() < 1e-6);
    }

    #[test]
    fn test_ndc_to_screen_filters_behind_camera() {
        assert!(ndc_to_screen([0.0, 0.0, -0.1], 1280.0, 720.0).is_none());
        assert!(ndc_to_screen([0.0, 0.0, 0.0], 1280.0, 720.0).is_none());
        let center = ndc_to_screen([0.0, 0.0, 0.5], 1280.0, 720.0).unwrap();
        assert!((center[0] - 640.0).abs() < 1e-3);
        assert!((center[1] - 360.0).abs() < 1e-3);
    }

    #[test]
    fn test_look_angles_and_lead_projectile() {
        let (yaw, pitch) = Vec3d::look_angles_to(Vec3d::ZERO, Vec3d::new(0.0, 0.0, 10.0));
        assert!(yaw.abs() < 1e-3);
        assert!(pitch.abs() < 1e-3);

        let (_, bow_pitch) = lead_projectile(
            Vec3d::ZERO,
            Vec3d::new(0.0, 0.0, 30.0),
            Vec3d::ZERO,
            3.0,
            0.05,
        );
        assert!(bow_pitch < 0.0, "Bow must aim slightly upward to compensate gravity");
    }

    #[test]
    fn test_angle_wrap_and_lerp() {
        assert!((angle_diff(170.0, -170.0) - 20.0).abs() < 1e-4);
        assert!((lerp_angle(170.0, -170.0, 0.5) - (-180.0)).abs() < 1e-4 || (lerp_angle(170.0, -170.0, 0.5) - 180.0).abs() < 1e-4);
    }
}
