//! 港のチームジャケット、作業用パンツとスニーカー。
//! 色の変わる生地は、肌や反射帯と分けて同じ骨格に取り付ける。
use super::{geometry::*, portrait, rig::*};
use bevy::prelude::*;

const NAVY: Ink = [34, 51, 68];
const INK: Ink = [20, 31, 44];
const CANVAS: Ink = [55, 76, 94];
const TAPE: Ink = [239, 246, 234];
const RUBBER: Ink = [25, 32, 43];
const HEM: Ink = [79, 98, 109];
const METAL: Ink = [165, 185, 186];
const CLOTH: Ink = [249, 249, 243];

pub(super) fn tailor(player: usize, close: bool) -> [Mesh; 2] {
    let mut base = Model::default();
    let mut team = Model::default();
    jacket(&mut base, &mut team, close);
    for side in SIDES {
        sleeve(&mut base, &mut team, side, close);
        trousers(&mut base, &mut team, side, close);
        shoe(&mut base, &mut team, side, close);
    }
    base.tailor(FIT[player]);
    team.tailor(FIT[player]);
    portrait::sculpt(&mut base, &mut team, player, close);
    [base.finish(false), team.finish(true)]
}

fn jacket(body: &mut Model, team: &mut Model, close: bool) {
    let hips = bind(HIPS);
    let chest = bind(CHEST);
    let count = if close { 24 } else { 12 };
    body.solid(
        0.,
        count,
        &[
            [823., 45., 55., 16.],
            [845., 86., 75., 17.],
            [873., 151., 112., 14.],
            [902., 184., 131., 10.],
            [950., 189., 133., 8.],
            [1016., 168., 114., 2.],
        ],
        tint(CANVAS, 0.92),
        hips,
    );
    body.solid(
        0.,
        count,
        &[
            [978., 178., 128., 2.],
            [985., 183., 131., 2.],
            [1022., 177., 123., 0.],
            [1032., 157., 103., 0.],
        ],
        INK,
        hips,
    );
    let weight = |y: f32| mix(HIPS, CHEST, (y - 1010.) / 134.);
    team.loft(
        0.,
        count,
        &[
            [1014., 165., 116., 0.],
            [1036., 179., 130., 0.],
            [1069., 190., 139., 5.],
            [1083., 183., 130., 5.],
            [1128., 173., 128., 4.],
            [1200., 181., 132., 2.],
            [1293., 205., 145., 0.],
            [1355., 211., 148., -2.],
            [1398., 216., 127., 0.],
            [1430., 183., 103., 4.],
            [1461., 88., 86., 0.],
        ],
        |mut p, a| {
            let fold = if close {
                (a * 8. + p.y * 0.043).sin() * 3.
            } else {
                0.
            };
            p.z += fold;
            let shade =
                0.96 - 0.19 * a.sin().abs().powi(4) - 0.17 * f32::from(p.y < 1040.) + fold * 0.014;
            (p, tint(CLOTH, shade), weight(p.y))
        },
    );
    // 肩布と反射帯。胸元に浅い V 字、背中には水平な帯を入れる。
    let yoke = |p: Vec3, a: f32| {
        let mut p = p;
        p.y += (a.sin() * a.sin() - 0.5) * 26. * ((1430. - p.y) / 72.).clamp(0., 1.);
        p
    };
    body.loft(
        0.,
        count,
        &[
            [1342., 217., 159., -1.],
            [1364., 219., 158., -1.],
            [1365., 219., 158., -1.],
            [1394., 225., 143., 2.],
            [1421., 225., 120., 3.],
            [1442., 193., 104., 0.],
            [1470., 93., 89., 0.],
        ],
        |p, a| (yoke(p, a), if p.y < 1365. { TAPE } else { NAVY }, chest),
    );
    // 二重の立ち襟。前を低く開けて顎を動かせるようにする。
    body.loft(
        0.,
        count,
        &[
            [1449., 112., 98., 0.],
            [1506., 112., 106., 2.],
            [1529., 105., 100., 3.],
            [1531., 98., 94., 3.],
            [1506., 83., 80., 3.],
        ],
        |mut p, a| {
            p.y -= a.cos().max(0.).powi(4) * 42.;
            (p, if p.y > 1502. { CANVAS } else { INK }, chest)
        },
    );
    team.loft(
        0.,
        count,
        &[
            [1460., 119., 105., 2.],
            [1490., 118., 114., 3.],
            [1516., 113., 110., 3.],
            [1510., 110., 105., 3.],
            [1460., 85., 82., 3.],
        ],
        |mut p, a| {
            p.y -= a.cos().max(0.).powi(4) * 43.;
            (p, CLOTH, chest)
        },
    );
    if !close {
        return;
    }
    // 中心のファスナーを腰と胸で一緒に変形させる。
    let zip = [
        [1016., -121.],
        [1036., -136.],
        [1069., -140.],
        [1085., -131.],
        [1128., -131.],
        [1200., -137.],
        [1290., -151.],
        [1320., -157.],
        [1329., -163.],
        [1353., -163.],
        [1383., -145.],
        [1421., -121.],
        [1450., -113.],
        [1478., -110.],
    ];
    body.grid(6, zip.len(), false, |i, j| {
        let [y, z] = zip[j];
        let x = [-10., -3., -2.8, 2.8, 3., 10.][i];
        (
            Vec3::new(x, y, z),
            if i == 2 || i == 3 { HEM } else { INK },
            weight(y),
        )
    });
    body.oval([0., 1412., -136.], [9., 18., 6.], METAL, chest);
    body.oval([0., 1001., -131.], [40., 25., 9.], HEM, hips);
    body.oval([0., 1001., -139.], [30., 16., 5.], INK, hips);
    body.cord(
        &[
            [0., 988., -122., 3.],
            [9., 948., -127., 3.],
            [9., 909., -125., 3.],
            [0., 897., -123., 2.],
        ],
        NAVY,
        hips,
    );
    // 背面と胸の二本線は離れた位置でも向きを区別できるように大きさを変える。
    for i in [-1., 1.] {
        body.cord(
            &[
                [85. + i * 11., 1243., -136., 5.],
                [101. + i * 11., 1285., -137., 5.],
            ],
            TAPE,
            chest,
        );
        body.cord(
            &[
                [i * 32. - 21., 1194., 137., 12.],
                [i * 32. + 22., 1297., 148., 12.],
            ],
            TAPE,
            chest,
        );
        let s = i;
        body.cord(
            &[
                [83. * s, 1078., -117., 6.],
                [110. * s, 1115., -104., 6.],
                [138. * s, 1170., -86., 6.],
            ],
            NAVY,
            bind(CHEST),
        );
        body.oval([125. * s, 998., -91.], [15., 30., 12.], CANVAS, hips);
    }
    body.cord(
        &[
            [-134., 1277., -117., 6.],
            [-97., 1290., -132., 6.],
            [-47., 1302., -148., 6.],
        ],
        INK,
        chest,
    );
    body.oval([-50., 1295., -152.], [5., 12., 3.], METAL, chest);
}

