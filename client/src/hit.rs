//! クライアント用の仮の当たり判定。共有実装に差し替えるときは `hitscan` の中身だけを替える。

use bevy::math::{DVec3, Vec3};
use edge_shared::movement::{Aabb, CollisionWorld};

pub struct HitQuery<'a> {
    pub origin: Vec3,
    pub direction: Vec3,
    pub max_distance: f32,
    pub world: &'a CollisionWorld,
    pub targets: &'a [TargetVolume],
}

#[derive(Debug, Clone, Copy)]
pub struct TargetVolume {
    pub id: u32,
    pub aabb: Aabb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitKind {
    World,
    Target(u32),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HitResult {
    pub kind: HitKind,
    pub point: Vec3,
    pub normal: Vec3,
    pub distance: f32,
}

pub fn hitscan(query: &HitQuery<'_>) -> Option<HitResult> {
    if !query.origin.is_finite() || !query.max_distance.is_finite() || query.max_distance < 0.0 {
        return None;
    }
    // 有限な f32 の方向なら、極端な長さでも正規化時の二乗があふれない。
    let direction = query.direction.as_dvec3().try_normalize()?;
    let origin = query.origin.as_dvec3();
    let mut closest = None;
    let mut closest_distance = f64::from(query.max_distance);
    let mut consider = |kind, distance: f64, normal| {
        // 同じ距離なら先に調べた面を採用し、遮蔽物を優先する。
        if distance >= 0.0
            && distance <= closest_distance
            && (closest.is_none() || distance < closest_distance)
        {
            let point = (origin + direction * distance).as_vec3();
            if point.is_finite() {
                closest_distance = distance;
                closest = Some(HitResult {
                    kind,
                    point,
                    normal,
                    distance: distance as f32,
                });
            }
        }
    };

    if direction.y != 0.0 && query.world.floor_y.is_finite() {
        let distance = (f64::from(query.world.floor_y) - origin.y) / direction.y;
        consider(
            HitKind::World,
            distance,
            Vec3::Y * -(direction.y.signum() as f32),
        );
    }
    for aabb in &query.world.boxes {
        if let Some((distance, normal)) = intersect_box(origin, direction, aabb) {
            consider(HitKind::World, distance, normal);
        }
    }
    for target in query.targets {
        if let Some((distance, normal)) = intersect_box(origin, direction, &target.aabb) {
            consider(HitKind::Target(target.id), distance, normal);
        }
    }
    closest
}

fn intersect_box(origin: DVec3, direction: DVec3, aabb: &Aabb) -> Option<(f64, Vec3)> {
    if !aabb.min.is_finite() || !aabb.max.is_finite() || !aabb.min.cmple(aabb.max).all() {
        return None;
    }

    let mut enter = (f64::NEG_INFINITY, Vec3::ZERO);
    let mut exit = (f64::INFINITY, Vec3::ZERO);
    for axis in 0..3 {
        let start = origin[axis];
        let speed = direction[axis];
        let min = f64::from(aabb.min[axis]);
        let max = f64::from(aabb.max[axis]);
        if speed == 0.0 {
            if start < min || start > max {
                return None;
            }
            continue;
        }

        let first = (min - start) / speed;
        let second = (max - start) / speed;
        let mut normal = Vec3::ZERO;
        normal[axis] = -(speed.signum() as f32);
        let near = first.min(second);
        let far = first.max(second);
        if near > enter.0 {
            enter = (near, normal);
        }
        if far < exit.0 {
            exit = (far, -normal);
        }
        if enter.0 > exit.0 {
            return None;
        }
    }

    // 箱の中から撃つ場合は、最初に通過する出口の面を返す。
    if enter.0 >= 0.0 {
        Some(enter)
    } else if exit.0 >= 0.0 {
        Some(exit)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIGIN: Vec3 = Vec3::new(0.0, 1.5, 0.0);
    const TARGET: TargetVolume = TargetVolume {
        id: 1,
        aabb: Aabb::from_min_max(Vec3::new(-0.5, 1.0, -6.0), Vec3::new(0.5, 2.0, -5.0)),
    };

    fn query(world: &CollisionWorld) -> HitQuery<'_> {
        HitQuery {
            origin: ORIGIN,
            direction: Vec3::NEG_Z * 2.0,
            max_distance: 20.0,
            world,
            targets: &[TARGET],
        }
    }

    #[test]
    fn hits_front_face_of_nearest_target() {
        let world = CollisionWorld::default();
        let mut query = query(&world);
        let far = TargetVolume {
            id: 2,
            aabb: Aabb::from_min_max(TARGET.aabb.min - Vec3::Z, TARGET.aabb.max - Vec3::Z),
        };
        let targets = [far, TARGET];
        query.targets = &targets;
        assert_eq!(
            hitscan(&query),
            Some(HitResult {
                kind: HitKind::Target(1),
                point: Vec3::new(0.0, 1.5, -5.0),
                normal: Vec3::Z,
                distance: 5.0,
            })
        );
    }

    #[test]
    fn parallel_ray_outside_a_slab_misses() {
        let world = CollisionWorld::default();
        let mut query = query(&world);
        query.origin.x = 1.0;
        assert_eq!(hitscan(&query), None);
    }

    #[test]
    fn world_occludes_target_even_at_equal_distance() {
        for front in [-2.0, -5.0] {
            let world = CollisionWorld {
                boxes: vec![Aabb::from_min_max(
                    Vec3::new(-1.0, 0.0, front - 1.0),
                    Vec3::new(1.0, 3.0, front),
                )],
                ..Default::default()
            };
            let hit = hitscan(&query(&world)).unwrap();
            assert_eq!(hit.kind, HitKind::World);
            assert_eq!(hit.distance, -front);
        }
    }

    #[test]
    fn hits_floor_with_upward_normal() {
        let world = CollisionWorld::default();
        let mut query = query(&world);
        query.direction = Vec3::NEG_Y;
        let hit = hitscan(&query).unwrap();
        assert_eq!(hit.kind, HitKind::World);
        assert_eq!(hit.point, Vec3::ZERO);
        assert_eq!(hit.normal, Vec3::Y);
        assert_eq!(hit.distance, 1.5);
    }

    #[test]
    fn maximum_distance_includes_the_endpoint() {
        let world = CollisionWorld::default();
        let mut query = query(&world);
        query.max_distance = 4.9;
        assert_eq!(hitscan(&query), None);
        query.max_distance = 5.0;
        assert!(hitscan(&query).is_some());
    }

    #[test]
    fn ray_from_inside_uses_the_outward_exit_normal() {
        let world = CollisionWorld::default();
        let mut query = query(&world);
        query.origin.z = -5.5;
        let hit = hitscan(&query).unwrap();
        assert_eq!(hit.normal, Vec3::NEG_Z);
        assert_eq!(hit.distance, 0.5);
    }

    #[test]
    fn rejects_invalid_inputs_and_skips_invalid_boxes() {
        let world = CollisionWorld {
            floor_y: f32::NAN,
            boxes: vec![Aabb::from_min_max(Vec3::splat(f32::NAN), Vec3::ONE)],
        };
        let mut query = query(&world);
        assert_eq!(hitscan(&query).unwrap().kind, HitKind::Target(1));
        for direction in [
            Vec3::ZERO,
            Vec3::splat(f32::NAN),
            Vec3::splat(f32::INFINITY),
        ] {
            query.direction = direction;
            assert_eq!(hitscan(&query), None);
        }
        query.direction = Vec3::NEG_Z;
        query.max_distance = f32::NAN;
        assert_eq!(hitscan(&query), None);
        query.max_distance = 20.0;
        query.origin.x = f32::NAN;
        assert_eq!(hitscan(&query), None);
    }
}
