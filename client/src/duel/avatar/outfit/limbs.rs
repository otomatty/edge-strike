//! 袖と膝は関節をまたいで変形し、硬いパーツは片側の骨だけに固定する。
use super::*;
use std::f32::consts::FRAC_PI_2;

pub(super) fn sleeve(m: &mut Model, band: &mut Model, side: Side, u: Uniform, close: bool) {
    let s = side.sign;
    let x = REST[side.upper].x * 1000.;
    let upper = bind(side.upper);
    let n = if close { 16 } else { 7 };
    m.surface(Surface::Camo);
    m.loft(
        x,
        n,
        &[
            [866., 53., 57., -2.],
            [918., 58., 59., -5.],
            [990., 70., 77., -6.],
            [1031., 73., 80., -8.],
            [1065., 68., 73., -3.],
            [1082., 78., 80., 3.],
            [1101., 70., 76., 2.],
            [1133., 72., 79., 0.],
            [1192., 74., 85., -1.],
            [1255., 80., 91., -2.],
            [1322., 81., 97., -3.],
            [1390., 87., 94., 0.],
            [1432., 71., 74., 3.],
            [1460., 31., 34., 4.],
        ],
        |mut p, a| {
            let fold = (a * 4. + p.y * 0.08).cos();
            p.y += fold * 6.;
            p.z += fold * 1.9;
            (
                p,
                tint(u.camo, 0.87 + 0.13 * fold - 0.09 * a.sin() * s),
                mix(side.elbow, side.upper, (p.y - 1030.) / 132.),
            )
        },
    );
    // 保護状態などは左右の腕章にも表示。斜めや横からも識別できるよう一周させる。
    m.surface(Surface::Webbing);
    m.solid(
        x,
        n,
        &[[1210., 79., 91., -3.], [1297., 88., 101., -3.]],
        INK,
        upper,
    );
    band.solid(
        x,
        n,
        &[[1225., 82., 95., -3.], [1278., 88., 104., -3.]],
        CLOTH,
        upper,
    );
    // 外側を長く残した肩当て。
    m.surface(Surface::Shell);
    m.loft(
        x,
        n,
        &[
            [1290., 88., 107., -1.],
            [1302., 91., 109., 0.],
            [1376., 98., 107., 0.],
            [1429., 84., 90., 3.],
            [1467., 52., 53., 4.],
            [1473., 19., 21., 5.],
        ],
        |mut p, a| {
            p.x += s * 4.;
            p.y += ((1360. - p.y) / 65.).max(0.) * 22. * (1. - s * a.sin());
            let color = if p.y < 1303. { INK } else { u.plate };
            (p, tint(color, 0.91 + 0.09 * a.cos().abs()), upper)
        },
    );
    if close {
        let at = [x + s * 92., 1376., 0.];
        let rotation = Quat::from_rotation_y(-s * FRAC_PI_2);
        m.orient(at, rotation, |m| {
            m.panel(at, [135., 147., 33., 21.], u.vest, upper);
            m.panel([at[0], 1381., -19.], [114., 120., 12., 22.], u.plate, upper);
            m.tab([at[0], 1388., -28.], [78., 57., 6.], INK, upper);
            insignia(m, [at[0], 1388., -34.], 32., upper);
            for k in [-1., 1.] {
                m.tab([at[0] + k * 24., 1336., -26.], [36., 6., 6.], u.edge, upper);
            }
            m.panel(
                [at[0] - 9., 1249., 7.],
                [89., 66., 14., 12.],
                u.strap,
                upper,
            );
        });
        band.orient(at, rotation, |b| {
            b.tab([at[0] - 9., 1252., -3.], [65., 39., 9.], CLOTH, upper);
        });
        for j in 0..2 {
            m.tab(
                [x + s * 21., 1334. + 18. * j as f32, -106.],
                [37., 9., 10.],
                INK,
                upper,
            );
        }
        let elbow = bind(side.elbow);
        m.panel([x, 1078., 66.], [109., 115., 75., 31.], INK, elbow);
        m.panel([x, 1084., 94.], [94., 101., 37., 25.], u.vest, elbow);
        m.solid(
            x,
            14,
            &[[1001., 75., 82., -6.], [1036., 77., 86., -6.]],
            u.vest,
            elbow,
        );
        let arm = [x + 68. * s, 955., -4.];
        m.orient(arm, rotation, |m| {
            m.panel(arm, [102., 157., 33., 18.], INK, elbow);
            m.panel([arm[0], 956., -23.], [88., 132., 17., 21.], u.plate, elbow);
            for y in [925., 944., 963.] {
                m.tab([arm[0], y, -32.], [55., 8., 5.], CLIP, elbow);
            }
        });
    }
    glove(m, band, side, u, close);
}