fn sleeve(body: &mut Model, team: &mut Model, side: Side, close: bool) {
    let x = REST[side.upper].x * 1000.;
    let upper = bind(side.upper);
    let wrist = bind(side.wrist);
    let count = if close { 14 } else { 8 };
    let weight = |y: f32| mix(side.elbow, side.upper, (y - 1030.) / 132.);
    team.loft(
        x,
        count,
        &[
            [873., 49., 51., 0.],
            [897., 56., 63., -4.],
            [916., 53., 57., -3.],
            [1003., 71., 74., -6.],
            [1051., 76., 76., -3.],
            [1065., 68., 70., -3.],
            [1094., 74., 76., 0.],
            [1133., 66., 74., 0.],
            [1220., 75., 85., -3.],
            [1312., 82., 96., -3.],
            [1374., 86., 94., 1.],
            [1429., 72., 76., 3.],
            [1457., 41., 45., 4.],
            [1464., 13., 15., 3.],
        ],
        |mut p, a| {
            let fold = (a * 3. + p.y * 0.08).cos();
            p.y += fold * 3.;
            (
                p,
                tint(CLOTH, 0.92 + 0.07 * fold - 0.08 * a.sin() * side.sign),
                weight(p.y),
            )
        },
    );
    body.solid(
        x,
        count,
        &[
            [1223., 78., 89., -3.],
            [1252., 82., 92., -3.],
            [1310., 86., 99., -3.],
        ],
        NAVY,
        upper,
    );
    body.solid(
        x,
        count,
        &[[1234., 82., 94., -3.], [1262., 85., 97., -3.]],
        TAPE,
        upper,
    );
    body.solid(
        x,
        count,
        &[
            [829., 46., 43., 0.],
            [840., 52., 52., 0.],
            [884., 55., 55., 0.],
        ],
        INK,
        bind(side.elbow),
    );
    body.solid(
        x,
        count,
        &[
            [707., 23., 27., -2.],
            [736., 39., 47., 0.],
            [798., 37., 51., -3.],
            [851., 33., 40., 0.],
        ],
        NAVY,
        wrist,
    );
    if !close {
        return;
    }
    let s = side.sign;
    body.oval([x + s * 85., 1290., -4.], [6., 14., 23.], METAL, upper);
    body.solid(
        x,
        14,
        &[[853., 55., 55., 0.], [866., 56., 55., 0.]],
        CANVAS,
        bind(side.elbow),
    );
    let forearm = bind(side.elbow);
    if s < 0. {
        body.oval([x, 858., -55.], [23., 19., 8.], HEM, forearm);
        body.oval([x, 858., -62.], [15., 14., 6.], INK, forearm);
        team.oval([x + 5., 862., -68.], [5., 4., 2.], CLOTH, forearm);
    }
    body.oval([x + s * 33., 776., -1.], [10., 32., 42.], CANVAS, wrist);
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

fn trousers(body: &mut Model, team: &mut Model, side: Side, close: bool) {
    let s = side.sign;
    let x = 100. * s;
    let count = if close { 16 } else { 8 };
    let weight = |y: f32| mix(side.knee, side.thigh, (y - 456.) / 120.);
    body.loft(
        x,
        count,
        &[
            [155., 55., 66., 0.],
            [215., 63., 73., 0.],
            [257., 74., 79., 8.],
            [278., 66., 75., 9.],
            [370., 81., 95., 17.],
            [447., 82., 91., 7.],
            [475., 78., 86., 6.],
            [516., 84., 94., -2.],
            [577., 79., 92., -5.],
            [669., 96., 107., -7.],
            [785., 103., 124., 0.],
            [872., 104., 131., 4.],
            [932., 101., 122., 6.],
            [974., 79., 106., 9.],
        ],
        |p, a| {
            let shadow = 0.94 + 0.09 * (a * 5. + p.y * 0.031).sin() + 0.1 * a.sin() * s;
            let skin = if p.y >= 872. {
                mix(side.thigh, HIPS, (p.y - 865.) / 110.)
            } else {
                weight(p.y)
            };
            (p, tint(CANVAS, shadow), skin)
        },
    );
    body.loft(
        x,
        count,
        &[
            [437., 77., 91., 4.],
            [462., 86., 93., 3.],
            [510., 88., 99., -8.],
            [565., 83., 97., -7.],
            [585., 76., 95., -5.],
        ],
        |p, _| (p, INK, weight(p.y)),
    );
    let shin = bind(side.knee);
    team.solid(
        x,
        count,
        &[
            [267., 75., 81., 7.],
            [292., 77., 83., 9.],
            [309., 76., 84., 10.],
        ],
        CLOTH,
        shin,
    );
    if !close {
        return;
    }
    let thigh = bind(side.thigh);
    // 斜めポケットと膝の布の折り返し。
    body.cord(
        &[
            [x + s * 73., 833., -91., 4.],
            [x + s * 50., 807., -111., 4.],
            [x + s * 26., 792., -123., 3.],
        ],
        NAVY,
        thigh,
    );
    body.cord(
        &[
            [x + s * 79., 823., -80., 2.],
            [x + s * 57., 799., -105., 2.],
            [x + s * 39., 789., -118., 1.],
        ],
        HEM,
        thigh,
    );
    body.oval([x + s * 87., 703., 3.], [33., 97., 79.], NAVY, thigh);
    body.oval([x + s * 104., 749., 5.], [21., 32., 77.], HEM, thigh);
    body.oval([x + s * 124., 740., 5.], [4., 7., 7.], RUBBER, thigh);
    body.loft(
        x,
        12,
        &[
            [455., 42., 23., -80.],
            [473., 63., 35., -78.],
            [527., 68., 38., -79.],
            [554., 58., 34., -78.],
            [567., 45., 28., -74.],
        ],
        |p, _| (p, NAVY, weight(p.y)),
    );
    body.solid(
        x,
        14,
        &[[279., 78., 85., 8.], [286., 78., 85., 9.]],
        TAPE,
        shin,
    );
}

fn shoe(body: &mut Model, team: &mut Model, side: Side, close: bool) {
    let x = 100. * side.sign;
    let ankle = bind(side.ankle);
    let n = if close { 16 } else { 8 };
    body.solid(
        x,
        n,
        &[
            [0., 64., 143., -56.],
            [9., 72., 152., -57.],
            [38., 73., 155., -57.],
        ],
        RUBBER,
        ankle,
    );
    body.solid(
        x,
        n,
        &[
            [23., 73., 153., -57.],
            [44., 74., 158., -58.],
            [58., 72., 152., -57.],
        ],
        METAL,
        ankle,
    );
    body.solid(
        x,
        n,
        &[
            [49., 72., 154., -58.],
            [76., 72., 151., -58.],
            [94., 69., 142., -56.],
            [103., 67., 117., -33.],
            [136., 66., 98., -12.],
            [186., 66., 84., 1.],
            [212., 70., 86., 2.],
            [225., 61., 76., 2.],
        ],
        INK,
        ankle,
    );
    team.solid(
        x,
        n,
        &[[166., 70., 92., 0.], [189., 70., 88., 0.]],
        CLOTH,
        ankle,
    );
    if !close {
        return;
    }
    for i in 0..4 {
        let t = i as f32;
        body.cord(
            &[
                [x - 37., 104. + 14. * t, -113. + 9. * t, 4.],
                [x, 108. + 14. * t, -144. + 13. * t, 5.],
                [x + 37., 104. + 14. * t, -113. + 9. * t, 4.],
            ],
            HEM,
            ankle,
        );
    }
    body.solid(
        x,
        16,
        &[
            [56., 31., 54., -156.],
            [79., 45., 57., -151.],
            [91., 33., 38., -157.],
        ],
        RUBBER,
        ankle,
    );
    body.oval([x, 191., 85.], [19., 34., 10.], NAVY, ankle);
}
