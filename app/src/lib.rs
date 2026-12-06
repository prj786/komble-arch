//! Komble on libewe (`docs/KOMBLE-LIBEWE.md`). The back end is `komble-core`;
//! this crate is the window.
//!
//! - [`app`]: the [`Komble`] app — its [`Message`] tree, `update`, the launch,
//!   the shortcut map, the `--shot=` scenes.
//! - [`model`]: apps, the shared lists, each page's state, search, the
//!   curated list, the demo answers.
//! - [`view`]: the rail, Discover, For you, the app's page, the cards.
//! - [`services`]: the back end's answers and events, app icons, the launch.

pub mod app;
pub mod aur_shots;
pub mod model;
pub mod ops;
/// The ops slice's calls, until the merge (`ops.rs` replaces it).
pub mod ops_shim;
pub mod services;
pub mod view;

pub use app::{Komble, Message};
