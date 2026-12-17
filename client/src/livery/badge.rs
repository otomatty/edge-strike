//! 外装の立体エンブレムと天面の象嵌。装飾全体で一つのメッシュを使う。
use super::{Finish, ViewModel};
use bevy::{asset::RenderAssetUsages, light::NotShadowCaster, mesh::PrimitiveTopology, prelude::*};

type Tint = [u8; 3];
const NAVY: Tint = [20, 42, 58];
const EDGE: Tint = [149, 180, 186];
const ICE: Tint = [93, 250, 246];
const AMBER: Tint = [255, 122, 37];

#[derive(Default)]
struct Badge {
    points: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
}

impl Badge {
    fn face<const N: usize>(&mut self, ring: [Vec3; N], tint: Tint) {
        let normal = (ring[1] - ring[0]).cross(ring[2] - ring[0]).normalize();
        let [r, g, b] = tint;
        let mut color = Color::srgb_u8(r, g, b).to_linear();
        if tint == ICE {
            color = LinearRgba::rgb(0.32, 3.1, 3.);
        }
        for i in 1..N - 1 {
            for point in [ring[0], ring[i], ring[i + 1]] {
                self.points.push((point * 0.001).to_array());
                self.normals.push(normal.to_array());
                self.colors.push(color.to_f32_array());
            }
        }
    }

    /// 外から見て反時計回りの輪郭を、内側の輪郭とつないで縁を作る。
    fn inset<const N: usize>(&mut self, rim: [Vec3; N], inner: [Vec3; N], color: Tint) {
        for i in 0..N {
            let j = (i + 1) % N;
            self.face([rim[i], rim[j], inner[j], inner[i]], color);
        }
    }

    fn insignia(&mut self) {
        let seal = [
            (-34., -9.),
            (-23., -23.),
            (19., -23.),
            (34., -9.),
            (34., 11.),
            (24., 23.),
            (-19., 23.),
            (-34., 9.),
        ];
        let ring = |scale: f32, depth: f32| {
            seal.map(|(u, v)| Vec3::new(-depth, 48. + scale * v, -24. + scale * u))
        };
        self.inset(ring(1., 30.), ring(0.94, 35.), NAVY);
        self.inset(ring(0.94, 35.), ring(0.81, 37.), EDGE);
        self.inset(ring(0.81, 37.), ring(0.72, 35.), NAVY);
        self.face(ring(0.72, 35.), NAVY);
        // 風の流れを表す三本線。角度の違う二面で光を拾う。
        for i in [-1., 0., 1.] {
            let u = i * 11. - 24.;
            let tint = if i > 0. { AMBER } else { ICE };
            let mark = |depth: f32, width: f32| {
                [
                    Vec3::new(-depth, 37., u - width - 5.),
                    Vec3::new(-depth, 37., u + width - 5.),
                    Vec3::new(-depth, 59., u + width + 5.),
                    Vec3::new(-depth, 59., u - width + 5.),
                ]
            };
            self.inset(mark(35., 4.), mark(36.4, 2.9), EDGE);
            self.face(mark(36.4, 2.9), tint);
        }
    }

    fn inlay(&mut self) {
        for sign in [-1., 1.] {
            let x = sign * 25.;
            let border = |y, depth| {
                [
                    Vec3::new(x - depth, y, -232.),
                    Vec3::new(x - depth, y, 31.),
                    Vec3::new(x + depth, y, 31.),
                    Vec3::new(x + depth, y, -232.),
                ]
            };
            self.inset(border(78., 4.4), border(81., 3.4), EDGE);
            self.face(border(81., 3.4), NAVY);
            for (a, b, tint) in [
                (-227., -172., AMBER),
                (-166., -161., AMBER),
                (-155., -150., AMBER),
                (-142., -48., EDGE),
                (-43., -21., ICE),
                (-16., 6., ICE),
                (11., 28., ICE),
            ] {
                self.face(
                    [
                        Vec3::new(x - 2., 81.4, a),
                        Vec3::new(x - 2., 81.4, b),
                        Vec3::new(x + 2., 81.4, b - 2.),
                        Vec3::new(x + 2., 81.4, a - 2.),
                    ],
                    tint,
                );
            }
        }
    }

    fn mesh(mut self) -> Mesh {
        self.insignia();
        self.inlay();
        // 頂点色で塗り分けた紋章に共通の白い研磨面を重ねる。
        let uv: Vec<[f32; 2]> = self
            .points
            .iter()
            .map(|&[x, y, z]| {
                [
                    (0.45 + z + 0.28 * x) / 0.64,
                    (0.306 + (y - 0.06 + 0.27 * x) * 0.16) / 0.64,
                ]
            })
            .collect();
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.points)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv);
        mesh.generate_tangents().expect("紋章は全て三角形");
        mesh
    }
}

pub(super) fn attach(
    mut commands: Commands,
    model: Single<Entity, With<ViewModel>>,
    mut meshes: ResMut<Assets<Mesh>>,
    finish: Res<Finish>,
) {
    commands.entity(*model).with_child((
        Mesh3d(meshes.add(Badge::default().mesh())),
        crate::weapon::armory::KiteBadge,
        MeshMaterial3d(finish.trim.clone()),
        NotShadowCaster,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    #[test]
    fn relief_fits_the_remaining_first_person_triangle_budget() {
        let mesh = Badge::default().mesh();
        assert!((1..=12000 - 11676).contains(&(mesh.count_vertices() / 3)));
        let Some(VertexAttributeValues::Float32x3(normals)) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!()
        };
        assert!(normals.iter().all(|n| Vec3::from_array(*n).is_normalized()));
        let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)
        else {
            panic!()
        };
        assert!(
            uv.iter()
                .all(|&[u, v]| (0. ..1.).contains(&u) && (0.297..0.315).contains(&(v * 0.64)))
        );
        let Some(VertexAttributeValues::Float32x4(tangents)) =
            mesh.attribute(Mesh::ATTRIBUTE_TANGENT)
        else {
            panic!()
        };
        assert!(
            tangents
                .iter()
                .all(|t| Vec4::from_array(*t).truncate().is_normalized())
        );
    }
}
