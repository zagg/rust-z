#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    if let Err(error) = rust_z::app::run() {
        // En mode fenêtre, il n'y a pas de console : on trace l'erreur pour le diagnostic.
        let path = std::env::temp_dir().join("rust-z-error.log");
        let _ = std::fs::write(&path, format!("Erreur au lancement de Rust-Z : {error}\n"));
        std::process::exit(1);
    }
}
