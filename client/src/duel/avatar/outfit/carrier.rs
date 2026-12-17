//! 帯、胸当て、背嚢。胴に密着する装具は胸または腰の一方に固定する。
use super::*;

pub(super) fn vest(m: &mut Model, band: &mut Model, u: Uniform, close: bool) {
    let chest = bind(CHEST);
    belt(m, u, close);
    m.surface(Surface::Webbing);
    m.solid(
        0.,
        if close { 18 } else { 10 },
        &[
            [1090., 178., 134., 9.],
            [1103., 194., 147., 8.],
            [1140., 196., 156., 5.],
            [1268., 207., 154., 5.],
            [1334., 211., 153., 4.],
            [1373., 184., 138., 3.],
        ],
        u.vest,
        chest,
    );

    m.surface(Surface::Shell);
    m.panel([0., 1244., -138.], [305., 300., 62., 42.], INK, chest);
    m.panel([0., 1244., -166.], [288., 284., 26., 40.], u.plate, chest);
    // 襟と肩の間は背中からつながる厚いパッド。
    for s in [-1., 1.] {
        let base = [s * 128., 1400., 7.];
        m.orient(base, Quat::from_rotation_z(-0.21 * s), |m| {
            m.panel(base, [72., 129., 231., 16.], u.vest, chest);
        });
        if close {
            harness(m, u, s);
        }
    }
    let tag = [0., 1319., -182.];
    m.tab(tag, [154., 59., 13.], INK, chest);
    band.tab([0., 1319., -190.], [140., 48., 6.], CLOTH, chest);
    if close {
        insignia(m, [40., 1319., -195.], 30., chest);
        // 横一列の小さな織りタグ。縫い目は影と光の二色に分ける。
        m.tab(
            [-21., 1319., -194.],
            [65., 25., 3.],
            tint(u.vest, 0.74),
            chest,
        );
        for n in 0..5 {
            m.tab(
                [-44. + 11. * n as f32, 1320., -197.],
                [if n % 2 == 0 { 7. } else { 4. }, 12., 2.],
                u.edge,
                chest,
            );
        }
        for n in 0..2 {
            let y = 1276. - 21. * n as f32;
            m.tab([0., y, -182.], [249., 15., 9.], u.vest, chest);
            for i in -2..=2 {
                m.tab([i as f32 * 49., y, -188.], [38., 13., 6.], u.strap, chest);
            }
        }
    }
    pouches(m, band, u, close);
    pack(m, band, u, close);
    collar(m, band, u, close);
    if close {
        comms(m, u);
    }
}

fn belt(m: &mut Model, u: Uniform, close: bool) {
    let hip = bind(HIPS);
    m.surface(Surface::Webbing);
    m.solid(
        0.,
        if close { 20 } else { 10 },
        &[
            [974., 179., 133., 4.],
            [984., 190., 141., 2.],
            [1026., 184., 139., 2.],
            [1033., 175., 132., 0.],
        ],
        INK,
        hip,
    );
    m.tab([0., 1004., -139.], [95., 49., 18.], CLIP, hip);
    if !close {
        return;
    }
    m.panel([0., 1004., -150.], [76., 42., 10., 8.], u.strap, hip);
    m.tab([0., 1004., -157.], [43., 25., 6.], RUBBER, hip);
    for side in [-1., 1.] {
        let base = [side * 156., 997., -75.];
        m.orient(base, Quat::from_rotation_y(-side * 0.98), |m| {
            m.panel(base, [94., 95., 58., 9.], u.vest, hip);
            m.panel([base[0], 1028., -104.], [94., 45., 16., 10.], u.strap, hip);
            m.tab([base[0], 1000., -112.], [24., 45., 6.], INK, hip);
            m.tab([base[0], 1007., -116.], [28., 18., 5.], CLIP, hip);
        });
        for i in 0..2 {
            m.tab(
                [side * (76. + i as f32 * 21.), 1003., -129. + 7. * i as f32],
                [13., 57., 14.],
                u.strap,
                hip,
            );
        }
    }
    m.panel([0., 999., 141.], [190., 76., 60., 12.], u.vest, hip);
    for i in [-1., 1.] {
        m.tab([i * 51., 999., 174.], [22., 70., 10.], u.strap, hip);
        m.tab([i * 51., 999., 181.], [27., 25., 7.], INK, hip);
    }
}

