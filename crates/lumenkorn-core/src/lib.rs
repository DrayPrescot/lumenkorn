//! Lumenkorn-Kern.
//!
//! Dieses Crate kennt weder Tauri noch eine Oberfläche. Es verwaltet den
//! Katalog (SQLite), scannt Quellordner direkt auf der Platte, bildet
//! Projekte aus beliebig vielen Ordnern und erzeugt Vorschaubilder.
//! Dadurch lässt es sich auf Desktop und Android identisch verwenden und
//! ohne GUI testen.

pub mod archive;
pub mod catalog;
pub mod dedup;
pub mod docstore;
pub mod error;
mod exif_guard;
pub mod exports;
pub mod formats;
pub mod geo;
pub mod geotime;
pub mod housekeeping;
pub mod imagemeta;
pub mod import;
pub mod maskstore;
pub mod metadata;
pub mod model;
pub mod paths;
pub mod people;
pub mod rename;
pub mod scanner;
pub mod stats;
pub mod thumbs;
pub mod timeshift;
pub mod watcher;
pub mod xmp;

pub use catalog::Catalog;
pub use error::{Error, Result};
pub use lumenkorn_develop::{LockExt, RwLockExt};
pub use model::*;
