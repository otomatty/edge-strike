//! 銃口の短い閃光と、排莢の瞬間にカメラから離れる薬莢。
use super::{Motion, Ports, ViewModel};
use crate::player::PlayerCamera;
use bevy::{
    asset::RenderAssetUsages,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

const COUNT: usize = 5;
const LIFE: f32 = 0.34;
const FLASH: f32 = 0.044;

#[derive(Component)]
pub(super) enum Effect {
    Flash,
    Case { slot: usize, flight: Option<Flight> },
}

pub(super) struct Flight {
    origin: Vec3,
    velocity: Vec3,
    initial: Quat,
    age: f32,
    scale: Vec3,
}

impl Flight {
    fn new(camera: &Transform, model: &Transform, eject: Vec3, index: u64) -> Self {
        let variation = (index % 7) as f32 / 6.;
        Self {
            // 表示した銃の位置と寸法をそのまま引き継ぎ、発射以降は世界座標で運動させる。
            origin: camera.transform_point(model.transform_point(eject)),
            scale: model.scale,
            velocity: camera.rotation
                * Vec3::new(1.66 + 0.36 * variation, 1.18 + 0.29 * variation, 0.10)
                * model.scale.x.sqrt(),
            initial: camera.rotation * Quat::from_rotation_x(-1.42),
            age: 0.,
        }
    }

    fn pose(&self) -> Transform {
        let t = self.age;
        Transform::from_translation(self.origin + self.velocity * t - Vec3::Y * (4.905 * t * t))
            .with_scale(self.scale)
            .with_rotation(
                self.initial * Quat::from_euler(EulerRot::XYZ, 43. * t, 21. * t, 37. * t),
            )
    }
}

pub(super) fn prepare(
    mut commands: Commands,
    view: Single<Entity, With<ViewModel>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        ChildOf(*view),
        Effect::Flash,
        NotShadowCaster,
        Visibility::Hidden,
        Mesh3d(meshes.add(flame())),
        MeshMaterial3d(materials.add(StandardMaterial {
            unlit: true,
            alpha_mode: AlphaMode::Add,
            cull_mode: None,
            ..default()
        })),
    ));
    let brass = materials.add(StandardMaterial {
        base_color: Color::srgb_u8(226, 157, 66),
        emissive: LinearRgba::rgb(0.062, 0.024, 0.008),
        metallic: 0.83,
        perceptual_roughness: 0.32,
        ..default()
    });
    let casing = meshes.add(casing());
    // 720 発/分での連射でも同時に残るのは最大5個。発射ごとの生成・破棄を避ける。
    for slot in 0..COUNT {
        commands.spawn((
            Effect::Case { slot, flight: None },
            NotShadowCaster,
            Visibility::Hidden,
            Mesh3d(casing.clone()),
            MeshMaterial3d(brass.clone()),
        ));
    }
}

// 断面を回して底の縁、細い溝、肩、開いた口まで一つのメッシュに収める。
fn casing() -> Mesh {
    const N: u16 = 10;
    let mut points = Vec::new();
    let mut colors = Vec::new();
    let mut normals = Vec::new();
    let mut faces = Vec::new();
    for (i, (y, radius, shade, up)) in [
        (-14., 0., 0.32, -1.),
        (-14., 4.3, 0.9, -0.7),
        (-12.8, 4.3, 1., 0.2),
        (-12.5, 3.6, 0.31, 0.),
        (-11.1, 4.2, 0.74, 0.),
        (7.2, 3.9, 1., 0.),
        (10., 2.95, 1.25, 0.52),
        (14., 2.95, 0.82, 0.),
        (14., 2.3, 0.29, 0.9),
        (10., 0., 0.02, 1.),
    ]
    .into_iter()
    .enumerate()
    {
        for k in 0..N {
            let a = std::f32::consts::TAU * k as f32 / N as f32;
            points.push([
                radius * a.cos() * 0.001,
                y * 0.001,
                radius * a.sin() * 0.001,
            ]);
            normals.push(Vec3::new(a.cos(), up, a.sin()).normalize().to_array());
            colors.push([shade, shade, shade, 1.]);
            if i > 0 {
                let p = i as u16 * N + k;
                let q = i as u16 * N + (k + 1) % N;
                if i > 1 {
                    faces.extend([p - N, p, q - N]);
                }
                if radius > 0. {
                    faces.extend([q - N, p, q]);
                }
            }
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U16(faces))
}

// 先端へ細くなる放射状の火と中心の白い芯。平面の画像や動的な光源を必要としない。
fn flame() -> Mesh {
    let mut points = Vec::new();
    let mut colors = Vec::new();
    for i in 0..9 {
        let angle = std::f32::consts::TAU * i as f32 / 9.;
        let axis = Vec3::new(angle.cos(), angle.sin(), 0.);
        let across = axis.cross(Vec3::Z);
        let size = 0.042 + ((i * 5) % 9) as f32 * 0.007;
        let end = axis * size - Vec3::Z * (0.16 - size);
        let left = axis * 0.024 - across * 0.014 - Vec3::Z * 0.038;
        let right = left + across * 0.028;
        let root = Vec3::NEG_Z * 0.003;
        let tip = Vec3::NEG_Z * (0.19 + size * 0.4);
        let white = [3.4, 2.2, 0.83, 1.];
        let gold = [1.8, 0.53, 0.075, 0.72];
        let fade = [1., 0.09, 0.013, 0.];
        for (p, c) in [
            (root, white),
            (right, gold),
            (left, gold),
            (left, gold),
            (right, gold),
            (end, fade),
            (left, gold),
            (right, gold),
            (tip, fade),
        ] {
            points.push(p.to_array());
            colors.push(c);
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 0., 1.]; points.len()])
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
}

