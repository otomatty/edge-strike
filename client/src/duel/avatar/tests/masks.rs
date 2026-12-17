//! 目出し穴とゴーグルが距離や表情で崩れないことを確認する。
use super::*;

#[test]
fn masks_cover_the_jaw_and_neck_and_only_exposed_eyes_blink() {
    for side in 0..2 {
        for close in [true, false] {
            let mut face = geometry::Model::skinned(close);
            portrait::sculpt(&mut face, side, close);
            let mesh = face.finish(false);
            let Some(Values::Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
                panic!()
            };
            let Some(Values::Float32x4(rgb)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR) else {
                panic!()
            };
            let Some(Values::Uint16x4(joints)) = mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX) else {
                panic!()
            };
            let mut eyes = [false; 2];
            let mut skin = false;
            for (i, &[x, y, z]) in points.iter().enumerate() {
                let [r, g, ..] = rgb[i];
                let exposed = r > 0.09 && r > 1.65 * g;
                let blink = joints[i][0] as usize == EYES;
                if exposed || blink {
                    assert!(side == 1 && (1.61..1.656).contains(&y) && x.abs() < 0.069 && z < 0.);
                }
                skin |= exposed;
                if blink {
                    eyes[usize::from(x > 0.)] = true;
                }
            }
            assert_eq!(eyes, [side == 1 && close; 2]);
            assert_eq!(skin, side == 1);
            // 首の後ろ、顎、鼻筋のどこにも抜けがない。正面は -Z。
            for [y, depth] in [[1.479, 0.058_f32], [1.53, -0.090], [1.59, -0.106]] {
                assert!(points.iter().any(|&[x, h, z]| x.abs() < 0.025
                    && (h - y).abs() < 0.016
                    && z * depth.signum() >= depth.abs()));
            }
        }
    }
}

#[test]
fn the_visor_keeps_its_finish_and_follows_the_head_at_both_distances() {
    let map = textile::finish_map();
    let texels = map.data.as_deref().unwrap();
    for side in 0..2 {
        for close in [true, false] {
            let [body, _] = outfit::tailor(side, close);
            let Some(Values::Float32x3(points)) = body.attribute(Mesh::ATTRIBUTE_POSITION) else {
                panic!()
            };
            let Some(Values::Float32x2(uv)) = body.attribute(Mesh::ATTRIBUTE_UV_1) else {
                panic!()
            };
            let Some(Values::Uint16x4(joints)) = body.attribute(Mesh::ATTRIBUTE_JOINT_INDEX) else {
                panic!()
            };
            let mut covered = [false; 2];
            for (i, &[_, v]) in uv.iter().enumerate() {
                let row = (map.height() as f32 * v) as usize;
                if texels[4 * row + 1] < 100 {
                    let [x, y, z] = points[i];
                    assert!(y > 1.59 && y < 1.67 && z < 0.);
                    assert_eq!(joints[i][0] as usize, HEAD);
                    covered[usize::from(x > 0.)] = true;
                }
            }
            assert_eq!(covered, [side == 0; 2]);
        }
    }
}

// 正面 (-Z) から投影し、実際に手前に出る面の生地を調べる。
// 目の頂点が存在しても、その前を簡略化した布が横切ると見えない。
fn visible_fabric(mesh: &Mesh, p: Vec2) -> f32 {
    let Some(Values::Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
        panic!()
    };
    let Some(Values::Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_1) else {
        panic!()
    };
    let indices: Vec<_> = mesh.indices().unwrap().iter().collect();
    let mut nearest = f32::INFINITY;
    let mut v = None;
    for &[i, j, k] in indices.as_chunks::<3>().0 {
        let [a, b, c] = [i, j, k].map(|n| Vec3::from(points[n]));
        let (ab, ac, ap) = ((b - a).xy(), (c - a).xy(), p - a.xy());
        let d = ab.perp_dot(ac);
        if d >= 0. {
            continue;
        }
        let x = ap.perp_dot(ac) / d;
        let y = ab.perp_dot(ap) / d;
        if x >= 0. && y >= 0. && x + y <= 1. {
            let depth = a.z + x * (b.z - a.z) + y * (c.z - a.z);
            if depth < nearest {
                nearest = depth;
                v = Some(uv[i][1]);
            }
        }
    }
    v.expect("目の高さに面が必要")
}

#[test]
fn the_opening_and_lens_cover_both_eye_positions_at_each_detail_level() {
    for side in 0..2 {
        let expected = if side == 0 { 504. } else { 480. };
        for close in [true, false] {
            let [body, _] = outfit::tailor(side, close);
            for sign in [-1., 1.] {
                for x in [0.018, 0.025, 0.034, 0.046] {
                    let p = Vec2::new(sign * x, 1.631);
                    assert_eq!(
                        visible_fabric(&body, p) * 512.,
                        expected,
                        "side={side}, close={close}, p={p}"
                    );
                }
            }
        }
    }
}
