//! The fourth: barracks of several storeys about a yard, with bunkers under them and a dome on the hill.
//! Not laid out yet: until then it is built as Foundry is, and nobody is offered it.

use super::foundry;
use super::maps::About;

pub const ABOUT: About = About { id: "garrison", built: false, size_m: foundry::SIZE, open: false, bots: super::raid::BOTS, build: foundry::build };
