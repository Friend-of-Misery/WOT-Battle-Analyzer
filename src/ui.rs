use anyhow::{Context, Result};
use chrono::Local;
use eframe::egui::{self, Color32, RichText, Stroke, Vec2};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::mpsc,
    time::{Duration, Instant},
};
use wot_insights::{
    analysis::{self, Filter, TankRow},
    replay::Battle,
    stats::{self, Summary},
    vehicles,
};

pub(super) const ACCENT: Color32 = Color32::from_rgb(78, 176, 255);
pub(super) const GREEN: Color32 = Color32::from_rgb(72, 214, 140);
pub(super) const RED: Color32 = Color32::from_rgb(255, 112, 122);
pub(super) const CANVAS: Color32 = Color32::from_rgb(8, 10, 14);
pub(super) const SIDEBAR: Color32 = Color32::from_rgb(12, 15, 20);
pub(super) const CARD: Color32 = Color32::from_rgb(24, 30, 40);
pub(super) const BORDER: Color32 = Color32::from_rgb(78, 96, 120);
const MUTED: Color32 = Color32::from_rgb(214, 222, 232);
const TEXT: Color32 = Color32::WHITE;
const VIEWS: [&str; 16] = [
    "Übersicht",
    "Panzer",
    "Gefechte",
    "Karten",
    "Verlauf",
    "Einstellungen",
    "Verdienst",
    "Replay-Archiv",
    "SQL",
    "Schaden",
    "Spielersuche",
    "Info",
    "Gefechtsauswertung",
    "Sitzung",
    "Vergleich",
    "Zug",
];
const BATTLES_VIEW: usize = 2;
const NAV: &[(&str, &[usize])] = &[
    ("Auswertung", &[BATTLES_VIEW, 0, 1, 12, 3, 4, 13, 14, 15]),
    ("Begegnungen", &[9, 10]),
    ("Wirtschaft", &[6]),
    ("Verwaltung", &[7, 8, 5, 11]),
];

