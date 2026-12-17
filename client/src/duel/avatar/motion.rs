//! 足の接地位置を先に決め、太腿とすねの長さから膝の位置を解く。
//! 描画用の姿勢のみを更新し、移動や通信の入力には触れない。
use super::{
    contact::surface,
    rig::*,
    stance::{Carry, near_cover},
};
use bevy::prelude::*;
use edge_shared::movement::{CollisionWorld, STEP_HEIGHT};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Default)]
pub(super) struct Sample {
    pub side: usize,
    pub loadout: edge_shared::weapon::WeaponKind,
    pub position: Vec3,
    pub velocity: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub crouch: f32,
    pub grounded: bool,
    pub flinch: f32,
    pub active: bool,
    pub prone: f32,
    pub vaulting: bool,
    pub fall: f32,
    pub reload: f32,
}

#[derive(Default)]
pub(super) struct Gait {
    last: Option<Vec3>,
    phase: f32,
    clock: f32,
    travel: Vec3,
    airborne: f32,
    tension: f32,
    vault: f32,
}

impl Gait {
    fn advance(&mut self, sample: Sample, dt: f32) -> f32 {
        let velocity = sample.velocity.with_y(0.);
        let stride = (1.18 + 0.27 * velocity.length()).min(3.1) - 0.39 * sample.crouch;
        let delta = self.last.map(|p| p.xz().distance(sample.position.xz()));
        // 位置の補正や再出現を大きな一歩にしない。足の位相は描画枚数に依存しない。
        if let Some(distance) = delta.filter(|&d| d < 2.0) {
            if sample.grounded {
                self.phase = (self.phase + distance / stride).fract();
            }
            let weight = 1.0 - (-18. * dt).exp();
            self.travel = self.travel.lerp(velocity, weight);
            self.vault += (f32::from(sample.vaulting) - self.vault) * weight;
            // 動作の始めには素早く腕を引き上げ、終わったら緩やかに戻す。
            let rate = if sample.active { 22. } else { 3.8 };
            self.tension += (f32::from(sample.active) - self.tension) * (1. - (-rate * dt).exp());
            self.airborne += (f32::from(!sample.grounded) - self.airborne) * weight;
        } else {
            self.phase = 0.;
            self.travel = velocity;
            self.vault = f32::from(sample.vaulting);
            self.tension = f32::from(sample.active);
            self.airborne = f32::from(!sample.grounded);
        }
        self.last = Some(sample.position);
        self.clock = (self.clock + dt) % 60.;
        stride
    }

