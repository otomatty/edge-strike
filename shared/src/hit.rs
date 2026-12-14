//! クライアントと試合サーバーで共用する当たり判定。

use glam::{DVec3, Vec3};

use crate::protocol::PlayerId;

pub const PLAYER_HEIGHT: f32 = 1.8;
pub const PLAYER_RADIUS: f32 = 0.35;
pub const EYE_HEIGHT: f32 = 1.6;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ray {
    pub origin: Vec3,
    pub dir: Vec3,
}

// 1 本のレイを複数の形状と照合するとき、検証と倍精度への変換を一度だけ行う。
struct RayQuery {
    origin: DVec3,
    dir: DVec3,
    max_distance: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sphere {
    pub center: Vec3,
    pub radius: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Capsule {
    pub a: Vec3,
    pub b: Vec3,
    pub radius: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Ray {
    pub fn new(origin: Vec3, dir: Vec3) -> Option<Self> {
        let dir = dir.as_dvec3();
        let length = dir.length();
        if !origin.is_finite() || length == 0.0 || !length.is_finite() {
            return None;
        }
        Some(Self {
            origin,
            dir: (dir / length).as_vec3(),
        })
    }

    pub fn from_yaw_pitch(origin: Vec3, yaw: f32, pitch: f32) -> Self {
        let (sin_yaw, cos_yaw) = yaw.sin_cos();
        let (sin_pitch, cos_pitch) = pitch.sin_cos();
        Self {
            origin,
            dir: Vec3::new(-sin_yaw * cos_pitch, sin_pitch, -cos_yaw * cos_pitch),
        }
    }

    // フィールドを直接指定した場合も、方向の長さと距離の単位を保証する。
    fn query(&self, max_distance: f32) -> Option<RayQuery> {
        if !self.origin.is_finite()
            || !self.dir.is_normalized()
            || !max_distance.is_finite()
            || max_distance < 0.0
        {
            return None;
        }
        Some(RayQuery {
            origin: self.origin.as_dvec3(),
            dir: self.dir.as_dvec3(),
            max_distance,
        })
    }
}

pub fn ray_sphere(ray: &Ray, sphere: &Sphere, max_distance: f32) -> Option<f32> {
    let ray = ray.query(max_distance)?;
    if !sphere.center.is_finite() || !valid_radius(sphere.radius) {
        return None;
    }
    let offset = ray.origin - sphere.center.as_dvec3();
    let radius_squared = f64::from(sphere.radius).powi(2);
    let distance = sphere_entry(offset, ray.dir, radius_squared)?;
    bounded_distance(distance, max_distance)
}

pub fn ray_capsule(ray: &Ray, capsule: &Capsule, max_distance: f32) -> Option<f32> {
    capsule_distance(&ray.query(max_distance)?, capsule)
}

fn capsule_distance(ray: &RayQuery, capsule: &Capsule) -> Option<f32> {
    if !capsule.a.is_finite() || !capsule.b.is_finite() || !valid_radius(capsule.radius) {
        return None;
    }
    let a = capsule.a.as_dvec3();
    let segment = capsule.b.as_dvec3() - a;
    let length = segment.length();
    let offset = ray.origin - a;
    let dir = ray.dir;
    let max_distance = ray.max_distance;
    let radius_squared = f64::from(capsule.radius).powi(2);
    if length == 0.0 {
        return bounded_distance(sphere_entry(offset, dir, radius_squared)?, max_distance);
    }

    let axis = segment / length;
    let origin_height = offset.dot(axis);
    let closest_offset = offset - axis * origin_height.clamp(0.0, length);
    if closest_offset.length_squared() <= radius_squared {
        return bounded_distance(0.0, max_distance);
    }

    // 外積で軸に垂直な成分を取り出し、円柱側面の交点を求める。
    // 軸と平行なら側面の交点はなく、両端の球との交点だけで決まる。
    let side = surface_entry(offset.cross(axis), dir.cross(axis), radius_squared)
        .filter(|&distance| (0.0..=length).contains(&(origin_height + dir.dot(axis) * distance)));
    [
        side,
        sphere_entry(offset, dir, radius_squared),
        sphere_entry(offset - segment, dir, radius_squared),
    ]
    .into_iter()
    .flatten()
    .reduce(f64::min)
    .and_then(|distance| bounded_distance(distance, max_distance))
}

fn valid_radius(radius: f32) -> bool {
    radius >= 0.0 && radius.is_finite()
}

fn sphere_entry(offset: DVec3, dir: DVec3, radius_squared: f64) -> Option<f64> {
    if offset.length_squared() <= radius_squared {
        return Some(0.0);
    }
    surface_entry(offset, dir, radius_squared)
}

fn surface_entry(offset: DVec3, dir: DVec3, radius_squared: f64) -> Option<f64> {
    let speed_squared = dir.length_squared();
    let approach = -offset.dot(dir);
    if speed_squared == 0.0 || approach < 0.0 {
        return None;
    }
    // 外積を使い、遠くの物体に対する判別式の桁落ちを抑える。
    let discriminant = speed_squared * radius_squared - offset.cross(dir).length_squared();
    if discriminant < 0.0 {
        return None;
    }
    let distance = (approach - discriminant.sqrt()) / speed_squared;
    (distance >= 0.0).then_some(distance)
}

fn bounded_distance(distance: f64, max_distance: f32) -> Option<f32> {
    let result = distance as f32;
    (result.is_finite() && (0.0..=f64::from(max_distance)).contains(&distance)).then_some(result)
}

pub fn ray_aabb(ray: &Ray, aabb: &Aabb, max_distance: f32) -> Option<f32> {
    aabb_distance(&ray.query(max_distance)?, aabb)
}

fn aabb_distance(ray: &RayQuery, aabb: &Aabb) -> Option<f32> {
    if !aabb.min.is_finite() || !aabb.max.is_finite() || aabb.min.cmpgt(aabb.max).any() {
        return None;
    }

    let mut entry = 0.0_f64;
    let mut exit = f64::from(ray.max_distance);
    for axis in 0..3 {
        let origin = ray.origin[axis];
        let direction = ray.dir[axis];
        let min = f64::from(aabb.min[axis]);
        let max = f64::from(aabb.max[axis]);
        if direction == 0.0 {
            if !(min..=max).contains(&origin) {
                return None;
            }
            continue;
        }

        // 各軸の帯を通る距離区間を交差させる。
        let first = (min - origin) / direction;
        let second = (max - origin) / direction;
        entry = entry.max(first.min(second));
        exit = exit.min(first.max(second));
        if entry > exit {
            return None;
        }
    }
    bounded_distance(entry, ray.max_distance)
}

pub fn player_capsule(feet: Vec3) -> Capsule {
    Capsule {
        a: feet + Vec3::Y * PLAYER_RADIUS,
        b: feet + Vec3::Y * (PLAYER_HEIGHT - PLAYER_RADIUS),
        radius: PLAYER_RADIUS,
    }
}

pub fn eye_position(feet: Vec3) -> Vec3 {
    feet + Vec3::Y * EYE_HEIGHT
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    pub player: PlayerId,
    pub distance: f32,
}

/// 射手以外のうち、遮蔽物より手前で最も近い命中を返す。
pub fn hitscan(
    ray: &Ray,
    max_distance: f32,
    shooter: PlayerId,
    targets: &[(PlayerId, Vec3)],
    blockers: &[Aabb],
) -> Option<Hit> {
    let query = ray.query(max_distance)?;
    let blocker_distance = blockers
        .iter()
        .filter_map(|blocker| aabb_distance(&query, blocker))
        .reduce(f32::min);

    let mut nearest: Option<Hit> = None;
    for &(player, feet) in targets {
        if player == shooter {
            continue;
        }
        if let Some(distance) = capsule_distance(&query, &player_capsule(feet))
            && blocker_distance.is_none_or(|blocker| distance < blocker)
            && nearest.is_none_or(|hit| distance < hit.distance)
        {
            nearest = Some(Hit { player, distance });
        }
    }
    nearest
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_2;

    use super::*;

    const CAPSULE: Capsule = Capsule {
        a: Vec3::ZERO,
        b: Vec3::Y,
        radius: 0.5,
    };

    fn ray(origin: Vec3, dir: Vec3) -> Ray {
        Ray::new(origin, dir).unwrap()
    }

    #[test]
    fn ray_normalizes_and_rejects_invalid_directions() {
        let origin = Vec3::ONE;
        let ray = Ray::new(origin, 7.0 * Vec3::NEG_Z).unwrap();
        assert_eq!(ray.origin, origin);
        assert_eq!(ray.dir, Vec3::NEG_Z);
        for dir in [
            Vec3::ZERO,
            Vec3::splat(f32::NAN),
            Vec3::splat(f32::INFINITY),
        ] {
            assert_eq!(Ray::new(origin, dir), None);
        }
    }

    #[test]
    fn invalid_rays_and_ranges_are_rejected_even_inside_a_shape() {
        let sphere = Sphere {
            center: Vec3::ZERO,
            radius: 1.0,
        };
        let aabb = Aabb {
            min: Vec3::NEG_ONE,
            max: Vec3::ONE,
        };
        let reject = |ray: Ray, range| {
            assert_eq!(ray_sphere(&ray, &sphere, range), None);
            assert_eq!(ray_capsule(&ray, &CAPSULE, range), None);
            assert_eq!(ray_aabb(&ray, &aabb, range), None);
            assert_eq!(
                hitscan(&ray, range, PlayerId(0), &[(PlayerId(1), Vec3::ZERO)], &[]),
                None
            );
        };
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let origin = Vec3::splat(value);
            assert!(Ray::new(origin, Vec3::X).is_none());
            reject(
                Ray {
                    origin,
                    dir: Vec3::X,
                },
                1.0,
            );
            reject(Ray::from_yaw_pitch(Vec3::ZERO, value, 0.0), 1.0);
        }
        for dir in [Vec3::ZERO, Vec3::X * 2.0, Vec3::splat(f32::NAN)] {
            reject(
                Ray {
                    origin: Vec3::ZERO,
                    dir,
                },
                1.0,
            );
        }
        for range in [-1.0, f32::NAN, f32::INFINITY] {
            reject(ray(Vec3::ZERO, Vec3::X), range);
        }
        assert!(ray(Vec3::ZERO, Vec3::splat(f32::MAX)).dir.is_normalized());
    }

    #[test]
    fn yaw_and_pitch_follow_bevy_axes() {
        let origin = Vec3::ONE;
        let forward = Ray::from_yaw_pitch(origin, 0.0, 0.0);
        assert_eq!(forward.origin, origin);
        assert_eq!(forward.dir, Vec3::NEG_Z);
        let left = Ray::from_yaw_pitch(origin, FRAC_PI_2, 0.0);
        assert!(left.dir.abs_diff_eq(Vec3::NEG_X, 1e-6));
        let up = Ray::from_yaw_pitch(origin, 0.0, FRAC_PI_2);
        assert!(up.dir.abs_diff_eq(Vec3::Y, 1e-6));
    }

    #[test]
    fn sphere_entry_respects_direction_and_range() {
        let sphere = Sphere {
            center: Vec3::ZERO,
            radius: 1.0,
        };
        let incoming = ray(Vec3::Z * 3.0, Vec3::NEG_Z);
        assert_eq!(ray_sphere(&incoming, &sphere, 2.0), Some(2.0));
        assert_eq!(ray_sphere(&incoming, &sphere, 1.99), None);
        let miss = ray(Vec3::new(1.01, 0.0, 3.0), Vec3::NEG_Z);
        assert_eq!(ray_sphere(&miss, &sphere, 10.0), None);
        let backwards = ray(Vec3::Z * 3.0, Vec3::Z);
        assert_eq!(ray_sphere(&backwards, &sphere, 10.0), None);
        let inside = ray(Vec3::X * 0.5, Vec3::Z);
        assert_eq!(ray_sphere(&inside, &sphere, 0.0), Some(0.0));
    }

    #[test]
    fn capsule_side_and_hemisphere_entries() {
        for (height, distance) in [
            (0.5, 1.5),
            (1.25, 2.0 - 0.1875_f32.sqrt()),
            (-0.25, 2.0 - 0.1875_f32.sqrt()),
        ] {
            let incoming = ray(Vec3::new(2.0, height, 0.0), Vec3::NEG_X);
            assert_eq!(ray_capsule(&incoming, &CAPSULE, 3.0), Some(distance));
        }
        let inside = ray(Vec3::new(0.25, 0.5, 0.0), Vec3::Y);
        assert_eq!(ray_capsule(&inside, &CAPSULE, 0.0), Some(0.0));
        let miss = ray(Vec3::new(2.0, 0.5, 0.5001), Vec3::NEG_X);
        assert_eq!(ray_capsule(&miss, &CAPSULE, 10.0), None);
        let tangent = ray(Vec3::new(2.0, 0.5, 0.5), Vec3::NEG_X);
        assert_eq!(ray_capsule(&tangent, &CAPSULE, 2.0), Some(2.0));
    }

    #[test]
    fn capsule_parallel_rays_and_zero_length() {
        let above = ray(Vec3::Y * 3.0, Vec3::NEG_Y);
        let below = ray(Vec3::NEG_Y * 2.0, Vec3::Y);
        let outside = ray(Vec3::new(0.6, 3.0, 0.0), Vec3::NEG_Y);
        assert_eq!(ray_capsule(&above, &CAPSULE, 1.5), Some(1.5));
        assert_eq!(ray_capsule(&below, &CAPSULE, 1.5), Some(1.5));
        assert_eq!(ray_capsule(&above, &CAPSULE, 1.49), None);
        assert_eq!(ray_capsule(&outside, &CAPSULE, 10.0), None);

        let capsule = Capsule {
            b: CAPSULE.a,
            ..CAPSULE
        };
        let sphere = Sphere {
            center: capsule.a,
            radius: capsule.radius,
        };
        assert_eq!(ray_capsule(&above, &capsule, 10.0), Some(2.5));
        assert_eq!(
            ray_capsule(&above, &capsule, 10.0),
            ray_sphere(&above, &sphere, 10.0)
        );
    }

    #[test]
    fn capsule_matches_sampled_spheres() {
        const STEPS: u16 = 2048;
        const MAX_DISTANCE: f32 = 20.0;
        let capsule = Capsule {
            a: Vec3::new(-0.5, -1.0, 0.75),
            b: Vec3::new(0.5, 1.0, -0.25),
            radius: 0.45,
        };
        let mut seed = 0x1234_5678_u32;
        let mut sample = |scale: f32| {
            Vec3::from_array(std::array::from_fn(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let unit = (seed >> 8) as f32 / 16_777_216.0;
                (2.0 * unit - 1.0) * scale
            }))
        };
        let mut hits = 0;
        for _ in 0..256 {
            let origin = sample(4.0);
            let ray = ray(origin, sample(1.5) - origin);
            let expected = (0..=STEPS)
                .filter_map(|step| {
                    let fraction = f32::from(step) / f32::from(STEPS);
                    let sphere = Sphere {
                        center: capsule.a.lerp(capsule.b, fraction),
                        radius: capsule.radius,
                    };
                    ray_sphere(&ray, &sphere, MAX_DISTANCE)
                })
                .reduce(f32::min);
            let actual = ray_capsule(&ray, &capsule, MAX_DISTANCE);
            match (actual, expected) {
                (Some(actual), Some(expected)) => {
                    assert!(
                        (actual - expected).abs() < 0.002,
                        "{ray:?}: {actual}, {expected}"
                    );
                    hits += 1;
                }
                (None, None) => {}
                _ => panic!("命中判定が不一致です {ray:?}: {actual:?}, {expected:?}"),
            }
        }
        assert!(hits > 0 && hits < 256);
    }

    #[test]
    fn aabb_parallel_rays_and_inside_start() {
        let aabb = Aabb {
            min: Vec3::NEG_ONE,
            max: Vec3::ONE,
        };
        let incoming = ray(Vec3::new(1.0, 0.0, 3.0), Vec3::NEG_Z);
        let miss = ray(Vec3::new(1.1, 0.0, 3.0), Vec3::NEG_Z);
        let inside = ray(Vec3::ZERO, Vec3::X);
        let backwards = ray(Vec3::Z * 3.0, Vec3::Z);
        assert_eq!(ray_aabb(&incoming, &aabb, 2.0), Some(2.0));
        assert_eq!(ray_aabb(&incoming, &aabb, 1.99), None);
        assert_eq!(ray_aabb(&miss, &aabb, 10.0), None);
        assert_eq!(ray_aabb(&inside, &aabb, 0.0), Some(0.0));
        assert_eq!(ray_aabb(&backwards, &aabb, 10.0), None);
    }

    #[test]
    fn player_geometry_uses_feet_as_origin() {
        let feet = Vec3::new(2.0, 3.0, -4.0);
        let capsule = player_capsule(feet);
        assert_eq!(capsule.radius, PLAYER_RADIUS);
        assert!((capsule.a - Vec3::Y * capsule.radius).abs_diff_eq(feet, 1e-6));
        assert!(
            (capsule.b + Vec3::Y * capsule.radius)
                .abs_diff_eq(feet + Vec3::Y * PLAYER_HEIGHT, 1e-6)
        );
        assert_eq!(eye_position(feet), feet + Vec3::Y * EYE_HEIGHT);
    }

    #[test]
    fn one_invalid_shape_does_not_affect_the_other_intersections() {
        let test_ray = ray(Vec3::Y, Vec3::NEG_Z);
        let invalid = Aabb {
            min: Vec3::splat(f32::NAN),
            max: Vec3::ONE,
        };
        let feet = Vec3::NEG_Z * 3.0;
        let target = PlayerId(2);
        let targets = [(PlayerId(1), Vec3::splat(f32::INFINITY)), (target, feet)];
        let distance = ray_capsule(&test_ray, &player_capsule(feet), 10.0).unwrap();
        assert_eq!(
            hitscan(&test_ray, 10.0, PlayerId(0), &targets, &[invalid]),
            Some(Hit {
                player: target,
                distance
            })
        );
        assert_eq!(
            hitscan(&test_ray, 1.0, PlayerId(0), &targets, &[invalid]),
            None
        );
    }

    #[test]
    fn hitscan_returns_nearest_visible_target_and_excludes_shooter() {
        let shooter = PlayerId(1);
        let near = PlayerId(2);
        let far = PlayerId(3);
        let ray = ray(eye_position(Vec3::ZERO), Vec3::NEG_Z);
        let targets = [
            (far, Vec3::NEG_Z * 8.0),
            (shooter, Vec3::ZERO),
            (near, Vec3::NEG_Z * 4.0),
        ];
        let near_hit = hitscan(&ray, 10.0, shooter, &targets, &[]).unwrap();
        assert_eq!(near_hit.player, near);
        assert!(near_hit.distance < 4.0);
        assert_eq!(hitscan(&ray, 10.0, shooter, &targets[1..2], &[]), None);

        let wall = |depth: f32| Aabb {
            min: Vec3::new(-1.0, 0.0, -depth - 1.0),
            max: Vec3::new(1.0, 2.0, -depth),
        };
        assert_eq!(
            hitscan(&ray, 10.0, shooter, &targets, &[wall(6.0)]),
            Some(near_hit)
        );
        assert_eq!(
            hitscan(&ray, 10.0, shooter, &targets[..1], &[wall(6.0)]),
            None
        );
        assert_eq!(
            hitscan(&ray, 10.0, shooter, &targets, &[wall(6.0), wall(3.0)]),
            None
        );
        assert_eq!(
            hitscan(&ray, 10.0, shooter, &targets, &[wall(near_hit.distance)]),
            None
        );
    }
}
