//! Interface graphique de Rust-Z (egui / eframe).
//!
//! Sept onglets à la manière de CPU-Z : UC, Carte mère, Mémoire, SPD,
//! Graphismes, Bench et À propos. Le rendu s'appuie sur le thème de
//! [`crate::theme`] et sur les données réelles de [`crate::hardware`].

use crate::bench::{self, format_metric, BenchProgress, BenchRun, BenchStage};
use crate::format;
use crate::hardware::model::{CacheInfo, HardwareReport, LiveClock, MemoryModule};
use crate::hardware;
use crate::report;
use crate::theme::{self, ButtonKind, Tone};
use crate::{APP_NAME, APP_TAGLINE, APP_VERSION};
use eframe::egui::{
    self, Align, Align2, Color32, ComboBox, CornerRadius, FontFamily, FontId, Frame, Label, Layout,
    Margin, Panel, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui,
};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

/// Ouvre la fenêtre principale et lance la boucle egui.
pub fn run() -> eframe::Result {
    let report = hardware::collect();
    let icon = theme::app_icon();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(format!("{APP_NAME} {APP_VERSION}"))
            .with_inner_size([1060.0, 800.0])
            .with_min_inner_size([860.0, 640.0])
            .with_icon(icon),
        ..Default::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |cc| {
            theme::install(&cc.egui_ctx);
            Ok(Box::new(RustZApp::new(report)))
        }),
    )
}

// ---------------------------------------------------------------------------
// Onglets
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    Cpu,
    Mainboard,
    Memory,
    Spd,
    Graphics,
    Bench,
    About,
}

impl Tab {
    const ALL: [Tab; 7] = [
        Tab::Cpu,
        Tab::Mainboard,
        Tab::Memory,
        Tab::Spd,
        Tab::Graphics,
        Tab::Bench,
        Tab::About,
    ];

    fn label(self) -> &'static str {
        match self {
            Tab::Cpu => "UC",
            Tab::Mainboard => "Carte mère",
            Tab::Memory => "Mémoire",
            Tab::Spd => "SPD",
            Tab::Graphics => "Graphismes",
            Tab::Bench => "Bench",
            Tab::About => "À propos",
        }
    }
}

// ---------------------------------------------------------------------------
// Benchmark en arrière-plan
// ---------------------------------------------------------------------------

enum BenchMessage {
    Progress(BenchProgress),
    Finished(BenchRun),
}

enum BenchState {
    Idle,
    Running {
        rx: Receiver<BenchMessage>,
        progress: BenchProgress,
        started: Instant,
    },
    Done {
        run: BenchRun,
        saved: Result<(), String>,
    },
}

enum PollOutcome {
    IdleOrRunning,
    StillRunning,
    Finished(BenchRun),
    Crashed,
}

struct Toast {
    text: String,
    at: Instant,
}

impl Toast {
    fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            at: Instant::now(),
        }
    }
}

// ---------------------------------------------------------------------------
// Application
// ---------------------------------------------------------------------------

pub struct RustZApp {
    report: HardwareReport,
    tab: Tab,
    clock: Option<LiveClock>,
    last_clock_update: Instant,
    spd_selected: usize,
    gpu_selected: usize,
    bench: BenchState,
    bench_history: Vec<BenchRun>,
    toast: Option<Toast>,
}

impl RustZApp {
    fn new(report: HardwareReport) -> Self {
        let clock = hardware::live_clock(&report.cpu);
        let bench_history = bench::load_history();
        let spd_selected = report.slots.iter().position(|s| s.populated).unwrap_or(0);
        let gpu_selected = report.gpus.iter().position(|g| g.is_active).unwrap_or(0);
        Self {
            report,
            tab: Tab::Cpu,
            clock,
            last_clock_update: Instant::now(),
            spd_selected,
            gpu_selected,
            bench: BenchState::Idle,
            bench_history,
            toast: None,
        }
    }

    fn refresh(&mut self) {
        self.report = hardware::collect();
        self.clock = hardware::live_clock(&self.report.cpu);
        self.last_clock_update = Instant::now();
        if self.gpu_selected >= self.report.gpus.len() {
            self.gpu_selected = self.report.gpus.iter().position(|g| g.is_active).unwrap_or(0);
        }
        if self.spd_selected >= self.report.slots.len() {
            self.spd_selected = self.report.slots.iter().position(|s| s.populated).unwrap_or(0);
        }
        self.toast = Some(Toast::new("Informations matérielles actualisées"));
    }

    fn start_bench(&mut self) {
        if matches!(self.bench, BenchState::Running { .. }) {
            return;
        }
        let cpu_name = self.report.cpu.name.clone();
        let threads = self.report.cpu.threads.max(1);
        let (tx, rx) = channel::<BenchMessage>();
        let progress_tx: Sender<BenchMessage> = tx.clone();
        let progress = move |p: BenchProgress| {
            let _ = progress_tx.send(BenchMessage::Progress(p));
            // Réveille l'interface au cas où elle serait en veille de repaint.
        };
        std::thread::spawn(move || {
            let run = bench::run_benchmark(&cpu_name, threads, &progress);
            let _ = tx.send(BenchMessage::Finished(run));
        });
        self.bench = BenchState::Running {
            rx,
            progress: BenchProgress {
                stage: BenchStage::Calibrating,
                test_name: "Préparation".to_string(),
                test_index: 0,
                test_total: 0,
                fraction: 0.0,
            },
            started: Instant::now(),
        };
    }

    /// Lit la progression du benchmark et applique le résultat une fois terminé.
    fn poll_bench(&mut self, ctx: &egui::Context) -> Duration {
        let mut repaint = Duration::from_millis(500);
        let outcome = if let BenchState::Running { rx, progress, .. } = &mut self.bench {
            let mut finished: Option<BenchRun> = None;
            let mut disconnected = false;
            loop {
                match rx.try_recv() {
                    Ok(BenchMessage::Progress(p)) => *progress = p,
                    Ok(BenchMessage::Finished(run)) => {
                        finished = Some(run);
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
            if let Some(run) = finished {
                PollOutcome::Finished(run)
            } else if disconnected {
                PollOutcome::Crashed
            } else {
                PollOutcome::StillRunning
            }
        } else {
            PollOutcome::IdleOrRunning
        };

        match outcome {
            PollOutcome::Finished(run) => {
                let saved = match bench::record_run(&run) {
                    Ok(runs) => {
                        self.bench_history = runs;
                        Ok(())
                    }
                    Err(error) => {
                        self.bench_history.push(run.clone());
                        if self.bench_history.len() > 25 {
                            let excess = self.bench_history.len() - 25;
                            self.bench_history.drain(0..excess);
                        }
                        Err(error.to_string())
                    }
                };
                self.toast = Some(Toast::new(match &saved {
                    Ok(()) => "Benchmark terminé : résultat enregistré dans l'historique".to_string(),
                    Err(error) => format!("Benchmark terminé, mais historique non enregistré ({error})"),
                }));
                self.bench = BenchState::Done { run, saved };
                repaint = Duration::from_millis(250);
            }
            PollOutcome::Crashed => {
                self.bench = BenchState::Idle;
                self.toast = Some(Toast::new(
                    "Le benchmark s'est arrêté de façon inattendue ; aucun résultat n'a été enregistré",
                ));
            }
            PollOutcome::StillRunning => {
                repaint = Duration::from_millis(40);
            }
            PollOutcome::IdleOrRunning => {}
        }
        ctx.request_repaint_after(repaint);
        repaint
    }

    fn tick(&mut self, ctx: &egui::Context) {
        if self.last_clock_update.elapsed() >= Duration::from_millis(500) {
            self.clock = hardware::live_clock(&self.report.cpu);
            self.last_clock_update = Instant::now();
        }
        let _ = self.poll_bench(ctx);
        if let Some(toast) = &self.toast {
            if toast.at.elapsed() > Duration::from_secs(4) {
                self.toast = None;
            }
        }
    }

    // -----------------------------------------------------------------------
    // Bandeau d'en-tête
    // -----------------------------------------------------------------------

    fn header(&mut self, ui: &mut Ui) {
        let width = ui.available_width();
        let height = 94.0;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
        let painter = ui.painter_at(rect);

        // Fond dégradé et cercles décoratifs très discrets.
        theme::gradient_rect_vertical(&painter, rect, theme::HEADER_TOP, theme::HEADER_BOTTOM);
        painter.circle_filled(
            egui::pos2(rect.right() - 130.0, rect.top() - 40.0),
            150.0,
            Color32::from_rgba_unmultiplied(255, 255, 255, 6),
        );
        painter.circle_filled(
            egui::pos2(rect.left() + rect.width() * 0.56, rect.bottom() + 60.0),
            130.0,
            Color32::from_rgba_unmultiplied(255, 255, 255, 4),
        );
        // Liseré inférieur dégradé bleu → turquoise.
        let strip = Rect::from_min_max(
            egui::pos2(rect.left(), rect.bottom() - 3.0),
            rect.max,
        );
        theme::gradient_rect(
            &painter,
            strip,
            Color32::from_rgb(0x3B, 0x8B, 0xFF),
            Color32::from_rgb(0x22, 0xB8, 0xCF),
        );

        // Logo « RZ ».
        let logo = Rect::from_min_size(
            egui::pos2(rect.left() + 22.0, rect.center().y - 27.0),
            egui::vec2(54.0, 54.0),
        );
        painter.rect_filled(
            logo.translate(egui::vec2(0.0, 3.0)),
            CornerRadius::same(15),
            Color32::from_rgba_unmultiplied(0, 8, 24, 90),
        );
        painter.rect_filled(logo, CornerRadius::same(15), Color32::from_rgb(0x2E, 0x7B, 0xF0));
        let gloss = Rect::from_min_max(logo.min, egui::pos2(logo.right(), logo.center().y));
        painter.rect_filled(
            gloss,
            CornerRadius {
                nw: 15,
                ne: 15,
                sw: 0,
                se: 0,
            },
            Color32::from_rgba_unmultiplied(255, 255, 255, 18),
        );
        painter.rect_stroke(
            logo,
            CornerRadius::same(15),
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 70)),
            StrokeKind::Inside,
        );
        painter.text(
            logo.center() + egui::vec2(0.0, 1.0),
            Align2::CENTER_CENTER,
            "RZ",
            FontId::new(23.0, theme::bold_family()),
            Color32::WHITE,
        );

        // Titre + pastille de version.
        let tx = logo.right() + 16.0;
        let title_font = FontId::new(25.0, theme::bold_family());
        let title_galley = painter.layout_no_wrap("Rust-Z".to_owned(), title_font, Color32::WHITE);
        let title_size = title_galley.size();
        let title_pos = egui::pos2(tx, rect.top() + 11.0);
        painter.galley(title_pos, title_galley, Color32::WHITE);

        let version_font = FontId::new(10.0, theme::bold_family());
        let version_color = Color32::from_rgb(0xD5, 0xE3, 0xFF);
        let version_galley =
            painter.layout_no_wrap(APP_VERSION.to_owned(), version_font, version_color);
        let version_size = version_galley.size();
        let pill_size = egui::vec2(version_size.x + 16.0, 19.0);
        let pill_center = egui::pos2(
            title_pos.x + title_size.x + 10.0 + pill_size.x / 2.0,
            title_pos.y + title_size.y / 2.0,
        );
        let pill_rect = Rect::from_center_size(pill_center, pill_size);
        painter.rect_filled(
            pill_rect,
            CornerRadius::same(9),
            Color32::from_rgba_unmultiplied(255, 255, 255, 24),
        );
        painter.rect_stroke(
            pill_rect,
            CornerRadius::same(9),
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 40)),
            StrokeKind::Inside,
        );
        painter.galley(
            egui::pos2(
                pill_center.x - version_size.x / 2.0,
                pill_center.y - version_size.y / 2.0,
            ),
            version_galley,
            version_color,
        );

