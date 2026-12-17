//! 足の接地位置を先に決め、太腿とすねの長さから膝の位置を解く。
//! 描画用の姿勢のみを更新し、移動や通信の入力には触れない。
use super::{contact::surface, rig::*};
use bevy::prelude::*;
use edge_shared::movement::{CollisionWorld, STEP_HEIGHT};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Default)]
pub(super) struct Sample {
    pub side: usize,
    pub position: Vec3,
    pub velocity: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub crouch: f32,
    pub grounded: bool,
    pub flinch: f32,
    pub active: bool,
}

#[derive(Default)]
pub(super) struct Gait {
    last: Option<Vec3>,
    phase: f32,
    clock: f32,
    travel: Vec3,
    airborne: f32,
    tension: f32,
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
            // 動作の始めには素早く腕を引き上げ、終わったら緩やかに戻す。
            let rate = if sample.active { 22. } else { 3.8 };
            self.tension += (f32::from(sample.active) - self.tension) * (1. - (-rate * dt).exp());
            self.airborne += (f32::from(!sample.grounded) - self.airborne) * weight;
        } else {
            self.phase = 0.;
            self.travel = velocity;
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
        let lean =
            0.11 + 0.36 * crouch + run * 0.19 - sample.pitch * 0.11 + breath * 0.009 + 0.08 * flex
                - 0.11 * flinch;
        // 斜め後ろへ下がる時は、進行方向に背を向けて歩く。
        let twist =
            -heading.x * (0.99 - 1.86 * ease(backward / 0.83)) * moving - 0.3 * idle * fit.stance;
        let lateral = Quat::from_rotation_y(twist) * Vec3::X;
        let hips = Quat::from_rotation_y(twist - 0.12 * sway) * Quat::from_rotation_z(0.025 * sway);
        let chest = Quat::from_rotation_y(
            0.19 * sway + twist * 0.52 + idle * 0.075 * breath - 0.15 * flinch * fit.stance,
        ) * Quat::from_rotation_x(-lean);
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
        for (side, foot) in SIDES.into_iter().zip(feet) {
            let s = side.sign;
            let hip = pelvis + hips * (REST[side.thigh] - REST[HIPS]);
            let outward =
                Quat::from_rotation_y(twist - s * (0.14 + crouch * (0.21 + 0.11 * moving)));
            solve_leg(&mut joints, side, hip, foot, outward);
            let arm_root = REST[side.upper] - REST[CHEST];
            let shoulder = torso + chest * arm_root.with_x(arm_root.x * fit.shoulder);
            let balance = self.airborne * (0.58 + s * 0.12);
            let swing = s * sway * (0.32 + 0.51 * run) * (1. - 0.72 * crouch);
            // 静止時は片腕をベルトの前に寄せ、反対の手を腿のポケットから離す。
            let ready = idle * (1. - crouch) * (1. - self.airborne) * (1. - flex);
            let leading = 0.5 + 0.5 * s * fit.stance;
            // しゃがみや横移動では肘を開き、腰をひねる方向へ腕を向ける。
            let spread = 0.16
                + 0.37 * crouch
                + balance
                + 0.15 * ready * leading
                + (0.15 + 0.04 * heading.x.abs()) * moving * (1. - crouch);
            let upper =
                Quat::from_rotation_y(0.17 * sway + s * 0.17 + twist * (0.1 + 0.45 * moving))
                    * Quat::from_rotation_z(s * spread)
                    * Quat::from_rotation_x(
                        swing * (1. - 0.65 * flex) - 0.08 - 0.15 * run
                            + (0.57 - s * 0.13) * flex
                            + 0.16 * flinch
                            + (0.42 + 0.18 * s * fit.stance) * crouch
                            + idle * (0.12 * s * fit.stance + 0.02 * breath)
                            + ready * (0.06 + 0.15 * leading)
                            - 0.1 * self.airborne,
                    );
            let lower = upper
                * Quat::from_rotation_y(s * 0.61 * ready * leading)
                * Quat::from_rotation_x(
                    0.58 + 0.87 * run
                        + 0.57 * flex
                        + 0.35 * crouch
                        + 0.17 * self.airborne
                        + idle * s * 0.17 * fit.stance
                        + ready * (0.26 + 0.04 * leading),
                );
            let elbow = shoulder + upper * (REST[side.elbow] - REST[side.upper]);
            let wrist = elbow + lower * (REST[side.wrist] - REST[side.elbow]);
            joints[side.upper] = Transform::from_translation(shoulder).with_rotation(upper);
            joints[side.elbow] = Transform::from_translation(elbow).with_rotation(lower);
            joints[side.wrist] = Transform::from_translation(wrist)
                .with_rotation(lower * Quat::from_rotation_z(-0.16 * s));
        }
        joints
    }
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn solve_leg(pose: &mut Pose, side: Side, hip: Vec3, foot: Transform, outward: Quat) {
    let a = REST[side.thigh].y - REST[side.knee].y;
    let b = REST[side.knee].y - REST[side.ankle].y;
    let delta = foot.translation - hip;
    let axis = delta.normalize_or(Vec3::NEG_Y);
    let d = delta.length().clamp(a - b + 0.001, a + b - 0.0001);
    let along = (a * a - b * b + d * d) / (2. * d);
    let pole = (outward * Vec3::NEG_Z)
        .reject_from_normalized(axis)
        .normalize_or(Vec3::X * side.sign);
    let knee = hip + axis * along + pole * (a * a - along * along).max(0.).sqrt();
    let bone = |from: Vec3, to: Vec3| {
        Transform::from_translation(from).with_rotation(
            Quat::from_rotation_arc(Vec3::NEG_Y, (to - from).normalize_or(Vec3::NEG_Y)) * outward,
        )
    };
    pose[side.thigh] = bone(hip, knee);
    pose[side.knee] = bone(knee, foot.translation);
    pose[side.ankle] = foot;
}
