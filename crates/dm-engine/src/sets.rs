//! Set pieces: groups of props the DM can stamp onto the map in one go, like a camp
//! or a market, so a scene looks lived in without placing every barrel.

/// One set piece: its name, what it is (for the DM), and its props, each at an
/// offset from where it's stamped, with its look.
pub struct Set {
    pub name: &'static str,
    pub about: &'static str,
    pub props: &'static [(i32, i32, &'static str)],
}

pub const SETS: &[Set] = &[
    Set { name: "camp", about: "tents round a campfire, with crates and a barrel", props: &[(0, 0, "campfire"), (-1, -1, "tent"), (1, -1, "tent"), (-1, 1, "crate"), (1, 1, "barrel"), (0, -2, "haystack")] },
    Set { name: "market", about: "stalls, a cart, and goods for sale", props: &[(0, 0, "stall"), (2, 0, "stall"), (-2, 0, "stall"), (1, 1, "crate"), (-1, 1, "barrel"), (0, 2, "cart"), (2, 1, "apple"), (-2, 1, "bread")] },
    Set { name: "tavern", about: "tables and chairs, a bar of barrels, and plates of food", props: &[(0, 0, "table"), (-1, 0, "chair"), (1, 0, "chair"), (0, 2, "table"), (-1, 2, "chair"), (1, 2, "chair"), (3, -1, "barrel"), (3, 0, "barrel"), (3, 1, "barrel"), (0, 1, "meat")] },
    Set { name: "graveyard", about: "rows of graves and gravestones", props: &[(0, 0, "gravestone"), (2, 0, "gravestone"), (4, 0, "gravestone"), (0, 1, "grave"), (2, 1, "grave"), (4, 1, "grave"), (1, 3, "gravestone"), (3, 3, "gravestone")] },
    Set { name: "ritual", about: "an altar ringed with crystals", props: &[(0, 0, "altar"), (-2, 0, "crystal"), (2, 0, "crystal"), (0, -2, "crystal"), (0, 2, "crystal")] },
    Set { name: "library", about: "bookshelves, a reading table, and a chair", props: &[(-1, -1, "bookshelf"), (0, -1, "bookshelf"), (1, -1, "bookshelf"), (0, 1, "table"), (1, 1, "chair"), (-2, 0, "bookshelf")] },
    Set { name: "storeroom", about: "stacked crates and barrels", props: &[(0, 0, "crate"), (1, 0, "crate"), (0, 1, "barrel"), (1, 1, "barrel"), (2, 0, "barrel"), (-1, 0, "crate")] },
    Set { name: "farm", about: "haystacks, a cart and a tractor or cart by the fields", props: &[(0, 0, "haystack"), (1, 0, "haystack"), (0, 1, "cart"), (2, 1, "bucket"), (-1, 1, "barrel")] },
    Set { name: "dock", about: "a rowboat, barrels and crates at the water's edge", props: &[(0, 0, "rowboat"), (1, -1, "barrel"), (2, -1, "crate"), (-1, -1, "crate"), (1, -2, "barrel")] },
    Set { name: "wreck", about: "an overturned cart and scattered goods", props: &[(0, 0, "cart"), (1, 1, "crate"), (-1, 1, "barrel"), (2, 0, "chest"), (-1, -1, "crate")] },
    Set { name: "office", about: "desks with computers and chairs", props: &[(0, 0, "desk"), (0, 1, "chair"), (2, 0, "desk"), (2, 1, "chair"), (1, -1, "computer"), (3, -1, "computer")] },
    Set { name: "kitchen", about: "a stove, a fridge, a table and chairs", props: &[(0, 0, "stove"), (1, 0, "fridge"), (0, 2, "table"), (-1, 2, "chair"), (1, 2, "chair")] },
    Set { name: "living-room", about: "a sofa facing a TV, a lamp and a rug's worth of chairs", props: &[(0, 0, "sofa"), (0, 2, "tv"), (1, 0, "lamp"), (-1, 1, "chair")] },
    Set { name: "shop", about: "shelves, a cash register and a shopping cart", props: &[(0, 0, "shop-shelf"), (2, 0, "shop-shelf"), (4, 0, "shop-shelf"), (1, 2, "cash-register"), (3, 2, "shopping-cart")] },
    Set { name: "street", about: "streetlights, a bench, a dumpster and a parked car", props: &[(0, 0, "streetlight"), (4, 0, "streetlight"), (1, 0, "bench"), (3, 0, "dumpster"), (2, 1, "car")] },
    Set { name: "lab", about: "computers, servers and a cryo pod", props: &[(0, 0, "computer"), (1, 0, "server"), (2, 0, "server"), (0, 2, "terminal"), (2, 2, "cryo-pod")] },
    Set { name: "landing-pad", about: "a lander with crates and a rover beside it", props: &[(0, 0, "lander"), (2, 0, "rover"), (-1, 1, "crate"), (1, 1, "crate"), (2, 2, "solar-panel")] },
    Set { name: "winter", about: "a snowman, a decorated tree, presents and a sled", props: &[(0, 0, "christmas-tree"), (1, 1, "present"), (-1, 1, "present"), (2, 0, "snowman"), (-2, 0, "sled")] },
    Set { name: "siege", about: "a catapult and cannons with crates of ammunition", props: &[(0, 0, "catapult"), (2, 0, "cannon"), (-2, 0, "cannon"), (1, 1, "crate"), (-1, 1, "barrel")] },
];

pub fn find(name: &str) -> Option<&'static Set> {
    SETS.iter().find(|set| set.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_set_uses_real_looks() {
        for set in SETS {
            for (_, _, look) in set.props {
                assert!(crate::looks::is_look(look), "{} uses {look}, which isn't a look", set.name);
            }
        }
    }
}
