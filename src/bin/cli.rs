//! Compagnon en ligne de commande de Rust-Z (console).
//!
//! Utile pour exporter le rapport matériel, lancer le benchmark sans interface
//! ou automatiser une collecte de données.

use rust_z::bench::{self, BenchProgress, BenchStage};
use rust_z::hardware;
use rust_z::report;
use rust_z::{APP_NAME, APP_VERSION};
use std::io::Write;

const HELP: &str = "\
Rust-Z — clone de CPU-Z en Rust (Windows x64)

USAGE :
    rust-z-cli [OPTION]

OPTIONS :
    --dump, -d      Affiche le rapport matériel complet en texte
    --json, -j      Affiche le rapport matériel complet en JSON
    --bench, -b     Lance le benchmark CPU (mono + multi) et l'enregistre
    --gui, -g       Lance l'interface graphique
    --help, -h      Affiche cette aide
    --version, -V   Affiche la version

Sans option, l'aide est affichée. L'application graphique est rust-z.exe.
";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = args.first().map(String::as_str);

    match command {
        None | Some("--help") | Some("-h") => print!("{HELP}"),
        Some("--version") | Some("-V") => println!("{APP_NAME} {APP_VERSION}"),
        Some("--dump") | Some("-d") => {
            let report = hardware::collect();
            print!("{}", report::format_report(&report));
        }
        Some("--json") | Some("-j") => {
            let report = hardware::collect();
            println!("{}", report::to_json(&report));
        }
        Some("--gui") | Some("-g") => {
            if let Err(error) = rust_z::app::run() {
                eprintln!("Impossible de lancer l'interface graphique : {error}");
                std::process::exit(1);
            }
        }
        Some("--bench") | Some("-b") => run_bench_cli(),
        Some(other) => {
            eprintln!("Option inconnue : {other}\n");
            print!("{HELP}");
            std::process::exit(2);
        }
    }
}

fn run_bench_cli() {
    let report = hardware::collect();
    let cpu = &report.cpu;
    let threads = cpu.threads.max(1);

    eprintln!("{APP_NAME} {APP_VERSION} — benchmark de {} ({} threads)", cpu.name, threads);

    let progress = |event: BenchProgress| {
        let stage = match event.stage {
            BenchStage::Calibrating => "Calibration",
            BenchStage::Single => "Mono-thread",
            BenchStage::Multi => "Multi-thread",
            BenchStage::Done => "Terminé",
        };
        let mut stdout = std::io::stdout();
        let _ = write!(
            stdout,
            "\r[{:>5.1} %] {:<12} {:<38}",
            event.fraction * 100.0,
            stage,
            format!("{}/{}", event.test_index + 1, event.test_total),
        );
        let _ = stdout.flush();
    };

    let run = bench::run_benchmark(&cpu.name, threads, &progress);
    println!();
    match bench::record_run(&run) {
        Ok(_) => eprintln!("Résultat enregistré dans {}", bench::history_path().display()),
        Err(error) => eprintln!("Résultat non enregistré ({error})"),
    }
    print!("{}", report::format_bench(&run));
}
