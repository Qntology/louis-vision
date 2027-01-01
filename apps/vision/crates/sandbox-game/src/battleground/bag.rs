//! The bag of a raid: cells that hold things of different sizes, a weight that slows whoever carries it, and what is best left behind for something better.

use super::wares::{of, whole};

/// Cells across and down.
pub const ACROSS: u8 = 6;
pub const DOWN: u8 = 5;
/// So much, with what is worn, weighs nobody down; more than the second nobody takes up. Between the two he gets slower down to the last. Assumed.
pub const EASY_KG: f32 = 16.0;
pub const MOST_KG: f32 = 40.0;
const SLOWEST: f32 = 0.55;

/// How fast somebody goes who carries so much, of what he does without.
pub fn pace(kg: f32) -> f32 {
    1.0 - (1.0 - SLOWEST) * ((kg - EASY_KG) / (MOST_KG - EASY_KG)).clamp(0.0, 1.0)
}

/// Something in the bag: where its upper left cell is, and whether it lies on its side. `found`: it was taken here and not brought along.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Put {
    pub ware: u8,
    pub at: [u8; 2],
    pub turned: bool,
    pub found: bool,
    /// What of it is left, of [`whole`]: armour that was shot at, a medkit that was opened, a carton with some rounds.
    pub left: u8,
}

impl Put {
    pub fn cells(&self) -> [u8; 2] {
        let [a, b] = of(self.ware).cells;
        if self.turned { [b, a] } else { [a, b] }
    }

