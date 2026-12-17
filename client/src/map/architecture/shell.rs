//! 高さごとに八角形の断面をつなぎ、金属の面取りと窓の傾斜を同じ寸法から作る。
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use edge_shared::movement::Aabb;

pub(super) type Paint = [u8; 3];

#[derive(Clone, Copy)]
pub(super) struct Plan {
    pub origin: Vec3,
    pub half: Vec2,
    pub height: f32,
    cut: f32,
}

impl Plan {
    pub fn new(bounds: Aabb, cut: f32) -> Self {
        let size = bounds.max - bounds.min;
        Self {
            origin: ((bounds.min + bounds.max) * 0.5).with_y(bounds.min.y),
            half: size.xz() * 0.5,
            height: size.y,
            cut,
        }
    }

    /// 上から見て反時計回り。切り欠きは長辺・短辺に同じ長さを取る。
    fn ring(self, y: f32, inset: f32) -> [Vec3; 8] {
        let [x, z] = (self.half - Vec2::splat(inset)).to_array();
        let r = self.cut.min(x.min(z) * 0.72);
        [
            (-x + r, -z),
            (-x, -z + r),
            (-x, z - r),
            (-x + r, z),
            (x - r, z),
            (x, z - r),
            (x, -z + r),
            (x - r, -z),
        ]
        .map(|(dx, dz)| self.origin + Vec3::new(dx, y, dz))
    }

    pub fn sides(self) -> [Side; 4] {
        [Vec3::Z, Vec3::NEG_Z, Vec3::X, Vec3::NEG_X].map(|out| {
            let right = Vec3::Y.cross(out);
            Side {
                origin: self.origin + out * out.xz().abs().dot(self.half),
                right,
                width: 2. * (right.xz().abs().dot(self.half) - self.cut),
            }
        })
    }
}

#[derive(Clone, Copy)]
pub(super) struct Side {
    origin: Vec3,
    pub right: Vec3,
    pub width: f32,
}

impl Side {
    pub fn point(self, x: f32, y: f32, depth: f32) -> Vec3 {
        self.origin + self.right * x + Vec3::Y * y + self.right.cross(Vec3::Y) * depth
    }

    pub fn panel(self, x: f32, y: f32, w: f32, h: f32, depth: f32) -> [Vec3; 4] {
        let p = self.point(x, y, depth);
        let x = self.right * w * 0.5;
        let y = Vec3::Y * h * 0.5;
        [p - x - y, p + x - y, p + x + y, p - x + y]
    }
}

#[derive(Default)]
pub(super) struct Batch {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub tangents: Vec<[f32; 4]>,
    colors: Vec<[f32; 4]>,
    uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

impl Batch {
    /// 凸多角形を扇形に分ける。同じ平面は頂点・法線を共用する。
    pub fn face<const N: usize>(&mut self, points: [Vec3; N], paint: Paint) {
        let offset = self.positions.len() as u32;
        let u = (points[1] - points[0]).normalize();
        let normal = u.cross(points[2] - points[0]).normalize();
        let v = u.cross(normal);
        let [r, g, b] = paint;
        let color = Color::srgb_u8(r, g, b).to_linear().to_f32_array();
        for p in points {
            self.positions.push(p.to_array());
            self.normals.push(normal.to_array());
            self.tangents.push(u.extend(-1.).to_array());
            self.colors.push(color);
            self.uvs.push([p.dot(u) / 2.2, p.dot(v) / 2.2]);
        }
        for i in 1..N as u32 - 1 {
            self.indices.extend([offset, offset + i, offset + i + 1]);
        }
    }

    /// 葉脈を茎から先端まで伸ばす。先端で色を明るくし、葉の重なりに奥行きを付ける。
    pub fn leaf(&mut self, points: [Vec3; 4], paint: Paint) {
        let i = self.positions.len();
        self.face(points, paint);
        self.uvs[i..].copy_from_slice(&[[0.5, 0.015], [0.015, 0.57], [0.5, 0.985], [0.985, 0.57]]);
        for (color, light) in self.colors[i..].iter_mut().zip([0.64, 1.18, 2.18, 1.46]) {
            for c in &mut color[..3] {
                *c *= light;
            }
        }
    }

    pub fn ends(&mut self, plan: Plan, base: f32, roof: f32, paint: Paint) {
        let mut bottom = plan.ring(0., base);
        bottom.reverse();
        self.face(bottom, paint);
        self.face(plan.ring(plan.height, roof), paint);
    }

    /// (高さ、外面からの引き込み量) の二断面の間だけを張る。中間に隠れる蓋は作らない。
    pub fn band(&mut self, plan: Plan, from: (f32, f32), to: (f32, f32), paint: Paint) {
        self.gradient(plan, from, to, paint, paint);
    }

    pub fn gradient(
        &mut self,
        plan: Plan,
        from: (f32, f32),
        to: (f32, f32),
        bottom: Paint,
        top: Paint,
    ) {
        let a = plan.ring(from.0, from.1);
        let b = plan.ring(to.0, to.1);
        let [r, g, b_top] = top;
        let color = Color::srgb_u8(r, g, b_top).to_linear().to_f32_array();
        for i in 0..8 {
            let j = (i + 1) % 8;
            self.face([a[i], a[j], b[j], b[i]], bottom);
            let count = self.colors.len();
            self.colors[count - 2..].fill(color);
        }
    }

    /// 正面の向きと両端を指定して、斜めの梁にも側面と陰影を付ける。
    pub fn bar(&mut self, a: Vec3, b: Vec3, front: Vec3, size: [f32; 2], paint: Paint) {
        let dir = (b - a).normalize();
        let right = dir.cross(front).normalize();
        let x = right * size[0] * 0.5;
        let z = dir.cross(right) * size[1] * 0.5;
        let ring = [-x - z, x - z, x + z, -x + z];
        for i in 0..4 {
            let p = ring[i];
            let q = ring[(i + 1) % 4];
            self.face([a + p, a + q, b + q, b + p], paint);
        }
        let mut start = ring.map(|p| a + p);
        start.reverse();
        self.face(start, paint);
        self.face(ring.map(|p| b + p), paint);
    }

    pub fn mesh(self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, self.tangents)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
        .with_inserted_indices(Indices::U32(self.indices))
    }
}