        // Accroche + résumé matériel.
        let tag_font = FontId::new(11.0, FontFamily::Proportional);
        let tag_y = title_pos.y + title_size.y - 1.0;
        painter.text(
            egui::pos2(tx, tag_y),
            Align2::LEFT_TOP,
            APP_TAGLINE,
            tag_font,
            theme::HEADER_MUTED,
        );

        let right_block_w = 195.0;
        let summary_max = (rect.right() - 24.0 - right_block_w) - tx;
        if summary_max > 80.0 {
            let summary = header_summary(&self.report);
            let sum_font = FontId::new(11.5, theme::bold_family());
            let fitted = theme::fit_text(&painter, &summary, sum_font.clone(), summary_max);
            painter.text(
                egui::pos2(tx, tag_y + 18.0),
                Align2::LEFT_TOP,
                fitted,
                sum_font,
                Color32::from_rgb(0xD9, 0xE6, 0xFA),
            );
        }

        // Bloc de droite : fréquence courante.
        let rx = rect.right() - 24.0;
        painter.text(
            egui::pos2(rx, rect.top() + 20.0),
            Align2::RIGHT_CENTER,
            "FRÉQUENCE COURANTE",
            FontId::new(9.0, theme::bold_family()),
            Color32::from_rgba_unmultiplied(255, 255, 255, 155),
        );
        match &self.clock {
            Some(clock) => {
                painter.text(
                    egui::pos2(rx, rect.top() + 46.0),
                    Align2::RIGHT_CENTER,
                    format::mhz_plain(clock.current_mhz),
                    FontId::new(23.0, theme::bold_family()),
                    Color32::WHITE,
                );
                let detail = format!(
                    "× {}  ·  bus {}",
                    decimal(clock.multiplier, 1),
                    format::mhz_plain(self.report.cpu.bus_mhz)
                );
                painter.text(
                    egui::pos2(rx, rect.top() + 70.0),
                    Align2::RIGHT_CENTER,
                    detail,
                    FontId::new(10.5, FontFamily::Proportional),
                    theme::HEADER_MUTED,
                );
            }
            None => {
                painter.text(
                    egui::pos2(rx, rect.top() + 47.0),
                    Align2::RIGHT_CENTER,
                    "—",
                    FontId::new(23.0, theme::bold_family()),
                    Color32::WHITE,
                );
            }
        }
    }

    // -----------------------------------------------------------------------
    // Barre d'onglets et barre d'état
    // -----------------------------------------------------------------------

    fn tab_bar(&mut self, ui: &mut Ui) {
        let mut picked: Option<Tab> = None;
        let mut refresh = false;
        let response = ui.horizontal(|ui| {
            ui.add_space(12.0);
            ui.spacing_mut().item_spacing.x = 2.0;
            for tab in Tab::ALL {
                if theme::tab(ui, tab.label(), self.tab == tab).clicked() {
                    picked = Some(tab);
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(12.0);
                let resp = theme::button(ui, "Actualiser", ButtonKind::Ghost);
                if resp.on_hover_text("Relire toutes les sources matérielles").clicked() {
                    refresh = true;
                }
            });
        });
        ui.painter().hline(
            response.response.rect.x_range(),
            response.response.rect.bottom(),
            Stroke::new(1.0, theme::BORDER),
        );
        if let Some(tab) = picked {
            self.tab = tab;
        }
        if refresh {
            self.refresh();
        }
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        Frame::new()
            .fill(theme::SURFACE)
            .inner_margin(Margin {
                left: 18,
                right: 18,
                top: 7,
                bottom: 7,
            })
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                let top = ui.max_rect().top();
                let range = ui.max_rect().x_range();
                ui.painter()
                    .hline(range, top - 7.0, Stroke::new(1.0, theme::BORDER));
                ui.horizontal(|ui| {
                    let warnings = self.report.warnings.len();
                    let (dot, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), Sense::hover());
                    ui.painter().circle_filled(
                        dot.center(),
                        3.5,
                        if warnings == 0 { theme::GOOD } else { theme::WARN },
                    );
                    let text = if warnings == 0 {
                        "Détection native — CPUID · SMBIOS · registre Windows · API Win32".to_string()
                    } else {
                        format!(
                            "Détection native — {warnings} avertissement{} (onglet À propos)",
                            if warnings > 1 { "s" } else { "" }
                        )
                    };
                    ui.add(Label::new(theme::regular(text, 10.5, theme::TEXT_MUTED)).selectable(false));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add(
                            Label::new(theme::regular(
                                format!("{APP_NAME} {APP_VERSION}"),
                                10.5,
                                theme::TEXT_FAINT,
                            ))
                            .selectable(false),
                        );
                    });
                });
            });
    }

    fn toast_area(&self, ctx: &egui::Context) {
        let Some(toast) = &self.toast else {
            return;
        };
        egui::Area::new(egui::Id::unique("rz_toast_rustz"))
            .order(egui::Order::Foreground)
            .interactable(false)
            .anchor(Align2::RIGHT_BOTTOM, egui::vec2(-18.0, -46.0))
            .show(ctx, |ui| {
                Frame::new()
                    .fill(theme::NAVY)
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(14, 9))
                    .shadow(egui::Shadow {
                        offset: [0, 5],
                        blur: 16,
                        spread: 0,
                        color: Color32::from_rgba_unmultiplied(8, 15, 30, 70),
                    })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (dot, _) =
                                ui.allocate_exact_size(egui::vec2(8.0, 8.0), Sense::hover());
                            ui.painter().circle_filled(dot.center(), 3.5, Color32::from_rgb(0x4A, 0xDE, 0x80));
                            ui.add(
                                Label::new(theme::bold(toast.text.clone(), 11.5, Color32::WHITE))
                                    .selectable(false),
                            );
                        });
                    });
            });
    }

    // -----------------------------------------------------------------------
    // Contenu des onglets
    // -----------------------------------------------------------------------

    fn content(&mut self, ui: &mut Ui) {
        match self.tab {
            Tab::Cpu => self.cpu_tab(ui),
            Tab::Mainboard => self.mainboard_tab(ui),
            Tab::Memory => self.memory_tab(ui),
            Tab::Spd => self.spd_tab(ui),
            Tab::Graphics => self.graphics_tab(ui),
            Tab::Bench => self.bench_tab(ui),
            Tab::About => self.about_tab(ui),
        }
    }

    fn cpu_tab(&mut self, ui: &mut Ui) {
        let report = &self.report;
        let cpu = &report.cpu;
        let clock = self.clock.clone();

        theme::two_columns(
            ui,
            |ui| {
                // ----- Processeur -----
                theme::card(ui, "Processeur", Some("CPUID"), |ui| {
                    ui.add(Label::new(theme::bold(cpu.name.clone(), 19.0, theme::NAVY)).wrap());
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                        if !cpu.code_name.is_empty() {
                            theme::badge(ui, &cpu.code_name, theme::ACCENT_DARK, theme::ACCENT_TINT);
                        }
                        if cpu.cores > 0 {
                            theme::badge(
                                ui,
                                &format!("{} cœurs · {} threads", cpu.cores, cpu.threads),
                                theme::GOOD_DARK,
                                theme::GOOD_TINT,
                            );
                        }
                        if let Some(socket) = cpu.socket.as_deref().filter(|s| !s.is_empty()) {
                            theme::badge(ui, socket, theme::NAVY, theme::BG_SOFT);
                        }
                        if let Some(tdp) = cpu.tdp_w {
                            theme::badge(ui, &format!("{tdp} W (indicatif)"), theme::NAVY, theme::BG_SOFT);
                        }
                        if let Some(tech) = cpu.technology.as_deref().filter(|s| !s.is_empty()) {
                            theme::badge(
                                ui,
                                &format!("{tech} (indicatif)"),
                                theme::NAVY,
                                theme::BG_SOFT,
                            );
                        }
                    });
                    theme::divider(ui);
                    let fields: Vec<(&str, String)> = vec![
                        (
                            "Famille / Modèle / Stepping",
                            format!(
                                "{} / {} (0x{:X}) / {}",
                                cpu.family, cpu.model, cpu.model, cpu.stepping
                            ),
                        ),
                        ("Spécification", cpu.name.clone()),
                        (
                            "Fabricant",
                            if cpu.vendor.trim().is_empty() {
                                "Non détecté".to_string()
                            } else {
                                cpu.vendor.clone()
                            },
                        ),
                        (
                            "Nom de code",
                            if cpu.code_name.trim().is_empty() {
                                "Non détecté".to_string()
                            } else {
                                cpu.code_name.clone()
                            },
                        ),
                        ("Socket / package", opt_text(&cpu.socket)),
                        ("Microarchitecture", opt_text(&cpu.microarchitecture)),
                        (
                            "TDP (indicatif)",
                            cpu.tdp_w
                                .map(|w| format!("{w} W"))
                                .unwrap_or_else(|| "Non estimé".to_string()),
                        ),
                        ("Technologie (indicative)", opt_text(&cpu.technology)),
                        (
                            "Famille étendue / modèle étendu",
                            format!("0x{:X} / 0x{:X}", cpu.ext_family, cpu.ext_model),
                        ),
                        (
                            "Feuilles CPUID",
                            format!(
                                "max. 0x{:X} · étendue 0x{:X}",
                                cpu.max_leaf, cpu.max_extended_leaf
                            ),
                        ),
                    ];
                    theme::field_grid(ui, &fields);
                    ui.add_space(2.0);
                    theme::note(ui, "Le TDP et la technologie de gravure sont indicatifs : ils sont déduits du nom de code et du modèle commercial, et non lus sur le silicium.");
                });

                // ----- Jeu d'instructions -----
                ui.add_space(8.0);
                theme::card(ui, "Jeu d'instructions", Some("détecté par CPUID"), |ui| {
                    ui.add(
                        Label::new(theme::bold("INSTRUCTIONS", 10.0, theme::TEXT_MUTED))
                            .selectable(false),
                    );
                    ui.add_space(4.0);
                    theme::chips(
                        ui,
                        &cpu.instructions,
                        theme::ACCENT_DARK,
                        theme::ACCENT_TINT,
                    );
                    ui.add_space(12.0);
                    ui.add(
                        Label::new(theme::bold("EXTENSIONS", 10.0, theme::TEXT_MUTED))
                            .selectable(false),
                    );
                    ui.add_space(4.0);
                    theme::chips(ui, &cpu.extensions, theme::NAVY, theme::BG_SOFT);
                    ui.add_space(8.0);
                    theme::note(ui, "Drapeaux lus dans CPUID (feuilles 1, 7 et 0x80000001) ; les noms sont regroupés par familles.");
                });
            },
            |ui| {
                // ----- Horloge en direct -----
                theme::card(
                    ui,
                    "Horloge en direct",
                    Some("rafraîchie toutes les 0,5 s"),
                    |ui| {
                        if let Some(clock) = &clock {
                            ui.add(
                                Label::new(theme::bold(
                                    "FRÉQUENCE COURANTE",
                                    10.0,
                                    theme::TEXT_MUTED,
                                ))
                                .selectable(false),
                            );
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                ui.label(theme::bold(
                                    format::mhz_plain(clock.current_mhz),
                                    30.0,
                                    theme::ACCENT,
                                ));
                                ui.label(theme::bold(
                                    format!("× {}", decimal(clock.multiplier, 1)),
                                    15.0,
                                    theme::TEXT_MUTED,
                                ));
                            });
                            let ceiling = clock
                                .max_mhz
                                .max(clock.limit_mhz)
                                .max(cpu.max_mhz)
                                .max(cpu.base_mhz)
                                .max(clock.current_mhz)
                                .max(1.0);
                            let fraction = (clock.current_mhz / ceiling).clamp(0.0, 1.0) as f32;
                            theme::progress_bar(ui, fraction, 8.0, theme::ACCENT, theme::BG_SOFT);
                            ui.add_space(2.0);
                            ui.horizontal(|ui| {
                                ui.add(
                                    Label::new(theme::regular(
                                        format!("Base {}", format::mhz(cpu.base_mhz)),
                                        10.0,
                                        theme::TEXT_MUTED,
                                    ))
                                    .selectable(false),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.add(
                                        Label::new(theme::regular(
                                            format!(
                                                "Échelle max. {}",
                                                format::mhz_plain(ceiling)
                                            ),
                                            10.0,
                                            theme::TEXT_MUTED,
                                        ))
                                        .selectable(false),
                                    );
                                });
                            });
                            theme::divider(ui);
                            let observed = if clock.min_mhz > 0.0
                                && (clock.max_mhz - clock.min_mhz) >= 100.0
                            {
                                format!(
                                    "{} – {}",
                                    format::mhz_plain(clock.min_mhz),
                                    format::mhz_plain(clock.max_mhz)
                                )
                            } else {
                                "Uniforme".to_string()
                            };
                            let fields: Vec<(&str, String)> = vec![
                                ("Fréquence de base", format::mhz(cpu.base_mhz)),
                                (
                                    "Turbo maximum",
                                    if cpu.max_mhz > 0.0 {
                                        format::mhz(cpu.max_mhz)
                                    } else {
                                        "Non détecté".to_string()
                                    },
                                ),
                                (
                                    "Multiplicateur",
                                    format!("× {}", decimal(clock.multiplier, 1)),
                                ),
                                ("Bus", format::mhz_plain(cpu.bus_mhz)),
                                (
                                    "Plafond observé",
                                    if clock.limit_mhz > 0.0 {
                                        format::mhz_plain(clock.limit_mhz)
                                    } else {
                                        "Non détecté".to_string()
                                    },
                                ),
                                ("Plage entre cœurs", observed),
                            ];
                            theme::field_grid(ui, &fields);
                            theme::note(ui, "Lecture via CallNtPowerInformation (limiteur de puissance Windows). Le plafond dépend de la charge, de la température et du refroidissement.");
                        } else {
                            ui.add(
                                Label::new(theme::regular(
                                    "Fréquence courante indisponible sur ce système.",
                                    12.5,
                                    theme::TEXT_MUTED,
                                ))
                                .wrap(),
                            );
                            ui.add_space(8.0);
                            let fields: Vec<(&str, String)> = vec![
                                ("Fréquence de base", format::mhz(cpu.base_mhz)),
                                (
                                    "Turbo maximum",
                                    if cpu.max_mhz > 0.0 {
                                        format::mhz(cpu.max_mhz)
                                    } else {
                                        "Non détecté".to_string()
                                    },
                                ),
                                (
                                    "Multiplicateur",
                                    format!("× {}", decimal(cpu.multiplier, 1)),
                                ),
                                ("Bus", format::mhz_plain(cpu.bus_mhz)),
                            ];
                            theme::field_grid(ui, &fields);
                        }
                    },
                );

                // ----- Caches -----
                ui.add_space(8.0);
                theme::card(ui, "Caches", Some("CPUID · feuilles 4 / 0x8000001D"), |ui| {
                    cache_row(ui, "L1d", "L1 données", &cpu.l1_data);
                    ui.add_space(8.0);
                    cache_row(ui, "L1i", "L1 instructions", &cpu.l1_instruction);
                    ui.add_space(8.0);
                    cache_row(ui, "L2", "Cache L2", &cpu.l2);
                    ui.add_space(8.0);
                    cache_row(ui, "L3", "Cache L3", &cpu.l3);
                    ui.add_space(6.0);
                    theme::note(ui, "Tailles cumulées : L1 et L2 par cœur physique, L3 par domaine de partage (socket ou CCX/CCD).");
                });
            },
        );
    }

    fn mainboard_tab(&mut self, ui: &mut Ui) {
        let report = &self.report;
        let board = &report.board;
        let system = &report.system;
        let bios = &report.bios;
        let chipset = &report.chipset;
        let os = &report.os;
        let pc_name = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Inconnu".to_string());

        theme::two_columns(
            ui,
            |ui| {
                // ----- Carte mère -----
                theme::card(ui, "Carte mère", Some("SMBIOS · type 2"), |ui| {
                    ui.add(
                        Label::new(theme::regular(
                            opt_or(&board.manufacturer, "Fabricant non renseigné"),
                            11.5,
                            theme::TEXT_MUTED,
                        ))
                        .selectable(false),
                    );
                    ui.add_space(2.0);
                    ui.add(
                        Label::new(theme::bold(
                            opt_or(&board.product, "Modèle non renseigné"),
                            20.0,
                            theme::NAVY,
                        ))
                        .wrap(),
                    );
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                        if let Some(chip) = chipset.chipset.as_deref() {
                            theme::badge(ui, chip, theme::ACCENT_DARK, theme::ACCENT_TINT);
                        }
                        if let Some(ver) = board.version.as_deref().filter(|s| !s.is_empty()) {
                            theme::badge(ui, ver, theme::NAVY, theme::BG_SOFT);
                        }
                        if let Some(socket) = report.cpu.socket.as_deref().filter(|s| !s.is_empty())
                        {
                            theme::badge(ui, &format!("Socket {socket}"), theme::NAVY, theme::BG_SOFT);
                        }
                    });
                    theme::divider(ui);
                    let fields: Vec<(&str, String)> = vec![
                        ("Fabricant", opt_or(&board.manufacturer, "Non renseigné")),
                        ("Modèle", opt_or(&board.product, "Non renseigné")),
                        ("Révision", opt_or(&board.version, "Non renseignée")),
                        ("Chipset", opt_text(&chipset.chipset)),
                        ("Southbridge / PCH", opt_text(&chipset.southbridge)),
                        ("Contrôleur LPC / eSPI", opt_text(&chipset.lpc_device)),
                        ("Socket", opt_text(&report.cpu.socket)),
                        ("Numéro de série", opt_or(&board.serial, "Non renseigné")),
                    ];
                    theme::field_grid(ui, &fields);
                    if let Some(source) = chipset.ids_source.as_deref() {
                        theme::note(ui, &format!("Méthode d'identification du chipset : {source}."));
                    }
                });

                // ----- Système & Windows -----
                ui.add_space(8.0);
                theme::card(ui, "Système & Windows", Some("SMBIOS · registre"), |ui| {
                    let system_missing = system.manufacturer.is_none()
                        && system.product.is_none()
                        && system.version.is_none();
                    if system_missing {
                        theme::callout(
                            ui,
                            Tone::Muted,
                            "Informations système non renseignées",
                            "Le firmware n'a pas fourni de champs exploitables (SMBIOS type 1 absent ou valeurs génériques). Les informations Windows restent disponibles ci-dessous.",
                        );
                        ui.add_space(10.0);
                    }
                    let mut fields: Vec<(&str, String)> = Vec::new();
                    if !system_missing {
                        fields.push(("Fabricant", opt_or(&system.manufacturer, "Non renseigné")));
                        fields.push(("Produit", opt_or(&system.product, "Non renseigné")));
                        fields.push(("Version", opt_or(&system.version, "Non renseignée")));
                    }
                    fields.push((
                        "Système d'exploitation",
                        format!("{} {}", os.name, os.version),
                    ));
                    fields.push(("Architecture", os.architecture.clone()));
                    fields.push(("Nom de l'appareil", pc_name.clone()));
                    fields.push(("Mode de démarrage", opt_text(&bios.firmware_mode)));
                    fields.push((
                        "Version SMBIOS",
                        bios.smbios_version
                            .map(|(a, b)| format!("{a}.{b}"))
                            .unwrap_or_else(|| "Non détectée".to_string()),
                    ));
                    theme::field_grid(ui, &fields);
                });
            },
            |ui| {
                // ----- Chipset -----
                theme::card(ui, "Chipset", Some("énumération PCI"), |ui| {
                    ui.horizontal(|ui| {
                        theme::monogram(ui, "IC", theme::ACCENT_TINT, theme::ACCENT_DARK);
                        ui.add_space(6.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 3.0;
                            ui.add(
                                Label::new(theme::bold(opt_text(&chipset.chipset), 20.0, theme::NAVY))
                                    .wrap(),
                            );
                            let pci_line = match chipset.chipset_pci.as_deref() {
                                Some(pci) => format!("Identifiant PCI {pci}"),
                                None => "Identifiant PCI non détecté".to_string(),
                            };
                            ui.add(
                                Label::new(theme::regular(pci_line, 11.5, theme::TEXT_MUTED))
                                    .selectable(false),
                            );
                        });
                    });
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                        if chipset.southbridge.is_some() {
                            theme::badge(ui, "Pont sud / PCH identifié", theme::GOOD_DARK, theme::GOOD_TINT);
                        }
                        theme::badge(ui, "Table pci.ids embarquée", theme::NAVY, theme::BG_SOFT);
                    });
                    theme::divider(ui);
                    let fields: Vec<(&str, String)> = vec![
                        ("Chipset", opt_text(&chipset.chipset)),
                        ("ID PCI", opt_text(&chipset.chipset_pci)),
                        ("Southbridge / PCH", opt_text(&chipset.southbridge)),
                        ("ID PCI sud", opt_text(&chipset.southbridge_pci)),
                        ("Contrôleur LPC / eSPI", opt_text(&chipset.lpc_device)),
                        ("Méthode", opt_or(&chipset.ids_source, "Non renseignée")),
                    ];
                    theme::field_grid(ui, &fields);
                    theme::note(ui, "Le chipset est déduit du contrôleur LPC/eSPI (ou, à défaut, d'un autre pont) énuméré sur le bus PCI, puis résolu via la table pci.ids embarquée ; pour certains chipsets AMD, le nom de la carte mère sert d'indice.");
                });

                // ----- BIOS -----
                ui.add_space(8.0);
                theme::card(ui, "BIOS", Some("SMBIOS · type 0"), |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 3.0;
                            ui.add(
                                Label::new(theme::bold(
                                    opt_or(&bios.vendor, "Marque non renseignée"),
                                    11.5,
                                    theme::TEXT_MUTED,
                                ))
                                .selectable(false),
                            );
                            ui.add(
                                Label::new(theme::bold(
                                    format!("Version {}", opt_or(&bios.version, "inconnue")),
                                    22.0,
                                    theme::NAVY,
                                ))
                                .wrap(),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if let Some(date) = bios.release_date.as_deref() {
                                theme::badge(ui, date, theme::ACCENT_DARK, theme::ACCENT_TINT);
                            }
                        });
                    });
                    theme::divider(ui);
                    let fields: Vec<(&str, String)> = vec![
                        ("Marque", opt_or(&bios.vendor, "Non renseignée")),
                        ("Version", opt_or(&bios.version, "Non renseignée")),
                        ("Date de sortie", opt_or(&bios.release_date, "Non renseignée")),
                        (
                            "Version SMBIOS",
                            bios.smbios_version
                                .map(|(a, b)| format!("{a}.{b}"))
                                .unwrap_or_else(|| "Non détectée".to_string()),
                        ),
                        (
                            "Taille de la ROM",
                            bios.rom_size_bytes
                                .map(|bytes| format::bytes_short(bytes as u64))
                                .unwrap_or_else(|| "Non renseignée".to_string()),
                        ),
                        ("Mode de démarrage", opt_text(&bios.firmware_mode)),
                    ];
                    theme::field_grid(ui, &fields);
                    theme::note(ui, "La date est convertie au format français (JJ/MM/AAAA) ; le mode de démarrage provient de GetFirmwareType.");
                });
            },
        );
    }

    fn memory_tab(&mut self, ui: &mut Ui) {
        let report = &self.report;
        let mem = &report.memory;

        theme::two_columns(
            ui,
            |ui| {
                theme::card(ui, "Mémoire vive", Some("GlobalMemoryStatusEx · SMBIOS"), |ui| {
                    ui.horizontal(|ui| {
                        theme::monogram(ui, "RAM", theme::ACCENT_TINT, theme::ACCENT_DARK);
                        ui.add_space(6.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 3.0;
                            ui.label(theme::bold(
                                format::bytes_short(mem.installed_bytes),
                                24.0,
                                theme::NAVY,
                            ));
                            let sub = match &mem.memory_type {
                                Some(ty) => format!(
                                    "{ty} · {} module(s) installé(s)",
                                    mem.installed_modules
                                ),
                                None => format!("{} module(s) installé(s)", mem.installed_modules),
                            };
                            ui.add(
                                Label::new(theme::regular(sub, 11.5, theme::TEXT_MUTED))
                                    .selectable(false),
                            );
                        });
                    });
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                        if let Some(ty) = mem.memory_type.as_deref() {
                            theme::badge(ui, ty, theme::ACCENT_DARK, theme::ACCENT_TINT);
                        }
                        if let Some(mode) = mem.channel_mode.as_deref() {
                            let suffix = if mem.channels_inferred { " (déduit)" } else { "" };
                            theme::badge(
                                ui,
                                &format!("{mode}{suffix}"),
                                theme::NAVY,
                                theme::BG_SOFT,
                            );
                        }
                        if let Some(mv) = mem.voltage_mv {
                            theme::badge(ui, &format::voltage(mv), theme::NAVY, theme::BG_SOFT);
                        }
                    });
                    theme::divider(ui);

                    // Jauge d'occupation vue par Windows.
                    ui.horizontal(|ui| {
                        ui.add(
                            Label::new(theme::bold(
                                "UTILISATION PAR WINDOWS",
                                10.0,
                                theme::TEXT_MUTED,
                            ))
                            .selectable(false),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(theme::bold(
                                format!("{} %", mem.load_percent),
                                14.0,
                                theme::ACCENT,
                            ));
                        });
                    });
                    ui.add_space(2.0);
                    theme::progress_bar(
                        ui,
                        (mem.load_percent as f32 / 100.0).clamp(0.0, 1.0),
                        8.0,
                        theme::ACCENT,
                        theme::BG_SOFT,
                    );
                    ui.add_space(3.0);
                    ui.add(
                        Label::new(theme::regular(
                            format!(
                                "{} disponibles sur {} utilisables par le système",
                                format::bytes(mem.available_bytes),
                                format::bytes(mem.total_bytes)
                            ),
                            10.5,
                            theme::TEXT_MUTED,
                        ))
                        .selectable(false),
                    );
                    theme::divider(ui);

                    let slots_line = if report.slots.is_empty() {
                        "Non décrits par le SMBIOS".to_string()
                    } else {
                        format!(
                            "{} occupés sur {} décrits",
                            mem.installed_modules,
                            report.slots.len()
                        )
                    };
                    let fields: Vec<(&str, String)> = vec![
                        ("Type", opt_text(&mem.memory_type)),
                        ("Capacité installée", format::bytes_short(mem.installed_bytes)),
                        ("Mémoire utilisable (OS)", format::bytes(mem.total_bytes)),
                        ("Disponible", format::bytes(mem.available_bytes)),
                        ("Utilisée", format!("{} %", mem.load_percent)),
                        ("Modules installés", mem.installed_modules.to_string()),
                        ("Canaux", opt_text(&mem.channel_mode)),
                        ("Emplacements mémoire", slots_line),
                    ];
                    theme::field_grid(ui, &fields);
                    if mem.channels_inferred {
                        theme::note(ui, "Le nombre de canaux est déduit de l'emplacement des modules (ChannelA/B-DIMMx) et du nombre de barrettes ; il ne remplace pas une lecture SPD.");
                    }
                });
            },
            |ui| {
                theme::card(ui, "Fréquence & bande passante", Some("SMBIOS type 17"), |ui| {
                    let fields: Vec<(&str, String)> = vec![
                        (
                            "Vitesse configurée",
                            mem.configured_mts
                                .map(format::speed_mts)
                                .unwrap_or_else(|| "Non détectée".to_string()),
                        ),
                        (
                            "Fréquence DRAM",
                            mem.dram_mhz
                                .map(format::mhz_plain)
                                .unwrap_or_else(|| "Non détectée".to_string()),
                        ),
                        ("Ratio bus:DRAM", opt_text(&mem.ratio)),
                        (
                            "Tension DRAM",
                            mem.voltage_mv
                                .map(format::voltage)
                                .unwrap_or_else(|| "Non détectée".to_string()),
                        ),
                        (
                            "Bande passante théorique",
                            mem.theoretical_bandwidth_gbps
                                .map(|v| format!("{} Go/s", decimal(v, 1)))
                                .unwrap_or_else(|| "Non calculable".to_string()),
                        ),
                        ("Type mémoire", opt_text(&mem.memory_type)),
                    ];
                    theme::field_grid(ui, &fields);
                    ui.add_space(2.0);
                    theme::note(ui, "La fréquence DRAM (horloge réelle) vaut la moitié de la vitesse DDR. Bande passante théorique = canaux × 64 bits × vitesse configurée ; elle suppose que tous les canaux sont peuplés.");
                });

                ui.add_space(8.0);
                theme::card(ui, "Timings fins (CAS#, tRCD, tRP, tRAS)", Some("non disponibles"), |ui| {
                    let fields: Vec<(&str, String)> = vec![
                        ("CAS# Latency (tCL)", "Non accessible".to_string()),
                        ("RAS to CAS Delay (tRCD)", "Non accessible".to_string()),
                        ("Row Precharge Time (tRP)", "Non accessible".to_string()),
                        ("RAS Active Time (tRAS)", "Non accessible".to_string()),
                        ("Command Rate (CR)", "Non accessible".to_string()),
                        ("Refresh Cycle Time (tRFC)", "Non accessible".to_string()),
                    ];
                    theme::field_grid(ui, &fields);
                    ui.add_space(4.0);
                    theme::callout(
                        ui,
                        Tone::Warn,
                        "Pourquoi ces valeurs sont absentes",
                        "Windows n'expose pas les registres SMBus des barrettes depuis l'espace utilisateur, et Rust-Z n'installe aucun pilote noyau. Les timings fins ne sont donc pas affichés plutôt qu'estimés ou inventés. Les seules informations mémoire réelles sont la capacité, le type, la vitesse configurée, la tension, les canaux et le détail SMBIOS de chaque module (onglet SPD).",
                    );
                });
            },
        );
    }

    fn spd_tab(&mut self, ui: &mut Ui) {
        let slots = &self.report.slots;
        if slots.is_empty() {
            theme::card(ui, "Modules mémoire (SPD)", None, |ui| {
                theme::callout(
                    ui,
                    Tone::Muted,
                    "Aucun emplacement décrit",
                    "Le firmware n'a pas fourni de description des emplacements mémoire (SMBIOS type 17 absent ou inaccessible). La mémoire totale reste visible dans l'onglet Mémoire.",
                );
            });
            return;
        }

        let mut selected = self.spd_selected.min(slots.len() - 1);
        let occupied = slots.iter().filter(|s| s.populated).count();
        theme::card(
            ui,
            "Emplacements mémoire",
            Some(&format!(
                "{occupied} occupé{} sur {}",
                if occupied > 1 { "s" } else { "" },
                slots.len()
            )),
            |ui| {
                let avail = ui.available_width();
                let cols = slots.len().clamp(1, 3);
                let gap = 8.0;
                let tile_w = ((avail - gap * (cols as f32 - 1.0)) / cols as f32).floor();
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
                    for (i, slot) in slots.iter().enumerate() {
                        let title = if slot.locator.trim().is_empty() {
                            format!("Emplacement #{}", i + 1)
                        } else {
                            slot.locator.clone()
                        };
                        let subtitle = if slot.populated {
                            let ty = slot
                                .memory_type
                                .clone()
                                .unwrap_or_else(|| "type inconnu".to_string());
                            let speed = slot
                                .configured_mts
                                .or(slot.speed_mts)
                                .map(format::speed_mts)
                                .unwrap_or_else(|| "vitesse inconnue".to_string());
                            format!("{} · {ty} · {speed}", format::bytes_short(slot.size_bytes))
                        } else {
                            "Emplacement vide".to_string()
                        };
                        if theme::selectable_tile(ui, &title, &subtitle, i == selected, tile_w)
                            .clicked()
                        {
                            selected = i;
                        }
                    }
                });
                ui.add_space(6.0);
                theme::note(ui, "Sélectionnez un emplacement pour afficher le module correspondant. Source : SMBIOS type 17 ; aucun pilote SMBus n'est utilisé.");
            },
        );
        ui.add_space(8.0);
        self.spd_selected = selected;

        let slot = &slots[selected];
        theme::two_columns(
            ui,
            |ui| spd_module_card(ui, slot, selected),
            |ui| {
                theme::card(ui, "Timings SPD", Some("non disponibles"), |ui| {
                    let fields: Vec<(&str, String)> = vec![
                        ("CAS# Latency (tCL)", "Non accessible".to_string()),
                        ("RAS to CAS Delay (tRCD)", "Non accessible".to_string()),
                        ("Row Precharge Time (tRP)", "Non accessible".to_string()),
                        ("RAS Active Time (tRAS)", "Non accessible".to_string()),
                        ("Command Rate (CR)", "Non accessible".to_string()),
                        ("Refresh Cycle Time (tRFC)", "Non accessible".to_string()),
                    ];
                    theme::field_grid(ui, &fields);
                    ui.add_space(4.0);
                    theme::callout(
                        ui,
                        Tone::Warn,
                        "Pourquoi ces valeurs sont absentes",
                        "Windows n'expose pas les registres SMBus des barrettes depuis l'espace utilisateur, et Rust-Z n'installe aucun pilote noyau. Les timings fins (CAS#, tRCD, tRP, tRAS, table des profils XMP/JEDEC) ne sont donc pas affichés plutôt qu'estimés ou inventés. Les champs du module proviennent du SMBIOS (type 17) : taille, type, vitesses, tension, rang, largeur de bus, fabricant et référence.",
                    );
                });
            },
        );
    }

    fn graphics_tab(&mut self, ui: &mut Ui) {
        let gpus = &self.report.gpus;
        let display = &self.report.display;
        if gpus.is_empty() {
            theme::card(ui, "Graphiques", None, |ui| {
                theme::callout(
                    ui,
                    Tone::Warn,
                    "Aucune carte graphique détectée",
                    "Aucun adaptateur n'a été trouvé dans la classe « Display » du registre Windows. Les pilotes graphiques sont peut-être absents ou non signés.",
                );
            });
            return;
        }

        let mut selected = self.gpu_selected.min(gpus.len() - 1);
        let labels: Vec<String> = gpus
            .iter()
            .map(|gpu| {
                let state = if gpu.is_active { "active" } else { "inactive" };
                format!("{} — {} ({state})", gpu.name, gpu.vendor)
            })
            .collect();
        ui.horizontal(|ui| {
            ui.add(
                Label::new(theme::bold("CARTE AFFICHÉE", 10.0, theme::TEXT_MUTED))
                    .selectable(false),
            );
            ComboBox::from_id_salt("gpu_selector")
                .width(400.0)
                .selected_text(theme::bold(labels[selected].clone(), 12.0, theme::TEXT))
                .show_ui(ui, |ui| {
                    for (i, label) in labels.iter().enumerate() {
                        ui.selectable_value(&mut selected, i, label);
                    }
                });
            ui.add(
                Label::new(theme::regular(
                    "La carte active est celle qui pilote l'affichage courant.",
                    10.5,
                    theme::TEXT_MUTED,
                ))
                .selectable(false),
            );
        });
        ui.add_space(8.0);
        self.gpu_selected = selected;

        let gpu = &gpus[selected];
        theme::two_columns(
            ui,
            |ui| {
                // ----- Carte graphique -----
                theme::card(
                    ui,
                    "Carte graphique",
                    Some("registre Windows · classe Display"),
                    |ui| {
                        let initials = vendor_initials(&gpu.vendor);
                        ui.horizontal(|ui| {
                            theme::monogram(ui, &initials, theme::ACCENT_TINT, theme::ACCENT_DARK);
                            ui.add_space(6.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.add(
                                    Label::new(theme::bold(gpu.name.clone(), 20.0, theme::NAVY))
                                        .wrap(),
                                );
                                let sub = format!(
                                    "{} · fournisseur {}",
                                    gpu.vendor,
                                    opt_or(&gpu.provider, "inconnu")
                                );
                                ui.add(
                                    Label::new(theme::regular(sub, 11.5, theme::TEXT_MUTED))
                                        .selectable(false),
                                );
                            });
                        });
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                            if gpu.is_active {
                                theme::badge(ui, "Active", theme::GOOD_DARK, theme::GOOD_TINT);
                            } else {
                                theme::badge(ui, "Inactive", theme::TEXT_MUTED, theme::BG_SOFT);
                            }
                            if gpu.is_discrete {
                                theme::badge(ui, "Carte dédiée", theme::ACCENT_DARK, theme::ACCENT_TINT);
                            } else {
                                theme::badge(ui, "Graphique intégré", theme::NAVY, theme::BG_SOFT);
                            }
                            match gpu.memory_bytes {
                                Some(bytes) if bytes > 0 => {
                                    theme::badge(
                                        ui,
                                        &format!("{} dédiés", format::bytes_short(bytes)),
                                        theme::NAVY,
                                        theme::BG_SOFT,
                                    );
                                }
                                _ => {
                                    theme::badge(ui, "Mémoire partagée", theme::NAVY, theme::BG_SOFT);
                                }
                            }
                        });
                        theme::divider(ui);
                        let fields: Vec<(&str, String)> = vec![
                            ("Nom", gpu.name.clone()),
                            (
                                "Fabricant",
                                if gpu.vendor.trim().is_empty() {
                                    "Non détecté".to_string()
                                } else {
                                    gpu.vendor.clone()
                                },
                            ),
                            ("Fournisseur", opt_or(&gpu.provider, "Non détecté")),
                            (
                                "Type",
                                if gpu.is_discrete {
                                    "Carte graphique dédiée".to_string()
                                } else {
                                    "Graphique intégré (mémoire partagée)".to_string()
                                },
                            ),
                            (
                                "État",
                                if gpu.is_active {
                                    "Actif (pilote l'affichage)".to_string()
                                } else {
                                    "Inactif".to_string()
                                },
                            ),
                            ("ID PCI", opt_text(&gpu.pci_id)),
                            ("ID Plug and Play", opt_text(&gpu.pnp_id)),
                            (
                                "Mémoire dédiée",
                                gpu.memory_bytes
                                    .map(format::bytes)
                                    .unwrap_or_else(|| "Non détectée (mémoire partagée)".to_string()),
                            ),
                        ];
                        theme::field_grid(ui, &fields);
                    },
                );

                // ----- Affichage -----
                ui.add_space(8.0);
                theme::card(ui, "Affichage", Some("EnumDisplaySettingsW"), |ui| {
                    if let Some(display) = display {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.add(
                                    Label::new(theme::bold(
                                        "RÉSOLUTION COURANTE",
                                        10.0,
                                        theme::TEXT_MUTED,
                                    ))
                                    .selectable(false),
                                );
                                ui.label(theme::bold(
                                    format!("{} × {}", display.width, display.height),
                                    24.0,
                                    theme::NAVY,
                                ));
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                theme::badge(
                                    ui,
                                    &format!("{} Hz", display.refresh_hz),
                                    theme::ACCENT_DARK,
                                    theme::ACCENT_TINT,
                                );
                            });
                        });
                        theme::divider(ui);
                        let adapters = if display.active_adapters.is_empty() {
                            "Non détectés".to_string()
                        } else {
                            display.active_adapters.join(", ")
                        };
                        let fields: Vec<(&str, String)> = vec![
                            (
                                "Résolution",
                                format!("{} × {} pixels", display.width, display.height),
                            ),
                            (
                                "Fréquence de rafraîchissement",
                                format!("{} Hz", display.refresh_hz),
                            ),
                            (
                                "Profondeur de couleur",
                                format!("{} bits par pixel", display.bits_per_pixel),
                            ),
                            ("Adaptateurs actifs", adapters),
                        ];
                        theme::field_grid(ui, &fields);
                        theme::note(ui, "Mode courant du bureau via EnumDisplaySettingsW ; les adaptateurs actifs proviennent d'EnumDisplayDevicesW.");
                    } else {
                        ui.add(
                            Label::new(theme::regular(
                                "Aucun mode d'affichage n'a pu être lu.",
                                12.5,
                                theme::TEXT_MUTED,
                            ))
                            .wrap(),
                        );
                    }
                });
            },
            |ui| {
                // ----- Pilote & micrologiciel -----
                theme::card(ui, "Pilote & micrologiciel", Some("registre Windows"), |ui| {
                    let driver = match (&gpu.driver_version, &gpu.driver_date) {
                        (Some(v), Some(d)) => format!("{v} · {d}"),
                        (Some(v), None) => v.clone(),
                        (None, Some(d)) => format!("date {d}"),
                        (None, None) => "Non détecté".to_string(),
                    };
                    let fields: Vec<(&str, String)> = vec![
                        ("Version du pilote", opt_text(&gpu.driver_version)),
                        ("Date du pilote", opt_or(&gpu.driver_date, "Non détectée")),
                        ("Fichier pilote OpenGL", opt_or(&gpu.opengl_driver, "Non détecté")),
                        ("BIOS graphique", opt_or(&gpu.bios, "Non détecté")),
                    ];
                    theme::field_grid(ui, &fields);
                    ui.add_space(2.0);
                    theme::note(ui, &format!("Pilote : {driver}."));
                });

                // ----- Sources & méthode -----
                ui.add_space(8.0);
                theme::card(ui, "Sources & méthode", Some("transparence"), |ui| {
                    ui.add(
                        Label::new(theme::regular(
                            "•  Adaptateurs énumérés dans la classe de périphériques « Display » du registre Windows :",
                            12.0,
                            theme::TEXT,
                        ))
                        .wrap(),
                    );
                    ui.add_space(3.0);
                    ui.horizontal(|ui| {
                        ui.add_space(18.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            // Chemin découpé sur deux lignes courtes pour rester
                            // lisible sans coupure au milieu d'un mot.
                            for line in [
                                "HKLM\\SYSTEM\\CurrentControlSet\\Control\\Class\\",
                                "{4d36e968-e325-11ce-bfc1-08002be10318}",
                            ] {
                                ui.add(
                                    Label::new(theme::mono(line, 10.0, theme::TEXT_MUTED))
                                        .selectable(false),
                                );
                            }
                        });
                    });
                    ui.add_space(7.0);
                    for item in [
                        "État actif déduit des adaptateurs de sortie renvoyés par EnumDisplayDevicesW.",
                        "Mémoire dédiée lue dans HardwareInformation.qwMemorySize (absente pour les cartes intégrées, qui utilisent la mémoire système).",
                        "Nom du pilote OpenGL : fichier ICD déclaré par le pilote (nvoglv64.dll, ig9icd64.dll, aticfx64.dll…).",
                        "Aucune fréquence GPU, température ou consommation n'est affichée : ces mesures ne sont pas exposées par le registre sans pilote dédié.",
                    ] {
                        ui.add(Label::new(theme::regular(format!("•  {item}"), 12.0, theme::TEXT)).wrap());
                        ui.add_space(4.0);
                    }
                });
            },
        );
    }

    fn bench_tab(&mut self, ui: &mut Ui) {
        let mut start_requested = false;
        let mut clear_requested = false;

        let running = match &self.bench {
            BenchState::Running {
                progress, started, ..
            } => Some((progress.clone(), started.elapsed().as_secs_f32())),
            _ => None,
        };
        let saved_state: Option<Result<(), String>> = match &self.bench {
            BenchState::Done { saved, .. } => Some(saved.clone()),
            _ => None,
        };
        let displayed: Option<BenchRun> = match &self.bench {
            BenchState::Done { run, .. } => Some(run.clone()),
            _ => self.bench_history.last().cloned(),
        };
        let history: Vec<BenchRun> = self.bench_history.clone();
        let threads = self.report.cpu.threads.max(1);

        // ----- Statistiques principales -----
        let width = ui.available_width();
        let gap = 14.0;
        let (mono_value, multi_value, scaling_value) = match &displayed {
            Some(run) => (
                format::score(run.single),
                format::score(run.multi),
                format!("{} %", decimal(run.scaling_percent, 1)),
            ),
            None => ("—".to_string(), "—".to_string(), "—".to_string()),
        };
        let (mono_caption, multi_caption, scaling_caption) = match &displayed {
            Some(run) => (
                format!("{} · 1 thread", run.date_label),
                format!("{} · {} threads", run.date_label, run.threads),
                format!("multi ÷ mono · {}", run.date_label),
            ),
            None => (
                "Aucun passage enregistré".to_string(),
                "Lancez le benchmark ci-dessous".to_string(),
                "Rapport multi / mono".to_string(),
            ),
        };
        let stats: [(&str, &str, &str, Color32); 3] = [
            (
                "Score mono-thread",
                &mono_value,
                &mono_caption,
                theme::ACCENT,
            ),
            (
                "Score multi-thread",
                &multi_value,
                &multi_caption,
                theme::VIOLET,
            ),
            (
                "Passage à l'échelle",
                &scaling_value,
                &scaling_caption,
                theme::AMBER,
            ),
        ];
        if width >= 760.0 {
            let card_w = ((width - 2.0 * gap) / 3.0).floor();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (title, value, caption, accent) in stats {
                    stat_card(ui, card_w, title, value, caption, accent);
                }
            });
        } else {
            for (title, value, caption, accent) in stats {
                stat_card(ui, width, title, value, caption, accent);
                ui.add_space(8.0);
            }
        }
        ui.add_space(8.0);

        // ----- Progression ou lancement -----
        if let Some((progress, elapsed_secs)) = &running {
            theme::card(ui, "Benchmark en cours", Some(bench::BENCH_VERSION), |ui| {
                ui.horizontal(|ui| {
                    ui.label(theme::bold(stage_label(progress.stage), 15.0, theme::NAVY));
                    if progress.test_total > 0 {
                        let detail = format!(
                            "· test {}/{} — {}",
                            (progress.test_index + 1).min(progress.test_total),
                            progress.test_total,
                            progress.test_name
                        );
                        ui.add(Label::new(theme::regular(detail, 12.0, theme::TEXT_MUTED)).truncate());
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(theme::bold(
                            format!("{} %", decimal((progress.fraction * 100.0) as f64, 0)),
                            18.0,
                            theme::ACCENT,
                        ));
                    });
                });
                ui.add_space(8.0);
                theme::progress_bar(ui, progress.fraction, 10.0, theme::ACCENT, theme::BG_SOFT);
                ui.add_space(6.0);
                ui.add(
                    Label::new(theme::regular(
                        format!(
                            "Écoulé : {} s — mesure en cours sur {} thread(s) logique(s) ; évitez de solliciter le processeur pendant la mesure.",
                            decimal(*elapsed_secs as f64, 1),
                            threads
                        ),
                        11.0,
                        theme::TEXT_MUTED,
                    ))
                    .wrap(),
                );
            });
        } else {
            let has_history = !history.is_empty();
            let button_label = if has_history {
                "Relancer le benchmark"
            } else {
                "Lancer le benchmark"
            };
            theme::card(ui, "Benchmark processeur", Some(bench::BENCH_VERSION), |ui| {
                ui.add(
                    Label::new(theme::regular(
                        "Quatre charges réelles sont calibrées puis mesurées une première fois sur un seul thread, puis sur tous les threads logiques : calcul entier (xorshift64*), virgule flottante (AVX2 + FMA si disponible), chiffrement AES-128 (AES-NI) et hachage SHA-256 logiciel. Le score est la somme pondérée des débits obtenus.",
                        12.5,
                        theme::TEXT,
                    ))
                    .wrap(),
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if theme::button(ui, button_label, ButtonKind::Primary).clicked() {
                        start_requested = true;
                    }
                    if has_history
                        && theme::button(ui, "Effacer l'historique", ButtonKind::Ghost).clicked()
                    {
                        clear_requested = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add(
                            Label::new(theme::regular(
                                format!("{} passage(s) dans l'historique", history.len()),
                                10.5,
                                theme::TEXT_MUTED,
                            ))
                            .selectable(false),
                        );
                    });
                });
                if let Some(Err(error)) = &saved_state {
                    ui.add_space(10.0);
                    theme::callout(
                        ui,
                        Tone::Warn,
                        "Résultat non enregistré",
                        &format!(
                            "Le score s'affiche mais n'a pas pu être écrit dans l'historique : {error}"
                        ),
                    );
                }
                ui.add_space(8.0);
                theme::note(ui, "Durée : quelques secondes. Les mesures sont sensibles à la charge système, à la température et aux limites de puissance ; fermez les applications gourmandes pour un résultat représentatif.");
            });
        }
        ui.add_space(8.0);

        // ----- Historique -----
        theme::card(
            ui,
            "Historique des scores",
            Some(&format!(
                "{} passage(s) conservé(s) · 25 maximum",
                history.len()
            )),
            |ui| {
                ui.horizontal(|ui| {
                    theme::legend_dot(ui, theme::ACCENT, "Mono-thread");
                    ui.add_space(8.0);
                    theme::legend_dot(ui, theme::VIOLET, "Multi-thread");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add(
                            Label::new(theme::regular(
                                "Échelle Rust-Z (points)",
                                10.5,
                                theme::TEXT_MUTED,
                            ))
                            .selectable(false),
                        );
                    });
                });
                ui.add_space(4.0);
                draw_history_chart(ui, &history, 200.0);
                ui.add_space(6.0);
                theme::note(ui, "Survolez un groupe de barres pour revoir le détail d'un passage. Seuls les derniers passages tenant dans la largeur du graphique sont tracés ; l'historique complet reste conservé dans le fichier JSON.");
            },
        );
        ui.add_space(8.0);

        // ----- Détail du passage -----
        if let Some(run) = &displayed {
            theme::card(
                ui,
                "Détail du passage",
                Some(&format!("{} · {} threads", run.date_label, run.threads)),
                |ui| {
                    ui.add(
                        Label::new(theme::regular(
                            format!("{} — {}", run.cpu_name, run.benchmark_version),
                            11.5,
                            theme::TEXT_MUTED,
                        ))
                        .wrap(),
                    );
                    ui.add_space(8.0);
                    bench_table(ui, run);
                    ui.add_space(8.0);
                    theme::note(ui, "Chaque test est calibré pour viser environ 0,38 s de mesure ; les poids sont normalisés (sans AES-NI, les autres poids sont renforcés). Le score total est la somme des points pondérés des tests.");
                },
            );
        } else {
            theme::card(ui, "Détail du passage", None, |ui| {
                ui.add(
                    Label::new(theme::regular(
                        "Aucun résultat à détailler pour l'instant. Lancez le benchmark : les temps, débits et points de chaque test s'afficheront ici.",
                        12.5,
                        theme::TEXT_MUTED,
                    ))
                    .wrap(),
                );
            });
        }

        // ----- Actions différées -----
        if clear_requested {
            match bench::clear_history() {
                Ok(()) => {
                    self.bench_history.clear();
                    self.bench = BenchState::Idle;
                    self.toast = Some(Toast::new("Historique du benchmark effacé"));
                }
                Err(error) => {
                    self.toast = Some(Toast::new(format!(
                        "Impossible d'effacer l'historique : {error}"
                    )));
                }
            }
        }
        if start_requested && !matches!(self.bench, BenchState::Running { .. }) {
            self.start_bench();
        }
    }

    fn about_tab(&mut self, ui: &mut Ui) {
        let mut copy_text = false;
        let mut copy_json = false;
        let mut refresh = false;

        // ----- Bannière -----
        Frame::new()
            .fill(theme::HEADER_TOP)
            .corner_radius(CornerRadius::same(14))
            .inner_margin(Margin::same(24))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(66.0, 66.0), Sense::hover());
                    let painter = ui.painter_at(rect);
                    painter.rect_filled(rect, CornerRadius::same(18), Color32::from_rgb(0x2E, 0x7B, 0xF0));
                    let gloss = Rect::from_min_max(rect.min, egui::pos2(rect.right(), rect.center().y));
                    painter.rect_filled(
                        gloss,
                        CornerRadius {
                            nw: 18,
                            ne: 18,
                            sw: 0,
                            se: 0,
                        },
                        Color32::from_rgba_unmultiplied(255, 255, 255, 18),
                    );
                    painter.rect_stroke(
                        rect,
                        CornerRadius::same(18),
                        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 70)),
                        StrokeKind::Inside,
                    );
                    painter.text(
                        rect.center() + egui::vec2(0.0, 1.0),
                        Align2::CENTER_CENTER,
                        "RZ",
                        FontId::new(28.0, theme::bold_family()),
                        Color32::WHITE,
                    );
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.horizontal(|ui| {
                            ui.label(theme::bold(APP_NAME, 27.0, Color32::WHITE));
                            ui.label(theme::bold(
                                format!("version {APP_VERSION}"),
                                11.0,
                                theme::HEADER_MUTED,
                            ));
                        });
                        ui.add(
                            Label::new(theme::regular(APP_TAGLINE, 12.5, theme::HEADER_MUTED))
                                .selectable(false),
                        );
                        ui.add_space(4.0);
                        ui.add(
                            Label::new(theme::regular(
                                "Clone de CPU-Z écrit en Rust pour Windows : informations matérielles réelles, lues sans WMI, sans PowerShell et sans pilote noyau, et benchmark processeur maison.",
                                12.5,
                                theme::HEADER_TEXT,
                            ))
                            .wrap(),
                        );
                    });
                });
            });
        ui.add_space(10.0);

        // ----- Fonctionnalités / limites -----
        theme::two_columns(
            ui,
            |ui| {
                theme::card(ui, "Ce que fait Rust-Z", None, |ui| {
                    for item in [
                        "Lit le processeur directement par CPUID : nom commercial, famille, modèle, stepping, caches, fréquences et jeux d'instructions.",
                        "Interroge le firmware (SMBIOS) pour le BIOS, la carte mère, le socket et les modules mémoire.",
                        "Identifie le chipset par énumération du bus PCI et une table pci.ids embarquée.",
                        "Énumère les cartes graphiques et l'affichage via le registre Windows et les API d'affichage.",
                        "Lit la fréquence courante des cœurs avec CallNtPowerInformation (limiteur de puissance Windows).",
                        "Mesure le processeur avec quatre charges réelles (entiers, AVX2/FMA, AES-NI, SHA-256), en mono et multi-thread.",
                        "Fonctionne aussi en ligne de commande : rust-z-cli --dump, --json ou --bench.",
                    ] {
                        ui.add(Label::new(theme::regular(format!("•  {item}"), 12.0, theme::TEXT)).wrap());
                        ui.add_space(5.0);
                    }
                });
            },
            |ui| {
                theme::card(ui, "Limites assumées", None, |ui| {
                    theme::callout(
                        ui,
                        Tone::Warn,
                        "Timings SPD",
                        "Les valeurs fines (CAS#, tRCD, tRP, tRAS, table des profils XMP/JEDEC) ne sont pas accessibles sans pilote noyau de type SMBus. L'onglet SPD décrit les modules à partir du SMBIOS, sans rien inventer.",
                    );
                    ui.add_space(8.0);
                    theme::callout(
                        ui,
                        Tone::Muted,
                        "Valeurs indicatives",
                        "Le TDP et la gravure sont déduits du nom commercial et du nom de code ; la mémoire dédiée des cartes graphiques vient du registre et peut manquer. Chaque valeur réellement lue est distinguée d'une estimation.",
                    );
                    ui.add_space(8.0);
                    theme::callout(
                        ui,
                        Tone::Info,
                        "Échelle de benchmark maison",
                        "Les points Rust-Z (1 000 pts ≈ référence i5-7600K) ne sont pas comparables aux scores officiels de CPU-Z. Aucun score de référence externe n'est intégré.",
                    );
                });
            },
        );
        ui.add_space(8.0);

        // ----- Rapport & presse-papiers -----
        theme::card(ui, "Rapport & presse-papiers", None, |ui| {
            ui.add(
                Label::new(theme::regular(
                    "Exportez l'instantané complet des informations matérielles au format texte ou JSON, prêt à coller dans un courriel ou un forum.",
                    12.0,
                    theme::TEXT,
                ))
                .wrap(),
            );
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                if theme::button(ui, "Copier le rapport (texte)", ButtonKind::Secondary).clicked() {
                    copy_text = true;
                }
                if theme::button(ui, "Copier le rapport (JSON)", ButtonKind::Secondary).clicked() {
                    copy_json = true;
                }
                if theme::button(ui, "Actualiser la détection", ButtonKind::Ghost).clicked() {
                    refresh = true;
                }
            });
            ui.add_space(6.0);
            ui.add(
                Label::new(theme::mono(
                    format!("Historique du benchmark : {}", bench::history_path().display()),
                    10.5,
                    theme::TEXT_FAINT,
                ))
                .selectable(false)
                .wrap(),
            );
        });
        ui.add_space(8.0);

        // ----- État de la détection -----
        theme::card(ui, "État de la détection", None, |ui| {
            if self.report.warnings.is_empty() {
                theme::callout(
                    ui,
                    Tone::Good,
                    "Aucun avertissement",
                    "Toutes les sources (CPUID, SMBIOS, PCI, registre, API Win32) ont été lues avec succès.",
                );
            } else {
                for warning in &self.report.warnings {
                    theme::callout(ui, Tone::Warn, "Avertissement", warning);
                    ui.add_space(6.0);
                }
            }
        });
        ui.add_space(8.0);

        // ----- Mentions -----
        theme::card(ui, "Mentions", None, |ui| {
            ui.add(
                Label::new(theme::regular(
                    "Rust-Z est un projet indépendant, sans affiliation avec CPUID. CPU-Z est une marque de CPUID ; Rust-Z ne reprend ni son code, ni ses ressources graphiques, ni sa base de données. Les noms de produits cités appartiennent à leurs propriétaires respectifs. Les informations sont fournies telles quelles, sans garantie.",
                    11.5,
                    theme::TEXT_MUTED,
                ))
                .wrap(),
            );
        });

        // ----- Actions différées -----
        if refresh {
            self.refresh();
        }
        if copy_text {
            ui.ctx().copy_text(report::format_report(&self.report));
            self.toast = Some(Toast::new("Rapport texte copié dans le presse-papiers"));
        }
        if copy_json {
            ui.ctx().copy_text(report::to_json(&self.report));
            self.toast = Some(Toast::new("Rapport JSON copié dans le presse-papiers"));
        }
    }
}