fn harness(m: &mut Model, u: Uniform, s: f32) {
    let chest = bind(CHEST);
    let front = if u.guard { -123. } else { -115. };
    let point = [s * 134., 1360., front];
    let pitch = if u.guard { 0.27 } else { 0.44 };
    m.surface(Surface::Webbing);
    m.orient(
        point,
        Quat::from_rotation_z(-s * 0.20) * Quat::from_rotation_x(pitch),
        |m| {
            m.panel(point, [70., 193., 36., 12.], u.strap, chest);
            if u.guard {
                let x = point[0];
                m.panel([x, 1415., front - 26.], [64., 31., 10., 5.], INK, chest);
                m.tab([x, 1415., front - 32.], [47., 15., 6.], CLIP, chest);
                for sign in [-1., 1.] {
                    m.tab(
                        [x + sign * 14., 1415., front - 36.],
                        [8., 17., 4.],
                        u.strap,
                        chest,
                    );
                }
            }
            m.tab(
                [s * 134., 1356., front - 20.],
                [45., 175., 9.],
                u.vest,
                chest,
            );
            for t in [-1., 1.] {
                m.tab(
                    [s * 134. + t * 20., 1359., front - 25.],
                    [3., 148., 3.],
                    u.edge,
                    chest,
                );
            }
        },
    );
    m.panel([s * 118., 1346., -169.], [67., 71., 23., 12.], INK, chest);
    for z in [-1., 1.] {
        m.tab(
            [s * 118., 1346. + 22. * z, -182.],
            [51., 8., 10.],
            u.strap,
            chest,
        );
    }
    m.tab([s * 118., 1346., -184.], [33., 22., 11.], CLIP, chest);
    m.tab([s * 118., 1346., -191.], [17., 9., 5.], METAL, chest);
}

fn pouches(m: &mut Model, band: &mut Model, u: Uniform, close: bool) {
    let chest = bind(CHEST);
    m.surface(Surface::Webbing);
    let row: &[(f32, f32)] = if u.guard {
        &[(-95., 86.), (0., 86.), (95., 86.)]
    } else {
        &[(-83., 111.), (62., 158.)]
    };
    for &(x, w) in row {
        let base = [x, 1174., -192.];
        m.panel(base, [w, 123., 68., 10.], tint(u.vest, 1.16), chest);
        if !close {
            continue;
        }
        for s in [-1., 1.] {
            m.tab(
                [x + s * (w * 0.5 - 9.), 1166., -227.],
                [4., 74., 4.],
                u.strap,
                chest,
            );
        }
        m.panel([x, 1213., -223.], [w + 2., 59., 21., 10.], u.plate, chest);
        m.tab([x, 1191., -235.], [w - 12., 5., 3.], u.edge, chest);
        m.tab([x, 1172., -233.], [24., 87., 9.], INK, chest);
        m.tab([x, 1183., -241.], [31., 30., 13.], CLIP, chest);
        m.tab([x, 1185., -248.], [18., 13., 4.], RUBBER, chest);
        if x <= 0. {
            band.tab([x, 1161., -240.], [17., 10., 4.], CLOTH, chest);
        }
    }
}

