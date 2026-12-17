//! 手首を基準に、握りと前側の外装に沿って手袋を配置する。
use super::super::stance::{GRIP, SUPPORT};
use super::*;

pub(super) fn hold(body: &mut Model, uniform: Uniform, close: bool) {
    body.surface(Surface::Webbing);
    let [left, right] = SIDES;
    let sides = if close { 12 } else { 6 };
    let [x, y, z] = ((REST[right.wrist] - GRIP) * 1000.).to_array();
    let palm = bind(right.wrist);
    body.solid(
        x + 40.,
        sides,
        &[
            [y - 128., 14., 32., z + 42.],
            [y - 100., 25., 52., z + 48.],
            [y - 69., 27., 60., z + 48.],
            [y - 35., 19., 46., z + 36.],
        ],
        CLIP,
        palm,
    );
    if close {
        body.panel(
            [x + 65., y - 79., z + 47.],
            [14., 64., 61., 6.],
            uniform.plate,
            palm,
        );
        body.cord(
            &[
                [x + 35., y - 55., z + 68., 16.],
                [x + 3., y - 43., z + 75., 16.],
                [x - 26., y - 43., z + 51., 14.],
                [x - 32., y - 47., z + 18., 9.],
            ],
            INK,
            palm,
        );
        for i in 0..4 {
            let v = y - 42. - i as f32 * 23.;
            let d = z + i as f32 * 9.;
            body.cord(
                &[
                    [x + 48., v, d + 18., 14.],
                    [x + 37., v - 3., d - 17., 13.],
                    [x + 14., v - 4., d - 28., 12.],
                    [x - 16., v - 5., d - 17., 10.],
                    [x - 28., v - 6., d + 1., 8.],
                ],
                INK,
                palm,
            );
            body.tab([x + 58., v, d + 8.], [11., 15., 18.], RUBBER, palm);
        }
    }

    let [x, y, z] = ((REST[left.wrist] - SUPPORT) * 1000.).to_array();
    let palm = bind(left.wrist);
    body.solid(
        x - 53.,
        sides,
        &[
            [y - 89., 17., 48., z - 294.],
            [y - 65., 37., 74., z - 303.],
            [y - 37., 34., 62., z - 318.],
            [y - 9., 15., 37., z - 325.],
        ],
        CLIP,
        palm,
    );
    if !close {
        return;
    }
    body.panel(
        [x - 83., y - 56., z - 304.],
        [17., 43., 68., 7.],
        uniform.plate,
        palm,
    );
    body.cord(
        &[
            [x - 62., y - 46., z - 270., 15.],
            [x - 65., y - 6., z - 277., 16.],
            [x - 56., y + 21., z - 304., 13.],
            [x - 53., y + 29., z - 336., 10.],
        ],
        INK,
        palm,
    );
    for i in 0..4 {
        let d = z - 370. + 22. * i as f32;
        body.cord(
            &[
                [x - 52., y - 41., d, 12.],
                [x - 28., y - 53., d, 13.],
                [x + 6., y - 47., d, 13.],
                [x + 39., y - 32., d, 12.],
                [x + 50., y - 6., d, 11.],
                [x + 48., y + 12., d, 8.],
            ],
            INK,
            palm,
        );
        body.tab([x - 62., y - 61., d], [19., 18., 14.], RUBBER, palm);
    }
}