    pub fn covers(&self, x: u8, y: u8) -> bool {
        let [w, h] = self.cells();
        (self.at[0]..self.at[0] + w).contains(&x) && (self.at[1]..self.at[1] + h).contains(&y)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bag {
    pub all: Vec<Put>,
}

fn place(all: &[Put], ware: u8, found: bool) -> Option<Put> {
    let square = of(ware).cells[0] == of(ware).cells[1];
    let spots = (0..DOWN).flat_map(|y| (0..ACROSS).map(move |x| [x, y])).flat_map(|at| [false, true].map(|turned| Put { ware, at, turned, found, left: whole(ware) }));
    spots.filter(|p| !(p.turned && square)).find(|p| {
        let [w, h] = p.cells();
        p.at[0] + w <= ACROSS && p.at[1] + h <= DOWN && !(p.at[0]..p.at[0] + w).any(|x| (p.at[1]..p.at[1] + h).any(|y| all.iter().any(|o| o.covers(x, y))))
    })
}

/// The same things and one more: as they lie, else all put in anew, the largest first.
fn with(all: &[Put], ware: u8, found: bool, left: u8) -> Option<Vec<Put>> {
    if let Some(p) = place(all, ware, found) {
        return Some(all.iter().copied().chain([Put { left, ..p }]).collect());
    }
    let mut things: Vec<(u8, bool, u8)> = all.iter().map(|p| (p.ware, p.found, p.left)).chain([(ware, found, left)]).collect();
    things.sort_by_key(|t| { let [w, h] = of(t.0).cells; std::cmp::Reverse((w * h, w)) });
    things.into_iter().try_fold(Vec::new(), |mut all, (ware, found, left)| { let p = place(&all, ware, found)?; all.push(Put { left, ..p }); Some(all) })
}

impl Bag {
    pub fn free(&self) -> u32 {
        u32::from(ACROSS * DOWN) - self.all.iter().map(|p| { let [w, h] = p.cells(); u32::from(w * h) }).sum::<u32>()
    }

    pub fn kg(&self) -> f32 {
        self.all.iter().map(|p| of(p.ware).kg).sum()
    }

    /// What of it was found here is worth.
    pub fn worth(&self) -> u32 {
        self.all.iter().filter(|p| p.found).map(|p| of(p.ware).worth * u32::from(p.left) / u32::from(whole(p.ware))).sum()
    }

    pub fn count(&self, ware: u8) -> u32 {
        self.all.iter().filter(|p| p.ware == ware).count() as u32
    }

    /// Whether there is room for it, if need be after all is put in anew. `worn`: kilograms that are carried beside the bag.
    pub fn has_room(&self, ware: u8, worn: f32) -> bool {
        self.kg() + worn + of(ware).kg <= MOST_KG && with(&self.all, ware, true, whole(ware)).is_some()
    }

    /// Puts it in. False: it does not go in, or is too heavy, and nothing has changed.
    pub fn takes(&mut self, ware: u8, found: bool, worn: f32) -> bool {
        self.takes_used(ware, found, whole(ware), worn)
    }

    /// The same with something of which not all is left.
    pub fn takes_used(&mut self, ware: u8, found: bool, left: u8, worn: f32) -> bool {
        if self.kg() + worn + of(ware).kg > MOST_KG {
            return false;
        }
        match with(&self.all, ware, found, left) {
            Some(all) => { self.all = all; true }
            None => false,
        }
    }

    pub fn gives(&mut self, n: usize) -> Option<Put> {
        (n < self.all.len()).then(|| self.all.remove(n))
    }

    /// Takes one of a kind out, one that was brought along first.
    pub fn uses_up(&mut self, ware: u8) -> bool {
        let n = self.all.iter().position(|p| p.ware == ware && !p.found).or_else(|| self.all.iter().position(|p| p.ware == ware));
        n.and_then(|n| self.gives(n)).is_some()
    }

    /// What of a thing speaks for keeping it: its worth by the room and the strength it takes.
    pub fn keeps(ware: u8) -> f32 {
        let w = of(ware);
        w.worth as f32 / (f32::from(w.cells[0] * w.cells[1]) + 0.7 * w.kg)
    }

    /// What is best left behind so that this goes in, by its number, the last first; None if that would cost more than it brings. Rounds, medkits and what was
    /// brought along stay.
    pub fn leaves_for(&self, ware: u8, worn: f32) -> Option<Vec<usize>> {
        let mut poor: Vec<usize> = (0..self.all.len()).filter(|n| self.all[*n].found && of(self.all[*n].ware).sort.is_goods()).collect();
        poor.sort_by(|a, b| Bag::keeps(self.all[*a].ware).total_cmp(&Bag::keeps(self.all[*b].ware)));
        let (mut left, mut out) = (self.clone(), Vec::new());
        for n in std::iter::once(None).chain(poor.into_iter().map(Some)) {
            if let Some(n) = n {
                out.push(n);
                left.all = (0..self.all.len()).filter(|k| !out.contains(k)).map(|k| self.all[k]).collect();
            }
            if left.has_room(ware, worn) {
                let cost: u32 = out.iter().map(|n| of(self.all[*n].ware).worth).sum();
                out.sort_unstable_by(|a, b| b.cmp(a));
                return (cost < of(ware).worth).then_some(out);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::super::wares::{CARTON, WARES};
    use super::*;

    fn named(name: &str) -> u8 {
        WARES.iter().position(|w| w.name == name).expect("in the table") as u8
    }

    fn lies_well(b: &Bag) -> bool {
        (0..DOWN).all(|y| (0..ACROSS).all(|x| b.all.iter().filter(|p| p.covers(x, y)).count() <= 1)) && b.all.iter().all(|p| { let [w, h] = p.cells(); p.at[0] + w <= ACROSS && p.at[1] + h <= DOWN })
    }

    #[test]
    fn no_two_things_share_a_cell_and_a_full_bag_takes_nothing() {
        let mut dice = sandbox_world::rng::Rng::new(3);
        for _ in 0..200 {
            let mut b = Bag::default();
            for _ in 0..60 {
                let (ware, before) = (dice.below(WARES.len() as u32) as u8, b.clone());
                let (room, went) = (b.has_room(ware, 0.0), b.takes(ware, true, 0.0));
                assert_eq!(room, went);
                assert!(lies_well(&b) && b.kg() <= MOST_KG && (went || b == before), "{b:?}");
                assert_eq!(b.all.len(), before.all.len() + usize::from(went));
            }
        }
        let (mut b, wire) = (Bag::default(), named("platinum wire"));
        assert_eq!((0..40).filter(|_| b.takes(wire, true, 0.0)).count(), 30, "a cell each");
        assert_eq!((b.free(), b.worth()), (0, 30 * 650));
    }

    #[test]
    fn what_lies_badly_is_put_in_anew() {
        let (drill, wire) = (named("hand drill"), named("platinum wire"));
        // Every other column is taken, so that nowhere two by two are free, though half of it is.
        let mut b = Bag { all: (0..DOWN).flat_map(|y| (0..ACROSS).step_by(2).map(move |x| Put { ware: wire, at: [x + 1, y], turned: false, found: true, left: 100 })).collect() };
        assert!(lies_well(&b) && place(&b.all, drill, true).is_none(), "it lies there as meant: {b:?}");
        let n = b.all.len();
        assert!(b.takes(drill, true, 0.0) && lies_well(&b) && b.all.len() == n + 1);
    }

    #[test]
    fn weight_slows_and_too_much_of_it_stays_where_it_is() {
        assert_eq!((pace(0.0), pace(EASY_KG)), (1.0, 1.0));
        assert!((pace(MOST_KG) - SLOWEST).abs() < 1e-6 && pace((EASY_KG + MOST_KG) / 2.0) < 0.85);
        let (mut b, motor) = (Bag::default(), named("motor"));
        assert!(b.takes(motor, true, 10.0) && b.takes(motor, true, 10.0));
        // Two by three cells are free for a third, but not the back for it.
        assert!(b.free() >= 6 && place(&b.all, motor, true).is_some() && !b.takes(motor, true, 10.0) && !b.has_room(motor, 10.0));
        assert!(b.takes(motor, true, 0.0));
    }

    #[test]
    fn for_something_better_the_poorest_is_left_and_for_nothing_worse() {
        let (scrap, lens, motor, bolts) = (named("scrap steel"), named("lens in its case"), named("motor"), named("tin of bolts"));
        let mut b = Bag::default();
        assert!(b.takes(CARTON, false, 0.0));
        while b.takes(scrap, true, 0.0) {}
        while b.takes(lens, true, 0.0) {}
        assert_eq!(b.free(), 0);
        let out = b.leaves_for(motor, 0.0).expect("scrap goes for a motor");
        assert!(out.iter().all(|n| b.all[*n].ware == scrap) && out.windows(2).all(|w| w[0] > w[1]) && !out.is_empty(), "{out:?} of {b:?}");
        for n in out {
            b.gives(n);
        }
        assert!(b.takes(motor, true, 0.0) && b.count(CARTON) == 1);
        // Bolts are worth less than anything that would have to go.
        while b.takes(lens, true, 0.0) {}
        assert_eq!(b.leaves_for(bolts, 0.0), None);
        assert_eq!(Bag::default().leaves_for(bolts, 0.0), Some(vec![]), "there is room as it is");
        // Neither his rounds nor what he brought along go for anything.
        for (ware, found) in [(CARTON, true), (bolts, false)] {
            let mut b = Bag::default();
            while b.takes(ware, found, 0.0) {}
            assert_eq!(b.leaves_for(lens, 0.0), None);
        }
    }

    #[test]
    fn only_what_was_found_counts() {
        let mut b = Bag::default();
        b.takes(named("tin of bolts"), false, 0.0);
        assert_eq!(b.worth(), 0);
        b.takes(CARTON, true, 0.0);
        b.takes(CARTON, false, 0.0);
        assert_eq!(b.worth(), 30);
        assert!(b.uses_up(CARTON) && b.worth() == 30, "what was brought along goes first");
        assert!(b.uses_up(CARTON) && !b.uses_up(CARTON));
    }
}