impl eframe::App for RustZApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.tick(&ctx);

        Panel::top("rz_header")
            .frame(Frame::NONE)
            .resizable(false)
            .show_separator_line(false)
            .show(ui, |ui| self.header(ui));

        Panel::top("rz_tabs")
            .frame(Frame::NONE.fill(theme::SURFACE))
            .resizable(false)
            .show_separator_line(false)
            .show(ui, |ui| self.tab_bar(ui));

        Panel::bottom("rz_status")
            .frame(Frame::NONE.fill(theme::SURFACE))
            .resizable(false)
            .show_separator_line(false)
            .show(ui, |ui| self.status_bar(ui));

        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(theme::BG).inner_margin(Margin {
                left: 20,
                right: 20,
                top: 16,
                bottom: 8,
            }))
            .show(ui, |ui| {
                ScrollArea::vertical()
                    // Un identifiant par onglet : chacun garde sa propre position
                    // de défilement, et un onglet ouvert pour la première fois
                    // s'affiche en haut de page.
                    .id_salt(("rz_content", self.tab.label()))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.content(ui);
                        ui.add_space(16.0);
                    });
            });

        self.toast_area(&ctx);
    }
}

// ---------------------------------------------------------------------------
// Fragments d'interface propres aux onglets
// ---------------------------------------------------------------------------

