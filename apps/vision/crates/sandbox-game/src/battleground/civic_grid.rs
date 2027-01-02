//! The sixth: a piece of a town, a wide street between houses of up to five storeys, with cellars and a sewer under them.
//! Not laid out yet: until then it is built as Foundry is, and nobody is offered it.

use super::foundry;
use super::maps::About;

pub const ABOUT: About = About { id: "civic_grid", built: false, size_m: foundry::SIZE, open: false, bots: super::raid::BOTS, build: foundry::build };