fn glove(body: &mut Model, team: &mut Model, side: Side, u: Uniform, close: bool) {
    let s = side.sign;
    let x = REST[side.upper].x * 1000.;
    let wrist = bind(side.wrist);
    let forearm = bind(side.elbow);
    body.surface(Surface::Webbing);
    body.solid(
        x,
        if close { 12 } else { 6 },
        &[
            [828., 45., 43., 0.],
            [849., 53., 54., 0.],
            [901., 56., 59., 0.],
        ],
        INK,
        forearm,
    );
    body.solid(
        x,
        if close { 14 } else { 6 },
        &[
            [701., 25., 33., -4.],
            [737., 40., 49., -1.],
            [808., 39., 51., -3.],
            [850., 37., 41., 0.],
        ],
        CLIP,
        wrist,
    );
    if !close {
        return;
    }
    body.solid(
        x,
        12,
        &[[850., 55., 57., 0.], [874., 57., 57., 0.]],
        u.vest,
        forearm,
    );
    if s < 0. {
        body.oval([x, 861., -55.], [25., 24., 10.], u.strap, forearm);
        body.oval([x, 861., -62.], [18., 17., 7.], INK, forearm);
        team.tab([x + 4., 864., -69.], [9., 3., 2.], CLOTH, forearm);
    }
    body.panel(
        [x + s * 34., 778., -1.],
        [17., 59., 79., 7.],
        u.plate,
        wrist,
    );
    for j in 0..4 {
        body.tab(
            [x + s * 38., 758., -32. + 20. * j as f32],
            [15., 22., 13.],
            RUBBER,
            wrist,
        );
    }
    // 親指を内側に寄せ、ほかの指を軽く曲げる。
    body.cord(
        &[
            [x, 795., -35., 17.],
            [x - s * 8., 772., -55., 16.],
            [x - s * 28., 751., -59., 13.],
            [x - s * 35., 747., -54., 7.],
        ],
        INK,
        wrist,
    );
    for finger in 0..4 {
        let z = -34. + finger as f32 * 22.;
        let end = [692., 685., 690., 703.][finger];
        body.cord(
            &[
                [x + s * 9., 747., z, 13.],
                [x + s * 12., end + 16., z, 12.],
                [x - s * 6., end, z, 10.],
                [x - s * 27., end + 9., z, 8.],
            ],
            INK,
            wrist,
        );
    }
}

