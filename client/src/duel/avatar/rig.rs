//! 立位での関節の中心。足元が原点、前方は -Z。長さは移動処理と同じメートル。
use bevy::prelude::*;

pub(super) const HIPS: usize = 0;
pub(super) const CHEST: usize = 1;
pub(super) const HEAD: usize = 2;

#[derive(Clone, Copy)]
pub(super) struct Side {
    pub sign: f32,
    pub upper: usize,
    pub elbow: usize,
    pub wrist: usize,
    pub thigh: usize,
    pub knee: usize,
    pub ankle: usize,
}

pub(super) const SIDES: [Side; 2] = [Side::new(-1., 3), Side::new(1., 9)];
impl Side {
    const fn new(sign: f32, i: usize) -> Self {
        Self {
            sign,
            upper: i,
            elbow: i + 1,
            wrist: i + 2,
            thigh: i + 3,
            knee: i + 4,
            ankle: i + 5,
        }
    }
}

/// 体格による肩幅と衣服のゆとりの違い。身長と脚の長さは共通。
#[derive(Clone, Copy)]
pub(super) struct Fit {
    pub shoulder: f32,
    pub sleeve: f32,
    pub waist: f32,
    pub leg: f32,
    pub stance: f32,
}
pub(super) const FIT: [Fit; 2] = [
    Fit {
        shoulder: 0.978,
        sleeve: 0.929,
        waist: 0.98,
        leg: 0.978,
        stance: 1.,
    },
    Fit {
        shoulder: 0.85,
        sleeve: 0.809,
        waist: 0.847,
        leg: 0.889,
        stance: -1.,
    },
];

pub(super) const EYES: usize = 15;
pub(super) const COUNT: usize = 16;
pub(super) type Pose = [Transform; COUNT];
pub(super) const REST: [Vec3; COUNT] = {
    let mut joints = [Vec3::ZERO; COUNT];
    joints[HIPS] = Vec3::new(0., 0.950, 0.);
    joints[CHEST] = Vec3::new(0., 1.112, 0.);
    joints[HEAD] = Vec3::new(0., 1.515, 0.);
    joints[EYES] = Vec3::new(0., 1.630, -0.081);
    let mut i = 0;
    while i < 2 {
        let side = SIDES[i];
        let shoulder = 0.222 * side.sign;
        let hip = 0.100 * side.sign;
        joints[side.upper] = Vec3::new(shoulder, 1.396, 0.);
        joints[side.elbow] = Vec3::new(shoulder, 1.096, 0.);
        joints[side.wrist] = Vec3::new(shoulder, 0.842, 0.);
        joints[side.thigh] = Vec3::new(hip, 0.950, 0.);
        joints[side.knee] = Vec3::new(hip, 0.516, 0.);
        joints[side.ankle] = Vec3::new(hip, 0.100, 0.);
        i += 1;
    }
    joints
};

pub(super) fn rest_pose() -> Pose {
    REST.map(Transform::from_translation)
}
