//! The third: a house of shops in the middle of its car parks, with two open floors over a garage.
//! Not laid out yet: until then it is built as Foundry is, and nobody is offered it.

use super::foundry;
use super::maps::About;

pub const ABOUT: About = About { id: "galleria", built: false, size_m: foundry::SIZE, open: false, bots: super::raid::BOTS, build: foundry::build };
