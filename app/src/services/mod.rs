//! What the window needs from outside it: the back end's answers
//! ([`backend`]), its events ([`events`]), app icons ([`icons`]), the launch
//! ([`launch`]) and the start-up marks ([`trace`]).

pub mod aur;
pub mod backend;
pub mod drop;
pub mod events;
pub mod icons;
pub mod launch;
pub mod ops_shim;
pub mod trace;
