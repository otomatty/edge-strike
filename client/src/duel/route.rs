//! 市街地の移動。試合開始時に衝突判定を 50 cm 刻みの通路に変換する。
//! 連絡橋の上と下を別の層に置き、隣の足場との高低差が一段以下なら行き来できる。
use bevy::prelude::*;
use edge_shared::{
    duel::{Arena, TICKS_PER_SECOND, basin::Surface},
    movement::{Aabb, CollisionWorld, MoveTuning},
};
use std::collections::VecDeque;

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
            heights: vec![world.floor_y; plane],
        };
        let mut upper_floor = 0_f32;
        for part in arena.site().parts {
            if matches!(part.surface, Surface::Bridge | Surface::Step) {
                upper_floor = upper_floor.max(part.bounds.max.y);
                grid.heights.resize(2 * plane, f32::NAN);
                grid.paint(part.bounds, 0., plane, part.bounds.max.y);
            }
        }
        // 角を曲がる際の慣性分も空ける。上層では橋の上にある障害物を除く。
        let clearance = tuning.radius + 0.17;
        for &bounds in &world.boxes {
            if bounds.max.y > world.floor_y && bounds.min.y < world.floor_y + tuning.standing_height
            {
                // 階段の下端は次の格子から上層に移るため余白を設けない。
                let pad = if bounds.max.y <= world.floor_y + 0.20 {
                    0.
                } else {
                    clearance
                };
                grid.paint(bounds, pad, 0, f32::NAN);
            } else if grid.heights.len() > plane
                && bounds.min.y >= upper_floor
                && bounds.min.y < upper_floor + tuning.standing_height
            {
                grid.paint(bounds, clearance, plane, f32::NAN);
            }
        }
        grid
    }

    fn paint(&mut self, bounds: Aabb, pad: f32, layer: usize, height: f32) {
        let cell = |p: Vec2| ((p - self.min) / CELL - Vec2::splat(0.5)).ceil().as_uvec2();
        let lo = cell(bounds.min.xz() - Vec2::splat(pad));
        let hi = cell(bounds.max.xz() + Vec2::splat(pad));
        for z in lo.y as usize..(hi.y as usize).min(self.plane / self.width) {
            let i = layer + z * self.width;
            self.heights[i + lo.x as usize..i + (hi.x as usize).min(self.width)].fill(height);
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
        let mut parent = vec![NONE; self.heights.len()];
        let mut queue = VecDeque::from([start]);
        parent[start] = start;
        while let Some(here) = queue.pop_front() {
            if here == end {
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
                return route;
            }
            // 地区の外周一列は必ず護岸。進む向きで縦と横の優先順を変える。
            let i = here % self.plane;
            let x_pair = [i - 1, i + 1];
            let z_pair = [i - self.width, i + self.width];
            let pairs = if from.z > to.z {
                [x_pair, z_pair]
            } else {
                [z_pair, x_pair]
            };
            for cell in pairs.into_iter().flatten() {
                for j in (cell..self.heights.len()).step_by(self.plane) {
                    if parent[j] == NONE && (self.heights[j] - self.heights[here]).abs() <= 0.20 {
                        parent[j] = here;
                        queue.push_back(j);
                    }
                }
            }
        }
        vec![]
    }
}

pub(super) struct Route {
    grid: Grid,
    turns: Vec<Vec3>,
    goal: Vec3,
    age: u32,
}

impl Route {
    pub(super) fn new(arena: Arena, world: &CollisionWorld, tuning: &MoveTuning) -> Self {
        Self {
            grid: Grid::new(arena, world, tuning),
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
        for arena in [Arena::Market, Arena::Grove, Arena::Plant] {
            let [p, q] = arena.site().spawns.map(|s| s.position);
            walk(arena, p, q);
            walk(arena, q, p);
        }
    }

    #[test]
    fn reaches_both_floors_of_the_bridge() {
        let arena = Arena::Plant;
        for spawn in arena.site().spawns {
            let top = Vec3::Y * 3.375;
            walk(arena, spawn.position, top);
            walk(arena, top, spawn.position);
            walk(arena, spawn.position, Vec3::ZERO);
        }
    }
}
