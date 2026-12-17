mod masks;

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
        assert!(full < 30_000 && (1..=4_000).contains(&far) && 5 * far < full);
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
            assets.spawn_players(commands, None, &Handle::default(), view, Handle::default());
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
        if let Some(root) = roots.get_mut(avatar.seat) {
            *root = id;
        }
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
                    Some(&RenderLayers::layer(actor.seat + 1))
                );
            }
        }
    }
}

#[test]
fn loading_only_overrides_one_avatars_visibility_until_the_playfield_is_shown() {
    use bevy::camera::visibility::NoFrustumCulling;
    let mut app = scene();
    app.init_resource::<crate::duel::ReadyFrames>()
        .add_systems(PostUpdate, prepare);
    app.world_mut().write_message(Start::Duel(Opponent::Cpu));
    app.update();
    let id = actors(&mut app)[1];
    let parts = app.world().get::<Avatar>(id).unwrap().parts;
    for mesh in parts {
        assert!(app.world().get::<NoFrustumCulling>(mesh).is_some());
        assert_eq!(
            app.world().get::<Visibility>(mesh),
            Some(&Visibility::Visible)
        );
    }
    app.world_mut()
        .remove_resource::<crate::duel::ReadyFrames>();
    app.update();
    for mesh in parts {
        assert!(app.world().get::<NoFrustumCulling>(mesh).is_none());
        assert_eq!(
            app.world().get::<Visibility>(mesh),
            Some(&Visibility::Inherited)
        );
    }
}

#[test]
fn squad_shares_clothing_but_shows_three_distinct_actors_on_the_main_camera() {
    let mut app = scene();
    app.world_mut().write_message(Start::Duel(Opponent::Cpu));
    app.update();
    {
        let mut round = app.world_mut().resource_mut::<Round>();
        let session = round.duel_mut().unwrap();
        session.opponent = Opponent::Online;
        session.game = Duel::squad(
            session.arena,
            &session.arena.site().collision(),
            &MoveTuning::DEFAULT,
        );
        for (p, f) in session.previous.iter_mut().zip(session.game.fighters()) {
            *p = f.body;
        }
    }
    app.update();
    let w = app.world_mut();
    let mut seen = [false; 4];
    let mut meshes: [Option<Handle<Mesh>>; 2] = [None, None];
    for (a, shown) in w.query::<(&Avatar, &Visibility)>().iter(w) {
        let i = a.seat;
        seen[i] = *shown == Visibility::Inherited;
        assert_eq!(
            a.near[0],
            *meshes[i % 2].get_or_insert_with(|| a.near[0].clone())
        );
        assert_eq!(
            w.get::<RenderLayers>(a.parts[1]),
            Some(&RenderLayers::layer(if i == 0 { 1 } else { 2 }))
        );
        let colour = &w
            .get::<MeshMaterial3d<StandardMaterial>>(a.parts[1])
            .unwrap()
            .0;
        assert_eq!(colour, &w.resource::<Paint>().teams[i % 2]);
    }
    assert_eq!(seen, [false, true, true, true]);
    app.world_mut().write_message(Start::Duel(Opponent::Cpu));
    app.update();
    let w = app.world_mut();
    assert!(
        w.query::<(&Avatar, &Visibility)>()
            .iter(w)
            .all(|(a, v)| a.seat == 1 || *v == Visibility::Hidden)
    );
}

