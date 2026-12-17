//! 港の管理棟・回廊・搬送ケース。配置は物理側の箱から取り、描画だけを詳細化する。
mod districts;
pub(super) use districts::prepare_district;
mod landmarks;
mod shell;
mod walkways;
mod waterfront;

use super::{
    HarborMaterials, Layout, MapDef, SolidLook, Surface, basin,
    marks::{Mark, Sheet},
};
use bevy::{light::NotShadowCaster, prelude::*};
use edge_shared::movement::Aabb;
use shell::{Batch, Paint, Plan, Side};

const INK: Paint = [37, 53, 66];
const SLATE: Paint = [74, 98, 110];
const PEARL: Paint = [232, 234, 219];
const ORANGE: Paint = [255, 126, 37];
const BLUE: Paint = [35, 159, 218];
const LAMP: Paint = [172, 248, 255];

pub(super) fn is_module(surface: Surface) -> bool {
    matches!(
        surface,
        Surface::Terminal
            | Surface::Pillar
            | Surface::Awning
            | Surface::Skid
            | Surface::Step
            | Surface::Partition
    )
}

#[derive(Default)]
struct Works {
    steel: Batch,
    glazing: Batch,
    panes: Batch,
    lights: Batch,
    marks: Sheet,
}

impl Works {
    fn build(&mut self, surface: Surface, bounds: Aabb) {
        let center = (bounds.min + bounds.max) * 0.5;
        let accent = if center.z > 0. || (center.z == 0. && center.x >= 0.) {
            BLUE
        } else {
            ORANGE
        };
        match surface {
            Surface::Step => self.step(Plan::new(bounds, 0.), ORANGE),
            Surface::Partition => self.partition(Plan::new(bounds, 0.055), accent),
            Surface::Terminal => self.terminal(bounds, accent),
            Surface::Pillar => self.pillar(Plan::new(bounds, 0.10), accent),
            Surface::Awning => self.canopy(Plan::new(bounds, 0.56), accent),
            Surface::Skid => self.case(Plan::new(bounds, 0.14), accent),
            _ => unreachable!("外装のない部材"),
        }
    }

    fn terminal(&mut self, bounds: Aabb, accent: Paint) {
        let raised = bounds.min.y > 0.;
        let p = Plan::new(bounds, if raised { 0.64 } else { 0.24 });
        let h = p.height;
        let sill = if raised { 0.74 } else { h * 0.54 };
        let lintel = h - 0.47;
        self.steel.ends(p, 0., 0.14, SLATE);
        self.steel.band(p, (0., 0.), (0.23, 0.), INK);
        self.steel.band(p, (0.23, 0.), (sill - 0.18, 0.), PEARL);
        self.steel.band(p, (sill - 0.18, 0.), (sill, 0.21), accent);
        // ガラスは上に行くほど張り出す。斜めの縦枠もこの勾配に沿わせる。
        // 屋根に近いほど暗く、下端では外の光を拾う。窓ごとの鏡面反射は環境マップで動く。
        self.glazing.gradient(
            p,
            (sill, 0.21),
            (lintel, 0.05),
            [94, 174, 192],
            [20, 47, 67],
        );
        self.steel.band(p, (lintel, 0.05), (lintel + 0.10, 0.), INK);
        self.steel
            .band(p, (lintel + 0.10, 0.), (h - 0.13, 0.), PEARL);
        self.steel.band(p, (h - 0.13, 0.), (h, 0.14), SLATE);
        for side in p.sides() {
            let w = side.width;
            let panes = (w / 1.42).ceil() as i32;
            for i in 0..=panes {
                let x = (w - 0.52) * (i as f32 / panes as f32 - 0.5);
                let dx = if i % 2 == 0 { 0.13 } else { -0.13 };
                let t = if i == 0 || i == panes { 0.078 } else { 0.036 };
                let a = side.point(x, sill, -0.21);
                let b = side.point(x + dx, lintel, -0.05);
                let spread = side.right * t;
                // ガラスと接する背面を省き、上下の端は腰壁と庇に埋める。
                let front = side.right.cross(Vec3::Y) * 0.047;
                let c = a + front - Vec3::Y * 0.051;
                let d = b + front + Vec3::Y * 0.10;
                let face = if i == 0 || i == panes { PEARL } else { INK };
                self.steel
                    .face([c - spread, c + spread, d + spread, d - spread], face);
                self.steel
                    .face([a - spread, c - spread, d - spread, b - spread], INK);
                self.steel
                    .face([c + spread, a + spread, b + spread, d + spread], INK);
            }
            // 反射ガラスの下縁に細い日除けを重ねる。
            for r in [0.13, 0.21] {
                let z = -0.201 + r * 0.16;
                let y = sill + r * (lintel - sill);
                self.steel
                    .face(side.panel(0., y, w - 0.57, 0.027, z), SLATE);
            }
            // 屋上の帯と下部の装甲をずらし、遠くからも建物の向きが読めるようにする。
            self.steel
                .face(side.panel(0., h - 0.255, w - 0.12, 0.12, 0.006), INK);
            for sign in [-1., 1.] {
                self.lights.face(
                    side.panel(sign * w * 0.327, h - 0.255, 0.24 * w, 0.058, 0.01),
                    LAMP,
                );
            }
            if raised {
                self.marks.panel(
                    Mark::Vent,
                    side.point(0., 0.395, 0.),
                    side.right * (w - 0.8),
                    Vec3::Y * 0.29,
                );
            } else {
                self.facade(side, sill, accent);
            }
        }
    }

