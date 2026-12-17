//! 港湾警備兵と回収隊の工兵。状態色は識別布だけに重ねる。
mod carrier;
mod gloves;
mod headgear;
mod limbs;

use super::{geometry::*, portrait, rig::*};
use bevy::prelude::*;

const RUBBER: Ink = [24, 30, 32];
const INK: Ink = [34, 41, 44];
const CLIP: Ink = [53, 61, 61];
const METAL: Ink = [156, 164, 159];
pub(super) const CLOTH: Ink = [241, 245, 242];

/// 迷彩布、荷重を受けるベスト、硬い外装を同系色の明度差で分ける。
#[derive(Clone, Copy)]
struct Uniform {
    guard: bool,
    camo: Ink,
    vest: Ink,
    plate: Ink,
    strap: Ink,
    edge: Ink,
}

pub(super) const GUARD_CAMO: Ink = [102, 126, 143];

const TEAMS: [Uniform; 2] = [
    Uniform {
        guard: true,
        camo: GUARD_CAMO,
        vest: [57, 72, 79],
        plate: [85, 102, 110],
        strap: [100, 110, 112],
        edge: [155, 171, 174],
    },
    Uniform {
        guard: false,
        camo: [160, 154, 113],
        vest: [98, 98, 69],
        plate: [134, 123, 90],
        strap: [164, 146, 107],
        edge: [204, 185, 140],
    },
];

pub(super) fn tailor(player: usize, close: bool) -> [Mesh; 2] {
    let mut body = Model::skinned(close);
    let mut band = Model::skinned(close);
    let uniform = TEAMS[player];
    blouse(&mut body, uniform, close);
    carrier::vest(&mut body, &mut band, uniform, close);
    for side in SIDES {
        limbs::sleeve(&mut body, &mut band, side, uniform, close);
        limbs::trousers(&mut body, &mut band, side, uniform, close);
        limbs::boots(&mut body, side, uniform, close);
    }
    body.tailor(FIT[player]);
    band.tailor(FIT[player]);
    // 手は体格に合わせて縮めず、共通の握りの太さに合わせる。
    gloves::hold(&mut body, uniform, close);
    body.surface(Surface::Plain);
    portrait::sculpt(&mut body, player, close);
    headgear::equip(&mut body, &mut band, player, close);
    [body.finish(false), band.finish(true)]
}

fn blouse(body: &mut Model, uniform: Uniform, close: bool) {
    let n = if close { 20 } else { 10 };
    body.surface(Surface::Camo);
    body.solid(
        0.,
        n,
        &[
            [834., 62., 65., 16.],
            [879., 149., 111., 14.],
            [933., 186., 131., 7.],
            [1009., 169., 124., 3.],
        ],
        tint(uniform.camo, 0.86),
        bind(HIPS),
    );
    body.loft(
        0.,
        n,
        &[
            [990., 166., 117., 1.],
            [1032., 180., 131., 3.],
            [1051., 184., 137., 6.],
            [1069., 176., 126., 7.],
            [1112., 180., 134., 6.],
            [1213., 186., 139., 4.],
            [1334., 205., 143., -1.],
            [1398., 218., 128., -1.],
            [1430., 184., 101., 4.],
            [1461., 89., 86., 0.],
        ],
        |mut p, a| {
            let fold = (p.y * 0.054 + a * 6.).sin();
            p.z += fold * 3.;
            let shade = 0.91 - 0.16 * a.sin().abs().powi(4) + 0.063 * fold;
            (
                p,
                tint(uniform.camo, shade),
                mix(HIPS, CHEST, (p.y - 1010.) / 118.),
            )
        },
    );
}

/// 染め分けた識別布に港の二本線を入れる。前面と背面で同じ傾き。
fn insignia(m: &mut Model, at: [f32; 3], size: f32, skin: Skin) {
    let [x, y, z] = at;
    let dir = if z < 0. { -1. } else { 1. };
    for s in [-1., 1.] {
        let anchor = [x + s * size * 0.23, y, z];
        m.orient(anchor, Quat::from_rotation_z(-0.38 * dir), |m| {
            m.tab(anchor, [0.27 * size, size, 2.4], [222, 222, 191], skin);
        });
    }
}
