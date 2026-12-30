//! Nexus Download Manager çekirdek kütüphanesi.
//!
//! Bu crate arayüzden bağımsızdır: masaüstü uygulaması (Tauri), Native Messaging
//! köprüsü ve testler aynı kodu kullanır.

pub mod brand;
pub mod categories;
pub mod db;
pub mod engine;
pub mod error;
pub mod ipc;
pub mod models;
pub mod secrets;
pub mod seasonal;
pub mod ui_config;
pub mod report;
pub mod settings;
pub mod update;

pub use error::{NexusError, Result};
