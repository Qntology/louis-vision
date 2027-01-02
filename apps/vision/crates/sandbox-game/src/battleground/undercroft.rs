//! The second: a clean, bright station for research, all of it under the ground. Signs on the walls say where one is.
//! Not laid out yet: until then it is built as Foundry is, and nobody is offered it.

use super::foundry;
use super::maps::About;

pub const ABOUT: About = About { id: "undercroft", built: false, size_m: foundry::SIZE, open: false, bots: super::raid::BOTS, build: foundry::build };