pub fn configure(ctx: &egui::Context) {
    // Use the installed Windows UI font; keep egui's fonts as glyph fallbacks.
    static UI_FONT: std::sync::OnceLock<Option<std::sync::Arc<egui::FontData>>> =
        std::sync::OnceLock::new();
    let font = UI_FONT.get_or_init(|| {
        let windows = std::env::var_os("WINDIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("C:/Windows"));
        std::fs::read(windows.join("Fonts/segoeui.ttf"))
            .ok()
            .map(|bytes| std::sync::Arc::new(egui::FontData::from_owned(bytes)))
    });
    if let Some(font) = font {
        let mut fonts = egui::FontDefinitions::default();
        fonts
            .font_data
            .insert("Segoe UI".into(), std::sync::Arc::clone(font));
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .insert(0, "Segoe UI".into());
        ctx.set_fonts(fonts);
    }
    ctx.set_theme(egui::Theme::Dark);
    let mut style = (*ctx.style()).clone();
    style.visuals = egui::Visuals::dark();
    style.visuals.panel_fill = CANVAS;
    style.visuals.window_fill = CARD;
    style.visuals.window_stroke = Stroke::new(1_f32, BORDER);
    style.visuals.window_corner_radius = egui::CornerRadius::same(8);
    style.visuals.menu_corner_radius = egui::CornerRadius::same(8);
    style.visuals.extreme_bg_color = Color32::from_rgb(6, 8, 12);
    style.visuals.faint_bg_color = Color32::from_rgb(32, 40, 52);
    style.visuals.code_bg_color = Color32::from_rgb(16, 20, 28);
    style.visuals.override_text_color = Some(TEXT);
    style.visuals.weak_text_color = Some(MUTED);
    style.visuals.hyperlink_color = ACCENT;
    style.visuals.selection.bg_fill = Color32::from_rgb(32, 68, 98);
    style.visuals.selection.stroke = Stroke::new(1_f32, ACCENT);
    let radius = egui::CornerRadius::same(6);
    for visuals in [
        &mut style.visuals.widgets.noninteractive,
        &mut style.visuals.widgets.inactive,
        &mut style.visuals.widgets.hovered,
        &mut style.visuals.widgets.active,
        &mut style.visuals.widgets.open,
    ] {
        visuals.corner_radius = radius;
    }
    style.visuals.widgets.noninteractive.fg_stroke.color = TEXT;
    style.visuals.widgets.inactive.fg_stroke.color = TEXT;
    style.visuals.widgets.open.fg_stroke.color = TEXT;
    style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(36, 46, 60);
    style.visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(36, 46, 60);
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1_f32, BORDER);
    style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(48, 66, 88);
    style.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(48, 66, 88);
    style.visuals.widgets.hovered.fg_stroke.color = TEXT;
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1_f32, ACCENT);
    style.visuals.widgets.active.bg_fill = Color32::from_rgb(32, 68, 98);
    style.visuals.widgets.active.weak_bg_fill = Color32::from_rgb(32, 68, 98);
    style.visuals.widgets.active.fg_stroke.color = TEXT;
    style.visuals.widgets.noninteractive.bg_fill = CARD;
    style.visuals.widgets.noninteractive.weak_bg_fill = CARD;
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1_f32, BORDER);
    style.visuals.widgets.open = style.visuals.widgets.active;
    style.visuals.widgets.open.bg_stroke = Stroke::new(1_f32, ACCENT);
    style.spacing.item_spacing = Vec2::new(10., 8.);
    style.spacing.button_padding = Vec2::new(12., 6.);
    ctx.set_style(style);
    typography(ctx, 17.);
}
fn typography(ctx: &egui::Context, size: f32) {
    let size = if size.is_finite() {
        size.clamp(14., 22.)
    } else {
        17.
    };
    let mut style = (*ctx.style()).clone();
    for (text_style, points) in [
        (egui::TextStyle::Body, size),
        (egui::TextStyle::Button, size),
        (egui::TextStyle::Small, size - 2.),
        (egui::TextStyle::Monospace, size - 1.),
        (egui::TextStyle::Heading, size + 7.),
    ] {
        let family = if text_style == egui::TextStyle::Monospace {
            egui::FontFamily::Monospace
        } else {
            egui::FontFamily::Proportional
        };
        style
            .text_styles
            .insert(text_style, egui::FontId::new(points, family));
    }
    style.spacing.interact_size.y = size + 10.;
    style.spacing.item_spacing.y = 8.;
    ctx.set_style(style);
}
pub fn value(n: Option<f64>, suffix: &str) -> String {
    n.map(|v| wot_insights::tr_format!("{v:.1}{suffix}"))
        .unwrap_or_else(|| "–".into())
}
fn integer(n: Option<i64>) -> String {
    n.map(|v| money(Some(v as f64)))
        .unwrap_or_else(|| "–".into())
}
pub fn tank_name(tank: &str) -> String {
    if let Some(name)=wot_insights::vehicle_names::display(tank,&crate::i18n::language()) {return name;}
    let tank = tank.split_once('-').map(|(_, t)| t).unwrap_or(tank);
    let tank = tank
        .split_once('_')
        .filter(|(code, _)| code.chars().any(|c| c.is_ascii_digit()))
        .map(|(_, name)| name)
        .unwrap_or(tank);
    tank.replace('_', " ")
}
pub(super) fn signed(value: Option<f64>, suffix: &str) -> (String, Color32) {
    let Some(value) = value else {
        return ("–".into(), MUTED);
    };
    let color = if value > 0.05 {
        GREEN
    } else if value < -0.05 {
        RED
    } else {
        MUTED
    };
    let sign = if value > 0. { "+" } else { "" };
    (format!("{sign}{value:.1}{suffix}"), color)
}
pub(super) fn surface<R>(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1_f32, BORDER))
        .corner_radius(8.)
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| body(ui))
        .inner
}
fn nav_item(ui: &mut egui::Ui, selected: bool, label: &str) -> bool {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 32.), egui::Sense::click());
    let fill = if selected {
        Color32::from_rgb(28, 58, 82)
    } else if response.hovered() {
        Color32::from_rgb(32, 39, 50)
    } else {
        Color32::TRANSPARENT
    };
    if fill != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, 6., fill);
    }
    if selected {
        ui.painter().rect_filled(
            egui::Rect::from_min_size(rect.min, Vec2::new(3., rect.height())),
            2.,
            ACCENT,
        );
    }
    ui.painter().text(
        rect.left_center() + Vec2::new(14., 0.),
        egui::Align2::LEFT_CENTER,
        crate::i18n::text(label),
        egui::FontId::proportional(15.),
        if selected { TEXT } else { MUTED },
    );