    pub fn update(&mut self, sample: Sample, dt: f32, world: &CollisionWorld) -> Pose {
        let stride = self.advance(sample, dt);
        let facing = Quat::from_rotation_y(sample.yaw);
        let speed = self.travel.length();
        let heading = facing.inverse() * self.travel.normalize_or_zero();
        let moving = (speed / 1.65).min(1.);
        let run = (speed / 7.).min(1.);
        let sprint = ease((speed - 4.8) / 2.2) * (1. - self.airborne);
        let fit = FIT[sample.side];
        let crouch = sample.crouch;
        let backward = heading.z.max(0.);
        let contact = (0.47 - 0.238 * run - 0.088 * crouch) * (1. - 0.09 * backward);
        let cycle = ((self.phase + 0.25 - 0.5 * contact) * TAU).cos();
        let sway = moving * cycle * (1. - self.airborne) * (1. - 1.8 * backward);
        let breath = (self.clock * TAU / 3.).sin();
        let idle = 1. - moving;
        let flinch = sample.flinch;
        let flex = self.tension * (1. - 0.55 * run) * (1. - 0.45 * crouch);
        let lean = 0.11 + 0.14 * sprint + 0.25 * self.vault + 0.36 * crouch + run * 0.19
            - sample.pitch * 0.11
            + breath * 0.009
            + 0.08 * flex
            - 0.11 * flinch;
        // 斜め後ろへ下がる時は、進行方向に背を向けて歩く。
        let twist =
            -heading.x * (0.99 - 1.86 * ease(backward / 0.83)) * moving - 0.3 * idle * fit.stance;
        let lateral = Quat::from_rotation_y(twist) * Vec3::X;
        let hips = Quat::from_rotation_y(twist - 0.12 * sway) * Quat::from_rotation_z(0.025 * sway);
        // 壁際では肩を正面に戻し、左肘を曲げすぎずに胸の前で銃を立てる。
        let fold = near_cover(sample, world);
        let yaw = -0.39 - 0.18 * self.tension + 0.083 * sway + twist * 0.12 + idle * 0.034 * breath
            - 0.11 * flinch * fit.stance;
        let chest = Quat::from_rotation_y(yaw.lerp(-0.025, fold))
            * Quat::from_rotation_x(-lean.lerp(0.09 + 0.22 * crouch + 0.09 * run, fold));
        let bounce = -0.018
            * run
            * (1. - crouch)
            * (1. - self.airborne)
            * ((self.phase * 2. - contact) * TAU).cos();
        let mut pelvis = Vec3::new(
            0.020 * sway + 0.022 * idle * fit.stance,
            REST[HIPS].y - 0.019 - 0.525 * crouch - 0.054 * run + 0.004 * breath + bounce,
            0.034 + 0.168 * crouch + 0.012 * run + 0.064 * crouch * moving,
        );
        let mut feet = [Transform::IDENTITY; 2];
        for (n, side) in SIDES.into_iter().enumerate() {
            let t = (self.phase + 0.5 * n as f32).fract();
            let swing = ((t - contact) / (1. - contact)).max(0.);
            let plant = (t / contact).min(1.);
            let forward = if t < contact {
                0.5 - plant
            } else {
                ease(swing) - 0.5
            };
            // 横移動では腰と足の向きをそろえ、踏み出す幅を小さくする。
            let reach = stride * contact * moving * (1. - 0.24 * heading.x.abs());
            let lift = (PI * swing).sin().powi(2) * moving;
            let width = 0.151 - 0.011 * crouch - 0.048 * moving + 0.044 * heading.x.abs() * moving;
            let foot_yaw = Quat::from_rotation_y(twist - 0.13 * side.sign);
            let mut offset = Quat::from_rotation_y(twist)
                * Vec3::new(
                    side.sign * width,
                    0.,
                    side.sign * (idle * (0.094 + 0.101 * crouch)) * fit.stance,
                )
                + heading * forward * reach;
            // 踵から着いてつま先で離れる。靴を回転した分だけ足首を持ち上げる。
            let roll = if t < contact {
                0.24 * (1. - ease(plant * 3.)) - 0.69 * ease((plant - 0.47) / 0.53)
            } else {
                -0.69 + 0.93 * ease((swing - 0.28) / 0.67)
            };
            let toe = roll
                * (1. - 0.64 * backward)
                * moving
                * (1. - 0.84 * crouch)
                * (1. - heading.x.abs() * 0.57);
            let sole = if toe > 0. { 0.09 } else { -0.20 };
            let ankle = REST[side.ankle].y;
            offset += foot_yaw * Vec3::Z * (sole * (1. - toe.cos()) + ankle * toe.sin());
            // 進行方向を変えても、左右の靴が骨盤の中心を越えて交差しないようにする。
            let outside = lateral * side.sign;
            offset += outside * (0.088 - offset.dot(outside)).max(0.);
            let ground = if sample.grounded {
                let under = sample.position + facing * offset;
                let rise = surface(world, under).0 - sample.position.y;
                if rise >= -STEP_HEIGHT { rise } else { 0. }
            } else {
                0.
            };
            offset.y = ankle * toe.cos()
                + sole * toe.sin()
                + ground
                + lift * (0.087 + 0.124 * run) * (1.48 - swing) * (1. - 0.4 * crouch);
            offset = offset.lerp(
                Vec3::new(
                    side.sign * 0.16,
                    0.27 + 0.075 * side.sign,
                    -0.26 * side.sign,
                ),
                self.airborne,
            );
            let tucked = Vec3::new(0.17 * side.sign, 0.53 + 0.08 * side.sign, -0.29 * side.sign);
            offset = offset.lerp(tucked, self.vault);
            let hip = hips * (REST[side.thigh] - REST[HIPS]);
            let length = REST[side.thigh].y - ankle - 0.001;
            let across = (offset - pelvis - hip).xz().length_squared();
            let down = (length * length - across).max(0.).sqrt();
            // 段を下りる途中で、浮いている片脚に腰全体が引き下げられないようにする。
            if ground < 0. {
                offset.y = offset.y.max(pelvis.y + hip.y - down - 0.02);
            }
            pelvis.y = pelvis.y.min(offset.y - hip.y + down);
            feet[n] = Transform::from_translation(offset)
                .with_rotation(foot_yaw * Quat::from_rotation_x(toe.lerp(-0.4, self.airborne)));
        }
        let mut joints = rest_pose();
        joints[HIPS] = Transform::from_translation(pelvis).with_rotation(hips);
        let torso = pelvis + (REST[CHEST] - REST[HIPS]);
        joints[CHEST] = Transform::from_translation(torso).with_rotation(chest);
        let neck = torso + chest * (REST[HEAD] - REST[CHEST]);
        joints[HEAD] = Transform::from_translation(neck).with_rotation(Quat::from_euler(
            EulerRot::YXZ,
            0.032 * sway,
            sample.pitch.clamp(-0.68, 0.68) - 0.045 * crouch,
            0.018 * breath + 0.095 * flinch * fit.stance,
        ));
        // まばたき中も瞳とまぶたを同じ面に保つ。
        let blink = ((self.clock + 1.1 * sample.side as f32) % 4.0 - 2.6).abs();
        let head = joints[HEAD];
        joints[EYES] =
            Transform::from_translation(neck + head.rotation * (REST[EYES] - REST[HEAD]))
                .with_rotation(head.rotation)
                .with_scale(Vec3::new(
                    1.,
                    0.05 + 0.95 * ease(blink / 0.096) * (1. - 0.64 * flinch),
                    1.,
                ));
        let mut legs = std::array::from_fn(|i| {
            let s = SIDES[i].sign;
            let outward =
                Quat::from_rotation_y(twist - s * (0.14 + crouch * (0.21 + 0.11 * moving)));
            Limb {
                target: feet[i],
                pole: outward * Vec3::NEG_Z,
                twist: outward,
            }
        });
        let mut arms = Carry {
            fold,
            aim: self.tension,
            sway,
            run,
            airborne: self.airborne,
            breath,
        }
        .hold(sample, &joints);
        super::tactics::pose(
            &mut joints,
            sample,
            self.phase,
            self.vault,
            &mut legs,
            &mut arms,
        );
        for ((side, leg), arm) in SIDES.into_iter().zip(legs).zip(arms) {
            let hip = joints[HIPS].transform_point(REST[side.thigh] - REST[HIPS]);
            let shoulder = side.shoulder(joints[CHEST], fit);
            solve_limb(&mut joints, [side.thigh, side.knee, side.ankle], hip, leg);
            solve_limb(
                &mut joints,
                [side.upper, side.elbow, side.wrist],
                shoulder,
                arm,
            );
        }
        joints
    }
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
