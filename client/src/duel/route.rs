//! 市街地の移動。試合開始時に衝突判定を 50 cm 刻みの通路に変換する。
//! 荷台や橋の上と地上を別の層に置き、隣の足場との高低差が一段以下なら行き来できる。
use bevy::prelude::*;
use edge_shared::{
    duel::{Arena, TICKS_PER_SECOND, basin::Surface},
    movement::{Aabb, CollisionWorld, MoveTuning, STEP_HEIGHT},
};
use std::{collections::VecDeque, sync::Arc};

const CELL: f32 = 0.5;
const NONE: usize = usize::MAX;

struct Grid {
    min: Vec2,
    width: usize,
    plane: usize,
    heights: Vec<f32>,
}

impl Grid {
    fn new(arena: Arena, world: &CollisionWorld, tuning: &MoveTuning) -> Self {
        let floor = arena.site().floor();
        let size = ((floor.max - floor.min).xz() / CELL).as_uvec2();
        let plane = (size.x * size.y) as usize;
        let mut grid = Self {
            min: floor.min.xz(),
            width: size.x as usize,
            plane,
            heights: vec![f32::NAN; 2 * plane],
        };
        grid.heights[..plane].fill(world.floor_y);
        for part in arena.site().parts {
            if matches!(
                part.surface,
                Surface::Bridge | Surface::Step | Surface::Deck
            ) {
                grid.visit(part.bounds, 0., plane, |h| *h = part.bounds.max.y);
            }
        }
        // 各マスの足元から頭までを判定する。階段に隣接する荷台、頭上の橋、
        // 上層の手すりや荷物は一律の高さでは正しく振り分けられない。
        let clearance = tuning.radius + 0.17;
        for &bounds in &world.boxes {
            for layer in [0, plane] {
                grid.visit(bounds, clearance, layer, |h| {
                    if bounds.max.y > *h + STEP_HEIGHT && bounds.min.y < *h + tuning.standing_height
                    {
                        *h = f32::NAN;
                    }
                });
            }
        }
        grid
    }

    fn visit(&mut self, bounds: Aabb, pad: f32, layer: usize, mut update: impl FnMut(&mut f32)) {
        let cell = |p: Vec2| ((p - self.min) / CELL - Vec2::splat(0.5)).ceil().as_uvec2();
        let lo = cell(bounds.min.xz() - Vec2::splat(pad));
        let hi = cell(bounds.max.xz() + Vec2::splat(pad));
        for z in lo.y as usize..(hi.y as usize).min(self.plane / self.width) {
            let i = layer + z * self.width;
            let left = (lo.x as usize).min(self.width);
            let right = (hi.x as usize).min(self.width);
            for h in &mut self.heights[i + left..i + right] {
                update(h);
            }
        }
    }

    fn position(&self, index: usize) -> Vec3 {
        let x = index % self.width;
        let z = (index % self.plane) / self.width;
        Vec3::new(
            self.min.x + (x as f32 + 0.5) * CELL,
            self.heights[index],
            self.min.y + (z as f32 + 0.5) * CELL,
        )
    }

    fn nearest(&self, pos: Vec3) -> Option<usize> {
        let uv = ((pos.xz() - self.min) / CELL).floor().as_ivec2();
        let mut best = f32::INFINITY;
        let mut result = None;
        // プレイヤーは壁際や段差で格子から外れることがある。
        for z in (uv.y - 4).max(0)..=(uv.y + 4).min((self.plane / self.width) as i32 - 1) {
            for x in (uv.x - 4).max(0)..=(uv.x + 4).min(self.width as i32 - 1) {
                for i in
                    (z as usize * self.width + x as usize..self.heights.len()).step_by(self.plane)
                {
                    let d = self.position(i).distance_squared(pos);
                    if d < best {
                        best = d;
                        result = Some(i);
                    }
                }
            }
        }
        result
    }

    fn path(&self, from: Vec3, to: Vec3) -> Vec<Vec3> {
        let (Some(start), Some(end)) = (self.nearest(from), self.nearest(to)) else {
            return vec![];
        };
        let parent = self.search(start, Some(end), from.z > to.z);
        if parent[end] == NONE {
            return vec![];
        }
        // 逆順に積み、直線が続く区間は曲がり角だけを残す。
        let mut route = vec![self.position(end)];
        let mut i = end;
        while parent[i] != start && i != start {
            let j = parent[i];
            if self.position(i).xz() - self.position(j).xz()
                != self.position(j).xz() - self.position(parent[j]).xz()
            {
                route.push(self.position(j));
            }
            i = j;
        }
        route
    }

