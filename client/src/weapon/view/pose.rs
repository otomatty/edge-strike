//! カメラの反動は共有計算に任せ、こちらでは銃床の後退と手の姿勢だけを解く。
use super::Ports;
use crate::{map::ViewModel, weapon::WeaponKind};
use bevy::prelude::*;
use edge_shared::movement::{MoveTuning, PlayerState};

#[derive(Resource, Default)]
pub(super) struct Motion {
    pub kind: WeaponKind,
    pub active: bool,
    pub fired: bool,
    pub age: Option<f32>,
    pub index: u64,
    walk: f32,
    stride: f32,
    run: f32,
    vault: f32,
    prone: f32,
    reload: f32,
}

pub(super) struct Pose {
    pub root: Transform,
    pub hand: Transform,
    pub bolt: Vec3,
    pub pull: Vec3,
}

fn ease(start: f32, end: f32, value: f32) -> f32 {
    let t = ((value - start) / (end - start)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl Motion {
    pub fn update(&mut self, dt: f32, body: &PlayerState, reload: f32, fired: bool, index: u64) {
        self.active = true;
        self.fired = fired;
        self.reload = reload;
        self.index = index;
        self.age = if fired {
            Some(0.)
        } else {
            self.age.map(|age| age + dt).filter(|&age| age < 0.24)
        };
        let tuning = MoveTuning::DEFAULT;
        let speed = if body.on_ground {
            body.velocity.xz().length()
        } else {
            0.
        };
        let follow = 1. - (-13. * dt).exp();
        self.vault += (f32::from(body.vaulting) - self.vault) * follow;
        self.prone += (f32::from(body.prone) - self.prone) * follow;
        self.walk += ((speed / tuning.walk_speed).min(1.) - self.walk) * follow;
        let running = if self.age.is_some() || self.reload > 0. {
            0.
        } else {
            ease(tuning.walk_speed, tuning.sprint_speed, speed)
        };
        self.run += (running - self.run) * follow;
        self.stride = (self.stride + dt * speed * 1.86) % std::f32::consts::TAU;
    }

    pub fn pose(&self, lift: f32, ports: &Ports) -> Pose {
        let sight = ports.sight(self.kind);
        let mut rest = ViewModel::placement();
        match self.kind {
            WeaponKind::Kite => {}
            WeaponKind::Moth => rest.translation = Vec3::new(0.17, -0.205, -0.258),
            WeaponKind::Wren => rest.translation = Vec3::new(0.13, -0.17, -0.38),
        }
        let age = self.age.unwrap_or(1.);
        let kick = (1. - ease(0., 0.112, age))
            - 0.11 * ease(0.06, 0.12, age) * (1. - ease(0.12, 0.22, age));
        let side = if self.index.is_multiple_of(2) {
            -1.
        } else {
            1.
        };
        let bob = self.walk * (1. - lift);
        let running = self.run * (1. - lift);
        let t = self.reload;
        let tilt = ease(0., 0.19, t) * (1. - ease(0.75, 1., t));
        let pull = ease(0.23, 0.43, t) * (1. - ease(0.51, 0.69, t));
        let grip = ease(0.07, 0.23, t) * (1. - ease(0.70, 0.92, t));
        let rack = ease(0.72, 0.79, t) * (1. - ease(0.79, 0.84, t));
        let seat = ease(0.64, 0.69, t) * (1. - ease(0.69, 0.74, t));
        let cycle = ease(0., 0.021, age) * (1. - ease(0.021, 0.071, age));
        let bolt = Vec3::Z * (rack.max(cycle) * 0.058);
        let pull = Vec3::new(-0.032, -0.246, -0.042) * pull;
        // 手袋と袖口の帯を同じ行列で動かし、抜き差し中は弾倉の移動に追従する。
        let vault = self.vault * (1. - tilt);
        let crawl = self.prone * (1. - lift) * (1. - tilt);
        // 手袋の原点は Kite の補助グリップに合わせた造形。持ち替え先では
        // 銃ごとのソケットに合わせ、装填の間だけ弾倉をつかむ。
        let support = ports.support - Vec3::new(0., -0.004, -0.326);
        let magazine = ports.magazine + Vec3::new(-0.004, -0.060, 0.321);
        let hand = Transform::from_translation(
            support.lerp(magazine, grip) + pull + Vec3::new(-0.12, -0.065, -0.12) * vault,
        );
        let mut origin = rest.translation.lerp(sight.translation, lift);
        origin += Vec3::new(
            0.009 * self.stride.sin() * bob,
            0.007 * (self.stride * 2.).cos() * bob,
            0.,
        );
        origin += Vec3::new(0.035, -0.092, 0.024) * vault;
        origin += Vec3::new(0.017 * self.stride.sin() * self.walk, 0.021, -0.012) * crawl;
        origin += Vec3::new(-0.045, -0.026, -0.03) * running;
        origin += Vec3::new(-0.06, 0.026, -0.052) * tilt + Vec3::Y * 0.012 * seat;
        origin += Vec3::new(0.002 * side * (1. - lift), 0., 0.038 - 0.019 * lift) * kick;
        let rotation = rest.rotation.slerp(sight.rotation, lift)
            * Quat::from_euler(
                EulerRot::YXZ,
                0.42 * running - 0.21 * tilt - 0.26 * vault,
                -0.20 * running - 0.35 * vault + 0.105 * tilt + (0.047 - 0.041 * lift) * kick,
                0.011 * bob * self.stride.sin() + 0.13 * vault - 0.11 * crawl + 0.12 * running
                    - 0.58 * tilt
                    + 0.018 * side * kick * (1. - lift),
            );
        Pose {
            root: Transform::from_translation(origin).with_rotation(rotation),
            hand,
            pull,
            bolt,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn near_plane_clears_the_sights_and_a_wall_clears_the_barrel() {
        let ports = Ports {
            rear: Vec3::new(0., 0.109, 0.066),
            front: Vec3::new(0., 0.109, -0.433),
            muzzle: Vec3::new(0., 0.034, -0.528),
            ..default()
        };
        for lift in [0., 0.5, 1.] {
            for reload in [0., 0.48, 0.79] {
                let motion = Motion {
                    reload,
                    ..default()
                };
                let model = super::super::close_to_eye(motion.pose(lift, &ports).root);
                assert!(model.transform_point(ports.rear).z < -0.04);
                assert!(
                    model.transform_point(ports.muzzle).xz().length() < MoveTuning::DEFAULT.radius
                );
            }
        }
    }

    #[test]
    fn raised_sights_stay_centered_while_moving_and_reload_parts_return_home() {
        let ports = Ports {
            rear: Vec3::new(0., 0.109, 0.066),
            front: Vec3::new(0., 0.109, -0.433),
            support: Vec3::new(0., -0.004, -0.326),
            magazine: Vec3::new(0., -0.035, -0.166),
            ..default()
        };
        let mut motion = Motion {
            walk: 1.,
            run: 1.,
            stride: 1.,
            ..default()
        };
        let pose = motion.pose(1., &ports);
        for socket in [ports.rear, ports.front] {
            let p = pose.root.transform_point(socket);
            assert!(p.z < -0.1 && p.xy().length() < 0.0011);
        }
        motion.reload = 0.48;
        let pose = motion.pose(0., &ports);
        assert!(pose.pull.y < -0.20);
        assert!((pose.hand.translation.y - pose.pull.y + 0.095).abs() < 1e-5);
        motion.reload = 0.79;
        assert!(motion.pose(0., &ports).bolt.z > 0.05);
        motion.reload = 1.;
        let pose = motion.pose(0., &ports);
        assert_eq!(pose.bolt, Vec3::ZERO);
        assert_eq!(pose.pull, Vec3::ZERO);
        assert_eq!(pose.hand, Transform::IDENTITY);
    }
}