fn opt_text(value: &Option<String>) -> String {
    value
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| "Non détecté".to_string())
}

fn opt_or(value: &Option<String>, fallback: &str) -> String {
    value
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| fallback.to_string())
}

fn decimal(value: f64, decimals: usize) -> String {
    format!("{value:.decimals$}").replace('.', ",")
}

fn header_summary(report: &HardwareReport) -> String {
    let cpu = &report.cpu;
    let mut parts: Vec<String> = Vec::new();
    if !cpu.name.trim().is_empty() {
        parts.push(cpu.name.clone());
    }
    if !cpu.code_name.trim().is_empty() {
        parts.push(cpu.code_name.clone());
    }
    if cpu.cores > 0 {
        parts.push(format!("{} cœurs / {} threads", cpu.cores, cpu.threads));
    }
    parts.join("  ·  ")
}

fn cache_size_label(cache: &CacheInfo) -> String {
    if cache.total_kb > cache.instance_kb
        && cache.instance_kb > 0
        && cache.total_kb % cache.instance_kb == 0
    {
        format!(
            "{} × {}",
            cache.total_kb / cache.instance_kb,
            format::cache_kb(cache.instance_kb)
        )
    } else {
        format::cache_kb(cache.total_kb)
    }
}

fn cache_detail_label(cache: &CacheInfo) -> String {
    let mut parts = Vec::new();
    if cache.ways > 0 {
        parts.push(format!("{} voies", cache.ways));
    }
    if cache.line_bytes > 0 {
        parts.push(format!("ligne {} o", cache.line_bytes));
    }
    if cache.sets > 0 {
        parts.push(format!("{} ensembles", cache.sets));
    }
    parts.join(" · ")
}

