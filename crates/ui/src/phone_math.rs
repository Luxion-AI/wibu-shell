//! Exact 2.5D matrix math ported from SekaiPop PhoneMath.js + 3x3 inverse homography.

pub const FACE_W: f32 = 654.0;
pub const FACE_H: f32 = 1214.0;
pub const CORNER_R: f32 = 74.0;
pub const THICKNESS: f32 = 60.0;
pub const RIM_W: f32 = 6.0;
pub const BEZEL_W: f32 = 7.0;
pub const SCREEN_INSET: f32 = 13.0;
pub const PERSPECTIVE: f32 = 3400.0;
pub const DEFAULT_YAW: f32 = 33.0;
pub const DEFAULT_PITCH: f32 = 18.0;
pub const VOLUME_Y: f32 = 288.0;
pub const VOLUME_H: f32 = 168.0;
pub const POWER_Y: f32 = 500.0;
pub const POWER_H: f32 = 102.0;
pub const BUTTON_STICK: f32 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhonePose {
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
}

impl Default for PhonePose {
    fn default() -> Self {
        Self {
            yaw: DEFAULT_YAW,
            pitch: DEFAULT_PITCH,
            roll: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Mat4(pub [f32; 16]);

impl Mat4 {
    pub fn mul(a: &Self, b: &Self) -> Self {
        let mut r = [0.0; 16];
        for i in 0..4 {
            for j in 0..4 {
                let mut s = 0.0;
                for k in 0..4 {
                    s += a.0[i * 4 + k] * b.0[k * 4 + j];
                }
                r[i * 4 + j] = s;
            }
        }
        Self(r)
    }

    pub fn trans(x: f32, y: f32, z: f32) -> Self {
        Self([
            1.0, 0.0, 0.0, x,
            0.0, 1.0, 0.0, y,
            0.0, 0.0, 1.0, z,
            0.0, 0.0, 0.0, 1.0,
        ])
    }

    pub fn scale2d(sx: f32, sy: f32) -> Self {
        Self([
            sx, 0.0, 0.0, 0.0,
            0.0, sy, 0.0, 0.0,
            0.0, 0.0, 1.0, 0.0,
            0.0, 0.0, 0.0, 1.0,
        ])
    }

    pub fn rot_x(deg: f32) -> Self {
        let r = deg.to_radians();
        let (s, c) = r.sin_cos();
        Self([
            1.0, 0.0, 0.0, 0.0,
            0.0, c, -s, 0.0,
            0.0, s, c, 0.0,
            0.0, 0.0, 0.0, 1.0,
        ])
    }

    pub fn rot_y(deg: f32) -> Self {
        let r = deg.to_radians();
        let (s, c) = r.sin_cos();
        Self([
            c, 0.0, s, 0.0,
            0.0, 1.0, 0.0, 0.0,
            -s, 0.0, c, 0.0,
            0.0, 0.0, 0.0, 1.0,
        ])
    }

    pub fn rot_z(deg: f32) -> Self {
        let r = deg.to_radians();
        let (s, c) = r.sin_cos();
        Self([
            c, -s, 0.0, 0.0,
            s, c, 0.0, 0.0,
            0.0, 0.0, 1.0, 0.0,
            0.0, 0.0, 0.0, 1.0,
        ])
    }

    pub fn persp(d: f32) -> Self {
        Self([
            1.0, 0.0, 0.0, 0.0,
            0.0, 1.0, 0.0, 0.0,
            0.0, 0.0, 1.0, 0.0,
            0.0, 0.0, -1.0 / d, 1.0,
        ])
    }

    pub fn apply(&self, x: f32, y: f32, z: f32) -> (f32, f32) {
        let m = &self.0;
        let px = m[0] * x + m[1] * y + m[2] * z + m[3];
        let py = m[4] * x + m[5] * y + m[6] * z + m[7];
        let w = m[12] * x + m[13] * y + m[14] * z + m[15];
        if w.abs() < 1e-6 {
            (px, py)
        } else {
            (px / w, py / w)
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PhoneProjection {
    pub m: Mat4,
    pub inv_face_h: [[f32; 3]; 3],
}

pub fn rounded_rect_points(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    segs_per_corner: usize,
) -> Vec<(f32, f32)> {
    let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
    let segs = segs_per_corner.max(2);
    let corners = [
        (x + r, y + r, std::f32::consts::PI),
        (x + w - r, y + r, 1.5 * std::f32::consts::PI),
        (x + w - r, y + h - r, 0.0),
        (x + r, y + h - r, 0.5 * std::f32::consts::PI),
    ];
    let mut pts = Vec::with_capacity(corners.len() * (segs + 1));
    for (cx, cy, start) in corners {
        for i in 0..=segs {
            let a = start + (i as f32 / segs as f32) * std::f32::consts::FRAC_PI_2;
            pts.push((cx + r * a.cos(), cy + r * a.sin()));
        }
    }
    pts
}

fn core_matrix(pose: PhonePose) -> Mat4 {
    let rot = Mat4::mul(
        &Mat4::rot_y(-pose.yaw),
        &Mat4::mul(&Mat4::rot_x(pose.pitch), &Mat4::rot_z(pose.roll)),
    );
    let centered = Mat4::mul(
        &rot,
        &Mat4::trans(-FACE_W * 0.5, -FACE_H * 0.5, THICKNESS * 0.5),
    );
    Mat4::mul(&Mat4::persp(PERSPECTIVE), &centered)
}

fn invert_mat3(m: [[f32; 3]; 3]) -> Option<[[f32; 3]; 3]> {
    let c00 = m[1][1] * m[2][2] - m[1][2] * m[2][1];
    let c01 = -(m[1][0] * m[2][2] - m[1][2] * m[2][0]);
    let c02 = m[1][0] * m[2][1] - m[1][1] * m[2][0];
    let det = m[0][0] * c00 + m[0][1] * c01 + m[0][2] * c02;
    if det.abs() < 1e-10 {
        return None;
    }
    let inv_det = 1.0 / det;
    let c10 = -(m[0][1] * m[2][2] - m[0][2] * m[2][1]);
    let c11 = m[0][0] * m[2][2] - m[0][2] * m[2][0];
    let c12 = -(m[0][0] * m[2][1] - m[0][1] * m[2][0]);
    let c20 = m[0][1] * m[1][2] - m[0][2] * m[1][1];
    let c21 = -(m[0][0] * m[1][2] - m[0][2] * m[1][0]);
    let c22 = m[0][0] * m[1][1] - m[0][1] * m[1][0];
    Some([
        [c00 * inv_det, c10 * inv_det, c20 * inv_det],
        [c01 * inv_det, c11 * inv_det, c21 * inv_det],
        [c02 * inv_det, c12 * inv_det, c22 * inv_det],
    ])
}

pub fn build_projection(
    pose: PhonePose,
    view_w: f32,
    view_h: f32,
    pad: f32,
    peek_fraction: f32,
    y_lift: f32,
) -> PhoneProjection {
    let c = core_matrix(pose);
    let outline = rounded_rect_points(0.0, 0.0, FACE_W, FACE_H, CORNER_R, 8);
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;

    for z in [0.0, -THICKNESS] {
        for &(x, y) in &outline {
            let (px, py) = c.apply(x, y, z);
            min_x = min_x.min(px);
            max_x = max_x.max(px);
            min_y = min_y.min(py);
            max_y = max_y.max(py);
        }
    }
    for y in [VOLUME_Y, POWER_Y + POWER_H] {
        let (px, py) = c.apply(FACE_W + BUTTON_STICK + 4.0, y, -THICKNESS * 0.5);
        min_x = min_x.min(px);
        max_x = max_x.max(px);
        min_y = min_y.min(py);
        max_y = max_y.max(py);
    }

    let raw_w = (max_x - min_x).max(1.0);
    let raw_h = (max_y - min_y).max(1.0);
    let peek = peek_fraction.clamp(0.4, 1.0);
    let avail_w = (view_w - pad * 2.0).max(64.0);
    let avail_h = (view_h - pad).max(64.0);
    let scale = (avail_w / raw_w).min(avail_h / (raw_h * peek));

    let scaled_w = raw_w * scale;
    let tx = (view_w - scaled_w) * 0.5 - min_x * scale;
    // Anchor top edge cleanly at `pad` above bottom fraction, so bottom (1 - peek) peeks seamlessly
    let ty = view_h - (raw_h * peek) * scale - min_y * scale + y_lift;
    let screen_xform = Mat4::mul(&Mat4::trans(tx, ty, 0.0), &Mat4::scale2d(scale, scale));
    let full = Mat4::mul(&screen_xform, &c);

    let m = full.0;
    let h = [
        [m[0], m[1], m[3]],
        [m[4], m[5], m[7]],
        [m[12], m[13], m[15]],
    ];
    let inv_face_h = invert_mat3(h).unwrap_or([
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
    ]);

    PhoneProjection {
        m: full,
        inv_face_h,
    }
}

impl PhoneProjection {
    pub fn project(&self, x: f32, y: f32, z: f32) -> (f32, f32) {
        self.m.apply(x, y, z)
    }

    pub fn screen_to_face(&self, sx: f32, sy: f32) -> Option<(f32, f32)> {
        let h = &self.inv_face_h;
        let u = h[0][0] * sx + h[0][1] * sy + h[0][2];
        let v = h[1][0] * sx + h[1][1] * sy + h[1][2];
        let q = h[2][0] * sx + h[2][1] * sy + h[2][2];
        if q.abs() <= 1e-5 {
            return None;
        }
        let fx = u / q;
        let fy = v / q;
        if (0.0..=FACE_W).contains(&fx) && (0.0..=FACE_H).contains(&fy) {
            Some((fx, fy))
        } else {
            None
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn project_rounded_rect(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        z: f32,
        segs_per_corner: usize,
    ) -> Vec<(f32, f32)> {
        rounded_rect_points(x, y, w, h, r, segs_per_corner)
            .into_iter()
            .map(|(px, py)| self.project(px, py, z))
            .collect()
    }

    pub fn project_quad_z_band(
        &self,
        x0: f32,
        x1: f32,
        y0: f32,
        y1: f32,
        z0: f32,
        z1: f32,
    ) -> [(f32, f32); 4] {
        [
            self.project(x0, y0, z0),
            self.project(x1, y0, z1),
            self.project(x1, y1, z1),
            self.project(x0, y1, z0),
        ]
    }

    /// Projects the outer strip of a right-edge physical button protruding along +X.
    pub fn project_side_box(
        &self,
        y: f32,
        h: f32,
        stick: f32,
        z_start: f32,
        z_end: f32,
    ) -> Vec<(f32, f32)> {
        let x0 = FACE_W - 2.0;
        let x1 = FACE_W + stick;
        vec![
            self.project(x0, y, z_start),
            self.project(x1, y, z_start),
            self.project(x1, y, z_end),
            self.project(x1, y + h, z_end),
            self.project(x1, y + h, z_start),
            self.project(x0, y + h, z_start),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_roundtrip(pose: PhonePose) {
        let proj = build_projection(pose, 680.0, 960.0, 24.0, 0.88, 18.0);
        for &(fx, fy) in &[(40.0, 80.0), (327.0, 607.0), (600.0, 1100.0), (120.0, 900.0)] {
            let (sx, sy) = proj.project(fx, fy, 0.0);
            let got = proj.screen_to_face(sx, sy).expect("in bounds");
            assert!((got.0 - fx).abs() < 0.05, "x mismatch: {} vs {}", got.0, fx);
            assert!((got.1 - fy).abs() < 0.05, "y mismatch: {} vs {}", got.1, fy);
        }
    }

    #[test]
    fn roundtrips_tilted_and_flat_poses() {
        assert_roundtrip(PhonePose::default());
        assert_roundtrip(PhonePose {
            yaw: -20.0,
            pitch: 10.0,
            roll: 4.0,
        });
        assert_roundtrip(PhonePose {
            yaw: 0.0,
            pitch: 0.0,
            roll: 0.0,
        });
    }
}
