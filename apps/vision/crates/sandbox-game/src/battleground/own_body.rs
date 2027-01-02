//! What the player knows of its own body and of what lies at its feet where the whole game is played, from the signs on its screen and nothing else: the seven
//! parts, blood, what is broken, food and drink (raid_signs.rs). It does not know what is in its bag. It presses the key, and if nothing begins there was
//! nothing for it: then it is not tried again before a while, or before it has taken up something new.

use super::raid_signs::{read, BodySigns, Thing};
use super::wares::{of, Sort};
use super::{StepInput, STEPS_PER_S};
use crate::render::GameFrame;

/// So many steps after the key the bar is to be seen, if there is anything for it. It is read from every second or third look.
const BEGINS: u64 = 20;
const AGAIN: u64 = 60 * STEPS_PER_S as u64;
/// Less of a part than that is worth a dressing, and less food or drink than that a meal. What is eaten too early is lost.
const HURT: f32 = 0.6;
const HUNGRY: f32 = 0.3;

#[derive(Clone, Debug, Default)]
pub(super) struct OwnBody {
    on: bool,
    body: Option<BodySigns>,
    thing: Option<Thing>,
    rounds: Option<[u8; 2]>,
    treats: bool,
    /// It stands before something that can be searched; it is searching; the door before it is locked and it has no key.
    may_search: bool,
    searches: bool,
    pub locked_out: bool,
    searched_at: Option<u64>,
    /// When it pressed the key, until something came of it.
    pressed: Option<u64>,
    not_before: u64,
    other_rounds_at: u64,
    /// How often the key did something, for the record.
    pub treated: u32,
}

impl OwnBody {
    pub fn new(whole: bool) -> Self {
        OwnBody { on: whole, ..OwnBody::default() }
    }

    pub fn is_on(&self) -> bool {
        self.on
    }

    pub fn reads(&mut self, frame: &GameFrame, now: u64) {
        if !self.on {
            return;
        }
        let signs = read(frame);
        self.body = signs.body.or(self.body);
        (self.thing, self.rounds, self.treats) = (signs.thing, signs.rounds, signs.treating.is_some());
        (self.may_search, self.searches, self.locked_out) = (signs.can_search, signs.searching.is_some(), signs.locked == Some(false));
        if let Some(at) = self.pressed {
            if self.treats {
                self.pressed = None;
                self.treated += 1;
            } else if now > at + BEGINS {
                (self.pressed, self.not_before) = (None, now + AGAIN);
            }
        }
    }

    /// Whether what lies at its feet is worth its weight. None: there is nothing of the kind, and the rules of before say what to do.
    pub fn wants(&self) -> Option<bool> {
        let thing = self.thing.filter(|_| self.on)?;
        Some(thing.room && matches!(of(thing.ware).sort, Sort::Rounds(_) | Sort::Medical { .. } | Sort::Cure(_) | Sort::Meal { .. } | Sort::Thrown(_)))
    }

    /// Searches what it stands before. Two seconds without the bar, and it is done or it was never begun.
    pub fn looks_into_it(&mut self, now: u64) -> Option<Vec<StepInput>> {
        if !self.on {
            return None;
        }
        if self.searches {
            return Some(vec![StepInput::wait(10)]);
        }
        if self.may_search && self.searched_at.is_none_or(|at| now > at + 2 * u64::from(STEPS_PER_S)) {
            self.searched_at = Some(now);
            return Some(vec![StepInput::hold(&["f"], 1), StepInput::wait(6)]);
        }
        None
    }

    /// It takes something up that may be just what was missing.
    pub fn takes(&mut self, now: u64) {
        self.not_before = self.not_before.min(now);
    }

    /// Blood that runs fast does not wait for a quiet place.
    pub fn is_urgent(&self) -> bool {
        self.on && self.body.is_some_and(|b| b.parts.iter().any(|p| p.bleeds == 2))
    }

    fn lacks(&self) -> bool {
        self.body.is_some_and(|b| b.parts.iter().any(|p| p.bleeds > 0 || p.broken || p.left < HURT) || b.hurts && !b.stilled || b.meters.iter().any(|m| *m < HUNGRY))
    }

    /// With nobody about: dresses itself, eats, or brings another kind of rounds to hand when those for the gun are gone.
    pub fn sees_to_itself(&mut self, now: u64, spare: Option<u32>) -> Option<Vec<StepInput>> {
        if !self.on {
            return None;
        }
        // A step would break it off.
        if self.treats || self.pressed.is_some() {
            return Some(vec![StepInput::wait(8)]);
        }
        if self.lacks() && now >= self.not_before {
            self.pressed = Some(now);
            return Some(vec![StepInput::hold(&["7"], 1), StepInput::wait(6)]);
        }
        if spare == Some(0) && self.rounds.is_some() && now >= self.other_rounds_at {
            self.other_rounds_at = now + 10 * u64::from(STEPS_PER_S);
            return Some(vec![StepInput::hold(&["b"], 1), StepInput::wait(2)]);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::super::raid::tests::on_the_island;
    use super::super::senses::Numb;
    use super::super::survivor::{play_on, Survivor, Told};
    use super::super::wares;
    use super::*;

    /// On a bare field, told of whom and what is there as in every drill: its body it reads from the screen.
    fn lives(steps: u64, prepares: impl Fn(&mut super::super::Battle)) -> (super::super::Battle, Survivor) {
        let mut b = on_the_island(1);
        b.clear_field();
        b.loot.clear();
        b.stand(0, (200.0, 200.0), 0);
        b.fighters[1].alive = false;
        prepares(&mut b);
        let mut player = Survivor::of(&b.config);
        let until = b.step + steps;
        play_on(&mut b, &mut player, &mut Numb, until, Told { people: true, things: true, ways: true, sounds: true }, false).unwrap();
        (b, player)
    }

    #[test]
    fn it_stops_its_blood_with_what_it_has_and_does_not_stand_there_if_it_has_nothing() {
        let bleeds = |b: &mut super::super::Battle| b.raid.as_mut().unwrap().bodies[0].limbs[2].bleeds = 1;
        let (b, _) = lives(600, |b| { bleeds(b); b.raid.as_mut().unwrap().bag.takes(wares::DRESSING, true, 0.0); });
        let r = b.raid.as_ref().unwrap();
        assert!(r.bodies[0].limbs[2].bleeds == 0 && r.treated >= 1, "{:?}, treated {}", r.bodies[0].limbs[2], r.treated);
        let (b, player) = lives(600, bleeds);
        assert!(b.raid.as_ref().unwrap().treated == 0 && player.went().iter().any(|w| *w != 0.0), "it goes on with its life");
    }

    #[test]
    fn hungry_it_eats_what_it_finds() {
        let meal = wares::WARES.iter().position(|w| matches!(w.sort, Sort::Meal { food, .. } if food > 0)).unwrap() as u8;
        let (b, _) = lives(900, |b| {
            let r = b.raid.as_mut().unwrap();
            r.lying.clear();
            r.bodies[0].meters = [20.0, 60.0];
            r.lying.push(super::super::raid::Lies { ware: meal, at: [200.0, b.land.height(200.0, 206.0), 206.0], found: true, left: wares::whole(meal), taken: false });
        });
        let r = b.raid.as_ref().unwrap();
        assert!(r.lying[0].taken && r.treated == 1 && r.bodies[0].meters[0] > 20.5, "taken {}, treated {}, food {:.1}", r.lying[0].taken, r.treated, r.bodies[0].meters[0]);
    }
}
