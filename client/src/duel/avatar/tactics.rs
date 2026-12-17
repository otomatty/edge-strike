//! 低姿勢、乗り越え、装填と倒れ込み。骨盤と肩を起点に手足の届く距離を制限する。
use super::{
    motion::Sample,
    rig::*,
    stance::{GRIP, support},
};
use bevy::prelude::*;
use edge_shared::duel::{RESPAWN_TICKS, TICKS_PER_SECOND};

pub(super) fn visible(ticks: u32) -> bool {
    ticks == 0 || RESPAWN_TICKS.saturating_sub(ticks) < TICKS_PER_SECOND * 2
}

pub(super) fn fall(ticks: u32, fraction: f32) -> f32 {
    if ticks == 0 {
        0.
    } else {
        ((RESPAWN_TICKS.saturating_sub(ticks) as f32 + fraction) / (TICKS_PER_SECOND as f32 * 0.86))
            .min(1.)
    }
}

fn smooth(x: f32) -> f32 {
    let t = x.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn joint(pose: &mut Pose, i: usize, position: Vec3, rotation: Quat, weight: f32) {
    let t = &mut pose[i];
    t.translation = t.translation.lerp(position, weight);
    t.rotation = t.rotation.slerp(rotation, weight);
}

fn reach(pose: &mut Pose, chain: [usize; 3], start: Vec3, mut target: Transform, pole: Vec3) {
    let [upper, _, end] = chain;
    let length = REST[upper].y - REST[end].y - 0.003;
    target.translation = start + (target.translation - start).clamp_length_max(length);
    solve_limb(pose, chain, start, target, pole, Quat::IDENTITY);
}

pub(super) fn pose(joints: &mut Pose, sample: Sample, phase: f32, vault: f32) {
    let prone = smooth(sample.prone);
    let down = smooth(sample.fall * 1.3);
    let load = smooth(sample.reload / 0.19) * smooth((1. - sample.reload) / 0.22);
    if prone.max(down).max(vault).max(load) < 0.0001 {
        return;
    }
    let low = prone.max(down);
    let side = FIT[sample.side].stance;
    let crawl = (phase * std::f32::consts::TAU).sin()
        * (sample.velocity.xz().length() / 1.15).min(1.)
        * (1. - down);
    if low > 0. {
        // 腰を先に落とし、肩を少し遅らせる。伏せ移動では左右の膝を交互に引く。
        let sink = prone.max(smooth(sample.fall * 1.92));
        let hips = Vec3::new(0.026 * crawl, 0.176, 0.35 - 0.11 * down);
        let rotation = Quat::from_euler(EulerRot::YXZ, 0.12 * crawl, -1.44, side * 0.5 * down);
        joint(joints, HIPS, hips, rotation, sink);
        let chest = Vec3::new(-0.04 * side * down, 0.217, 0.20 - 0.11 * down);
        let upper = Quat::from_euler(
            EulerRot::YXZ,
            0.09 * crawl,
            -1.28 - 0.31 * down,
            side * 0.9 * down,
        );
        joint(joints, CHEST, chest, upper, low);
        let neck = joints[CHEST].transform_point(REST[HEAD] - REST[CHEST]);
        let head = Quat::from_euler(
            EulerRot::YXZ,
            0.8 * side * down,
            -0.22 + sample.pitch.clamp(-0.35, 0.36) * (1. - down) - down,
            0.44 * side * down,
        );
        joint(joints, HEAD, neck, head, low);
        let look = joints[HEAD];
        joints[EYES].translation = look.transform_point(REST[EYES] - REST[HEAD]);
        joints[EYES].rotation = look.rotation;
        joints[EYES].scale.y *= 1. - 0.95 * down;
        for leg in SIDES {
            let s = leg.sign;
            let start = joints[HIPS].transform_point(REST[leg.thigh] - REST[HIPS]);
            let advance = (0.095 * crawl * s).max(0.);
            let mut foot = joints[leg.ankle];
            let goal = hips
                + Vec3::new(
                    s * (0.245 + advance + 0.11 * down),
                    -0.074,
                    0.82 - advance - 0.12 * down,
                );
            foot.translation = foot.translation.lerp(goal, sink);
            foot.rotation = foot.rotation.slerp(
                Quat::from_euler(EulerRot::YXZ, -0.14 * s, -1.21, 0.24 * s),
                sink,
            );
            reach(
                joints,
                [leg.thigh, leg.knee, leg.ankle],
                start,
                foot,
                Vec3::new(s, 0.085, -0.16),
            );
        }
    }

    // 弾倉へ伸ばす手と障害物に添える手は左。右の手首は常に銃の親になる。
    let natural = joints[SIDES[1].wrist];
    let mut rotation = natural
        .rotation
        .slerp(Quat::from_euler(EulerRot::YXZ, -0.48, 0.24, -0.58), load);
    rotation = rotation.slerp(Quat::from_euler(EulerRot::YXZ, -0.35, 0.76, -0.42), vault);
    rotation = rotation.slerp(
        Quat::from_euler(
            EulerRot::YXZ,
            0.04 + 0.55 * down,
            sample.pitch.clamp(-0.23, 0.42) * (1. - down),
            -0.74 * down,
        ),
        low,
    );
    let raised = Vec3::new(0.20, joints[CHEST].translation.y - 0.065, -0.31);
    let low_grip = Vec3::new(
        0.115 + 0.18 * down,
        0.345 - 0.16 * down,
        -0.30 + 0.065 * down,
    );
    let grip = (natural.translation - natural.rotation * GRIP)
        .lerp(raised, load.max(vault))
        .lerp(low_grip, low);
    for (i, arm) in SIDES.into_iter().enumerate() {
        let offset = REST[arm.upper] - REST[CHEST];
        let shoulder =
            joints[CHEST].transform_point(offset.with_x(offset.x * FIT[sample.side].shoulder));
        let mut wrist = grip
            + rotation
                * if i == 0 {
                    support(sample.loadout)
                } else {
                    GRIP
                };
        if i == 0 {
            let draw =
                smooth((sample.reload - 0.24) / 0.17) * smooth((0.69 - sample.reload) / 0.17);
            use edge_shared::weapon::WeaponKind;
            let z = match sample.loadout {
                WeaponKind::Kite => -0.166,
                WeaponKind::Moth => -0.157,
                WeaponKind::Wren => 0.039,
            };
            let mag = grip + rotation * Vec3::new(-0.033, -0.12 - 0.17 * draw, z);
            wrist = wrist.lerp(mag, load);
            wrist = wrist.lerp(Vec3::new(-0.26, 0.8, -0.37), vault);
            wrist = wrist.lerp(Vec3::new(-0.45, 0.115, -0.18), down);
        }
        let target = Transform::from_translation(wrist).with_rotation(rotation);
        reach(
            joints,
            [arm.upper, arm.elbow, arm.wrist],
            shoulder,
            target,
            Vec3::new(arm.sign, -0.65, 0.25),
        );
    }
}
