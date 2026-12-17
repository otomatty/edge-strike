//! 迷彩、織り地、塗装を1枚にまとめる。肌とレンズは模様を持たず、光沢だけ変える。
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

const SIZE: usize = 512;

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Surface {
    #[default]
    Plain,
    Camo,
    Knit,
    Webbing,
    Shell,
    Lens,
}

impl Surface {
    /// U は横に繰り返し、V は部材ごとに寸法を合わせ、模様の境界に余白をとる。
    pub fn project(self, positions: &[[f32; 3]], out: &mut Vec<[f32; 2]>) {
        let (first, height, repeat) = match self {
            Self::Plain | Self::Lens => {
                let y = if self == Self::Lens { 504. } else { 480. };
                out.resize(out.len() + positions.len(), [0.5, y / SIZE as f32]);
                return;
            }
            Self::Camo => (0., 256., 570.),
            Self::Webbing => (256., 128., 325.),
            Self::Knit => (256., 128., 390.),
            Self::Shell => (384., 64., 460.),
        };
        // 頭と襟は円筒に沿わせ、耳の下で折り返す。正面の鼻や頬で柄が潰れない。
        let knit = self == Self::Knit;
        let vertical = |p: &[f32; 3]| if knit { p[1] } else { p[1] - p[2] * 0.31 };
        let (lo, hi) = positions
            .iter()
            .map(vertical)
            .fold((f32::MAX, f32::MIN), |(lo, hi), y| (lo.min(y), hi.max(y)));
        let scale = ((height - 16.) / (hi - lo).max(1.)).min(SIZE as f32 / repeat);
        out.extend(positions.iter().map(|p| {
            [
                if knit {
                    95. * p[0].atan2(p[2].abs()) / repeat
                } else {
                    (p[0] + 0.82 * p[2]) / repeat
                },
                (first + 0.5 * height + (vertical(p) - (hi + lo) * 0.5) * scale) / SIZE as f32,
            ]
        }));
    }
}

// 3段階の格子を重ねて大きな色面と縁の小さな斑点を作る。U の端でも連続させる。
fn noise(x: usize, y: usize, seed: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343) ^ (y as u32).wrapping_mul(0xd816_3841) ^ seed;
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb_352d);
    h = (h ^ (h >> 15)).wrapping_mul(0x846c_a68b);
    (h ^ (h >> 16)) & 255
}

fn patch(x: usize, y: usize, step: usize) -> u32 {
    let n = |a: usize, b: usize| noise((a % SIZE) / step, b / step, step as u32);
    let x = x + SIZE;
    4 * n(x, y) + n(x + step, y) + n(x - step, y) + n(x, y + step) + n(x, y.saturating_sub(step))
}

fn texel(x: usize, y: usize) -> [u8; 4] {
    let grain = noise(x, y, 17);
    let weave = if (x ^ (y >> 1)) & 1 == 0 { 15 } else { 0 };
    let (base, mix) = match y {
        0..256 => {
            // 袖やズボンの長手に伸びる投影に合わせて縦の密度を上げる。
            let ix = x / 8 * 8;
            let iy = y / 4 * 8;
            let ix = ix + (iy / 32) * 8;
            let field = (patch(ix, iy, 64) * 4 + patch(ix, iy, 32) * 4 + patch(ix, iy, 8) * 2) / 80;
            let tone = match field {
                0..=94 => [23, 24, 25],
                95..=114 => [68, 65, 55],
                115..=135 => [102, 124, 117],
                136..=153 => [155, 156, 144],
                _ => [221, 206, 171],
            };
            (tone, weave + grain / 9)
        }
        256..384 => {
            // 綾織りの畝に沿う太い糸と、縫い目よりも小さい毛羽立ち。
            let strand = (x + y * 2) % 8;
            let twill = [0, 14, 38, 43, 31, 18, 9, 3][strand];
            let nap = noise(x / 4, y / 3, 31) / 5;
            let check = if x % 16 < 2 || y.is_multiple_of(10) {
                33
            } else {
                0
            };
            ([98, 100, 99], twill + nap + check + weave + grain / 3)
        }
        384..448 => {
            // 塗装のまだらと、斜めに擦った細い傷。
            let streak = noise(((x + 4 * y) % SIZE) / 8, y, 23);
            let wear = if streak > 248 {
                52
            } else if streak < 6 {
                0
            } else {
                24
            };
            let grain = grain / 5 + noise(x / 4, y / 2, 47) / 10;
            let stain = noise(x / 16, y / 7, 29) / 8;
            ([125, 126, 124], grain + wear + stain)
        }
        _ => return [255; 4],
    };
    let [r, g, b] = base.map(|v: u32| (v + mix).min(255) as u8);
    [r, g, b, 255]
}

/// 布と光沢面の境界は模様と同じ V 座標を使う。1列だけ持ち、同じスキンのまま描く。
pub(super) fn finish_map() -> Image {
    let pixels = (0..32)
        .flat_map(|row| {
            let (roughness, metal) = match row {
                24..28 => (164, 0), // 塗装した外装
                31 => (62, 68),     // コーティングした防塵レンズ
                _ => (207, 0),
            };
            [255, roughness, metal, 255]
        })
        .collect();
    let mut image = Image::new(
        Extent3d {
            width: 1,
            height: 32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::nearest();
    image
}

/// 線形色で縮小してからGPUへ渡す。遠くで細かい格子がちらつくのを抑える。
pub(super) fn atlas() -> Image {
    let mut data = Vec::with_capacity(SIZE * SIZE * 16 / 3);
    for y in 0..SIZE {
        for x in 0..SIZE {
            data.extend(texel(x, y));
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: SIZE as u32,
            height: SIZE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    let pixels = image.data.as_mut().unwrap();
    let mut size = SIZE;
    // 最小でも8行を残す。無地に迷彩、金属に肌色など、別領域の混入を避ける。
    while size > 64 {
        let start = pixels.len() - size * size * 4;
        let stride = size * 4;
        for y in (0..size).step_by(2) {
            for x in (0..size).step_by(2) {
                let i = start + y * stride + x * 4;
                for ch in 0..4 {
                    let sum: u16 = [i, i + 4, i + stride, i + stride + 4]
                        .map(|j| pixels[j + ch] as u16)
                        .into_iter()
                        .sum();
                    pixels.push(((sum + 2) / 4) as u8);
                }
            }
        }
        image.texture_descriptor.mip_level_count += 1;
        size /= 2;
    }
    let mut sampler = ImageSamplerDescriptor::linear();
    sampler.address_mode_u = ImageAddressMode::Repeat;
    image.sampler = ImageSampler::Descriptor(sampler);
    image
}

#[test]
fn atlas_keeps_its_uncoloured_strip_and_opaque_fabric_at_every_scale() {
    let atlas = atlas();
    let data = atlas.data.as_deref().unwrap();
    assert_eq!(atlas.texture_descriptor.mip_level_count, 4);
    let mut offset = 0;
    for size in [SIZE, SIZE / 2, SIZE / 4, SIZE / 8] {
        let bytes = size * size * 4;
        let (pixels, rest) = data[offset..offset + bytes].as_chunks::<4>();
        assert!(rest.is_empty());
        assert!(pixels.iter().all(|p| p[3] == 255));
        assert!(
            pixels[pixels.len() * 7 / 8..]
                .iter()
                .all(|p| *p == [255; 4])
        );
        let camo = &pixels[..pixels.len() / 2];
        assert!(camo.iter().any(|p| p[0] < 100));
        assert!(camo.iter().any(|p| p[0] > 180));
        offset += bytes;
    }
    assert_eq!(data.len(), offset);
}
