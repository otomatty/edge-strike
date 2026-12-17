//! 一人称の手元と対戦中の兵士。姿勢、服の色、表示する層はすべてクライアントで決める。
mod arm;
mod contact;
mod geometry;
mod motion;
mod outfit;
mod portrait;
mod rig;
mod stance;
mod tactics;
#[cfg(test)]
mod tests;
mod textile;

use super::{Opponent, Status};
use crate::{
    map::{DuelCollision, HarborMaterials},
    round::{Round, Screen},
};
use bevy::{
    camera::visibility::{DynamicSkinnedMeshBounds, RenderLayers},
    mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
    prelude::*,
};
use edge_shared::{duel::team, movement::MoveTuning};
use motion::{Gait, Sample};
use rig::{COUNT, REST};

#[derive(Component)]
pub(super) struct PoseNode;

#[derive(Component)]
pub(super) struct Avatar {
    seat: usize,
    joints: [Entity; COUNT],
    parts: [Entity; 2],
    shadows: [Entity; 2],
    near: [Handle<Mesh>; 2],
    far: [Handle<Mesh>; 2],
    detailed: bool,
    gait: Gait,
}

#[derive(Resource)]
pub(super) struct Paint {
    teams: [Handle<StandardMaterial>; 2],
    flash: Handle<StandardMaterial>,
    shield: Handle<StandardMaterial>,
    pulse: Handle<StandardMaterial>,
}

impl Paint {
    fn select(
        &self,
        side: usize,
        shield: bool,
        hit: bool,
        pulse: bool,
    ) -> &Handle<StandardMaterial> {
        if shield {
            &self.shield
        } else if hit {
            &self.flash
        } else if pulse {
            &self.pulse
        } else {
            &self.teams[side]
        }
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct AvatarAssets<'w> {
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
    images: ResMut<'w, Assets<Image>>,
    bindposes: ResMut<'w, Assets<SkinnedMeshInverseBindposes>>,
}

pub(super) fn spawn(
    commands: Commands,
    assets: AvatarAssets,
    harbor: Res<HarborMaterials>,
    server: Res<AssetServer>,
    view: Single<Entity, With<crate::map::ViewModel>>,
) {
    let rifle = server.load(GltfAssetLabel::Scene(0).from_asset("weapons/ar_kite_lod1.glb"));
    assets.spawn_players(
        commands,
        harbor.canvas.clone(),
        &harbor.contact,
        *view,
        rifle,
    );
}

impl AvatarAssets<'_> {
    fn spawn_players(
        self,
        mut commands: Commands,
        canvas: Option<Handle<Image>>,
        shade: &Handle<StandardMaterial>,
        view: Entity,
        rifle: Handle<WorldAsset>,
    ) {
        let Self {
            mut meshes,
            mut materials,
            mut images,
            mut bindposes,
        } = self;
        let inverse_bindposes = bindposes.add(SkinnedMeshInverseBindposes::from(
            REST.map(|point| Mat4::from_translation(-point)).to_vec(),
        ));
        // 日陰の顔や濃い生地にもわずかな環境光を残す。補間する4色は暖色の肌と寒色の服に共用。
        let fill = images.add(indirect_light());
        let body = materials.add(StandardMaterial {
            base_color_texture: Some(images.add(textile::atlas())),
            base_color_channel: bevy::mesh::UvChannel::Uv1,
            emissive_texture: Some(fill),
            emissive: LinearRgba::rgb(0.17, 0.16, 0.15),
            metallic_roughness_texture: Some(images.add(textile::finish_map())),
            metallic_roughness_channel: bevy::mesh::UvChannel::Uv1,
            metallic: 1.,
            perceptual_roughness: 1.,
            reflectance: 0.25,
            ..default()
        });
        let mut fabric = |[r, g, b]: [u8; 3], glow: f32| {
            // 地区と共用の帆布は生成り色なので、青とオレンジを保つよう補正する。
            let dye = Color::srgb_u8(r, g, b).to_linear();
            let color = LinearRgba::rgb(dye.red * 1.80, dye.green * 2.12, dye.blue * 3.33);
            materials.add(StandardMaterial {
                base_color: color.into(),
                emissive: color * glow,
                base_color_texture: canvas.clone(),
                emissive_texture: canvas.clone(),
                perceptual_roughness: 0.67,
                reflectance: 0.3,
                ..default()
            })
        };
        let paint = Paint {
            teams: [fabric([21, 154, 255], 0.33), fabric([255, 91, 19], 0.29)],
            flash: fabric([255, 255, 255], 0.93),
            shield: fabric([40, 254, 172], 0.58),
            pulse: fabric([255, 211, 39], 0.49),
        };
        // 視点用モデルと一緒に非表示にすれば、画面分割時に相手の視点へ映り込まない。
        for (mesh, material) in arm::hand().into_iter().zip([&body, &paint.teams[0]]) {
            commands.spawn((
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(material.clone()),
                bevy::light::NotShadowCaster,
                ChildOf(view),
                crate::weapon::SupportHand,
            ));
        }
        for (mesh, material) in arm::trigger().into_iter().zip([&body, &paint.teams[0]]) {
            commands.spawn((
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(material.clone()),
                bevy::light::NotShadowCaster,
                ChildOf(view),
                Visibility::Hidden,
                crate::weapon::TriggerHand,
            ));
        }
        let contact_mesh = meshes.add(contact::mesh());
        // 同じ陣営の兵士は服と装具の両LODを共用し、関節と姿勢だけ個別に持つ。
        let outfits = [0, 1].map(|side| {
            [true, false].map(|detail| outfit::tailor(side, detail).map(|m| meshes.add(m)))
        });
        for seat in 0..edge_shared::duel::MAX_FIGHTERS {
            let side = team(seat);
            let uniform = &paint.teams[side];
            let [near, far] = outfits[side].clone();
            let root = commands
                .spawn((Transform::IDENTITY, Visibility::Hidden))
                .id();
            // 各関節はアバター原点からの姿勢を持つ。階層を深くせずに左右の脚を独立して解く。
            let joints = REST.map(|center| {
                commands
                    .spawn((PoseNode, Transform::from_translation(center), ChildOf(root)))
                    .id()
            });
            stance::equip(&mut commands, &joints, seat, rifle.clone());
            let parts = std::array::from_fn(|i| {
                commands
                    .spawn((
                        Mesh3d(near[i].clone()),
                        MeshMaterial3d(if i == 0 {
                            body.clone()
                        } else {
                            uniform.clone()
                        }),
                        layers(seat),
                        SkinnedMesh {
                            inverse_bindposes: inverse_bindposes.clone(),
                            joints: joints.to_vec(),
                        },
                        DynamicSkinnedMeshBounds,
                        ChildOf(root),
                    ))
                    .id()
            });
            let shadows = std::array::from_fn(|_| {
                commands
                    .spawn((
                        PoseNode,
                        Mesh3d(contact_mesh.clone()),
                        MeshMaterial3d(shade.clone()),
                        Visibility::Hidden,
                        bevy::light::NotShadowCaster,
                        layers(seat),
                        ChildOf(root),
                    ))
                    .id()
            });
            commands.entity(root).insert(Avatar {
                seat,
                joints,
                parts,
                shadows,
                near,
                far,
                detailed: true,
                gait: default(),
            });
        }
        commands.insert_resource(paint);
    }
}