    fn facade(&mut self, side: Side, sill: f32, accent: Paint) {
        let w = side.width;
        let base = 0.23;
        let top = sill - 0.18;
        let middle = (top + base) * 0.5;
        let left = -w * 0.5;
        let right = w * 0.5;
        // 左端の色面と右端の排気口。長い側面では外板を等間隔に割る。
        self.steel.face(
            [
                side.point(left, base, 0.007),
                side.point(left + 0.49, base, 0.007),
                side.point(left + 1.15, top, 0.007),
                side.point(left, top, 0.007),
            ],
            accent,
        );
        for dx in [0.12, 0.27] {
            self.steel.face(
                [
                    side.point(left + dx, base, 0.011),
                    side.point(left + dx + 0.073, base, 0.011),
                    side.point(left + dx + 0.733, top, 0.011),
                    side.point(left + dx + 0.66, top, 0.011),
                ],
                PEARL,
            );
        }
        self.steel.face(
            side.panel(right - 0.66, middle, 1.32, top - base, 0.006),
            SLATE,
        );
        self.marks.panel(
            Mark::Vent,
            side.point(right - 0.66, top - 0.48, 0.006),
            side.right * 1.08,
            Vec3::Y * 0.59,
        );
        self.marks.panel(
            Mark::Hazard,
            side.point(right - 0.66, base + 0.25, 0.006),
            side.right * 1.08,
            Vec3::Y * 0.15,
        );
        let span = w - 2.65;
        let n = (span / 1.5).ceil() as i32;
        for i in 0..=n {
            let x = left + 1.23 + span * (i as f32 / n as f32);
            self.steel
                .face(side.panel(x, middle, 0.028, top - base, 0.006), SLATE);
        }
        self.steel
            .face(side.panel(-0.09, base + 0.25, span, 0.15, 0.009), accent);
    }

    fn pillar(&mut self, p: Plan, accent: Paint) {
        let h = p.height;
        self.steel.ends(p, 0., 0., INK);
        self.steel.band(p, (0., 0.), (0.38, 0.), INK);
        self.steel.band(p, (0.38, 0.), (0.63, 0.05), accent);
        self.steel.band(p, (0.63, 0.05), (h - 0.88, 0.05), SLATE);
        self.steel.band(p, (h - 0.88, 0.05), (h - 0.36, 0.), PEARL);
        self.steel.band(p, (h - 0.36, 0.), (h, 0.), INK);
        for side in p.sides() {
            self.marks.panel(
                Mark::Hazard,
                side.point(0., 0.24, 0.),
                side.right * side.width,
                Vec3::Y * 0.14,
            );
            self.steel
                .face(side.panel(0., h * 0.5, 0.20, h - 2., -0.043), INK);
            self.lights
                .face(side.panel(0., h - 1.59, 0.073, 0.93, -0.036), LAMP);
        }
    }