#[test]
fn moving_between_detail_levels_preserves_joints_and_feedback() {
    let mut app = scene();
    let rival = actors(&mut app)[1];
    app.world_mut().write_message(Start::Duel(Opponent::Cpu));
    app.update();
    let id = app.world().get::<Avatar>(rival).unwrap();
    let [skin, band] = id.parts;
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
            session.previous[..2].copy_from_slice(&session.game.sides().each_ref().map(|f| f.body));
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
            &w.get::<MeshMaterial3d<StandardMaterial>>(band).unwrap().0,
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
    assert_eq!(children.len(), 4);
    let meshes = world.resource::<Assets<Mesh>>();
    for child in children.iter() {
        if world.get::<Visibility>(child) == Some(&Visibility::Hidden) {
            // 拳銃専用の右腕には別の保持位置を使う。
            continue;
        }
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

#[test]
fn uniforms_use_the_same_fabric_regions_in_both_views_and_keep_skin_plain() {
    for [body, band] in [
        outfit::tailor(0, true),
        outfit::tailor(0, false),
        outfit::tailor(1, true),
        outfit::tailor(1, false),
        arm::hand(),
    ] {
        // 識別布は地区と共用している帆布に UV0 を使う。
        assert!(!band.contains_attribute(Mesh::ATTRIBUTE_UV_1));
        let Some(Values::Float32x2(uv)) = body.attribute(Mesh::ATTRIBUTE_UV_1) else {
            panic!("本体の模様には第2のUVが必要");
        };
        let mut used = [false; 5];
        assert_eq!(uv.len(), body.count_vertices());
        for &[u, v] in uv {
            assert!(u.is_finite());
            // 最小のミップマップでも隣の模様が混ざらない余白を確保する。
            let region = match v * 512. {
                7.99..=248.01 => 0,
                263.99..=376.01 => 1,
                391.99..=440.01 => 2,
                480. => 3,
                504. => 4,
                _ => panic!("領域外のV座標 {v}"),
            };
            used[region] = true;
        }
        assert!(used[0] && used[1] && used[2]);
        if body.contains_attribute(Mesh::ATTRIBUTE_JOINT_INDEX) {
            assert!(used[3]);
        }
    }
}

#[test]
fn team_colours_survive_the_distance_switch_on_all_sides() {
    for player in 0..2 {
        for close in [true, false] {
            let [_, band] = outfit::tailor(player, close);
            let Some(Values::Float32x3(points)) = band.attribute(Mesh::ATTRIBUTE_POSITION) else {
                panic!()
            };
            let Some(Values::Uint16x4(joints)) = band.attribute(Mesh::ATTRIBUTE_JOINT_INDEX) else {
                panic!()
            };
            let visible = |joint: usize, side: fn(Vec3) -> bool| {
                points
                    .iter()
                    .zip(joints)
                    .any(|(p, j)| j[0] as usize == joint && side(Vec3::from(*p)))
            };
            // 体格ごとに胸の厚みが異なる。中央の識別布が残っているかを調べる。
            assert!(visible(rig::CHEST, |p| p.z < -0.15
                && p.y > 1.3
                && p.x.abs() < 0.08));
            assert!(visible(rig::CHEST, |p| p.z > 0.2
                && p.y > 1.3
                && p.x.abs() < 0.08));
            for side in SIDES {
                assert!(visible(side.upper, |p| p.x.abs() > 0.25));
            }
        }
    }
}

#[test]
fn hands_clear_the_thigh_pouches_during_a_stride() {
    let floor = CollisionWorld::default();
    for (player, fit) in rig::FIT.iter().enumerate() {
        let [body, _] = outfit::tailor(player, true);
        let Some(Values::Float32x3(points)) = body.attribute(Mesh::ATTRIBUTE_POSITION) else {
            panic!()
        };
        let Some(Values::Uint16x4(joints)) = body.attribute(Mesh::ATTRIBUTE_JOINT_INDEX) else {
            panic!()
        };
        for side in SIDES {
            let fingers: Vec<_> = points
                .iter()
                .zip(joints)
                .filter(|(_, j)| j[0] as usize == side.wrist)
                .map(|(p, _)| Vec3::from(*p) - REST[side.wrist])
                .collect();
            assert!(!fingers.is_empty());
            // 腿ボーンから見たポーチの中心。面取りした縁を除く内側だけを調べる。
            let center = Vec3::new(0.1 * side.sign, -0.238, -0.003);
            let half = Vec3::new(0.07, 0.072, 0.03);
            let unturn = Quat::from_rotation_y(1.29 * side.sign);
            for velocity in [
                Vec3::ZERO,
                Vec3::NEG_Z * 4.8,
                Vec3::NEG_Z * 7.,
                Vec3::X * 4.8,
            ] {
                let mut gait = Gait::default();
                for frame in 0..72 {
                    let sample = Sample {
                        velocity,
                        position: velocity * (frame as f32 / 60.),
                        ..standing(player)
                    };
                    let pose = gait.update(sample, 1. / 60., &floor);
                    let leg = pose[side.thigh];
                    let hand = pose[side.wrist];
                    for &point in &fingers {
                        let p = leg.rotation.inverse()
                            * (hand.transform_point(point) - leg.translation);
                        let local = unturn * (p / Vec3::new(fit.leg, 1., fit.leg) - center);
                        assert!(
                            !local.abs().cmplt(half).all(),
                            "player={player} {velocity} frame={frame}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn rifle_meshes_inherit_only_the_opposing_camera_layer_when_loaded() {
    use bevy::world_serialization::{WorldInstanceReady, WorldInstanceSpawner};
    let mut app = scene();
    let actors = actors(&mut app);
    let world = app.world_mut();
    for (player, id) in actors.into_iter().enumerate() {
        let hand = world.get::<Avatar>(id).unwrap().joints[SIDES[1].wrist];
        let gun = *world.get::<Children>(hand).unwrap().first().unwrap();
        assert_eq!(world.get::<Visibility>(gun), Some(&Visibility::Hidden));
        assert!(world.get::<WorldAssetRoot>(gun).is_some());
        let transform = world.get::<Transform>(gun).unwrap();
        assert_eq!(transform.translation, -stance::GRIP);

        // glTF が生成する階層と同じく、直下の部品とさらに深い階層の部品を置く。
        let body = world.spawn((Mesh3d::default(), ChildOf(gun))).id();
        let node = world.spawn((Transform::IDENTITY, ChildOf(gun))).id();
        let magazine = world.spawn((Mesh3d::default(), ChildOf(node))).id();
        let instance_id = WorldInstanceSpawner::default().spawn(Handle::<WorldAsset>::default());
        world.trigger(WorldInstanceReady {
            entity: gun,
            instance_id,
        });
        world.flush();
        for mesh in [body, magazine] {
            assert_eq!(
                world.get::<RenderLayers>(mesh),
                Some(&RenderLayers::layer(player + 1))
            );
        }
        assert_eq!(world.get::<Visibility>(gun), Some(&Visibility::Inherited));
    }
}

#[test]
fn both_hands_follow_the_same_grip_without_stretching_the_arms() {
    let world = CollisionWorld::default();
    let [left, right] = SIDES;
    for player in 0..2 {
        for angle in [-1.5, -0.6, 0., 0.6, 1.5] {
            for (velocity, crouch, grounded) in [
                (Vec3::ZERO, 0., true),
                (Vec3::ZERO, 1., true),
                (Vec3::NEG_Z * 7., 0., true),
                (Vec3::Z * 4.8, 0., true),
                (Vec3::X * 4.8, 0., true),
                (Vec3::NEG_X * 2.4, 1., true),
                (Vec3::NEG_Z * 5., 0., false),
            ] {
                let mut gait = Gait::default();
                for i in 0..90 {
                    let sample = Sample {
                        position: velocity * (i as f32 / 60.),
                        pitch: angle,
                        velocity,
                        grounded,
                        crouch,
                        active: (20..60).contains(&i),
                        flinch: f32::from((34..40).contains(&i)),
                        ..standing(player)
                    };
                    let pose = gait.update(sample, 1. / 60., &world);
                    let stock = pose[right.wrist];
                    let support = pose[left.wrist];
                    let offset = stance::SUPPORT - stance::GRIP;
                    assert!(support.translation.distance(stock.transform_point(offset)) < 1e-5);
                    assert_eq!(stock.rotation, support.rotation);
                    for arm in SIDES {
                        for (a, b) in [(arm.upper, arm.elbow), (arm.elbow, arm.wrist)] {
                            let d = pose[a].translation.distance(pose[b].translation);
                            assert!(
                                (d - REST[a].distance(REST[b])).abs() < 0.0001,
                                "player {player}, {a} {b}, {d}m, pitch {angle}, {i}, {velocity}"
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn bringing_the_barrel_in_near_a_wall_does_not_shift_the_feet() {
    let open = CollisionWorld::default();
    let [left, right] = SIDES;
    for player in 0..2 {
        for degrees in [-90_f32, -65., -40., 0., 25., 90., 180.] {
            let yaw = degrees.to_radians();
            let facing = Quat::from_rotation_y(yaw);
            for (pitch, crouch, active) in [
                (0., 0., false),
                (0., 0., true),
                (-0.5, 0., true),
                (0.5, 0., true),
                (0., 1., true),
            ] {
                let s = Sample {
                    yaw,
                    pitch,
                    crouch,
                    active,
                    ..standing(player)
                };
                let rest = Gait::default().update(s, 0., &open);
                // 対角線上でも腕を畳む範囲（中心から約33 cm + 半径90 cm）の外まで確かめる。
                for cm in 35..=125 {
                    let d = cm as f32 * 0.01;
                    let wall = Aabb::from_center_half_extents(
                        Vec3::new(0., 1., -d - 0.03),
                        Vec3::new(1., 1., 0.03),
                    );
                    let blocked = CollisionWorld {
                        boxes: vec![wall],
                        ..default()
                    };
                    let pose = Gait::default().update(s, 0., &blocked);
                    let hand = pose[right.wrist];
                    let tip = facing * hand.transform_point(stance::MUZZLE - stance::GRIP);
                    assert!(
                        -tip.z < d,
                        "player={player} {pitch} {crouch} {active} {yaw} {cm} {tip}"
                    );
                    assert_eq!(pose[left.ankle], rest[left.ankle]);
                    assert_eq!(pose[right.ankle], rest[right.ankle]);
                    if cm == 125 || degrees == 180. {
                        assert_eq!(hand, rest[right.wrist]);
                    }
                }
            }
        }
    }
}

#[test]
fn crawl_vault_and_fall_are_articulated_and_respawn_starts_clean() {
    use edge_shared::duel::RESPAWN_TICKS;
    let world = CollisionWorld::default();
    for team in 0..2 {
        let pose = |sample| Gait::default().update(sample, 0., &world);
        let base = standing(team);
        let crawl = pose(Sample {
            prone: 1.,
            crouch: 1.,
            ..base
        });
        let vault = pose(Sample {
            vaulting: true,
            grounded: false,
            ..base
        });
        let down = pose(Sample { fall: 1., ..base });
        assert!((crawl[EYES].translation.y - edge_shared::movement::PRONE_EYE).abs() < 0.055);
        assert!(down[HEAD].translation.y < 0.29 && down[EYES].scale.y < 0.1);
        assert!(SIDES.iter().all(|s| crawl[s.ankle].translation.z > 0.89));
        assert!(SIDES.iter().any(|s| vault[s.ankle].translation.y > 0.48));
        for p in [crawl, vault, down] {
            assert!(
                p.iter()
                    .all(|t| t.rotation.is_normalized() && t.translation.is_finite())
            );
            for s in SIDES {
                for pair in [
                    [s.upper, s.elbow],
                    [s.elbow, s.wrist],
                    [s.thigh, s.knee],
                    [s.knee, s.ankle],
                ] {
                    let [i, j] = pair;
                    let actual = p[i].translation.distance(p[j].translation);
                    let length = REST[i].distance(REST[j]);
                    assert!((actual - length).abs() < 0.001, "{i} {j} {actual} {length}");
                }
            }
        }
    }
    assert!(tactics::visible(RESPAWN_TICKS));
    assert!(!tactics::visible(1));
    assert!(tactics::visible(0));
    assert_eq!(tactics::fall(0, 0.8), 0.);
}

#[test]
fn torso_and_neck_stay_connected_as_the_knees_and_elbows_fold() {
    use rig::CHEST;
    let world = CollisionWorld::default();
    let spine = REST[CHEST].distance(REST[HIPS]);
    // 端点だけでは腰と胸の時間差による伸縮や、動き始めの肘の跳びを検出できない。
    let check = |sample: &dyn Fn(f32) -> Sample| {
        let mut gait = Gait::default();
        let mut previous = gait.update(sample(0.), 0., &world);
        for frame in 1..=120 {
            let pose = gait.update(sample(frame as f32 / 120.), 1. / 120., &world);
            let length = pose[HIPS].translation.distance(pose[CHEST].translation);
            let neck = pose[CHEST].transform_point(REST[HEAD] - REST[CHEST]);
            assert!((length - spine).abs() < 0.001, "腰から胸 {frame} {length}");
            assert!(neck.distance(pose[HEAD].translation) < 0.001, "首 {frame}");
            for (i, (before, after)) in previous.iter().zip(&pose).enumerate() {
                let step = before.translation.distance(after.translation);
                assert!(step < 0.08, "関節 {i} 段階 {frame} 移動 {step}");
                assert!(after.translation.y > 0., "床下の関節 {i} 段階 {frame}");
                assert!(after.rotation.is_normalized());
            }
            previous = pose;
        }
    };
    for side in 0..2 {
        let base = standing(side);
        check(&|fall| Sample { fall, ..base });
        for loadout in edge_shared::weapon::WeaponKind::ALL {
            let moving = Sample {
                loadout,
                crouch: 1.,
                velocity: Vec3::X * 1.15,
                ..base
            };
            check(&|prone| Sample {
                prone,
                position: moving.velocity * prone,
                ..moving
            });
            check(&|fall| Sample { fall, ..moving });
            check(&|fall| Sample {
                fall,
                prone: 1.,
                reload: 0.5,
                ..moving
            });
            check(&|reload| Sample {
                loadout,
                reload,
                ..base
            });
        }
    }
}

#[test]
fn unreachable_targets_do_not_stretch_or_collapse_the_forearm() {
    let mut pose = rig::rest_pose();
    let arm = SIDES[1];
    let chain = [arm.upper, arm.elbow, arm.wrist];
    let start = REST[arm.upper];
    for goal in [start, start + Vec3::X * 2.] {
        rig::solve_limb(
            &mut pose,
            chain,
            start,
            rig::Limb {
                target: Transform::from_translation(goal),
                pole: Vec3::Z,
                twist: Quat::IDENTITY,
            },
        );
        for [a, b] in [[arm.upper, arm.elbow], [arm.elbow, arm.wrist]] {
            let actual = pose[a].translation.distance(pose[b].translation);
            assert!((actual - REST[a].distance(REST[b])).abs() < 0.001);
        }
    }
}
