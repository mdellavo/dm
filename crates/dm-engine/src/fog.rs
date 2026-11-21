//! Fog of war: the party sees only what their characters can see from where they
//! stand, and remembers the ground they've seen. The DM sees the whole world; the
//! players are sent `GameState::party_view`.
//!
//! Each row's squares are bits of a `u64` (maps are at most `MAX_WIDTH` wide, which
//! keeps them exact as JavaScript numbers): `visible` is
//! what's in sight now, and `explored` everything seen since the party came to this
//! map. A world with no `explored` rows predates fog, and shows everything.

use crate::state::{GameState, Kind};

/// How far a character sees, in squares.
pub const SIGHT: i32 = 6;

/// Ground that blocks sight. The square itself is seen, but nothing behind it.
pub fn blocks_sight(tile: char) -> bool {
    matches!(tile, '#' | '^' | 'T' | '+')
}

impl GameState {
    /// Whether a square is in the party's sight now. Everything is, without fog.
    pub fn in_sight(&self, x: usize, y: usize) -> bool {
        self.explored.is_empty() || self.visible.get(y).is_some_and(|row| row >> x & 1 == 1)
    }

    /// Whether the party is in a fight: a monster still standing is in its sight.
    pub fn in_fight(&self) -> bool {
        !self.initiative.is_empty()
            || self.entities.iter().any(|entity| entity.kind == Kind::Monster && entity.hp.is_none_or(|hp| hp > 0) && self.in_sight(entity.x, entity.y))
    }

    /// Whether the party has seen a square since coming to this map.
    pub fn explored_square(&self, x: usize, y: usize) -> bool {
        self.explored.is_empty() || self.explored.get(y).is_some_and(|row| row >> x & 1 == 1)
    }

    /// Clears what the party knows of the map, for a new one.
    pub(crate) fn forget_map(&mut self) {
        self.explored = vec![0; self.height];
        self.visible = vec![0; self.height];
    }

    /// Lets the party see the whole map, or a circle of it, without having to look.
    pub(crate) fn reveal(&mut self, around: Option<(usize, usize, usize)>) {
        self.start_fog();
        for y in 0..self.height {
            for x in 0..self.width {
                let inside = around.is_none_or(|(cx, cy, radius)| distance(x, y, cx, cy) <= radius as f64 + 0.5);
                if inside {
                    self.explored[y] |= 1 << x;
                }
            }
        }
    }

    /// Works out what the party sees from where they stand, and remembers it.
    pub fn look(&mut self) {
        self.start_fog();
        let eyes: Vec<(usize, usize)> = self.entities.iter().filter(|entity| entity.kind == Kind::Player).map(|entity| (entity.x, entity.y)).collect();
        let mut visible = vec![0u64; self.height];
        for (ex, ey) in eyes {
            for (y, row) in visible.iter_mut().enumerate() {
                for x in 0..self.width {
                    if distance(x, y, ex, ey) <= SIGHT as f64 + 0.5 && self.clear_line((ex, ey), (x, y)) {
                        *row |= 1 << x;
                    }
                }
            }
        }
        // A wall's corner can hide behind the next wall square along the line, so
        // ground that blocks sight is also seen beside open ground that is.
        let open_in_sight = visible.clone();
        for (y, row) in visible.iter_mut().enumerate() {
            for x in 0..self.width {
                if blocks_sight(self.tile(x, y)) && neighbours(x, y, self.width, self.height).any(|(nx, ny)| open_in_sight[ny] >> nx & 1 == 1 && !blocks_sight(self.tile(nx, ny))) {
                    *row |= 1 << x;
                }
            }
        }
        for (explored, seen) in self.explored.iter_mut().zip(&visible) {
            *explored |= seen;
        }
        self.visible = visible;
    }

    /// The world as the party knows it: unexplored ground is darkness, and only their
    /// own characters, what's in sight, and places and things they've seen are on it.
    pub fn party_view(&self) -> GameState {
        let mut view = self.clone();
        // The DM's notes are its own, fog or no fog.
        view.notes.clear();
        if self.explored.is_empty() {
            return view;
        }
        view.rows = self
            .rows
            .iter()
            .enumerate()
            .map(|(y, row)| row.chars().enumerate().map(|(x, tile)| if self.explored_square(x, y) { tile } else { ' ' }).collect())
            .collect();
        view.entities.retain(|entity| {
            entity.kind == Kind::Player
                || self.in_sight(entity.x, entity.y)
                || (matches!(entity.kind, Kind::Feature | Kind::Item) && self.explored_square(entity.x, entity.y))
        });
        view.props.retain(|prop| self.explored_square(prop.x, prop.y));
        // Only those the party can see are in the turn order it's shown.
        view.initiative.retain(|id| view.entities.iter().any(|entity| &entity.id == id));
        view
    }

