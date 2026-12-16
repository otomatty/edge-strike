use super::*;
use crate::round::{RoundPlugin, Start};
use bevy::{input::InputPlugin, mesh::VertexAttributeValues as Values, time::TimeUpdateStrategy};
use edge_shared::{
    duel::{Duel, Spawn},
    movement::{Aabb, CollisionWorld},
};
use rig::{EYES, HEAD, HIPS, SIDES};
use std::time::Duration;

#[test]
fn both_outfits_have_valid_skinning_and_a_cheaper_distant_mesh() {
    for player in 0..2 {
        let triangles = |detail| {
            let mut tris = 0;
            for mesh in outfit::tailor(player, detail) {
                let n = mesh.count_vertices();
                let attr = |id| mesh.attribute(id).unwrap();
                let Values::Uint16x4(joints) = attr(Mesh::ATTRIBUTE_JOINT_INDEX) else {
                    panic!()
                };
                let Values::Float32x4(weights) = attr(Mesh::ATTRIBUTE_JOINT_WEIGHT) else {
                    panic!()
                };
                let Values::Float32x3(normals) = attr(Mesh::ATTRIBUTE_NORMAL) else {
                    panic!()
                };
                let Values::Float32x3(positions) = attr(Mesh::ATTRIBUTE_POSITION) else {
                    panic!()
                };
                let Values::Float32x2(uv) = attr(Mesh::ATTRIBUTE_UV_0) else {
                    panic!()
                };
                for i in 0..n {
                    assert!(joints[i].iter().all(|j| (*j as usize) < COUNT));
                    assert!((weights[i].iter().sum::<f32>() - 1.).abs() < 0.00001);
                    assert!(weights[i].iter().all(|v| (0.0..=1.0).contains(v)));
                    assert!(Vec3::from(normals[i]).is_normalized());
                    assert!(Vec3::from(positions[i]).is_finite());
                    assert!(Vec2::from(uv[i]).is_finite());
                }
                let indices = mesh.indices().unwrap();
                assert!(indices.iter().all(|i| i < n));
                tris += indices.len() / 3;
            }
            tris
        };
        let full = triangles(true);
        let far = triangles(false);
        assert!(full < 30000 && far > 0 && 5 * far < full);
    }
}

fn standing(side: usize) -> Sample {
    Sample {
        side,
        grounded: true,
        ..default()
    }
}

#[test]
fn crouch_bends_legs_and_blinks_leave_the_head_intact() {
    let world = CollisionWorld::default();
    for index in 0..2 {
        let base = standing(index);
        let sit = Sample { crouch: 1., ..base };
        let pose = |s, dt| Gait::default().update(s, dt, &world);
        let tall = pose(base, 0.);
        let bent = pose(sit, 0.);
        let eye = |p: rig::Pose| p[EYES].translation.y;
        assert!((eye(tall) - MoveTuning::DEFAULT.standing_eye_height).abs() < 0.04);
        assert!((eye(bent) - MoveTuning::DEFAULT.crouching_eye_height).abs() < 0.04);
        assert!(tall[HIPS].translation.y - bent[HIPS].translation.y > 0.48);
        assert_eq!(bent[HEAD].scale, Vec3::ONE);
        for side in SIDES {
            assert!(bent[side.knee].translation.z < bent[HIPS].translation.z - 0.16);
            assert!((bent[side.ankle].translation.y - REST[side.ankle].y).abs() < 0.001);
        }
        let blink = pose(base, 2.6 - index as f32 * 1.1);
        assert!(blink[EYES].scale.y < 0.1 && tall[EYES].scale.y > 0.99);
        assert_eq!(blink[HEAD].scale, Vec3::ONE);
    }
}