// 1人目のカメラからは自分以外を表示する。分割の2人目から見えるのは1人目のみ。
fn layers(seat: usize) -> RenderLayers {
    RenderLayers::layer(if seat == 0 { 1 } else { 2 })
}

fn indirect_light() -> Image {
    use bevy::{
        asset::RenderAssetUsages,
        render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    };
    let mut image = Image::new(
        Extent3d {
            width: 2,
            height: 2,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        vec![
            0, 0, 0, 255, 255, 91, 0, 255, 0, 140, 255, 255, 255, 255, 255, 255,
        ],
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = bevy::image::ImageSampler::linear();
    image
}

impl Avatar {
    fn detail(
        &mut self,
        distance: f32,
        parts: &mut Query<(&mut Mesh3d, &mut MeshMaterial3d<StandardMaterial>)>,
    ) {
        // 境界付近を往復しても毎フレーム切り替わらないよう、戻り側に余裕を持たせる。
        let near = distance < if self.detailed { 19. } else { 16. };
        if self.detailed != near {
            self.detailed = near;
            let meshes = if near { &self.near } else { &self.far };
            for (&id, mesh) in self.parts.iter().zip(meshes) {
                if let Ok((mut current, _)) = parts.get_mut(id) {
                    current.0 = mesh.clone();
                }
            }
        }
    }
}

/// 出撃位置は遮蔽物に囲まれるので、初めて敵や味方を見た瞬間にスキニングの
/// パイプラインを作ると一時的に銃だけ見える。読み込み画面の裏で1体分を準備する。
pub(super) fn prepare(
    mut commands: Commands,
    round: Res<Round>,
    frames: Option<Res<super::ReadyFrames>>,
    actors: Query<&Avatar>,
    mut preparing: Local<bool>,
) {
    use bevy::camera::visibility::NoFrustumCulling;
    let loading = round.duel().is_some() && round.loading(frames.as_deref());
    if *preparing == loading {
        return;
    }
    let Some(actor) = actors.iter().find(|actor| actor.seat == 1) else {
        return;
    };
    for id in actor.parts {
        let mut part = commands.entity(id);
        if loading {
            part.insert((Visibility::Visible, NoFrustumCulling));
        } else {
            part.remove::<NoFrustumCulling>()
                .insert(Visibility::Inherited);
        }
    }
    *preparing = loading;
}

pub(super) fn present(
    round: Res<Round>,
    (fixed, time): (Res<Time<Fixed>>, Res<Time>),
    world: Res<DuelCollision>,
    paint: Res<Paint>,
    mut actors: Query<(&mut Avatar, &mut Transform, &mut Visibility), Without<PoseNode>>,
    mut nodes: Query<(&mut Transform, Option<&mut Visibility>), With<PoseNode>>,
    mut parts: Query<(&mut Mesh3d, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    if round.screen == Screen::Pause {
        return;
    }
    let fraction = fixed.overstep_fraction();
    for (mut actor, mut root, mut visibility) in &mut actors {
        let i = actor.seat;
        let Some(session) = round.duel().filter(|s| {
            round.screen == Screen::Playing
                && (i != 0 || s.opponent == Opponent::Local)
                && s.game
                    .fighters()
                    .get(i)
                    .is_some_and(|f| tactics::visible(f.respawn_ticks))
                && !matches!(
                    s.network_status(),
                    Some(Status::Connecting | Status::Preparing | Status::Waiting)
                )
        }) else {
            if *visibility != Visibility::Hidden {
                *visibility = Visibility::Hidden;
                actor.gait = default();
            }
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        let fighter = &session.game.fighters()[i];
        let body = fighter.body;
        let previous = session.previous[i];
        let fall = tactics::fall(fighter.respawn_ticks, fraction);
        root.translation = previous.position.lerp(body.position, fraction);
        root.rotation = Quat::from_rotation_y(fighter.yaw);
        if fall > 0. && !body.on_ground {
            let ground = contact::surface(&world.0, body.position).0;
            root.translation.y = (root.translation.y - 4.905 * (fall * 0.86).powi(2)).max(ground);
        }
        let tuning = MoveTuning::DEFAULT;
        let height = previous.eye_height.lerp(body.eye_height, fraction);
        // ヒット時は胸と頭だけを動かす。補間で足がずれないよう下半身は通常のまま。
        let remaining = (session.hit_ticks[i] as f32 - fraction).max(0.) / super::HIT_TICKS as f32;
        let sample = Sample {
            side: team(i),
            loadout: fighter.loadout,
            position: root.translation,
            velocity: body.velocity,
            yaw: fighter.yaw,
            pitch: fighter.pitch,
            crouch: ((tuning.standing_eye_height - height)
                / (tuning.standing_eye_height - tuning.crouching_eye_height))
                .clamp(0., 1.),
            prone: ((tuning.crouching_eye_height - height)
                / (tuning.crouching_eye_height - edge_shared::movement::PRONE_EYE))
                .clamp(0., 1.),
            vaulting: body.vaulting,
            fall,
            reload: fighter.weapon.reload_remaining.map_or(0., |t| {
                (1. - t / fighter.loadout.spec().reload_seconds).clamp(0., 1.)
            }),
            grounded: body.on_ground,
            active: session.firing_ticks[i] > 0,
            flinch: (remaining * std::f32::consts::PI).sin(),
        };
        let pose = actor.gait.update(sample, time.delta_secs(), &world.0);
        for (&id, transform) in actor.joints.iter().zip(pose) {
            if let Ok((mut joint, _)) = nodes.get_mut(id) {
                joint.set_if_neq(transform);
            }
        }
        actor.detail(
            root.translation
                .distance(session.game.fighters()[usize::from(i == 0)].body.position),
            &mut parts,
        );
        for (side, id) in rig::SIDES.into_iter().zip(actor.shadows) {
            if let Ok((mut transform, Some(mut shown))) = nodes.get_mut(id) {
                let contact = (actor.detailed && fall < 0.32 && sample.prone < 0.5)
                    .then(|| contact::place(pose[side.ankle], sample, &world.0))
                    .flatten();
                if let Some(t) = contact {
                    transform.set_if_neq(t);
                    shown.set_if_neq(Visibility::Inherited);
                } else {
                    shown.set_if_neq(Visibility::Hidden);
                }
            }
        }
        if let Ok((_, mut band)) = parts.get_mut(actor.parts[1]) {
            let color = paint.select(
                team(i),
                fighter.shield_ticks > 0,
                session.hit_ticks[i] > 0,
                session.firing_ticks[i] > 0,
            );
            if &band.0 != color {
                band.0 = color.clone();
            }
        }
    }
}