    /// Fog starts when a world is first looked at. One saved before fog was seen whole
    /// by the party, so it starts with everything explored.
    fn start_fog(&mut self) {
        if self.explored.len() == self.height && self.visible.len() == self.height {
            return;
        }
        let whole = if self.explored.is_empty() { u64::MAX >> (64 - self.width.clamp(1, 64)) } else { 0 };
        self.explored = vec![whole; self.height];
        self.visible = vec![0; self.height];
    }

    /// Whether nothing between two squares blocks sight, along a straight line
    /// (Bresenham's). The squares at either end don't count, so a wall is seen.
    fn clear_line(&self, (x0, y0): (usize, usize), (x1, y1): (usize, usize)) -> bool {
        let (mut x, mut y) = (x0 as i32, y0 as i32);
        let (x1, y1) = (x1 as i32, y1 as i32);
        let (dx, dy) = ((x1 - x).abs(), -(y1 - y).abs());
        let (sx, sy) = (if x < x1 { 1 } else { -1 }, if y < y1 { 1 } else { -1 });
        let mut error = dx + dy;
        loop {
            if (x, y) == (x1, y1) {
                return true;
            }
            if (x, y) != (x0 as i32, y0 as i32) && blocks_sight(self.tile(x as usize, y as usize)) {
                return false;
            }
            let twice = 2 * error;
            if twice >= dy {
                error += dy;
                x += sx;
            }
            if twice <= dx {
                error += dx;
                y += sy;
            }
        }
    }
}

fn neighbours(x: usize, y: usize, width: usize, height: usize) -> impl Iterator<Item = (usize, usize)> {
    (-1i32..=1).flat_map(move |dy| (-1i32..=1).map(move |dx| (x as i32 + dx, y as i32 + dy))).filter(move |&(nx, ny)| {
        (nx, ny) != (x as i32, y as i32) && nx >= 0 && ny >= 0 && (nx as usize) < width && (ny as usize) < height
    }).map(|(nx, ny)| (nx as usize, ny as usize))
}

fn distance(x: usize, y: usize, cx: usize, cy: usize) -> f64 {
    let (dx, dy) = (x as f64 - cx as f64, y as f64 - cy as f64);
    (dx * dx + dy * dy).sqrt()
}

#[cfg(test)]
mod tests {
    use crate::state::{Change, GameState};

    fn changes(json: &str) -> Vec<Change> {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn sees_past_the_32nd_column_on_a_big_map() {
        use crate::state::{MAX_HEIGHT, MAX_WIDTH};
        let mut state = GameState::new(&[("u1".to_string(), "Alice".to_string(), "alice".to_string())]);
        let rows = vec![".".repeat(MAX_WIDTH); MAX_HEIGHT];
        let far = MAX_WIDTH - 2;
        state
            .apply(&[Change::SetMap { rows, name: None }, Change::Move { id: "alice".into(), x: far, y: MAX_HEIGHT - 2 }])
            .unwrap();
        assert!(state.in_sight(MAX_WIDTH - 1, MAX_HEIGHT - 1) && state.in_sight(far - 6, MAX_HEIGHT - 2));
        assert!(!state.in_sight(far - 8, MAX_HEIGHT - 2) && !state.explored_square(0, 0));
        // The rows reach players as JSON numbers, which must stay exact in JavaScript.
        let json = serde_json::to_value(state.party_view()).unwrap();
        for row in json["explored"].as_array().unwrap() {
            assert!(row.as_u64().unwrap() < 1 << 53, "{row}");
        }
        let widest = json["explored"][MAX_HEIGHT - 1].as_u64().unwrap();
        assert_eq!(widest >> (MAX_WIDTH - 1) & 1, 1, "the last column is explored");
    }

    /// Alice in the left room; a wall with a door between it and the right room,
    /// where a rat waits, and an altar and a key beyond.
    fn two_rooms() -> GameState {
        let mut state = GameState::new(&[("u1".to_string(), "Alice".to_string(), "alice".to_string())]);
        let rows = ["############", "#____#_____#", "#____+_____#", "#____#_____#", "############"];
        let mut batch: Vec<serde_json::Value> = vec![serde_json::json!({"op": "set_map", "rows": rows})];
        batch.extend(serde_json::from_str::<Vec<serde_json::Value>>(
            r#"[
                {"op": "move", "id": "alice", "x": 1, "y": 2},
                {"op": "add", "id": "rat", "kind": "monster", "name": "Rat", "x": 8, "y": 2},
                {"op": "add", "id": "altar", "kind": "feature", "name": "Altar", "x": 9, "y": 1},
                {"op": "add", "id": "lamp", "kind": "item", "name": "Lamp", "x": 3, "y": 3}
            ]"#,
        )
        .unwrap());
        state
            .apply(&serde_json::from_value::<Vec<Change>>(serde_json::Value::Array(batch)).unwrap())
            .unwrap();
        state
    }

