//! 一人称モデルの可動部を、本体の発射・装填結果に追従させる。
mod effects;
mod pose;

use super::{ShotFired, Sights, Weapon, WeaponKind};
use crate::{
    ClientSet,
    duel::{DuelCue, Opponent},
    map::ViewModel,
    player::{Player, SimState},
    round::{Round, Screen},
};
pub(crate) use Part::{SupportHand, TriggerHand};
use bevy::{prelude::*, transform::TransformSystems, world_serialization::WorldInstanceReady};
use pose::Motion;

pub(crate) struct WeaponViewPlugin;

impl Plugin for WeaponViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Motion>()
            .init_resource::<Ports>()
            .add_systems(PostStartup, effects::prepare.after(crate::map::harbor))
            .add_observer(bind)
            .add_systems(Update, super::armory::equip.after(crate::round::begin))
            .add_systems(
                PostUpdate,
                (advance, animate, effects::present)
                    .chain()
                    .after(ClientSet::Present)
                    .before(TransformSystems::Propagate),
            );
    }
}

#[derive(Component)]
pub(crate) enum Part {
    SupportHand,
    TriggerHand,
    Bolt(Transform),
    Magazine(Transform),
}

/// ソケットは GLB 内で本体の直下にあり、銃と同じローカル座標を使う。
#[derive(Resource, Default)]
struct Ports {
    rear: Vec3,
    front: Vec3,
    eject: Vec3,
    muzzle: Vec3,
    support: Vec3,
    magazine: Vec3,
}

impl Ports {
    fn sight(&self, kind: WeaponKind) -> Transform {
        let forward = (self.front - self.rear)
            .try_normalize()
            .unwrap_or(Vec3::NEG_Z);
        let rotation = Quat::from_rotation_arc(forward, Vec3::NEG_Z);
        // 照門の少し上を通り、照星の先端を画面中央に合わせる。
        let distance = if kind == WeaponKind::Wren {
            0.337
        } else {
            0.21
        };
        let origin = Vec3::new(0., -0.001, -distance) - rotation * self.rear;
        Transform::from_translation(origin).with_rotation(rotation)
    }
}

fn bind(
    ready: On<WorldInstanceReady>,
    views: Query<(), With<ViewModel>>,
    children: Query<&Children>,
    nodes: Query<(&Name, &Transform)>,
    mut ports: ResMut<Ports>,
    mut commands: Commands,
) {
    if !views.contains(ready.entity) {
        return;
    }
    for entity in children.iter_descendants(ready.entity) {
        let Ok((name, rest)) = nodes.get(entity) else {
            continue;
        };
        match name.as_str() {
            "bolt" | "slide" => {
                commands.entity(entity).insert(Part::Bolt(*rest));
            }
            "magazine" => {
                commands.entity(entity).insert(Part::Magazine(*rest));
            }
            "socket_sight_rear" => ports.rear = rest.translation,
            "socket_sight_front" => ports.front = rest.translation,
            "socket_grip_support" => ports.support = rest.translation,
            "socket_magazine" => ports.magazine = rest.translation,
            "socket_ejection" => ports.eject = rest.translation,
            "socket_muzzle" => ports.muzzle = rest.translation,
            _ => {}
        }
    }
}

fn advance(
    mut motion: ResMut<Motion>,
    time: Res<Time>,
    round: Res<Round>,
    state: Single<&SimState, With<Player>>,
    weapon: Res<Weapon>,
    mut shots: MessageReader<ShotFired>,
    mut cues: MessageReader<DuelCue>,
) {
    let solo = shots.read().last().is_some();
    let duel = cues.read().filter(|cue| cue.fired[0]).count() > 0;
    if round.screen != Screen::Playing
        || round
            .duel()
            .is_some_and(|d| !d.game.fighters()[0].alive() || d.opponent == Opponent::Local)
    {
        *motion = Motion::default();
        return;
    }
    let reload = weapon.state.reload_remaining.map_or(0., |time| {
        (1. - time / weapon.spec.reload_seconds).clamp(0., 1.)
    });
    motion.kind = weapon.spec.kind;
    motion.update(
        time.delta_secs(),
        &state.current,
        reload,
        if round.duel().is_some() { duel } else { solo },
        weapon.state.shots_fired,
    );
}

// 手元全体を視点の近くに置く。同じ比率で奥行きと寸法を縮めて見た目を保ち、
// 前を向いた状態で半径35cmのプレイヤーが壁に密着しても銃身を壁の手前に収める。
fn close_to_eye(mut transform: Transform) -> Transform {
    transform.translation *= 0.39;
    transform.scale *= 0.39;
    transform
}

fn animate(
    motion: Res<Motion>,
    ports: Res<Ports>,
    sights: Res<Sights>,
    mut model: Single<&mut Transform, With<ViewModel>>,
    mut parts: Query<(&Part, &mut Transform, Option<&mut Visibility>), Without<ViewModel>>,
) {
    let pose = motion.pose(sights.lift(0), &ports);
    model.set_if_neq(close_to_eye(pose.root));
    for (part, mut local, visible) in &mut parts {
        local.set_if_neq(match part {
            Part::SupportHand => pose.hand,
            Part::TriggerHand => {
                if let Some(mut visible) = visible {
                    visible.set_if_neq(if motion.kind == WeaponKind::Wren {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    });
                }
                continue;
            }
            Part::Bolt(rest) => Transform::from_translation(rest.translation + pose.bolt)
                .with_rotation(rest.rotation)
                .with_scale(rest.scale),
            Part::Magazine(rest) => Transform {
                translation: rest.translation + pose.pull,
                ..*rest
            },
        });
    }
}