fn cache_row(ui: &mut Ui, tag: &str, name: &str, cache: &Option<CacheInfo>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(40.0, 28.0), Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, CornerRadius::same(7), theme::ACCENT_TINT);
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            tag,
            FontId::new(11.0, theme::bold_family()),
            theme::ACCENT_DARK,
        );
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.add(Label::new(theme::regular(name, 10.5, theme::TEXT_MUTED)).selectable(false));
            match cache {
                Some(c) => {
                    let size = cache_size_label(c);
                    let detail = cache_detail_label(c);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.add(Label::new(theme::bold(size, 14.0, theme::TEXT)).selectable(false));
                        if !detail.is_empty() {
                            ui.add(
                                Label::new(theme::regular(detail, 10.5, theme::TEXT_FAINT))
                                    .selectable(false),
                            );
                        }
                    });
                }
                None => {
                    ui.add(
                        Label::new(theme::bold("Non détecté", 12.5, theme::TEXT_FAINT))
                            .selectable(false),
                    );
                }
            }
        });
    });
}

fn spd_module_card(ui: &mut Ui, slot: &MemoryModule, index: usize) {
    let locator = if slot.locator.trim().is_empty() {
        format!("Emplacement #{}", index + 1)
    } else {
        slot.locator.clone()
    };
    if !slot.populated {
        theme::card(ui, "Module sélectionné", Some("emplacement vide"), |ui| {
            ui.horizontal(|ui| {
                theme::monogram(ui, "—", theme::BG_SOFT, theme::TEXT_FAINT);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add(Label::new(theme::bold(locator.clone(), 18.0, theme::NAVY)).wrap());
                    ui.add(
                        Label::new(theme::regular("Emplacement vide", 11.5, theme::TEXT_MUTED))
                            .selectable(false),
                    );
                });
            });
            theme::divider(ui);
            ui.add(
                Label::new(theme::regular(
                    "Aucun module mémoire n'est installé dans cet emplacement, ou le firmware ne le signale pas comme occupé.",
                    12.5,
                    theme::TEXT_MUTED,
                ))
                .wrap(),
            );
        });
        return;
    }

    theme::card(ui, "Module sélectionné", Some("SMBIOS · type 17"), |ui| {
        ui.horizontal(|ui| {
            theme::monogram(ui, "RAM", theme::ACCENT_TINT, theme::ACCENT_DARK);
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.add(
                    Label::new(theme::bold(
                        opt_or(&slot.manufacturer, "Fabricant non renseigné"),
                        18.0,
                        theme::NAVY,
                    ))
                    .wrap(),
                );
                ui.add(
                    Label::new(theme::regular(
                        opt_or(&slot.part_number, "Référence non renseignée"),
                        12.0,
                        theme::TEXT_MUTED,
                    ))
                    .wrap(),
                );
            });
        });
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
            theme::badge(
                ui,
                &format::bytes_short(slot.size_bytes),
                theme::ACCENT_DARK,
                theme::ACCENT_TINT,
            );
            if let Some(ty) = &slot.memory_type {
                theme::badge(ui, ty, theme::NAVY, theme::BG_SOFT);
            }
            if let Some(mts) = slot.configured_mts.or(slot.speed_mts) {
                theme::badge(ui, &format::speed_mts(mts), theme::NAVY, theme::BG_SOFT);
            }
            if let Some(mv) = slot.voltage_mv {
                theme::badge(ui, &format::voltage(mv), theme::NAVY, theme::BG_SOFT);
            }
            if let Some(rank) = slot.rank {
                theme::badge(ui, &format!("Rang {rank}"), theme::NAVY, theme::BG_SOFT);
            }
            if matches!(slot.ecc, Some(true)) {
                theme::badge(ui, "ECC", theme::GOOD_DARK, theme::GOOD_TINT);
            }
        });
        theme::divider(ui);

        let bus = match (slot.total_width_bits, slot.data_width_bits) {
            (Some(total), Some(data)) => format!("{data} bits données / {total} bits total"),
            (None, Some(data)) => format!("{data} bits données"),
            _ => "Non renseignée".to_string(),
        };
        let ecc = match slot.ecc {
            Some(true) => "Oui",
            Some(false) => "Non",
            None => "Non détecté",
        }
        .to_string();
        let bank = if slot.bank.trim().is_empty() {
            "Non renseigné".to_string()
        } else {
            slot.bank.clone()
        };
        let fields: Vec<(&str, String)> = vec![
            ("Emplacement", locator.clone()),
            ("Banque", bank),
            ("Type mémoire", opt_text(&slot.memory_type)),
            ("Facteur de forme", opt_text(&slot.form_factor)),
            ("Capacité", format::bytes_short(slot.size_bytes)),
            (
                "Vitesse max déclarée",
                slot.speed_mts
                    .map(format::speed_mts)
                    .unwrap_or_else(|| "Non renseignée".to_string()),
            ),
            (
                "Vitesse configurée",
                slot.configured_mts
                    .map(format::speed_mts)
                    .unwrap_or_else(|| "Non renseignée".to_string()),
            ),
            (
                "Tension configurée",
                slot.voltage_mv
                    .map(format::voltage)
                    .unwrap_or_else(|| "Non renseignée".to_string()),
            ),
            (
                "Rang",
                slot.rank
                    .map(|r| r.to_string())
                    .unwrap_or_else(|| "Non renseigné".to_string()),
            ),
            ("Largeur de bus", bus),
            ("ECC", ecc),
            ("Numéro de série", opt_or(&slot.serial, "Non renseigné")),
        ];
        theme::field_grid(ui, &fields);
        theme::note(ui, "La vitesse configurée est celle appliquée au démarrage d'après le SMBIOS ; elle peut être inférieure à la vitesse maximale déclarée par la barrette.");
    });
}