    fn canopy(&mut self, p: Plan, accent: Paint) {
        self.roof(p);
        let h = p.height;
        self.steel.ends(p, 0.24, 0.08, INK);
        self.steel.band(p, (0., 0.24), (0.16, 0.), PEARL);
        self.steel.band(p, (0.16, 0.), (h - 0.18, 0.), SLATE);
        self.steel.band(p, (h - 0.18, 0.), (h - 0.08, 0.), accent);
        self.steel.band(p, (h - 0.08, 0.), (h, 0.08), INK);
        for side in p.sides() {
            let n = (side.width / 4.).ceil() as i32;
            let span = side.width / n as f32;
            for i in 0..n {
                let x = (i as f32 + 0.5) * span - side.width * 0.5;
                self.lights
                    .face(side.panel(x, h * 0.5, span * 0.65, 0.055, 0.006), LAMP);
            }
        }
        // 天井に折板と帯状の埋め込み照明。見上げたときだけ表を向く。
        let n = ((p.half.y - 0.69) / 1.1).ceil() as i32;
        let pitch = (p.half.y - 0.69) * 2. / n as f32;
        let half = p.half.x - 0.77;
        for i in 0..n {
            let z = (i as f32 + 0.5 - 0.5 * n as f32) * pitch;
            let panel = |x, drop: f32, width, length| {
                let c = p.origin + Vec3::new(x, -drop, z);
                let a = Vec3::X * width * 0.5;
                let b = Vec3::Z * length * 0.5;
                [c - a - b, c + a - b, c + a + b, c - a + b]
            };
            self.steel
                .face(panel(0., 0.009, half * 2., pitch - 0.18), SLATE);
            for sign in [-1., 1.] {
                let x = sign * half * 0.68;
                self.steel.face(panel(x, 0.015, 0.36, pitch - 0.25), INK);
                self.lights.face(panel(x, 0.022, 0.105, pitch - 0.42), LAMP);
            }
        }
    }

    fn case(&mut self, p: Plan, accent: Paint) {
        let h = p.height;
        self.steel.ends(p, 0.06, 0.092, SLATE);
        self.steel.band(p, (0., 0.06), (0.16, 0.), INK);
        self.steel.band(p, (0.16, 0.), (0.23, 0.), PEARL);
        self.steel.band(p, (0.23, 0.), (h - 0.28, 0.), accent);
        self.steel.band(p, (h - 0.28, 0.), (h - 0.21, 0.022), INK);
        self.steel.band(p, (h - 0.21, 0.022), (h - 0.10, 0.), SLATE);
        self.steel.band(p, (h - 0.10, 0.), (h, 0.092), PEARL);
        for side in p.sides() {
            for sign in [-1., 1.] {
                let x = sign * (side.width * 0.5 - 0.19);
                self.steel
                    .face(side.panel(x, h * 0.5, 0.21, h - 0.24, 0.007), INK);
                self.steel
                    .face(side.panel(x, h - 0.33, 0.12, 0.19, 0.012), PEARL);
            }
            let label = if accent == BLUE {
                Mark::Cargo
            } else {
                Mark::OtherCargo
            };
            let w = (side.width - 0.75).min(1.35);
            self.marks.panel(
                label,
                side.point(0., h * 0.5, 0.),
                side.right * w,
                Vec3::Y * (w * 0.24),
            );
        }
    }
}