fn pack(m: &mut Model, band: &mut Model, u: Uniform, close: bool) {
    let chest = bind(CHEST);
    m.surface(Surface::Webbing);
    m.panel([0., 1263., 156.], [299., 356., 90., 40.], INK, chest);
    m.panel([0., 1273., 205.], [271., 327., 79., 36.], u.vest, chest);
    m.panel([0., 1184., 240.], [246., 134., 62., 18.], u.plate, chest);
    band.tab([0., 1347., 249.], [158., 58., 10.], CLOTH, chest);
    if !close {
        return;
    }
    m.panel([0., 1347., 246.], [177., 76., 9., 11.], INK, chest);
    insignia(m, [0., 1347., 256.], 40., chest);
    for i in -1..=1 {
        m.tab(
            [0., 1179. + i as f32 * 27., 273.],
            [158., 14., 8.],
            u.vest,
            chest,
        );
    }
    m.tab([0., 1243., 270.], [210., 5., 5.], INK, chest);
    m.tab([-37., 1235., 276.], [8., 22., 5.], METAL, chest);
    for s in [-1., 1.] {
        m.panel(
            [s * 132., 1243., 183.],
            [64., 231., 80., 14.],
            u.plate,
            chest,
        );
        m.tab([s * 108., 1281., 244.], [29., 263., 16.], u.strap, chest);
        m.tab([s * 108., 1173., 271.], [27., 103., 10.], u.strap, chest);
        m.tab([s * 108., 1268., 256.], [37., 47., 16.], INK, chest);
        m.tab([s * 108., 1265., 266.], [22., 25., 7.], CLIP, chest);
        for i in 0..2 {
            m.tab(
                [s * 155., 1180. + 120. * i as f32, 184.],
                [25., 30., 95.],
                u.vest,
                chest,
            );
        }
    }
    if u.guard {
        m.cord(
            &[
                [-55., 1422., 177., 15.],
                [-56., 1462., 177., 14.],
                [0., 1466., 177., 15.],
                [56., 1462., 177., 14.],
                [55., 1422., 177., 15.],
            ],
            u.strap,
            chest,
        );
    } else {
        // 回収隊の背嚢に付けた巻き布。
        let pivot = [0., 1421., 216.];
        m.orient(
            pivot,
            Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
            |m| {
                m.solid(
                    0.,
                    14,
                    &[
                        [1264., 42., 44., 216.],
                        [1281., 50., 50., 216.],
                        [1561., 50., 50., 216.],
                        [1578., 42., 44., 216.],
                    ],
                    u.strap,
                    chest,
                );
                for y in [1326., 1516.] {
                    m.solid(
                        0.,
                        12,
                        &[[y - 15., 53., 54., 216.], [y + 15., 53., 54., 216.]],
                        INK,
                        chest,
                    );
                }
            },
        );
    }
}
fn collar(m: &mut Model, band: &mut Model, u: Uniform, close: bool) {
    let chest = bind(CHEST);
    let n = if close { 38 } else { 12 };
    m.surface(Surface::Knit);
    // 巻き襟の山と谷を交互に置く。顎に当たる前側を低くし、襟の内側まで布を返す。
    let cloth = if u.guard { [56, 67, 72] } else { [91, 80, 59] };
    let wrap = |mut p: Vec3, a: f32| {
        let fold = 0.52 * (4. * a + p.y * 0.04).sin() + 0.48 * (7. * a - p.y * 0.13).cos();
        let depth = 1. + 0.033 * fold;
        p.x *= depth;
        p.z *= depth;
        p.y -= 38. * a.cos().max(0.).powi(3) + a.sin() * 10. + fold * 5.;
        p
    };
    // 高さ、左右と前後の半径、奥行きの中心、布の明るさ。
    let rolls = [
        [1401., 110., 119., -2., 0.58],
        [1434., 135., 137., -8., 0.92],
        [1454., 144., 146., -9., 1.15],
        [1460., 135., 138., -8., 0.92],
        [1463., 127., 123., 0., 0.58],
        [1482., 139., 133., -3., 1.15],
        [1492., 132., 130., -1., 0.92],
        [1501., 114., 114., 3., 0.58],
        [1517., 124., 119., 4., 1.15],
        [1529., 116., 113., 4., 0.92],
        [1538., 104., 106., 4., 0.82],
        [1521., 68., 61., 5., 0.58],
    ];
    m.grid(n, rolls.len(), true, |i, j| {
        let a = i as f32 * std::f32::consts::TAU / n as f32;
        let [y, rx, rz, z, light] = rolls[j];
        let p = Vec3::new(rx * a.sin(), y, z - rz * a.cos());
        let v = light + 0.1 * (a * 9. + y * 0.052).cos();
        (wrap(p, a), tint(cloth, v), chest)
    });
    if close {
        let edge: Vec<_> = (0..=n)
            .map(|i| {
                let a = i as f32 * std::f32::consts::TAU / n as f32;
                let at = Vec3::new(117. * a.sin(), 1529., 4. - 114. * a.cos());
                wrap(at, a).extend(1.5).to_array()
            })
            .collect();
        m.cord(&edge, tint(cloth, 1.5), chest);
    }
    if u.guard {
        // 防水布をベストの留め具の間に垂らし、肩ひもを貫通させない。
        let columns = if close { 23 } else { 7 };
        m.grid(columns, 7, false, |i, j| {
            let u = i as f32 / (columns - 1) as f32 * 2. - 1.;
            let (rx, y, z) = [
                (17., 1360., -189.),
                (26., 1365., -195.),
                (42., 1376., -196.),
                (71., 1393., -184.),
                (99., 1416., -161.),
                (102., 1437., -127.),
                (91., 1450., -96.),
            ][j];
            let wave = (u * 8. + j as f32 * 0.32).cos();
            let p = Vec3::new(
                u * rx - 9.,
                y + u * 8. + wave * 1.5,
                z + 15. * u * u + wave * 3.5,
            );
            let ink = if i == 0 || i == columns - 1 || j == 1 {
                [91, 100, 99]
            } else {
                cloth
            };
            (p, tint(ink, 0.92 - 0.15 * wave), chest)
        });
    } else {
        m.surface(Surface::Webbing);
        // 工兵の襟は肩から胸の留め具へ回し、先端だけに反射布を縫う。
        for s in [-1., 1.] {
            let pivot = [125. * s, 1402., -130.];
            let rot = Quat::from_rotation_z(-s * 0.225) * Quat::from_rotation_x(0.60);
            m.orient(pivot, rot, |m| {
                m.panel(pivot, [77., 153., 61., 21.], u.vest, chest);
                if close {
                    m.panel(
                        [125. * s, 1411., -153.],
                        [66., 127., 28., 20.],
                        u.strap,
                        chest,
                    );
                    for t in [-1., 1.] {
                        m.tab(
                            [125. * s + t * 24., 1412., -167.],
                            [4., 91., 3.],
                            u.plate,
                            chest,
                        );
                    }
                    m.tab([125. * s, 1404., -170.], [72., 42., 8.], INK, chest);
                }
            });
            band.orient(pivot, rot, |b| {
                b.tab(
                    [125. * s, 1404., if close { -175. } else { -161. }],
                    [63., 25., 6.],
                    CLOTH,
                    chest,
                );
            });
        }
    }
}

