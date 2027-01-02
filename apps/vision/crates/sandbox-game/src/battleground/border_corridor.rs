//! The fifth: a long strip of works, yards and dormitories on both sides of a river, to be crossed from one end to the other.
//! Not laid out yet: until then it is built as Foundry is, and nobody is offered it.

use super::foundry;
use super::maps::About;

pub const ABOUT: About = About { id: "border_corridor", built: false, size_m: foundry::SIZE, open: false, bots: super::raid::BOTS, build: foundry::build };
