//! Rust-Z : clone de CPU-Z en Rust pour Windows.
//!
//! - `hardware` : détection native (CPUID, SMBIOS, registre Windows, Win32) ;
//! - `bench` : benchmark CPU mono-thread et multi-thread avec scores maison ;
//! - `app` : interface graphique egui/eframe ;
//! - `report` : rapport texte / JSON pour la ligne de commande.

#[cfg(not(windows))]
compile_error!("Rust-Z cible Windows (CPUID x86-64, SMBIOS, registre et API Win32).");

pub mod app;
pub mod bench;
pub mod format;
pub mod hardware;
pub mod report;
pub mod theme;

pub const APP_NAME: &str = "Rust-Z";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const APP_TAGLINE: &str = "Informations système & benchmark processeur";
