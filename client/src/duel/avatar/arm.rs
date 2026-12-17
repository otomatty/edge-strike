//! 主観カメラで見える手元。奥行きと親の座標は ViewModel に合わせる。
//! 袖の先は広い視野角でも画面下端の外へ伸ばす。
use super::{
    geometry::*,
    outfit::{CLOTH, GUARD_CAMO},
    rig::HIPS,
};
use bevy::prelude::*;

pub(super) fn hand() -> [Mesh; 2] {
    sleeve(false)
}

pub(super) fn trigger() -> [Mesh; 2] {
    sleeve(true)
}

fn sleeve(right_hand: bool) -> [Mesh; 2] {
    let mut m = Model::default();
    let mut band = Model::default();
    let fixed = bind(HIPS);
    // 手首が原点。前腕の軸に沿って袖の断面と時計の文字盤を配置する。
    let (cuff, axis) = if right_hand {
        (Vec3::new(34., -80., 65.), Vec3::new(-0.34, 0.46, -0.82))
    } else {
        (Vec3::new(-42., -77., -332.), Vec3::new(0.52, 0.55, -0.674))
    };
    let axis = axis.normalize();
    let right = axis.cross(Vec3::Y).normalize();
    let back = right.cross(axis);
    let project = |p: Vec3| cuff + right * p.x + axis * p.y + back * p.z;
    let black = [21, 29, 40];
    let dark = [36, 49, 66];
    let gray = [72, 92, 109];
    let tape = [221, 242, 249];
    m.surface(Surface::Camo);
    m.loft(
        0.,
        28,
        &[
            [-546., 84., 92., 0.],
            [-299., 76., 84., 1.],
            [-249., 72., 81., 2.],
            [-209., 73., 72., -3.],
            [-196., 70., 67., -5.],
            [-186., 67., 64., -2.],
            [-120., 62., 64., 2.],
            [-110., 60., 62., 2.],
            [-103., 56., 57., 0.],
            [-91., 58., 58., 1.],
            [-68., 53., 52., -3.],
            [-56., 56., 53., -1.],
            [-42., 50., 49., 0.],
            [-39., 43., 43., 0.],
        ],
        |mut p, a| {
            let fold = (a * 5. + p.y * 0.058).sin() + 0.5 * (a * 3. + p.y * 0.032).cos();
            p.y += fold * 4.;
            p.z += fold * 1.4;
            (
                project(p),
                tint(GUARD_CAMO, 0.91 + 0.08 * fold + 0.052 * (p.y * 0.197).sin()),
                fixed,
            )
        },
    );
    m.surface(Surface::Webbing);
    m.loft(
        0.,
        28,
        &[
            [-184., 71., 71., -1.],
            [-178., 72., 72., -1.],
            [-166., 71., 72., -1.],
            [-140., 70., 71., 1.],
            [-122., 69., 70., 1.],
            [-119., 65., 66., 1.],
        ],
        |p, _| (project(p), dark, fixed),
    );
    // 濃色の袖口の上に細い識別布。腕章と同じ染料と織り目を共有する。
    band.loft(
        0.,
        28,
        &[[-165., 73., 74., -1.], [-142., 72., 73., 1.]],
        |p, _| (project(p), CLOTH, fixed),
    );
    for (lo, hi, r, color) in [
        (-122., -119., 70., gray),
        (-49., -35., 49., dark),
        (-36., 7., 45., black),
        (-27., -6., 47., gray),
        (-24., -9., 47.5, dark),
        (3., 9., 43., dark),
    ] {
        m.loft(0., 24, &[[lo, r, r, 0.], [hi, r, r, 0.]], |p, _| {
            (project(p), color, fixed)
        });
    }
    m.surface(Surface::Shell);
    m.loft(
        0.,
        22,
        &[
            [-12., 42., 43., 0.],
            [18., 46., 38., -3.],
            [44., 54., 39., -5.],
            [78., 52., 36., -8.],
            [99., 34., 33., -12.],
        ],
        |p, _| (project(p), dark, fixed),
    );
    // 手袋の甲と腕時計。
    let mut spot = |p: [f32; 3], r: [f32; 3], c: Ink| {
        m.grid(18, 10, true, |col, row| {
            let a = col as f32 * std::f32::consts::TAU / 18.;
            let b = (row as f32 - 4.5) * 0.33;
            let xyz = Vec3::new(a.sin() * b.cos(), b.sin(), -a.cos() * b.cos());
            (project(Vec3::from(p) + Vec3::from(r) * xyz), c, fixed)
        })
    };
    spot([-6., 47., 27.], [39., 36., 12.], black);
    spot([-6., 49., 33.], [34., 32., 9.], gray);
    spot([-6., 49., 36.], [31., 29., 7.], dark);
    if !right_hand {
        spot([0., -17., 45.], [24., 23., 7.], black);
        spot([0., -17., 50.], [20., 20., 6.], gray);
        spot([0., -17., 54.], [18., 18., 4.], black);
        spot([0., -17., 58.], [2., 2., 1.], tape);
    }
    let line = |path: &[[f32; 4]], m: &mut Model, c: Ink| {
        m.cord(
            &path
                .iter()
                .map(|p| project(Vec4::from(*p).truncate()).extend(p[3]).to_array())
                .collect::<Vec<_>>(),
            c,
            fixed,
        );
    };
    for dx in [-6., 6.] {
        line(
            &[[-10. + dx, 40., 43., 2.2], [-1. + dx, 56., 43., 2.2]],
            &mut m,
            tape,
        );
    }
    if right_hand {
        // 拳銃のグリップを握る3本の指と、引き金に添えた人差し指。
        for y in [-39., -58., -77.] {
            m.cord(
                &[
                    [36., y, 22., 12.],
                    [29., y, -6., 12.],
                    [16., y, -20., 11.],
                    [-11., y, -17., 10.],
                    [-18., y, -4., 7.],
                ],
                black,
                fixed,
            );
        }
        m.cord(
            &[
                [33., -18., 23., 12.],
                [29., -16., -10., 11.],
                [14., -16., -34., 9.],
                [1., -17., -34., 7.],
            ],
            gray,
            fixed,
        );
        m.cord(
            &[
                [15., -33., 45., 16.],
                [-16., -22., 30., 15.],
                [-26., -15., 1., 13.],
                [-28., -13., -24., 9.],
            ],
            dark,
            fixed,
        );
        return [m.rigid(false), band.rigid(true)];
    }
    for n in 0..12 {
        let angle = n as f32 * std::f32::consts::TAU / 12.;
        let (x, y) = angle.sin_cos();
        line(
            &[
                [x * 15., -17. + y * 15., 56.8, 0.7],
                [x * 12., -17. + y * 12., 57.5, 0.7],
            ],
            &mut m,
            if n % 3 == 0 { tape } else { gray },
        );
    }
    line(
        &[
            [-6., -14., 58., 1.],
            [0., -17., 58.6, 1.3],
            [7., -10., 58., 0.84],
        ],
        &mut m,
        [87, 217, 253],
    );
    // 親指と曲げた4本の指。
    m.cord(
        &[
            [-53., -63., -348., 23.],
            [-53., -30., -363., 22.],
            [-44., -12., -384., 18.],
            [-38., -3., -410., 15.],
            [-33., 1., -433., 14.],
            [-29., 0., -441., 9.],
        ],
        dark,
        fixed,
    );
    m.cord(
        &[
            [-63., -33., -362., 7.],
            [-57., -10., -385., 6.],
            [-48., -1., -405., 4.],
        ],
        gray,
        fixed,
    );
    m.cord(
        &[
            [-52., 1., -401., 8.],
            [-46., 8., -411., 8.],
            [-42., 10., -429., 7.],
            [-33., 8., -440., 4.],
        ],
        black,
        fixed,
    );
    for i in 0..4 {
        let z = -431. + i as f32 * 23.;
        let r = [13., 14., 13., 12.][i];
        m.cord(
            &[
                [-46., -41., z, r],
                [-31., -58., z, r],
                [2., -62., z, r],
                [35., -53., z, r],
                [44., -29., z, r],
                [41., -17., z, r * 0.66],
            ],
            black,
            fixed,
        );
    }
    [m.rigid(false), band.rigid(true)]
}
