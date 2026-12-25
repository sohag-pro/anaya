mod app;
pub mod backups;
pub mod car;
pub mod config;
mod console;
pub mod deadlines;
pub mod events;
pub mod http;
pub mod internet;
pub mod listeners;
pub mod llm;
pub mod models;
pub mod money;
pub mod notes;
pub mod people;
pub mod pii;
pub mod power;
pub mod push;
pub mod routes;
#[path = "../database/seeders/mod.rs"]
pub mod seeders;
pub mod server;
pub mod settings;
pub mod tasks;
pub mod testing;
pub mod two_factor;
pub mod uptime;

pub use app::{configure, create};