pub(super) fn spawn(
    mut commands: Commands,
    map: Res<MapDef>,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    paint: Res<HarborMaterials>,
) {
    let mut practice = Works::default();
    for solid in &map.solids {
        if let SolidLook::Module(surface) = solid.look {
            practice.build(surface, solid.aabb);
        } else if solid.look == SolidLook::Wall && super::quay::has_windows(solid.aabb) {
            practice.windows(solid.aabb);
        }
    }
    practice.arrows(map.spawn.position - Vec3::Z * 2.25, 1.);
    let mut duel = Works::default();
    for part in basin::PARTS {
        if part.surface == Surface::Terminal && part.bounds.min.y > 0. {
            duel.beacon(part.bounds);
        }
        match part.surface {
            s if is_module(s) => duel.build(s, part.bounds),
            Surface::Seawall if super::quay::has_windows(part.bounds) => duel.windows(part.bounds),
            Surface::Frame if part.bounds.min.y == 0. => duel.entrance(part.bounds),
            Surface::Crane if part.bounds.min.y > 8. => duel.gantry(part.bounds),
            _ => {}
        }
    }
    for spawn in basin::SPAWNS {
        let sign = spawn.position.z.signum();
        duel.arrows(spawn.position - Vec3::Z * sign * 2.65, sign);
        for x in [-20., 20.] {
            duel.arrows(spawn.position.with_x(x), sign);
        }
    }
    // 色は頂点に持たせる。材質とテクスチャは両マップで共有し、照明には光源を追加しない。
    let steel = StandardMaterial {
        base_color: Color::WHITE,
        ..materials
            .get(&paint.surfaces[&Surface::Frame])
            .unwrap()
            .clone()
    };
    let steel = materials.add(steel);
    commands.spawn((
        Layout::InnerPort,
        Mesh3d(meshes.add(waterfront::boats().mesh())),
        MeshMaterial3d(steel.clone()),
        NotShadowCaster,
    ));
    let clear = materials.add(StandardMaterial {
        base_color: Color::srgba(0.55, 0.78, 0.82, 0.16),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.15,
        cull_mode: None,
        double_sided: true,
        ..default()
    });
    let glass = materials.add(StandardMaterial {
        metallic: 0.48,
        perceptual_roughness: 0.16,
        ..default()
    });
    let light = materials.add(StandardMaterial {
        unlit: true,
        ..default()
    });
    commands.insert_resource(districts::Finishes::new(
        &mut materials,
        &paint,
        &assets,
        [&steel, &glass, &light, &clear],
    ));
    for (layout, works) in [
        (Layout::Practice, practice),
        (Layout::Duel(basin::Arena::Basin), duel),
    ] {
        for (mesh, material) in [(works.steel.mesh(), &steel), (works.glazing.mesh(), &glass)] {
            commands.spawn((
                layout,
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(material.clone()),
            ));
        }
        for (mesh, material) in [
            (works.lights.mesh(), &light),
            (works.panes.mesh(), &clear),
            (works.marks.mesh(), &paint.marks),
        ] {
            commands.spawn((
                layout,
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(material.clone()),
                NotShadowCaster,
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_modules_follow_collision_and_have_finite_tangent_spaces() {
        let practice = MapDef::practice();
        let practice = practice.solids.iter().filter_map(|part| match part.look {
            SolidLook::Module(surface) => Some((surface, part.aabb)),
            _ => None,
        });
        let duel = basin::PARTS
            .iter()
            .filter(|p| is_module(p.surface))
            .map(|p| (p.surface, p.bounds));
        for (surface, bounds) in practice.chain(duel) {
            let mut works = Works::default();
            works.build(surface, bounds);
            let mut min = Vec3::splat(f32::MAX);
            let mut max = Vec3::splat(f32::MIN);
            let mut triangles = 0;
            for batch in [&works.steel, &works.glazing, &works.lights] {
                for (i, &point) in batch.positions.iter().enumerate() {
                    let pos = Vec3::from_array(point);
                    assert!(pos.is_finite());
                    min = min.min(pos);
                    max = max.max(pos);
                    let n = Vec3::from_array(batch.normals[i]);
                    let u = Vec4::from_array(batch.tangents[i]).truncate();
                    assert!(u.is_normalized() && n.is_normalized() && n.dot(u).abs() < 0.0001);
                }
                for triangle in batch.indices.as_chunks::<3>().0 {
                    let [a, b, c] =
                        [0, 1, 2].map(|i| Vec3::from_array(batch.positions[triangle[i] as usize]));
                    let n = Vec3::from_array(batch.normals[triangle[0] as usize]);
                    assert!((b - a).cross(c - a).dot(n) > 0.000001);
                    triangles += 1;
                }
            }
            assert!(min.abs_diff_eq(bounds.min, 0.025), "{surface:?} {min}");
            assert!(max.abs_diff_eq(bounds.max, 0.025), "{surface:?} {max}");
            let limit = if surface == Surface::Step {
                12..=20
            } else {
                50..=600
            };
            assert!(limit.contains(&triangles), "{surface:?} {triangles}");
        }
    }
}
