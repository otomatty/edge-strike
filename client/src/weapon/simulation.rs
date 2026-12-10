//! 固定刻みの武器判定をプレイヤーと練習用の的につなぐ。

use bevy::prelude::*;
use edge_shared::movement::eye_height;

use super::{WeaponEvent, WeaponInput, WeaponSpec, WeaponState, yaw_recoil};
use crate::{
    SimSet,
    hit::{self, HitKind, HitQuery, HitResult, TargetVolume},
    input::{LookAngles, PlayerIntent},
    map::MapCollision,
    player::{MoveTuningRes, Player, SimState, ViewKick, advance_player},
    target::{Target, TargetHit, advance_targets},
};

#[derive(Resource, Debug)]
pub struct Weapon {
    pub spec: WeaponSpec,
    pub state: WeaponState,
}

impl Default for Weapon {
    fn default() -> Self {
        let spec = WeaponSpec::KESTREL;
        Self {
            spec,
            state: WeaponState::new(&spec),
        }
    }
}

#[derive(Message, Debug, Clone, Copy)]
pub struct ShotFired {
    pub origin: Vec3,
    pub direction: Vec3,
    pub hit: Option<HitResult>,
}

pub struct WeaponPlugin;

impl Plugin for WeaponPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Weapon>()
            .add_message::<ShotFired>()
            .add_systems(
                FixedUpdate,
                advance_weapon
                    .after(advance_player)
                    .after(advance_targets)
                    .in_set(SimSet::Advance),
            )
            .add_systems(Update, recover_view_kick);
    }
}

fn advance_weapon(
    mut weapon: ResMut<Weapon>,
    (time, intent): (Res<Time<Fixed>>, Res<PlayerIntent>),
    (player, look, mut kick): (
        Single<&SimState, With<Player>>,
        Res<LookAngles>,
        ResMut<ViewKick>,
    ),
    (collision, tuning): (Res<MapCollision>, Res<MoveTuningRes>),
    mut targets: Query<&mut Target>,
    mut volumes: Local<Vec<TargetVolume>>,
    (mut shots, mut hits): (MessageWriter<ShotFired>, MessageWriter<TargetHit>),
) {
    let spec = weapon.spec;
    let input = WeaponInput {
        trigger_held: intent.fire_held,
        reload_pressed: intent.reload_pressed,
    };
    for event in weapon.state.tick(&spec, input, time.delta_secs()) {
        let WeaponEvent::Fired { shot_index } = event else {
            continue;
        };

        volumes.clear();
        volumes.extend(targets.iter().filter_map(Target::volume));
        let origin = player.current.position + Vec3::Y * eye_height(&player.current, &tuning.0);
        let direction = kick.rotation(&look) * Vec3::NEG_Z;
        let hit = hit::hitscan(&HitQuery {
            origin,
            direction,
            max_distance: spec.max_range,
            world: &collision.0,
            targets: &volumes,
        });
        shots.write(ShotFired {
            origin,
            direction,
            hit,
        });
        if let Some(HitKind::Target(id)) = hit.map(|result| result.kind)
            && let Some(mut target) = targets.iter_mut().find(|target| target.id == id)
        {
            hits.write(target.take_damage(spec.damage));
        }

        // 今の視線で判定してから、この弾の反動を次の視線に反映する。
        let limit = spec.recoil_max_pitch;
        kick.pitch = (kick.pitch + spec.recoil_pitch).min(limit);
        kick.yaw = (kick.yaw + spec.recoil_yaw * yaw_recoil(shot_index)).clamp(-limit, limit);
    }
}

fn recover_view_kick(time: Res<Time>, weapon: Res<Weapon>, mut kick: ResMut<ViewKick>) {
    let decay = (-weapon.spec.recoil_recovery * time.delta_secs()).exp();
    kick.pitch *= decay;
    kick.yaw *= decay;
}
