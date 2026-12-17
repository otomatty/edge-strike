//! 接地した靴の下にだけ薄い影を置く。床の高さは上の通路と区別する。
use super::motion::Sample;
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use edge_shared::movement::{CollisionWorld, STEP_HEIGHT};
use std::f32::consts::TAU;

pub(super) fn mesh() -> Mesh {
    const N: u16 = 16;
    let mut points = vec![[0., 0., 0.]];
    let mut colors = vec![[0.009, 0.016, 0.026, 0.63]];
    let mut faces = vec![];
    for (n, (scale, alpha)) in [(0.48, 0.51), (0.73, 0.19), (1., 0.)]
        .into_iter()
        .enumerate()
    {
        let first = 1 + n as u16 * N;
        for k in 0..N {
            let angle = TAU * k as f32 / N as f32;
            points.push([0.184 * scale * angle.cos(), 0., 0.245 * scale * angle.sin()]);
            colors.push([0.009, 0.016, 0.026, alpha]);
            let a = first + k;
            let b = first + (k + 1) % N;
            if n == 0 {
                faces.extend([0, b, a]);
            } else {
                faces.extend([a - N, b, a, a - N, b - N, b]);
            }
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 1., 0.]; points.len()])
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U16(faces))
}

/// 体の足元から一段以内の床とその縁までの距離。頭上の橋や壁の上面を除外する。
pub(super) fn surface(world: &CollisionWorld, point: Vec3) -> (f32, f32) {
    let mut top = world.floor_y;
    let mut edge = f32::INFINITY;
    for b in &world.boxes {
        if b.max.y <= point.y + STEP_HEIGHT + 0.001
            && b.max.y > top
            && point.xz().cmpge(b.min.xz()).all()
            && point.xz().cmple(b.max.xz()).all()
        {
            top = b.max.y;
            edge = (point - b.min).xz().min((b.max - point).xz()).min_element();
        }
    }
    (top, edge)
}

pub(super) fn place(foot: Transform, body: Sample, world: &CollisionWorld) -> Option<Transform> {
    if !body.grounded {
        return None;
    }
    let forward = (foot.rotation * Vec3::NEG_Z)
        .with_y(0.)
        .normalize_or(Vec3::NEG_Z);
    let center = foot.translation + forward * 0.054;
    let point = body.position + Quat::from_rotation_y(body.yaw) * center;
    let (top, edge) = surface(world, point.with_y(body.position.y));
    let size = (edge / 0.25).clamp(0., 1.);
    let lift = point.y - top - 0.10;
    if !(-0.04..0.17).contains(&lift) || size < 0.08 {
        return None;
    }
    let scale = size * (1. - lift.max(0.) / 0.18);
    Some(
        Transform::from_translation(center.with_y(top - body.position.y + 0.004))
            .looking_to(forward, Vec3::Y)
            .with_scale(Vec3::splat(scale)),
    )
}