    #[test]
    fn walls_and_doors_block_sight() {
        let state = two_rooms();
        assert!(state.in_sight(4, 2) && state.in_sight(5, 2), "the room, and the door itself");
        assert!(state.in_sight(0, 0), "the room's own walls");
        assert!(!state.in_sight(6, 2) && !state.explored_square(8, 2), "nothing past the door");
        let view = state.party_view();
        assert_eq!(view.rows[2], "#____+      ", "unexplored ground is darkness");
        let ids: Vec<&str> = view.entities.iter().map(|entity| entity.id.as_str()).collect();
        assert_eq!(ids, ["alice", "lamp"], "the rat and the altar are out of sight");
    }

    #[test]
    fn the_party_remembers_what_it_saw() {
        let mut state = two_rooms();
        state.apply(&changes(r#"[{"op": "set_tile", "x": 5, "y": 2, "tile": "_"}, {"op": "move", "id": "alice", "x": 6, "y": 2}]"#)).unwrap();
        assert!(state.in_sight(8, 2) && state.in_sight(9, 1), "through the open door");
        state.apply(&changes(r#"[{"op": "move", "id": "alice", "x": 1, "y": 1}, {"op": "set_tile", "x": 5, "y": 2, "tile": "+"}]"#)).unwrap();
        assert!(!state.in_sight(9, 1) && state.explored_square(9, 1), "remembered, not seen");
        let ids: Vec<String> = state.party_view().entities.into_iter().map(|entity| entity.id).collect();
        assert_eq!(ids, ["alice", "altar", "lamp"], "places stay on the map; the rat could have moved");

        // A new map starts dark again.
        state.apply(&changes(r#"[{"op": "set_map", "rows": ["........", "........", "........", "........"]}, {"op": "move", "id": "alice", "x": 0, "y": 0}, {"op": "remove", "id": "rat"}, {"op": "remove", "id": "altar"}, {"op": "remove", "id": "lamp"}]"#)).unwrap();
        assert!(state.in_sight(6, 0) && !state.in_sight(7, 0) && !state.in_sight(6, 3), "as far as Alice sees: 6 squares");
    }

    #[test]
    fn the_dm_can_reveal_the_map() {
        let mut state = two_rooms();
        state.apply(&changes(r#"[{"op": "reveal", "x": 8, "y": 2, "radius": 1}]"#)).unwrap();
        assert!(state.explored_square(8, 2) && state.explored_square(9, 2) && !state.explored_square(10, 2));
        assert!(!state.in_sight(8, 2), "known, not watched");
        state.apply(&changes(r#"[{"op": "reveal"}]"#)).unwrap();
        assert!(state.explored.iter().all(|row| *row == (1 << 12) - 1));
        assert!(state.clone().apply(&changes(r#"[{"op": "reveal", "x": 2}]"#)).is_err());
    }

    #[test]
    fn a_world_saved_before_fog_is_seen_whole_until_it_changes() {
        let old = r#"{"width": 4, "height": 4, "rows": ["X...", "X...", "X...", "X..."], "quest": "",
            "entities": [{"id": "alice", "kind": "player", "name": "Alice", "x": 3, "y": 0},
                         {"id": "rat", "kind": "monster", "name": "Rat", "x": 3, "y": 3}]}"#;
        let mut state: GameState = serde_json::from_str(old).unwrap();
        assert_eq!(state.party_view(), state, "nothing hidden");
        state.apply(&changes(r#"[{"op": "set_quest", "quest": "on"}]"#)).unwrap();
        assert!(state.explored.iter().all(|row| *row == 0b1111), "everything it showed stays known");
        assert!(state.in_sight(3, 3));
    }
}