fn vendor_initials(vendor: &str) -> String {
    let upper = vendor.to_ascii_uppercase();
    if upper.contains("NVIDIA") {
        "NV".to_string()
    } else if upper.contains("INTEL") {
        "IN".to_string()
    } else if upper.contains("AMD") || upper.contains("ADVANCED MICRO") || upper.contains("ATI") {
        "AM".to_string()
    } else {
        vendor
            .chars()
            .filter(|c| c.is_alphanumeric())
            .take(2)
            .collect::<String>()
            .to_uppercase()
    }
}

fn stage_label(stage: BenchStage) -> &'static str {
    match stage {
        BenchStage::Calibrating => "Calibration",
        BenchStage::Single => "Mesure mono-thread",
        BenchStage::Multi => "Mesure multi-thread",
        BenchStage::Done => "Terminé",
    }
}

fn stat_card(ui: &mut Ui, width: f32, title: &str, value: &str, caption: &str, accent: Color32) {
    let height = 112.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(12), theme::SURFACE);
    painter.rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(1.0, theme::BORDER),
        StrokeKind::Inside,
    );
    let strip = Rect::from_min_max(rect.min, egui::pos2(rect.right(), rect.top() + 4.0));
    painter.rect_filled(
        strip,
        CornerRadius {
            nw: 12,
            ne: 12,
            sw: 0,
            se: 0,
        },
        accent,
    );
    painter.text(
        egui::pos2(rect.left() + 16.0, rect.top() + 24.0),
        Align2::LEFT_CENTER,
        title.to_uppercase(),
        FontId::new(10.0, theme::bold_family()),
        theme::TEXT_MUTED,
    );
    let value_font = FontId::new(31.0, theme::bold_family());
    let value_galley = painter.layout_no_wrap(value.to_owned(), value_font, accent);
    painter.galley(egui::pos2(rect.left() + 16.0, rect.top() + 40.0), value_galley, accent);
    let caption_font = FontId::new(10.5, FontFamily::Proportional);
    let caption_text = theme::fit_text(&painter, caption, caption_font.clone(), width - 32.0);
    painter.text(
        egui::pos2(rect.left() + 16.0, rect.bottom() - 15.0),
        Align2::LEFT_CENTER,
        caption_text,
        caption_font,
        theme::TEXT_MUTED,
    );
}

