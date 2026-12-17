//! 衣服と顔の輪郭を断面から組み立てる。原型寸法は mm、法線計算の後に m に変換。
//! 体とジャケットをそれぞれひとつのスキンにし、小物単位の描画を増やさない。
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};
use std::f32::consts::TAU;

pub(super) type Ink = [u8; 3];

pub(super) fn tint(rgb: Ink, k: f32) -> Ink {
    rgb.map(|c| (c as f32 * k) as u8)
}

#[derive(Clone, Copy)]
pub(super) struct Skin(usize, usize, f32);

pub(super) fn bind(joint: usize) -> Skin {
    Skin(joint, joint, 0.)
}

pub(super) fn mix(a: usize, b: usize, ratio: f32) -> Skin {
    Skin(a, b, ratio.clamp(0., 1.))
}

#[derive(Default)]
pub(super) struct Model {
    positions: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    joints: Vec<[u16; 4]>,
    weights: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl Model {
    fn push(&mut self, position: Vec3, color: Ink, Skin(a, b, f): Skin) {
        self.positions.push(position.to_array());
        let [r, g, b8] = color;
        self.colors
            .push(Color::srgb_u8(r, g, b8).to_linear().to_f32_array());
        self.joints.push([a as u16, b as u16, 0, 0]);
        self.weights.push([1. - f, f, 0., 0.]);
    }

    /// 断面に沿って左から右へ、列を下から上へ張る。正面は -Z。
    pub fn grid(
        &mut self,
        columns: usize,
        rows: usize,
        closed: bool,
        point: impl Fn(usize, usize) -> (Vec3, Ink, Skin),
    ) {
        let base = self.positions.len() as u32;
        let width = columns as u32;
        for row in 0..rows {
            for col in 0..columns {
                let (p, ink, skin) = point(col, row);
                self.push(p, ink, skin);
                if row > 0 && (closed || col + 1 < columns) {
                    let lo = base + (row - 1) as u32 * width;
                    let i = lo + col as u32;
                    let j = lo + (col as u32 + 1) % width;
                    self.indices
                        .extend_from_slice(&[i, i + width, j, j, i + width, j + width]);
                }
            }
        }
        if closed {
            let top = base + (rows - 1) as u32 * width;
            for n in 1..width - 1 {
                self.indices.extend_from_slice(&[
                    base,
                    base + n,
                    base + n + 1,
                    top,
                    top + n + 1,
                    top + n,
                ]);
            }
        }
    }

    /// 各断面は高さ、幅の半径、奥行きの半径、中心の Z。
    pub fn loft(
        &mut self,
        x: f32,
        sides: usize,
        rings: &[[f32; 4]],
        paint: impl Fn(Vec3, f32) -> (Vec3, Ink, Skin),
    ) {
        self.grid(sides, rings.len(), true, |col, row| {
            let a = col as f32 * TAU / sides as f32;
            let [y, rx, rz, z] = rings[row];
            paint(Vec3::new(x + rx * a.sin(), y, z - rz * a.cos()), a)
        })
    }

    pub fn solid(&mut self, x: f32, sides: usize, rings: &[[f32; 4]], color: Ink, skin: Skin) {
        self.loft(x, sides, rings, |p, _| (p, color, skin));
    }

    pub fn oval(&mut self, p: [f32; 3], radius: [f32; 3], color: Ink, skin: Skin) {
        self.grid(10, 7, true, |col, row| {
            let a = col as f32 * TAU / 10.;
            let b = (row as f32 - 3.) * 0.5;
            let v = Vec3::new(a.sin() * b.cos(), b.sin(), -a.cos() * b.cos());
            (
                Vec3::from(p) + v * Vec3::from(radius),
                tint(color, 0.93 + 0.07 * b.sin()),
                skin,
            )
        })
    }

    /// 縁取り、指、髪の束などの太さを変えられる曲線。
    pub fn cord(&mut self, path: &[[f32; 4]], color: Ink, skin: Skin) {
        let at = |i: usize| Vec4::from(path[i]).truncate();
        let start = (at(1) - at(0)).normalize();
        let mut axis = start.any_orthonormal_vector();
        let frames: Vec<_> = (0..path.len())
            .map(|n| {
                let up = (at((n + 1).min(path.len() - 1)) - at(n.saturating_sub(1))).normalize();
                axis = axis
                    .reject_from_normalized(up)
                    .normalize_or(up.any_orthonormal_vector());
                (axis, up.cross(axis))
            })
            .collect();
        self.grid(7, path.len(), true, |col, row| {
            let (x, z) = frames[row];
            let t = col as f32 * TAU / 7.;
            (
                at(row) + (x * t.sin() + z * t.cos()) * path[row][3],
                color,
                skin,
            )
        });
    }

    /// 腕と脚の太さは関節の中心を基準に調整する。
    pub fn tailor(&mut self, fit: super::rig::Fit) {
        use super::rig::*;
        for (p, joints) in self.positions.iter_mut().zip(&self.joints) {
            let j = joints[0] as usize;
            let anchor = REST[j].x * 1000.;
            let scale = if SIDES.iter().any(|s| (s.upper..=s.wrist).contains(&j)) {
                fit.sleeve
            } else if SIDES.iter().any(|s| (s.thigh..=s.ankle).contains(&j)) {
                fit.leg
            } else {
                let waist = fit
                    .waist
                    .lerp(fit.shoulder, ((p[1] - 1090.) / 245.).clamp(0., 1.));
                0.954_f32.lerp(waist, ((p[1] - 902.) / 93.).clamp(0., 1.))
            };
            p[0] = anchor + (p[0] - anchor) * scale;
            p[2] *= scale;
        }
    }

    pub fn finish(mut self, woven: bool) -> Mesh {
        let indices = VertexAttributeValues::Uint16x4(std::mem::take(&mut self.joints));
        let weights = std::mem::take(&mut self.weights);
        self.rigid(woven)
            .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_INDEX, indices)
            .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, weights)
            .with_generated_skinned_mesh_bounds()
            .expect("服と体には関節とウェイトを割り当てる")
    }

    pub fn rigid(self, woven: bool) -> Mesh {
        let uv: Vec<[f32; 2]> = if woven {
            // 布は変形前の座標で投影し、腕や脚が動いても織り目を追従させる。
            self.positions
                .iter()
                .map(|[x, y, z]| [(x + 0.73 * z) / 310., (y - 0.21 * z) / 310.])
                .collect()
        } else {
            self.colors
                .iter()
                .map(|c| [0.25 + c[0] * 0.5, 0.25 + c[2] * 0.5])
                .collect()
        };
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_indices(Indices::U32(self.indices));
        // 目元や縫い目の三角形は数 mm。小面積の除外判定にかからない単位で法線を作る。
        mesh.compute_smooth_normals();
        mesh.scale_by(Vec3::splat(0.001));
        mesh
    }
}
