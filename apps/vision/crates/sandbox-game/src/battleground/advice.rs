//! Advice for a fight, learned from a teacher that sees the whole island from above.
//!
//! The teacher (examples/battle_teach.rs) stops a fight, copies it, tries every [`Order`] in the copies with other dice
//! each time, and looks how they end. The pupil never gets what the teacher saw: it only learns to foretell, from what
//! it sensed itself, how much better or worse than the rules every order ends. Told what the best order was, it would
//! copy a choice whose reason it cannot see; told what every order is worth, it learns the mean over all that may be so.
//! An order is only given when it is foretold to be clearly better; else the rules go on.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Order {
    /// What the rules say.
    #[default]
    Usual,
    /// Runs to the side of the other, away from him or at him; loads meanwhile, and looks to him at the end.
    Left,
    Right,
    Back,
    On,
    /// Steps aside with the rifle on him, shooting if he is seen.
    StepLeft,
    StepRight,
    /// Looks to him and looks again soon.
    Watch,
    /// Lies down.
    Down,
    /// Throws at the place where he is believed to be, or smoke before its own feet.
    Frag,
    Smoke,
    Stun,
}

impl Order {
    pub const ALL: [Order; 12] = [Order::Usual, Order::Left, Order::Right, Order::Back, Order::On, Order::StepLeft, Order::StepRight, Order::Watch, Order::Down, Order::Frag, Order::Smoke, Order::Stun];
}

pub const FACTS: usize = 39;

/// Two layers: what every order is worth beside the rules, from the facts.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Advice {
    pub mean: Vec<f32>,
    pub spread: Vec<f32>,
    /// Rows of the first and the second layer; the last number of a row is what is added.
    pub first: Vec<Vec<f32>>,
    pub second: Vec<Vec<f32>>,
    /// By how much an order has to be better than the rules.
    pub margin: f32,
}

impl Advice {
    pub fn worth(&self, facts: &[f32; FACTS]) -> Vec<f32> {
        let layer = |rows: &[Vec<f32>], x: &[f32]| -> Vec<f32> { rows.iter().map(|r| r.iter().zip(x).map(|(w, v)| w * v).sum::<f32>() + r[r.len() - 1]).collect() };
        let x: Vec<f32> = facts.iter().zip(&self.mean).zip(&self.spread).map(|((v, m), s)| (v - m) / s).collect();
        let hidden: Vec<f32> = layer(&self.first, &x).into_iter().map(f32::tanh).collect();
        layer(&self.second, &hidden)
    }

    pub fn choose(&self, facts: &[f32; FACTS]) -> Order {
        let worth = self.worth(facts);
        let best = (1..Order::ALL.len()).max_by(|a, b| worth[*a].total_cmp(&worth[*b])).expect("orders");
        if worth[best] - worth[0] > self.margin { Order::ALL[best] } else { Order::Usual }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advice_is_given_only_when_it_is_clearly_better() {
        let mut advice = Advice { mean: vec![0.0; FACTS], spread: vec![1.0; FACTS], first: vec![vec![0.0; FACTS + 1]], second: vec![vec![0.0; 2]; Order::ALL.len()], margin: 0.1 };
        assert_eq!(advice.choose(&[0.3; FACTS]), Order::Usual);
        advice.second[3][1] = 0.05;
        assert_eq!(advice.choose(&[0.3; FACTS]), Order::Usual);
        advice.second[3][1] = 0.2;
        assert_eq!(advice.choose(&[0.3; FACTS]), Order::Back);
    }
}