fn nice_ceiling(value: f64) -> f64 {
    if value <= 0.0 {
        return 1.0;
    }
    let exponent = value.log10().floor();
    let base = 10f64.powf(exponent);
    let frac = value / base;
    let nice = if frac <= 1.0 {
        1.0
    } else if frac <= 2.0 {
        2.0
    } else if frac <= 2.5 {
        2.5
    } else if frac <= 4.0 {
        4.0
    } else if frac <= 5.0 {
        5.0
    } else if frac <= 8.0 {
        8.0
    } else {
        10.0
    };
    nice * base
}

fn draw_history_chart(ui: &mut Ui, history: &[BenchRun], height: f32) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
    let painter = ui.painter_at(rect);

    if history.is_empty() {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "Aucun passage enregistré — lancez le benchmark pour afficher l'historique.",
            FontId::new(12.0, FontFamily::Proportional),
            theme::TEXT_MUTED,
        );
        return;
    }

    let left_pad = 56.0;
    let right_pad = 8.0;
    let top_pad = 12.0;
    let bottom_pad = 28.0;
    let plot = Rect::from_min_max(
        egui::pos2(rect.left() + left_pad, rect.top() + top_pad),
        egui::pos2(rect.right() - right_pad, rect.bottom() - bottom_pad),
    );
    let max_runs = ((plot.width() / 66.0).floor() as usize).clamp(1, 10);
    let runs: Vec<&BenchRun> = history.iter().rev().take(max_runs).rev().collect();
    let raw_max = runs
        .iter()
        .map(|r| r.multi.max(r.single))
        .fold(0.0f64, f64::max)
        .max(1.0);
    let max_score = nice_ceiling(raw_max);

    // Grille et graduations verticales.
    for i in 0..=4 {
        let t = i as f32 / 4.0;
        let y = plot.bottom() - t * plot.height();
        painter.hline(
            plot.x_range(),
            y,
            Stroke::new(
                1.0,
                if i == 0 {
                    theme::BORDER_STRONG
                } else {
                    theme::DIVIDER
                },
            ),
        );
        let label = if i == 0 {
            "0".to_string()
        } else {
            format::score(max_score * i as f64 / 4.0)
        };
        painter.text(
            egui::pos2(plot.left() - 8.0, y),
            Align2::RIGHT_CENTER,
            label,
            FontId::new(9.5, FontFamily::Proportional),
            theme::TEXT_MUTED,
        );
    }

    let count = runs.len();
    let group_w = plot.width() / count as f32;
    let bar_w = (group_w * 0.24).clamp(5.0, 22.0);
    let gap = (bar_w * 0.25).min(5.0);
    let total_bars = bar_w * 2.0 + gap;

    for (index, run) in runs.iter().enumerate() {
        let group_x0 = plot.left() + group_w * index as f32;
        let center_x = group_x0 + group_w / 2.0;
        let mono_x = center_x - total_bars / 2.0;
        let multi_x = mono_x + bar_w + gap;

        for (x, score, color) in [
            (mono_x, run.single, theme::ACCENT),
            (multi_x, run.multi, theme::VIOLET),
        ] {
            let bar_h = ((score / max_score) as f32 * plot.height()).max(1.5);
            let bar = Rect::from_min_max(
                egui::pos2(x, plot.bottom() - bar_h),
                egui::pos2(x + bar_w, plot.bottom() - 0.5),
            );
            painter.rect_filled(
                bar,
                CornerRadius {
                    nw: 3,
                    ne: 3,
                    sw: 0,
                    se: 0,
                },
                color,
            );
        }

        let label_galley = painter.layout_no_wrap(
            bench::short_date_label(&run.date_label),
            FontId::new(9.5, FontFamily::Proportional),
            theme::TEXT_MUTED,
        );
        let label_w = label_galley.size().x;
        painter.galley(
            egui::pos2(
                (center_x - label_w / 2.0).max(group_x0 + 1.0),
                plot.bottom() + 6.0,
            ),
            label_galley,
            theme::TEXT_MUTED,
        );

        // Zone de survol : tout le groupe de barres.
        let hover_rect = Rect::from_min_max(
            egui::pos2(group_x0 + 1.0, plot.top()),
            egui::pos2(group_x0 + group_w - 1.0, plot.bottom()),
        );
        let response = ui.interact(
            hover_rect,
            egui::Id::unique(("bench_chart_group", index, run.timestamp)),
            Sense::hover(),
        );
        if response.hovered() {
            painter.rect_stroke(
                hover_rect,
                CornerRadius::same(6),
                Stroke::new(1.0, theme::ACCENT),
                StrokeKind::Inside,
            );
        }
        response.on_hover_ui(|ui| {
            ui.add(Label::new(theme::bold(run.cpu_name.clone(), 12.0, theme::TEXT)).selectable(false));
            ui.add(Label::new(theme::regular(run.date_label.clone(), 11.0, theme::TEXT_MUTED)).selectable(false));
            ui.add(Label::new(theme::regular(
                format!("Mono-thread : {} pts", format::score(run.single)),
                12.0,
                theme::ACCENT,
            )));
            ui.add(Label::new(theme::regular(
                format!("Multi-thread : {} pts", format::score(run.multi)),
                12.0,
                theme::VIOLET,
            )));
            ui.add(Label::new(theme::regular(
                format!(
                    "Passage à l'échelle : {} %",
                    decimal(run.scaling_percent, 1)
                ),
                12.0,
                theme::TEXT,
            )));
        });
    }
}

