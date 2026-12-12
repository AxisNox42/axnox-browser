//! Lepton core: everything here is OS independent and unit tested.
/// The product's name, as shown and as its data folder.
pub const APP_NAME: &str = "Lepton";
/// The name before 0.8.0: its data folders are moved to the new name at start.
pub const OLD_APP_NAME: &str = "AxNox Browser";

pub mod ctxmenu;
pub mod downloads;
pub mod drag;
pub mod engine_pkg;
pub mod extensions;
pub mod history;
pub mod keys;
pub mod layout;
pub mod menus;
pub mod omnibox;
pub mod pack;
pub mod split;
pub mod store;
pub mod tabs;
pub mod theme;
pub mod tuning;
