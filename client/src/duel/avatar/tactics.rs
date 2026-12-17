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

pub(super) fn pose(
    joints: &mut Pose,
    sample: Sample,
    phase: f32,
    vault: f32,
    legs: &mut [Limb; 2],
    arms: &mut [Limb; 2],
) {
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
        joints[HIPS].translation = joints[HIPS].translation.lerp(hips, sink);
        joints[HIPS].rotation = joints[HIPS].rotation.slerp(rotation, sink);
        let chest = Vec3::new(-0.04 * side * down, 0.217, 0.20 - 0.11 * down);
        let upper = Quat::from_euler(
            EulerRot::YXZ,
            0.09 * crawl,
            -1.28 - 0.31 * down,
            side * 0.9 * down,
        );
        // 腰と肩の回転に時間差をつけても、腰から胸までの長さを変えない。
        let spine = REST[CHEST] - REST[HIPS];
        let direction = spine.lerp(chest - hips, low).normalize_or(Vec3::Y);
        joints[CHEST].translation = joints[HIPS].translation + direction * spine.length();
        joints[CHEST].rotation = joints[CHEST].rotation.slerp(upper, low);
        let neck = joints[CHEST].transform_point(REST[HEAD] - REST[CHEST]);
        let head = Quat::from_euler(
            EulerRot::YXZ,
            0.8 * side * down,
            -0.22 + sample.pitch.clamp(-0.35, 0.36) * (1. - down) - down,
            0.44 * side * down,
        );
        // 首の位置にはすでに胸の動きが反映されている。頭は向きだけを補間する。
        joints[HEAD].translation = neck;
        joints[HEAD].rotation = joints[HEAD].rotation.slerp(head, low);
        let look = joints[HEAD];
        joints[EYES].translation = look.transform_point(REST[EYES] - REST[HEAD]);
        joints[EYES].rotation = look.rotation;
        joints[EYES].scale.y *= 1. - 0.95 * down;
        for (side, leg) in SIDES.into_iter().zip(legs) {
            let s = side.sign;
            let advance = (0.095 * crawl * s).max(0.);
            let foot = &mut leg.target;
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
            // 足先が後ろに回り切る前に、踏み出した向きから膝を外に開く。
            let turn = 1. - (1. - sink).powi(3);
            let outward = Quat::from_rotation_y(-1.41 * s);
            leg.pole = leg.twist.slerp(outward, turn) * Vec3::NEG_Z + Vec3::Y * 0.085 * turn;
            leg.twist = leg.twist.slerp(Quat::IDENTITY, turn);
        }
    }

    // 弾倉へ伸ばす手と障害物に添える手は左。右の手首は常に銃の親になる。
    let natural = arms[1].target;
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
    // 伏せて装填する時は、弾倉を引き抜く隙間を床との間に作る。
    let low_grip = Vec3::new(
        0.115 + 0.18 * down,
        0.345 - 0.16 * down + 0.052 * load * (1. - down),
        -0.30 + 0.065 * down,
    );
    let grip = (natural.translation - natural.rotation * GRIP)
        .lerp(raised, load.max(vault))
        .lerp(low_grip, low);
    for (i, arm) in arms.iter_mut().enumerate() {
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
        arm.target = Transform::from_translation(wrist).with_rotation(rotation);
        // 体を伏せるにつれ肘を横に逃がし、装填で手首を下げても曲げる向きを保つ。
        let pole = Vec3::new(
            SIDES[i].sign,
            -0.65 + 0.90 * low + 0.25 * down,
            if i == 0 { 0. } else { 0.67 },
        );
        arm.pole = arm
            .pole
            .normalize()
            .lerp(pole.normalize(), low.max(load).max(vault));
    }
}