fn bench_table(ui: &mut Ui, run: &BenchRun) {
    let width = ui.available_width().max(520.0);
    let points_w = 84.0;
    let metric_w = 118.0;
    let points_multi_right = width - 8.0;
    let points_mono_right = points_multi_right - points_w;
    let metric_multi_right = points_mono_right - points_w;
    let metric_mono_right = metric_multi_right - metric_w;
    let test_right_limit = metric_mono_right - metric_w;

    // ----- En-tête -----
    let (head_rect, _) = ui.allocate_exact_size(egui::vec2(width, 26.0), Sense::hover());
    let painter = ui.painter_at(head_rect);
    let left = head_rect.left();
    let head_font = FontId::new(9.5, theme::bold_family());
    let head_y = head_rect.center().y;
    painter.text(
        egui::pos2(left + 10.0, head_y),
        Align2::LEFT_CENTER,
        "TEST",
        head_font.clone(),
        theme::TEXT_MUTED,
    );
    painter.text(
        egui::pos2(left + metric_mono_right, head_y),
        Align2::RIGHT_CENTER,
        "MONO-THREAD",
        head_font.clone(),
        theme::TEXT_MUTED,
    );
    painter.text(
        egui::pos2(left + metric_multi_right, head_y),
        Align2::RIGHT_CENTER,
        "MULTI-THREAD",
        head_font.clone(),
        theme::TEXT_MUTED,
    );
    painter.text(
        egui::pos2(left + points_mono_right, head_y),
        Align2::RIGHT_CENTER,
        "POINTS MONO",
        head_font.clone(),
        theme::TEXT_MUTED,
    );
    painter.text(
        egui::pos2(left + points_multi_right, head_y),
        Align2::RIGHT_CENTER,
        "POINTS MULTI",
        head_font.clone(),
        theme::TEXT_MUTED,
    );
    ui.add_space(2.0);

    // ----- Lignes de tests -----
    for (index, test) in run.tests.iter().enumerate() {
        let row_h = 50.0;
        let (row_rect, _) = ui.allocate_exact_size(egui::vec2(width, row_h), Sense::hover());
        let painter = ui.painter_at(row_rect);
        if index % 2 == 1 {
            painter.rect_filled(row_rect, CornerRadius::same(8), theme::BG_SOFT);
        }
        let left = row_rect.left();
        let name_font = FontId::new(12.5, theme::bold_family());
        painter.text(
            egui::pos2(left + 10.0, row_rect.top() + 17.0),
            Align2::LEFT_CENTER,
            test.name.clone(),
            name_font,
            theme::TEXT,
        );
        let detail = format!("{} · poids {:.0} %", test.detail, test.weight * 100.0);
        let detail_font = FontId::new(10.0, FontFamily::Proportional);
        let detail_text = theme::fit_text(
            &painter,
            &detail,
            detail_font.clone(),
            (test_right_limit - 14.0).max(60.0),
        );
        painter.text(
            egui::pos2(left + 10.0, row_rect.top() + 35.0),
            Align2::LEFT_CENTER,
            detail_text,
            detail_font,
            theme::TEXT_MUTED,
        );

        let metric_font = FontId::new(11.5, FontFamily::Proportional);
        painter.text(
            egui::pos2(left + metric_mono_right, row_rect.center().y),
            Align2::RIGHT_CENTER,
            format_metric(test.single_metric, &test.unit),
            metric_font.clone(),
            theme::TEXT,
        );
        painter.text(
            egui::pos2(left + metric_multi_right, row_rect.center().y),
            Align2::RIGHT_CENTER,
            format_metric(test.multi_metric, &test.unit),
            metric_font,
            theme::TEXT,
        );
        let points_font = FontId::new(13.0, theme::bold_family());
        painter.text(
            egui::pos2(left + points_mono_right, row_rect.center().y),
            Align2::RIGHT_CENTER,
            format::score(test.single_score),
            points_font.clone(),
            theme::ACCENT,
        );
        painter.text(
            egui::pos2(left + points_multi_right, row_rect.center().y),
            Align2::RIGHT_CENTER,
            format::score(test.multi_score),
            points_font,
            theme::VIOLET,
        );
        painter.hline(row_rect.x_range(), row_rect.bottom(), Stroke::new(1.0, theme::DIVIDER));
    }

    // ----- Total -----
    ui.add_space(4.0);
    let (total_rect, _) = ui.allocate_exact_size(egui::vec2(width, 44.0), Sense::hover());
    let painter = ui.painter_at(total_rect);
    painter.rect_filled(total_rect, CornerRadius::same(9), theme::ACCENT_TINT);
    let left = total_rect.left();
    painter.text(
        egui::pos2(left + 10.0, total_rect.center().y),
        Align2::LEFT_CENTER,
        format!("Score total pondéré ({} tests)", run.tests.len()),
        FontId::new(12.0, theme::bold_family()),
        theme::ACCENT_DARK,
    );
    let total_font = FontId::new(15.0, theme::bold_family());
    painter.text(
        egui::pos2(left + points_mono_right, total_rect.center().y),
        Align2::RIGHT_CENTER,
        format::score(run.single),
        total_font.clone(),
        theme::ACCENT,
    );
    painter.text(
        egui::pos2(left + points_multi_right, total_rect.center().y),
        Align2::RIGHT_CENTER,
        format::score(run.multi),
        total_font,
        theme::VIOLET,
    );
}