type MovingEffects = (Without<PlayerCamera>, Without<ViewModel>);

pub(super) fn present(
    motion: Res<Motion>,
    ports: Res<Ports>,
    time: Res<Time>,
    camera: Single<&Transform, With<PlayerCamera>>,
    model: Single<&Transform, With<ViewModel>>,
    mut effects: Query<(&mut Effect, &mut Transform, &mut Visibility), MovingEffects>,
) {
    for (mut effect, mut pose, mut visibility) in &mut effects {
        let next = match &mut *effect {
            Effect::Flash => motion
                .age
                .filter(|&age| age < FLASH && ports.muzzle.z < 0.)
                .map(|age| {
                    Transform::from_translation(ports.muzzle)
                        .with_rotation(Quat::from_rotation_z((motion.index % 17) as f32 * 1.43))
                        .with_scale(Vec3::splat((1. - age / FLASH).sqrt()))
                }),
            Effect::Case { slot, flight } => {
                if !motion.active {
                    *flight = None;
                } else if motion.fired
                    && *slot == motion.index as usize % COUNT
                    && ports.eject.z < 0.
                {
                    *flight = Some(Flight::new(&camera, &model, ports.eject, motion.index));
                } else if let Some(f) = flight {
                    f.age += time.delta_secs();
                    if f.age >= LIFE {
                        *flight = None;
                    }
                }
                flight.as_ref().map(Flight::pose)
            }
        };
        if let Some(t) = next {
            pose.set_if_neq(t);
            visibility.set_if_neq(Visibility::Inherited);
        } else {
            visibility.set_if_neq(Visibility::Hidden);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn casing_starts_at_the_rendered_socket_for_hip_and_sights() {
        use super::super::close_to_eye;
        let eye = Transform::from_xyz(4., 1.6, -3.).with_rotation(Quat::from_rotation_y(1.4));
        let ports = Ports {
            rear: Vec3::new(0., 0.109, 0.066),
            front: Vec3::new(0., 0.109, -0.433),
            eject: Vec3::new(0.035, 0.046, -0.075),
            ..default()
        };
        for rest in [
            ViewModel::placement(),
            ports.sight(crate::weapon::WeaponKind::Kite),
        ] {
            let model = close_to_eye(rest);
            let socket = eye.mul_transform(model).transform_point(ports.eject);
            let shell = Flight::new(&eye, &model, ports.eject, 1).pose();
            assert!(shell.translation.distance(socket) < 1e-6);
            assert_eq!(shell.scale, model.scale);
        }
    }

    #[test]
    fn ejection_leaves_the_view_and_gravity_is_world_relative() {
        let eye = Transform::from_xyz(5., 2., 4.).with_rotation(Quat::from_rotation_y(1.2));
        let port = Vec3::new(0.03, -0.06, -0.31);
        let mut f = Flight::new(&eye, &Transform::IDENTITY, port, 1);
        let start = f.pose().translation;
        assert_eq!(start, eye.transform_point(port));
        f.age = LIFE;
        let displacement = f.pose().translation - start;
        assert!(displacement.dot(*eye.right()) > 0.5);
        assert!(displacement.y < 0.);
        assert!(LIFE < COUNT as f32 * 60. / crate::weapon::WeaponSpec::KESTREL.rounds_per_minute);
    }
}