pub(super) fn trousers(m: &mut Model, band: &mut Model, side: Side, u: Uniform, close: bool) {
    let s = side.sign;
    let x = 100. * s;
    let n = if close { 16 } else { 7 };
    let knee = bind(side.knee);
    let thigh = bind(side.thigh);
    let flex = |y: f32| mix(side.knee, side.thigh, (y - 456.) / 120.);
    m.surface(Surface::Camo);
    m.loft(
        x,
        n,
        &[
            [183., 55., 66., 0.],
            [262., 68., 79., 9.],
            [277., 75., 83., 8.],
            [299., 70., 76., 9.],
            [372., 84., 94., 15.],
            [424., 83., 96., 11.],
            [466., 80., 89., 8.],
            [518., 84., 94., -2.],
            [577., 83., 96., -4.],
            [653., 98., 106., -8.],
            [786., 106., 123., 0.],
            [872., 104., 124., 4.],
            [934., 103., 123., 4.],
            [970., 76., 104., 9.],
        ],
        |mut p, a| {
            let fold = (a * 5. + p.y * 0.031).sin();
            p.y += fold * 5.;
            let shade = 0.94 + 0.09 * fold + 0.08 * a.sin() * s;
            let skin = if p.y >= 862. {
                mix(side.thigh, HIPS, (p.y - 861.) / 103.)
            } else {
                flex(p.y)
            };
            (p, tint(u.camo, shade), skin)
        },
    );
    m.surface(Surface::Webbing);
    // 膝の裏にまわる伸縮バンドは脚の曲げ伸ばしについていく。
    m.loft(
        x,
        n,
        &[
            [428., 84., 99., 9.],
            [463., 86., 102., 5.],
            [512., 90., 108., -5.],
            [565., 86., 106., -5.],
            [595., 91., 104., -4.],
        ],
        |p, _| (p, tint(u.vest, 0.74), flex(p.y)),
    );
    m.solid(
        x,
        n,
        &[[748., 111., 125., 0.], [794., 111., 130., 0.]],
        u.vest,
        thigh,
    );
    m.surface(Surface::Shell);
    // 一枚の硬い膝当て。すねの向きに合わせ、しゃがんだときに腿側へ引き伸ばさない。
    m.panel([x, 491., -90.], [123., 150., 59., 32.], INK, knee);
    let pocket = [x + s * 100., 712., -3.];
    let turn = Quat::from_rotation_y(-s * 1.29);
    m.orient(pocket, turn, |m| {
        m.surface(Surface::Webbing);
        m.panel(pocket, [166., 173., 73., 18.], u.vest, thigh);
        if close {
            m.panel(
                [pocket[0], 770., -35.],
                [173., 66., 27., 18.],
                u.strap,
                thigh,
            );
            m.tab([pocket[0], 713., -45.], [25., 106., 12.], INK, thigh);
            m.panel([pocket[0], 739., -55.], [41., 34., 13., 6.], CLIP, thigh);
            for t in [-1., 1.] {
                m.tab(
                    [pocket[0] + t * 56., 693., -41.],
                    [7., 98., 6.],
                    u.strap,
                    thigh,
                );
            }
        }
    });
    if !close {
        return;
    }
    m.surface(Surface::Shell);
    m.panel([x, 492., -120.], [109., 129., 22., 29.], u.plate, knee);
    m.panel(
        [x, 496., -132.],
        [87., 88., 11., 24.],
        tint(u.plate, 1.18),
        knee,
    );
    for j in [-1., 1.] {
        m.tab(
            [x, 496. + j * 26., -138.],
            [55., 8., 5.],
            tint(u.vest, 0.8),
            knee,
        );
        m.tab([x + j * 47., 492., -130.], [7., 28., 7.], INK, knee);
    }
    m.cord(
        &[
            [x + s * 73., 833., -91., 5.],
            [x + s * 50., 812., -111., 5.],
            [x + s * 26., 792., -123., 4.],
        ],
        INK,
        thigh,
    );
    m.tab([x + s * 32., 775., -120.], [47., 41., 19.], INK, thigh);
    band.tab(
        [x + s * 32., 775., -132.],
        [31., 14., 6.],
        [182, 184, 186],
        thigh,
    );
    m.solid(
        x,
        14,
        &[[300., 75., 84., 11.], [325., 80., 91., 10.]],
        u.vest,
        knee,
    );
}

pub(super) fn boots(m: &mut Model, side: Side, u: Uniform, close: bool) {
    let x = 100. * side.sign;
    let foot = bind(side.ankle);
    let n = if close { 16 } else { 7 };
    let leather = if u.guard { [47, 55, 60] } else { [91, 79, 59] };
    m.surface(Surface::Shell);
    m.solid(
        x,
        n,
        &[
            [0., 69., 152., -57.],
            [12., 76., 158., -57.],
            [31., 76., 158., -57.],
            [43., 73., 156., -57.],
        ],
        RUBBER,
        foot,
    );
    // つま先は本体と同じ面で塗り分け、近い距離でも革とゴムが交差しないようにする。
    m.loft(
        x,
        n,
        &[
            [34., 73., 154., -58.],
            [62., 73., 154., -58.],
            [89., 69., 148., -55.],
            [106., 67., 121., -35.],
            [136., 67., 103., -14.],
            [179., 66., 82., 2.],
            [246., 72., 85., 4.],
            [260., 68., 78., 4.],
        ],
        |p, _| {
            (
                p,
                if p.z < -126. && p.y < 100. {
                    INK
                } else {
                    leather
                },
                foot,
            )
        },
    );
    m.solid(
        x,
        n,
        &[[213., 74., 88., 4.], [247., 76., 90., 5.]],
        INK,
        foot,
    );
    if !close {
        return;
    }
    // 厚いブロック底。
    for s in [-1., 1.] {
        for i in 0..5 {
            let z = -164. + i as f32 * 54.;
            let r = 74. * (1. - ((z + 57.) / 158.).powi(2)).sqrt();
            m.tab([x + s * (r - 4.), 13., z], [21., 24., 31.], INK, foot);
        }
    }
    let tongue = [x, 161., -81.];
    m.orient(tongue, Quat::from_rotation_x(0.51), |a| {
        a.panel(tongue, [82., 139., 26., 11.], tint(leather, 1.22), foot);
    });
    for j in 0..5 {
        let t = j as f32;
        let z = [-145., -124., -107., -96., -88.][j];
        m.cord(
            &[
                [x - 39., 112. + 22. * t, z + 14., 4.],
                [x, 113. + 22. * t, z - 11., 4.],
                [x + 39., 122. + 22. * t, z + 14., 4.],
            ],
            u.strap,
            foot,
        );
    }
    m.tab([x, 231., 96.], [32., 56., 12.], u.strap, foot);
}
