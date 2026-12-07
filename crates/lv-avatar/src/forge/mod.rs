//! Procedural character, comic prop, accessory, and Keith Haring Rule 6 stage dancer generators.

pub mod haring;
pub mod zena_robot;

pub use haring::{build_haring_avatar_mesh, HaringAvatarConfig};
pub use zena_robot::{
    arrow_polygon, cylinder, emote_prop, extrude, heart_polygon, lathe, offset_polygon, part_mesh,
    robot_face, robot_zena, robot_zena_articulated, rounded_box, rounded_polygon, sparkle_polygon,
    sphere, star_polygon, torus_segment, tube, tube_var, Geo, ROBOT_MORPHS, ZENA_PURPLE,
    ZENA_VIOLET,
};
