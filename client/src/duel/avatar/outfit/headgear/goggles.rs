use super::*;

// 一枚のレンズをこめかみまで回し、鼻梁では下端だけ持ち上げる。
pub(super) fn fit(m: &mut Model, close: bool) {
    let h = bind(HEAD);
    let n = if close { 33 } else { 11 };
    let point = |a: f32, v: f32, margin: f32, lift: f32| {
        let side = a.abs();
        let bevel = (side - 0.9).max(0.) * 21.;
        let nose = 21. * (-((side / 0.203).powi(2))).exp();
        let low = 1598. + nose + side * 7. + bevel;
        let high = 1665. - side * 3. - bevel;
        let y = (low + margin).lerp(high - margin, v);
        let depth = 129. + lift - 4. * (2. * v - 1.).powi(2);
        Vec3::new(
            (99. + lift * 0.69) * a.sin(),
            y,
            3. - depth * a.cos() + 0.088 * (y - 1630.),
        )
    };
    // クッションの内側、前縁、レンズ固定枠を同じ断面から起こす。
    m.surface(Surface::Plain);
    let frame = if close { 9 } else { 4 };
    m.grid(n, frame, false, |i, j| {
        let u = 2. * i as f32 / (n - 1) as f32 - 1.;
        let (v, r, c) = [
            (0.10, -24., PAD),
            (0., -9., PAD),
            (0., 0., LINER),
            (0.07, 3., [69, 79, 81]),
            (0.50, 3., PAD),
            (0.91, 3., LINER),
            (1., 0., [69, 79, 81]),
            (1., -8., PAD),
            (0.94, -24., PAD),
        ][if close { j } else { [0, 2, 6, 8][j] }];
        (point(1.36 * u, v, 0., r), c, h)
    });
    m.surface(Surface::Lens);
    let dark = [16, 24, 32];
    let rows = if close { 10 } else { 4 };
    m.grid(n, rows, false, |i, j| {
        let u = 2. * i as f32 / (n - 1) as f32 - 1.;
        let (v, c) = [
            (0., dark),
            (0.12, [31, 45, 52]),
            (0.25, [41, 53, 61]),
            (0.43, [24, 35, 40]),
            (0.52, [17, 24, 31]),
            (0.55, [69, 83, 90]),
            (0.68, [56, 74, 82]),
            (0.86, [38, 57, 67]),
            (0.94, [84, 98, 104]),
            (1., dark),
        ][if close { j } else { [0, 4, 6, 9][j] }];
        let streak = (1. - ((u - 0.45).abs() * 7.).min(1.)) * v;
        let shine = 0.89 + 0.23 * (u * 7. - 1.).cos() + 0.27 * (u * 3.4).sin() + 0.63 * streak;
        let p = point(1.2 * u, v, 8.5, 6.5);
        (p, tint(c, shine), h)
    });
    if !close {
        return;
    }
    m.surface(Surface::Shell);
    for v in [0., 1.] {
        let seal: Vec<_> = (-18..=18)
            .map(|k| {
                let a = k as f32 / 18. * 1.22;
                point(a, v, 7.4, 6.5).extend(1.45).to_array()
            })
            .collect();
        m.cord(&seal, PAD, h);
    }
    m.surface(Surface::Webbing);
    for s in [-1., 1.] {
        let buckle = [s * 100., 1632., -38.];
        m.orient(buckle, Quat::from_rotation_y(-s * 1.34), |m| {
            m.panel(buckle, [41., 44., 15., 7.], PAD, h);
            m.panel([buckle[0], 1633., -48.], [24., 28., 8., 4.], LINER, h);
            m.tab([buckle[0], 1633., -53.], [7., 22., 3.], PAD, h);
        });
        for k in 0..5 {
            let a = s * (0.44 + k as f32 * 0.125);
            let p = point(a, 0.047, 0., 3.35).to_array();
            m.orient(p, Quat::from_rotation_y(-a), |m| {
                m.tab(p, [7., 2.6, 1.8], PAD, h)
            });
        }
    }
}