#[test]
fn feet_stay_apart_and_leg_lengths_are_constant_in_all_directions() {
    let world = CollisionWorld::default();
    for side in 0..2 {
        for angle in 0..16 {
            let yaw = angle as f32 * std::f32::consts::TAU / 16.;
            for (speed, crouch) in [(1., 0.35), (2.4, 1.), (4.8, 0.), (7., 0.)] {
                let mut gait = Gait::default();
                let velocity = Vec3::NEG_Z * speed;
                for frame in 0..60 {
                    let position = velocity * (frame as f32 / 60.);
                    let sample = Sample {
                        yaw,
                        crouch,
                        position,
                        velocity,
                        ..standing(side)
                    };
                    let pose = gait.update(sample, 1. / 60., &world);
                    for joint in pose {
                        assert!(joint.translation.is_finite() && joint.rotation.is_normalized());
                    }
                    let [left, right] = SIDES.map(|leg| pose[leg.ankle].translation);
                    assert!(left.distance(right) > 0.17);
                    for leg in SIDES {
                        assert!(pose[leg.knee].translation.y > 0.10);
                        for (a, b) in [(leg.thigh, leg.knee), (leg.knee, leg.ankle)] {
                            let d = pose[a].translation.distance(pose[b].translation);
                            assert!((d - REST[a].distance(REST[b])).abs() < 0.001);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn stride_follows_travel_and_resets_on_teleport() {
    let world = CollisionWorld::default();
    let forward = Sample {
        velocity: Vec3::NEG_Z * 4.8,
        ..standing(1)
    };
    let walk = |fps| {
        let mut gait = Gait::default();
        for i in 0..=fps {
            let t = i as f32 / fps as f32;
            gait.update(
                Sample {
                    position: forward.velocity * t,
                    ..forward
                },
                1. / fps as f32,
                &world,
            );
        }
        gait
    };
    let pose = |gait: &mut Gait, z| {
        gait.update(
            Sample {
                position: Vec3::Z * z,
                ..forward
            },
            0.,
            &world,
        )
    };
    let mut slow = walk(30);
    let a = pose(&mut slow, -4.8);
    let b = pose(&mut walk(120), -4.8);
    for leg in SIDES {
        assert!(a[leg.ankle].translation.distance(b[leg.ankle].translation) < 0.001);
    }
    let reset = pose(&mut slow, 29.);
    let fresh = pose(&mut Gait::default(), 29.);
    assert_eq!(reset[SIDES[0].ankle], fresh[SIDES[0].ankle]);
}

#[test]
fn shoes_and_shadows_follow_steps_and_the_correct_deck() {
    // 地面の左側だけに踏み段を置き、両足の上を橋が横切る。
    let world = CollisionWorld {
        floor_y: 0.,
        boxes: vec![
            Aabb::from_min_max(Vec3::new(-1., 0., -1.), Vec3::new(0., 0.18, 1.)),
            Aabb::from_min_max(Vec3::new(-2., 2.7, -2.), Vec3::new(2., 3., 2.)),
        ],
    };
    for (y, heights) in [(0., [0.18, 0.]), (3., [0., 0.])] {
        let sample = Sample {
            position: Vec3::Y * y,
            ..standing(0)
        };
        let pose = Gait::default().update(sample, 0., &world);
        for (leg, height) in SIDES.into_iter().zip(heights) {
            let foot = pose[leg.ankle];
            assert!((foot.translation.y - REST[leg.ankle].y - height).abs() < 0.001);
            let shadow = contact::place(foot, sample, &world).unwrap();
            assert!((shadow.translation.y - height).abs() < 0.01);
            assert!(
                contact::place(
                    foot,
                    Sample {
                        grounded: false,
                        ..sample
                    },
                    &world
                )
                .is_none()
            );
        }
    }
    let overhang = Sample {
        position: Vec3::new(1.96, 3., 0.),
        ..standing(0)
    };
    let foot = Gait::default().update(overhang, 0., &world)[SIDES[1].ankle];
    assert!(contact::place(foot, overhang, &world).is_none());
}

fn scene() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        InputPlugin,
        crate::HeadlessClientPlugins,
        RoundPlugin,
    ))
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO))
    .init_resource::<Assets<Mesh>>()
    .init_resource::<Assets<Image>>()
    .init_resource::<Assets<StandardMaterial>>()
    .init_resource::<Assets<SkinnedMeshInverseBindposes>>()
    .add_systems(
        PostStartup,
        |mut commands: Commands, assets: AvatarAssets| {
            let view = commands.spawn(crate::map::ViewModel).id();
            assets.spawn_pair(commands, None, &Handle::default(), view);
        },
    )
    .add_systems(PostUpdate, present);
    app.update();
    app
}

fn actors(app: &mut App) -> [Entity; 2] {
    let world = app.world_mut();
    let mut roots = [Entity::PLACEHOLDER; 2];
    for (id, avatar) in world.query::<(Entity, &Avatar)>().iter(world) {
        roots[avatar.side] = id;
    }
    roots
}

#[test]
fn solo_cpu_and_split_screen_show_only_the_other_player() {
    let mut app = scene();
    let roots = actors(&mut app);
    let off = Visibility::Hidden;
    let on = Visibility::Inherited;
    for (start, expected) in [
        (Start::Duel(Opponent::Cpu), [off, on]),
        (Start::Duel(Opponent::Local), [on, on]),
        (Start::Solo, [off, off]),
    ] {
        app.world_mut().write_message(start);
        app.update();
        let world = app.world();
        for (id, visibility) in roots.into_iter().zip(expected) {
            assert_eq!(world.get::<Visibility>(id), Some(&visibility));
            let actor = world.get::<Avatar>(id).unwrap();
            for mesh in actor.parts.into_iter().chain(actor.shadows) {
                assert_eq!(
                    world.get::<RenderLayers>(mesh),
                    Some(&RenderLayers::layer(actor.side + 1))
                );
            }
        }
    }
}

#[test]
fn moving_between_detail_levels_preserves_joints_and_feedback() {
    let mut app = scene();
    let rival = actors(&mut app)[1];
    app.world_mut().write_message(Start::Duel(Opponent::Cpu));
    app.update();
    let id = app.world().get::<Avatar>(rival).unwrap();
    let [skin, jacket] = id.parts;
    let joints = id.joints;
    let skin_material = app
        .world()
        .get::<MeshMaterial3d<StandardMaterial>>(skin)
        .unwrap()
        .0
        .clone();
    for (distance, near, hit, pulse) in [
        (23., false, 0, 0),
        (17., false, 0, 1),
        (8., true, 1, 1),
        (17., true, 0, 0),
        (22., false, 0, 1),
    ] {
        {
            let mut round = app.world_mut().resource_mut::<Round>();
            let session = round.duel_mut().unwrap();
            let spawns = [0., distance].map(|x| Spawn {
                position: Vec3::X * x,
                yaw: 0.,
            });
            session.game = Duel::new(spawns, &CollisionWorld::default(), &MoveTuning::DEFAULT);
            session.previous = session.game.fighters().each_ref().map(|f| f.body);
            session.hit_ticks[1] = hit;
            session.firing_ticks[1] = pulse;
        }
        app.update();
        let w = app.world();
        let a = w.get::<Avatar>(rival).unwrap();
        assert_eq!(a.joints, joints);
        assert_eq!(a.detailed, near);
        for (i, part) in a.parts.into_iter().enumerate() {
            assert_eq!(
                w.get::<Mesh3d>(part).unwrap().0,
                (if near { &a.near } else { &a.far })[i]
            );
        }
        let paint = w.resource::<Paint>();
        let expected = if hit > 0 {
            &paint.flash
        } else if pulse > 0 {
            &paint.pulse
        } else {
            &paint.teams[1]
        };
        assert_eq!(
            &w.get::<MeshMaterial3d<StandardMaterial>>(jacket).unwrap().0,
            expected
        );
        assert_eq!(
            w.get::<MeshMaterial3d<StandardMaterial>>(skin).unwrap().0,
            skin_material
        );
        assert_eq!(paint.select(1, true, true, true), &paint.shield);
    }
}

#[test]
fn the_first_person_sleeve_stays_below_the_center_and_uses_the_view_model() {
    use crate::map::ViewModel;
    let mut app = scene();
    let world = app.world_mut();
    let children = world
        .query_filtered::<&Children, With<ViewModel>>()
        .single(world)
        .unwrap();
    assert_eq!(children.len(), 2);
    let meshes = world.resource::<Assets<Mesh>>();
    for child in children.iter() {
        assert!(world.get::<bevy::light::NotShadowCaster>(child).is_some());
        let mesh = meshes.get(&world.get::<Mesh3d>(child).unwrap().0).unwrap();
        assert!(!mesh.contains_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT));
        let Values::Float32x3(positions) = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap() else {
            panic!()
        };
        let Values::Float32x3(normals) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL).unwrap() else {
            panic!()
        };
        let model = ViewModel::placement();
        for (&v, &n) in positions.iter().zip(normals) {
            let camera = model.transform_point(Vec3::from(v));
            assert!(camera.z < 0. && camera.y < 0.25 * camera.z);
            assert!(Vec3::from(n).is_normalized());
        }
    }
}

#[test]
fn upper_body_feedback_does_not_move_the_players_feet() {
    let world = CollisionWorld::default();
    let rest = standing(1);
    let pose = |s| Gait::default().update(s, 0., &world);
    let idle = pose(rest);
    let active = pose(Sample {
        active: true,
        ..rest
    });
    let surprised = pose(Sample { flinch: 1., ..rest });
    assert_ne!(surprised[HEAD], idle[HEAD]);
    for leg in SIDES {
        assert_eq!(surprised[leg.ankle], idle[leg.ankle]);
        assert_eq!(active[leg.ankle], idle[leg.ankle]);
        assert!(active[leg.wrist].translation.y > idle[leg.wrist].translation.y + 0.1);
    }
}
