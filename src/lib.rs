//! Lutra core: everything here is OS independent and unit tested.
/// The product's name, as shown and as its data folder.
pub const APP_NAME: &str = "Lutra";
/// The names before 1.3.0 and before 0.8.0, latest first: their data folders are moved to the
/// new name at start. (This crate keeps the name `lepton`; nobody sees it.)
pub const OLD_APP_NAMES: [&str; 2] = ["Lepton", "AxNox Browser"];

pub mod bookmarks;
pub mod ctxmenu;
pub mod downloads;
pub mod drag;
pub mod duallink;
pub mod engine_pkg;
pub mod extensions;
pub mod gesture;
pub mod history;
pub mod keys;
pub mod layout;
pub mod memory;
pub mod menus;
pub mod omnibox;
pub mod pack;
pub mod palette;
pub mod pointer;
pub mod split;
pub mod store;
pub mod tabs;
pub mod theme;
pub mod tuning;