/// 胸ポケット脇の通話器。服と一緒に動くよう、コードも胸のボーンだけに割り当てる。
fn comms(m: &mut Model, u: Uniform) {
    let chest = bind(CHEST);
    let s = if u.guard { 1. } else { -1. };
    let base = [s * 126., 1273., -180.];
    m.surface(Surface::Shell);
    m.orient(
        base,
        Quat::from_rotation_z(-0.16 * s) * Quat::from_rotation_y(-0.31 * s),
        |m| {
            m.panel(base, [58., 82., 30., 10.], RUBBER, chest);
            m.panel([base[0], 1273., -197.], [51., 69., 12., 9.], CLIP, chest);
            for y in [1266., 1276., 1286., 1296.] {
                m.tab([base[0], y, -204.], [31., 5., 4.], RUBBER, chest);
            }
            m.tab([base[0], 1251., -204.], [14., 6., 4.], u.edge, chest);
            m.tab(
                [base[0] + s * 29., 1283., -184.],
                [7., 22., 12.],
                u.strap,
                chest,
            );
        },
    );
    m.cord(
        &[
            [s * 137., 1303., -176., 6.],
            [s * 158., 1315., -168., 6.],
            [s * 172., 1339., -151., 6.],
            [s * 170., 1360., -144., 6.],
            [s * 158., 1384., -131., 6.],
            [s * 156., 1406., -97., 6.],
        ],
        INK,
        chest,
    );
}