    fn search(&self, start: usize, end: Option<usize>, prefer_x: bool) -> Vec<usize> {
        let mut parent = vec![NONE; self.heights.len()];
        let mut queue = VecDeque::from([start]);
        parent[start] = start;
        while let Some(here) = queue.pop_front() {
            if Some(here) == end {
                break;
            }
            // 地区の外周一列は必ず護岸。進む向きで縦と横の優先順を変える。
            let i = here % self.plane;
            let x_pair = [i - 1, i + 1];
            let z_pair = [i - self.width, i + self.width];
            let pairs = if prefer_x {
                [x_pair, z_pair]
            } else {
                [z_pair, x_pair]
            };
            for cell in pairs.into_iter().flatten() {
                for j in (cell..self.heights.len()).step_by(self.plane) {
                    if parent[j] == NONE
                        && (self.heights[j] - self.heights[here]).abs() <= STEP_HEIGHT
                    {
                        parent[j] = here;
                        queue.push_back(j);
                    }
                }
            }
        }
        parent
    }
}

// 地区ごとに格子を一度だけ作り、各CPUは進路と更新時刻だけを別に持つ。
#[derive(Clone)]
pub(super) struct Route {
    grid: Arc<Grid>,
    turns: Vec<Vec3>,
    goal: Vec3,
    age: u32,
}

impl Route {
    pub(super) fn new(arena: Arena, world: &CollisionWorld, tuning: &MoveTuning) -> Self {
        Self {
            grid: Arc::new(Grid::new(arena, world, tuning)),
            turns: vec![],
            goal: Vec3::ZERO,
            age: TICKS_PER_SECOND,
        }
    }

    pub(super) fn direction(&mut self, from: Vec3, to: Vec3) -> Option<Vec2> {
        // 目標が移動したときと、外部の移動で経路を外れたときだけ探索し直す。
        self.age += 1;
        if self.age >= TICKS_PER_SECOND / 2
            && (self.goal.distance_squared(to) > 2.25
                || self.age >= 3 * TICKS_PER_SECOND
                || self.turns.is_empty())
        {
            self.age = 0;
            self.goal = to;
            self.turns = self.grid.path(from, to);
        }
        while let Some(&turn) = self.turns.last() {
            let delta = turn.xz() - from.xz();
            if delta.length_squared() > 0.18 * 0.18 {
                return Some(delta.normalize());
            }
            self.turns.pop();
        }
        None
    }

    pub(super) fn clear(&mut self) {
        self.turns.clear();
        self.age = TICKS_PER_SECOND;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use edge_shared::movement::{self, MoveInput, PlayerState};

    fn walk(arena: Arena, start: Vec3, goal: Vec3) {
        let world = arena.site().collision();
        let tuning = MoveTuning::DEFAULT;
        let mut path = Route::new(arena, &world, &tuning);
        let mut state = PlayerState {
            position: start,
            on_ground: true,
            ..default()
        };
        for _ in 0..40 * TICKS_PER_SECOND {
            if state.position.distance(goal) < 0.7 {
                return;
            }
            let dir = path.direction(state.position, goal).unwrap_or_default();
            state = movement::step(
                &state,
                &MoveInput {
                    forward: -dir.y,
                    right: dir.x,
                    ..default()
                },
                1. / TICKS_PER_SECOND as f32,
                &world,
                &tuning,
            );
        }
        panic!(
            "{arena:?} {start} → {goal} を移動中に {} で停止、残り {:?}",
            state.position, path.turns
        );
    }

    #[test]
    fn traverses_every_district_in_both_directions() {
        for arena in Arena::ALL {
            let [p, q] = arena.site().spawns.map(|s| s.position);
            walk(arena, p, q);
            walk(arena, q, p);
        }
    }

    #[test]
    fn every_walkable_cell_is_connected() {
        for arena in Arena::ALL {
            let site = arena.site();
            let grid = Grid::new(arena, &site.collision(), &MoveTuning::DEFAULT);
            let start = grid.nearest(site.spawns[0].position).unwrap();
            let parent = grid.search(start, None, true);
            for (i, h) in grid.heights.iter().enumerate() {
                if h.is_finite() {
                    assert_ne!(
                        parent[i],
                        NONE,
                        "{arena:?} 孤立した通路 {}",
                        grid.position(i)
                    );
                }
            }
        }
    }

    #[test]
    fn reaches_upper_and_lower_paths_in_every_district() {
        // 船溜まりは荷台の横、ほかの地区は上層の真下に地上の目標を置く。
        for (arena, top, ground) in [
            (Arena::Basin, [14.5, 1.8, 0.], [20., 0., 0.]),
            (Arena::Market, [0., 3., 28.], [0., 0., 28.]),
            (Arena::Grove, [15.75, 3.75, 0.], [15.75, 0., 0.]),
            (Arena::Plant, [0., 3.375, 0.], [0., 0., 0.]),
        ] {
            let [top, ground] = [top, ground].map(Vec3::from_array);
            for spawn in arena.site().spawns {
                walk(arena, spawn.position, top);
                walk(arena, top, spawn.position);
                walk(arena, spawn.position, ground);
            }
            walk(arena, top, ground);
            walk(arena, ground, top);
        }
    }
}
