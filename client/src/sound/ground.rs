//! 接地した瞬間だけ、衝突判定に使った足場の上面と足の位置を照合する。
use crate::map::{MapDef, PropKind, SolidLook};
use bevy::prelude::*;
use edge_shared::{
    duel::{Arena, basin::Surface},
    movement::{Aabb, MoveTuning},
};

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(super) enum Ground {
    Concrete,
    Steel,
    Wood,
    Canvas,
}

impl Ground {
    pub fn file(self) -> &'static str {
        match self {
            Self::Concrete => "desktop/step_concrete.ogg",
            Self::Steel => "desktop/step_steel.ogg",
            Self::Wood => "desktop/step_wood.ogg",
            Self::Canvas => "desktop/step_canvas.ogg",
        }
    }

    fn from_prop(kind: PropKind) -> Self {
        match kind {
            PropKind::CrateWood => Self::Wood,
            PropKind::SandbagWall => Self::Canvas,
            PropKind::ContainerSteel | PropKind::DrumMetal => Self::Steel,
            PropKind::BarrierConcrete | PropKind::WallConcrete => Self::Concrete,
        }
    }

    fn from_surface(zone: Arena, face: Surface) -> Self {
        use Surface::*;
        match (zone, face) {
            (_, Floor | Seawall | Pillar | Terminal) => Self::Concrete,
            (_, Awning) | (Arena::Grove, Heart | Bed) => Self::Canvas,
            (_, Trunk) | (Arena::Market, Bridge | Bed | Shop | Kiosk) => Self::Wood,
            _ => Self::Steel,
        }
    }

    pub fn at(pos: Vec3, arena: Option<Arena>, practice: &MapDef) -> Self {
        let mut best = Self::Concrete;
        let mut nearest = f32::INFINITY;
        let mut try_floor = |b: Aabb, material| {
            if (pos.y - b.max.y).abs() > 0.025 {
                return;
            }
            let edge = (pos.xz() - pos.xz().clamp(b.min.xz(), b.max.xz())).abs();
            let d = edge.length_squared();
            if edge.max_element() <= MoveTuning::DEFAULT.radius && d < nearest {
                best = material;
                nearest = d;
            }
        };
        let props = if let Some(zone) = arena {
            let site = zone.site();
            for part in site.parts {
                if part.solid() {
                    try_floor(part.bounds, Self::from_surface(zone, part.surface));
                }
            }
            site.props
        } else {
            for solid in &practice.solids {
                let material = match solid.look {
                    SolidLook::Floor | SolidLook::Wall => Self::Concrete,
                    SolidLook::Beam | SolidLook::Block => Self::Steel,
                    SolidLook::Module(surface) => Self::from_surface(Arena::Basin, surface),
                };
                try_floor(solid.aabb, material);
            }
            &practice.props
        };
        for prop in props {
            try_floor(prop.aabb(), Self::from_prop(prop.kind));
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_solid_tops_on_the_actual_maps_including_rotated_crates() {
        let map = MapDef::practice();
        for zone in Arena::ALL {
            let site = zone.site();
            for spawn in site.spawns {
                assert_eq!(
                    Ground::at(spawn.position, Some(zone), &map),
                    Ground::Concrete
                );
            }
            for p in site.props {
                let b = p.aabb();
                let top = p.position.with_y(b.max.y);
                assert_eq!(
                    Ground::at(top, Some(zone), &map),
                    Ground::from_prop(p.kind),
                    "{zone:?} {p:?}"
                );
            }
        }
        for p in &map.props {
            let b = p.aabb();
            let top = p.position.with_y(b.max.y);
            assert_eq!(Ground::at(top, None, &map), Ground::from_prop(p.kind));
        }
        assert_eq!(Ground::at(map.spawn.position, None, &map), Ground::Concrete);
    }

    #[test]
    fn same_height_does_not_mean_same_material() {
        let mut map = MapDef::practice();
        map.solids.clear();
        map.props.clear();
        for (i, (kind, material)) in [
            (PropKind::CrateWood, Ground::Wood),
            (PropKind::SandbagWall, Ground::Canvas),
            (PropKind::DrumMetal, Ground::Steel),
            (PropKind::WallConcrete, Ground::Concrete),
        ]
        .into_iter()
        .enumerate()
        {
            let position = Vec3::new(i as f32 * 5., 3. - kind.local_bounds().max.y, 0.);
            map.props.push(crate::map::PropDef {
                kind,
                position,
                quarter_turns: 1,
            });
            assert_eq!(Ground::at(position.with_y(3.), None, &map), material);
            assert_eq!(
                Ground::at(position.with_y(3.4), None, &map),
                Ground::Concrete
            );
        }
    }
}