response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}
fn page_header(ui: &mut egui::Ui, title: &str, detail: Option<String>) {
    ui.horizontal(|ui| {
        ui.heading(crate::i18n::rich(title));
        if let Some(detail) = detail {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(crate::i18n::widget(RichText::new(detail).color(MUTED)));
            });
        }
    });
    ui.separator();
    ui.add_space(4.);
}
fn wr_color(wr: Option<f64>) -> Color32 {
    match wr {
        Some(v) if v >= 50. => GREEN,
        Some(_) => RED,
        None => MUTED,
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Sort {
    Name,
    Date,
    Battles,
    Winrate,
    Damage,
    Assist,
    Kills,
    Xp,
    Credits,
    Net,
    CleanNet,
    UnboostedNet,
    TotalNet,
    Expenses,
    Shots,
    Hits,
    Penetrations,
    HitRate,
    PenetrationRate,
    PenetrationPerShot,
    Duration,
    Recent,
    RecentWinrate,
    RecentDamage,
    DeltaDamage,
    DeltaWinrate,
    Mark,
    Spot,
    Track,
    Stun,
    Survival,
    Blocked,
    Higher,
    Ammo,
}
#[derive(Clone, Copy)]
struct Sorting {
    column: Sort,
    descending: bool,
}
impl Sorting {
    fn heading(&mut self, ui: &mut egui::Ui, label: &str, column: Sort) {
        let label = crate::i18n::text(label);
        let suffix = if self.column == column {
            if self.descending { " ↓" } else { " ↑" }
        } else {
            ""
        };
        if ui
            .selectable_label(
                self.column == column,
                crate::i18n::widget(wot_insights::tr_format!("{label}{suffix}")),
            )
            .clicked()
        {
            if self.column == column {
                self.descending = !self.descending;
            } else {
                self.column = column;
                self.descending = column != Sort::Name;
            }
        }
    }
}
use wot_insights::scan::Loaded;
type CleanupResult = Result<(usize, u64, Vec<String>)>;

pub struct App {
    pub(crate) logo: Option<egui::TextureHandle>,
    preferences: Preferences,
    settings_path: PathBuf,
    database: PathBuf,
    battles: Vec<Battle>,
    worker: std::sync::Arc<std::sync::Mutex<wot_insights::scan::Worker>>,
    receiver: Option<mpsc::Receiver<Result<Loaded>>>,
    last_scan: Instant,
    last_success: Option<String>,
    message: String,
    import_failed: bool,
    errors: Vec<String>,
    tank_sort: Sorting,
    battle_sort: Sorting,
    finance_sort: Sorting,
    page: usize,
    selected: Option<String>,
    details: crate::details_view::State,
    match_view: crate::match_view::State,
    cleanup_candidates: Vec<wot_insights::archive::Candidate>,
    cleanup_folder: String,
    cleanup_confirmed: bool,
    cleanup_message: String,
    cleanup_receiver: Option<mpsc::Receiver<CleanupResult>>,
    sql: crate::sql_view::State,
    damage_view: crate::interaction_view::State,
    player_view: crate::interaction_view::State,
}
impl App {
    pub fn new(game: PathBuf, replays: PathBuf, database: PathBuf) -> Self {
        let settings_path = database.with_file_name("settings.json");
        let settings = if settings_path.exists() {
            Preferences::load(&settings_path)
        } else {
            Ok(Preferences::default())
        };
        let settings_error = settings
            .as_ref()
            .err()
            .map(|e| wot_insights::tr_format!("Einstellungen konnten nicht geladen werden: {e:#}"));
        let mut preferences = settings.unwrap_or_default();
        if preferences.game_folder.is_empty() || std::env::var_os("WOT_GAME_DIR").is_some() {
            preferences.game_folder = game.to_string_lossy().into_owned();
        }
        if preferences.replay_folder.is_empty() || std::env::var_os("WOT_REPLAY_DIR").is_some() {
            preferences.replay_folder = replays.to_string_lossy().into_owned();
        }

        let mut app = Self {
            logo: None,
            preferences,
            settings_path,
            database,
            battles: Vec::new(),
            worker: Default::default(),
            receiver: None,
            last_scan: Instant::now(),
            last_success: None,
            message: String::new(),
            import_failed: false,
            errors: settings_error.into_iter().collect(),
            tank_sort: Sorting {
                column: Sort::Battles,
                descending: true,
            },
            battle_sort: Sorting {
                column: Sort::Date,
                descending: true,
            },
            finance_sort: Sorting {
                column: Sort::CleanNet,
                descending: true,
            },
            page: 0,
            selected: None,
            details: Default::default(),
            match_view: Default::default(),
            cleanup_candidates: Vec::new(),
            cleanup_folder: String::new(),
            cleanup_confirmed: false,
            cleanup_message: String::new(),
            cleanup_receiver: None,
            sql: Default::default(),
            damage_view: Default::default(),
            player_view: Default::default(),
        };
        if app.preferences.filter.player.is_empty() {
            app.preferences.filter.player = app
                .battles
                .first()
                .map(|b| b.player.clone())
                .unwrap_or_default();
        }
        // Show persisted battles before checking files or updating archive projections.
        app.scan_with_import(false);
        app
    }
    fn render(&mut self, ctx: &egui::Context) {
        crate::i18n::set_language(&self.preferences.language);
        if ctx.style().text_styles[&egui::TextStyle::Body].size != self.preferences.font_size {
            typography(ctx, self.preferences.font_size);
        }
        let previous = self.preferences.clone();
        egui::SidePanel::left("navigation")
            .exact_width(248.)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(SIDEBAR)
                    .inner_margin(egui::Margin::symmetric(12, 10)),
            )
            .show(ctx, |ui| {
                ui.add_space(4.);
                ui.horizontal(|ui| {
                    if let Some(logo) = &self.logo {
                        ui.image((logo.id(), Vec2::splat(32.)));
                    }
                    ui.vertical(|ui| {
                        ui.label(crate::i18n::widget(
                            RichText::new(wot_insights::brand::NAME).size(15.).strong(),
                        ));
                        ui.label(crate::i18n::widget(
                            RichText::new(env!("CARGO_PKG_VERSION")).small().color(MUTED),
                        ));
                    });
                });
                ui.add_space(8.);
                egui::ScrollArea::vertical()
                    .id_salt("nav_scroll")
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.;
                        for (section, views) in NAV {
                            ui.add_space(10.);
                            ui.label(crate::i18n::widget(
                                RichText::new(crate::i18n::text(*section))
                                    .small()
                                    .strong()
                                    .color(ACCENT),
                            ));
                            for view in *views {
                                if *view == 8 && !self.preferences.sql_enabled {
                                    continue;
                                }
                                if nav_item(ui, self.preferences.view == *view, VIEWS[*view]) {
                                    self.preferences.view = *view;
                                }
                            }
                        }
                    });
            });
        egui::TopBottomPanel::bottom("status")
            .frame(
                egui::Frame::new()
                    .fill(SIDEBAR)
                    .inner_margin(egui::Margin::symmetric(14, 8)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (label, color) = if self.import_failed {
                        ("● Importfehler", RED)
                    } else if self.receiver.is_some() {
                        ("● Aktualisiere …", ACCENT)
                    } else if self.preferences.automatic {
                        ("● Import aktiv", GREEN)
                    } else {
                        ("● Pausiert", MUTED)
                    };
                    ui.colored_label(
                        color,
                        egui::RichText::from(crate::i18n::rich(label)).strong(),
                    );
                    ui.separator();
                    ui.label(crate::i18n::widget(&self.message));
                    if let Some(time) = &self.last_success {
                        ui.weak(wot_insights::tr_format!("Stand {time}"));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(
                                self.receiver.is_none(),
                                egui::Button::new(crate::i18n::widget("Jetzt einlesen")),
                            )
                            .clicked()
                        {
                            self.scan();
                        }
                    });
                });
            });
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(CANVAS)
                    .inner_margin(egui::Margin::symmetric(16, 12)),
            )
            .show(ctx, |ui| {
            let analysis = !matches!(self.preferences.view, 5 | 7 | 8 | 9 | 10 | 11);
            if !analysis {
                page_header(ui, VIEWS[self.preferences.view], None);
                match self.preferences.view {
                    11 => self.info(ui),
                    5 => self.settings(ui),
                    7 => self.replay_archive(ui),
                    8 => self.sql.show(ui, &self.database),
                    9 => self.damage_view.show(ui, &self.database, true, &mut self.selected),
                    _ => self.player_view.show(ui, &self.database, false, &mut self.selected),
                }
                return;
            }
            let filtered = analysis::filter(
                &self.battles,
                &self.preferences.filter,
                &self.preferences.favorites,
                Local::now().date_naive(),
            );
            let total = stats::summarize(filtered.iter().copied());
            let detail = match self.preferences.view {
                13 => "Letzte Sitzung, ohne Panzer- oder Datumsfilter".to_string(),
                14 => wot_insights::tr_format!(
                    "Letzte {} gegen die {} davor, ohne Datumsfilter",
                    self.preferences.compare_count,
                    self.preferences.compare_count
                ),
                _ => wot_insights::tr_format!(
                    "{} Gefechte · {} Endergebnisse · {} offen",
                    total.count,
                    total.known_results,
                    total.count - total.known_results
                ),
            };
            page_header(ui, VIEWS[self.preferences.view], Some(detail));
            ui.weak(crate::i18n::rich(
                "Zufallsgefechte aus deinen gespeicherten Replays – keine vollständige Kontostatistik.",
            ));
            ui.add_space(8.);
            surface(ui, |ui| filters(ui, &self.battles, &mut self.preferences));
            ui.add_space(10.);
            if self.preferences.view == 13 {
                session_view(
                    ui,
                    &self.battles,
                    &self.preferences.filter.player,
                    &mut self.selected,
                );
                return;
            }
            if self.preferences.view == 14 {
                compare_view(ui, &self.battles, &mut self.preferences);
                return;
            }
            if filtered.is_empty() {
                ui.label(crate::i18n::widget(
                    "Keine Gefechte für diese Filter. Zeitraum, Favoriten und Datenquelle prüfen.",
                ));
                return;
            }
            match self.preferences.view {
                0=>overview(ui,&filtered,&total,&mut self.selected),
                1=>tank_table(ui,&filtered,&self.battles,&mut self.preferences,&mut self.tank_sort),
                2 => battle_table(
                    ui,
                    &filtered,
                    &mut self.preferences.columns,
                    &mut self.preferences.open_results_only,
                    &mut self.battle_sort,
                    &mut self.page,
                    &mut self.selected,
                ),
                3 => {
                    surface(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.selectable_value(&mut self.preferences.map_mode, 0, crate::i18n::widget("Karte × Klasse"));
                            ui.selectable_value(&mut self.preferences.map_mode, 1, crate::i18n::widget("Karten-Rangliste"));
                            ui.selectable_value(&mut self.preferences.map_mode, 2, crate::i18n::widget("Karte × Panzer"));
                            ui.separator();
                            ui.label(crate::i18n::widget("Mind. Endergebnisse"));
                            ui.add(egui::DragValue::new(&mut self.preferences.minimum).range(1..=500));
                        });
                    });
                    ui.add_space(8.);
                    if self.preferences.map_mode==0{crate::maps_view::heatmap(ui,&filtered,self.preferences.minimum,&mut self.preferences.map_metric);}
                    else if self.preferences.map_mode==1{crate::maps_view::ranking(ui,&filtered,self.preferences.minimum);}
                    else{crate::maps_view::by_tank(ui,&filtered,self.preferences.minimum);}
                }
                12=>self.match_view.show(ui,&self.database,&filtered,&mut self.selected),
                6=>finance_view(ui,&filtered,&total,&mut self.preferences,&mut self.finance_sort),
                15=>platoon_view(ui,&filtered,&mut self.preferences,&self.database),
                _=>trend_view(ui,&filtered,&mut self.preferences.trend_metric),
            }
        });
        if let Some(key) = &self.selected {
            if let Some(battle) = self.battles.iter().find(|b| b.key == *key) {
                self.details.select(&self.database, battle);
                self.details.minimized = false;
                if !self.details.window(ctx, battle, &self.preferences.player_search) {
                    self.selected = None;
                }
            } else {
                self.selected = None;
            }
        } else if self.details.minimized {
            self.selected = self.details.restore_bar(ctx);
        }
        if self.preferences.filter != previous.filter {
            self.page = 0;
        }
        if self.preferences != previous
            && let Err(e) = self.preferences.save(&self.settings_path)
        {
            self.message = wot_insights::tr_format!("Speichern fehlgeschlagen: {e:#}");
        }
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.poll();
        ctx.request_repaint_after(Duration::from_millis(500));
        self.render(ctx);
    }
}

mod detail_window;
mod preferences;
use preferences::{Columns, Preferences};
mod background;
mod settings;
mod trends;
use trends::*;
mod finance;
use finance::*;
mod battles;
use battles::*;
mod tanks;
use tanks::*;
mod tank_modes;
mod review;
use review::*;
mod overview;
use overview::*;
mod filters;
use filters::*;
#[cfg(test)]
mod tests;

mod info;
