#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod archive_ops;
mod audio_info;
mod cli;
mod doc_info;
mod file_ops;
mod geo_cities;
mod hash_utils;
mod image_ops;
mod lister_ops;
mod media_info;
mod photo_meta;
mod rename_engine;
mod scanner;
mod search_ops;
mod split_ops;
mod time_ops;
mod updater;

pub(crate) use rename_engine::decompose_timestamp;

use archive_ops::{ArchiveEntryInfo, ArchiveJob, ArchiveMsg, ArchiveOp};
use eframe::egui;
use egui_extras::{Column, TableBuilder};
use file_ops::{
    CompareStatus, ConflictPolicy, FolderSizeJob, FolderSizeMsg, SyncActionKind, SyncDirection,
    SyncPlanItem, TransferJob, TransferMode, TransferMsg,
};
use hash_utils::{DupScanMsg, DuplicateGroup, HashJob, HashJobMsg, HashResultRow};
use image_ops::{
    ImgConvertFormat, ImgConvertJob, ImgConvertMsg, ImgConvertOptions, SimScanJob, SimScanMsg,
    SimilarPhotoGroup,
};
use lister_ops::{DiffKind, DiffRow, ListerEncoding, ListerMode, SyntaxTokenKind};
use rename_engine::{
    build_rollback_bat, compute_preview, default_rule_order, execute_rename_batch,
    execute_undo_batch, format_timestamp, load_presets_json, save_presets_json, CaseMode,
    ConditionMode, ExtMode, FsEntry, FullPreset, HashCache, Lang, NumMode, NumStyle, PreviewRow,
    RenameConfig, ReplaceStep, RowIssue, RuleStage, SizeFilterMode, SortField, StatusFilter,
    TranslitMode, UndoBatch,
};
use split_ops::{SplitOpJob, SplitOpMsg};
use scanner::{ScanJob, ScanMsg};
use search_ops::{SearchJob, SearchMsg, SearchQuery};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use time_ops::TimestampMode;
use updater::{UpdateCheckState, UpdateInfo};

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const APP_LICENSE: &str = match option_env!("CARGO_PKG_LICENSE") {
    Some(lic) if !lic.is_empty() => lic,
    _ => "GPL-3.0-only",
};
const GITHUB_REPO_URL: &str = match option_env!("CARGO_PKG_REPOSITORY") {
    Some(url) if !url.is_empty() => url,
    _ => "https://github.com/pirotehnikng-cloud/ReStem",
};

fn main() -> eframe::Result<()> {
    let args: Vec<String> = env::args().collect();
    let cli_dir = match cli::handle_cli_args(&args, APP_VERSION) {
        cli::CliAction::ExitCode(code) => std::process::exit(code),
        cli::CliAction::LaunchGui(dir) => dir,
    };

    let icon = build_app_icon();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(format!(
                "ReStem v{} — Пакетное переименование файлов и папок",
                APP_VERSION
            ))
            .with_inner_size([1440.0, 880.0])
            .with_min_inner_size([960.0, 600.0])
            .with_drag_and_drop(true)
            .with_icon(Arc::new(icon)),
        ..Default::default()
    };

    eframe::run_native(
        "ReStem",
        options,
        Box::new(move |cc| {
            setup_custom_fonts(&cc.egui_ctx);
            let mut app = ReStemApp::default();
            app.load_settings();
            apply_theme_and_style(&cc.egui_ctx, app.dark_mode);
            cc.egui_ctx.set_pixels_per_point(app.ui_scale);
            if app.check_updates {
                app.trigger_update_check(&cc.egui_ctx);
            }
            app.load_session(&cc.egui_ctx);
            if let Some(dir) = cli_dir {
                app.open_dir_in_pane(0, dir, &cc.egui_ctx);
            }
            Ok(Box::new(app))
        }),
    )
}

fn setup_custom_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    if let Ok(segoe_bytes) = fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts.font_data.insert(
            "segoe_ui".to_owned(),
            egui::FontData::from_owned(segoe_bytes).into(),
        );
        if let Some(vec) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
            vec.insert(0, "segoe_ui".to_owned());
        }
    }

    if let Ok(consolas_bytes) = fs::read(r"C:\Windows\Fonts\consola.ttf") {
        fonts.font_data.insert(
            "consolas".to_owned(),
            egui::FontData::from_owned(consolas_bytes).into(),
        );
        if let Some(vec) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
            vec.insert(0, "consolas".to_owned());
        }
    }

    for (key, path) in [
        ("segoe_emoji", r"C:\Windows\Fonts\seguiemj.ttf"),
        ("segoe_symbol", r"C:\Windows\Fonts\seguisym.ttf"),
    ] {
        if let Ok(bytes) = fs::read(path) {
            fonts
                .font_data
                .insert(key.to_owned(), egui::FontData::from_owned(bytes).into());
            if let Some(vec) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                vec.push(key.to_owned());
            }
            if let Some(vec) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
                vec.push(key.to_owned());
            }
        }
    }

    ctx.set_fonts(fonts);
}

fn apply_theme_and_style(ctx: &egui::Context, dark_mode: bool) {
    let mut style = (*ctx.style()).clone();
    style.text_styles = [
        (
            egui::TextStyle::Heading,
            egui::FontId::new(17.5, egui::FontFamily::Proportional),
        ),
        (
            egui::TextStyle::Body,
            egui::FontId::new(14.5, egui::FontFamily::Proportional),
        ),
        (
            egui::TextStyle::Button,
            egui::FontId::new(14.0, egui::FontFamily::Proportional),
        ),
        (
            egui::TextStyle::Monospace,
            egui::FontId::new(13.0, egui::FontFamily::Monospace),
        ),
        (
            egui::TextStyle::Small,
            egui::FontId::new(12.5, egui::FontFamily::Proportional),
        ),
    ]
    .into();

    style.spacing.item_spacing = egui::vec2(7.0, 5.5);
    style.spacing.button_padding = egui::vec2(7.5, 4.0);

    let mut visuals = if dark_mode {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };

    if dark_mode {
        visuals.override_text_color = Some(egui::Color32::from_rgb(235, 240, 245));
        visuals.panel_fill = egui::Color32::from_rgb(20, 23, 30);
        visuals.window_fill = egui::Color32::from_rgb(28, 32, 42);
        visuals.extreme_bg_color = egui::Color32::from_rgb(14, 16, 22);
        visuals.faint_bg_color = egui::Color32::from_rgb(26, 31, 40);
        visuals.widgets.noninteractive.bg_stroke =
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(48, 55, 70));
        visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(38, 44, 56);
        visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(50, 60, 78);
        visuals.selection.bg_fill = egui::Color32::from_rgb(25, 110, 195);
    } else {
        visuals.override_text_color = Some(egui::Color32::from_rgb(22, 26, 34));
        visuals.panel_fill = egui::Color32::from_rgb(242, 244, 248);
        visuals.window_fill = egui::Color32::from_rgb(255, 255, 255);
        visuals.extreme_bg_color = egui::Color32::from_rgb(255, 255, 255);
        visuals.faint_bg_color = egui::Color32::from_rgb(233, 237, 244);
        visuals.widgets.noninteractive.bg_stroke =
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(210, 216, 226));
        visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(228, 233, 241);
        visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(210, 220, 235);
        visuals.selection.bg_fill = egui::Color32::from_rgb(18, 118, 215);
    }

    style.visuals = visuals;
    ctx.set_style(style);
}

fn card_frame(dark_mode: bool) -> egui::Frame {
    let (fill, stroke_col) = if dark_mode {
        (
            egui::Color32::from_rgb(30, 35, 45),
            egui::Color32::from_rgb(48, 56, 72),
        )
    } else {
        (
            egui::Color32::from_rgb(255, 255, 255),
            egui::Color32::from_rgb(218, 224, 234),
        )
    };

    egui::Frame::none()
        .fill(fill)
        .rounding(8.0)
        .stroke(egui::Stroke::new(1.0_f32, stroke_col))
        .inner_margin(egui::Margin::same(10.0))
}

fn pane_card_frame(dark_mode: bool, is_active: bool, show_active_border: bool) -> egui::Frame {
    let fill = if dark_mode {
        egui::Color32::from_rgb(30, 35, 45)
    } else {
        egui::Color32::from_rgb(255, 255, 255)
    };
    let (stroke_w, stroke_col) = if show_active_border && is_active {
        if dark_mode {
            (2.0_f32, egui::Color32::from_rgb(45, 165, 245))
        } else {
            (2.0_f32, egui::Color32::from_rgb(18, 118, 215))
        }
    } else if dark_mode {
        (1.0_f32, egui::Color32::from_rgb(48, 56, 72))
    } else {
        (1.0_f32, egui::Color32::from_rgb(218, 224, 234))
    };

    egui::Frame::none()
        .fill(fill)
        .rounding(8.0)
        .stroke(egui::Stroke::new(stroke_w, stroke_col))
        .inner_margin(egui::Margin::same(8.0))
}

fn section_title(ui: &mut egui::Ui, text: &str, dark_mode: bool) {
    let color = if dark_mode {
        egui::Color32::from_rgb(95, 175, 255)
    } else {
        egui::Color32::from_rgb(15, 90, 185)
    };
    ui.label(egui::RichText::new(text).strong().size(15.0).color(color));
}

fn build_app_icon() -> egui::IconData {
    let width = 32;
    let height = 32;
    let mut rgba = vec![0u8; width * height * 4];

    for y in 0..height {
        for x in 0..width {
            let idx = (y * width + x) * 4;
            let dx = (x as f32 - 15.5).abs();
            let dy = (y as f32 - 15.5).abs();

            if dx < 14.5
                && dy < 14.5
                && (dx < 11.5 || dy < 11.5 || (dx - 11.5).hypot(dy - 11.5) <= 3.0)
            {
                rgba[idx] = 20;
                rgba[idx + 1] = 30;
                rgba[idx + 2] = 48;
                rgba[idx + 3] = 255;

                let in_left_stem = (8..=12).contains(&x) && (7..=24).contains(&y);
                let in_top_bar = (12..=20).contains(&x) && (7..=10).contains(&y);
                let in_mid_bar = (12..=20).contains(&x) && (14..=17).contains(&y);
                let in_right_loop = (19..=23).contains(&x) && (9..=15).contains(&y);
                let in_leg = (17..=24).contains(&y) && ((x as i32 - (y as i32 - 3)).abs() <= 2);

                if in_left_stem || in_top_bar || in_mid_bar || in_right_loop || in_leg {
                    let t = y as f32 / 32.0;
                    rgba[idx] = (15.0 + t * 25.0) as u8;
                    rgba[idx + 1] = (185.0 + t * 35.0) as u8;
                    rgba[idx + 2] = (215.0 - t * 85.0) as u8;
                    rgba[idx + 3] = 255;
                }
            }
        }
    }

    egui::IconData {
        rgba,
        width: width as u32,
        height: height as u32,
    }
}

fn build_diff_layout_job(
    old_name: &str,
    new_name: &str,
    is_new_column: bool,
    dark_mode: bool,
) -> egui::text::LayoutJob {
    let old_chars: Vec<char> = old_name.chars().collect();
    let new_chars: Vec<char> = new_name.chars().collect();

    let mut pref = 0;
    while pref < old_chars.len()
        && pref < new_chars.len()
        && old_chars[pref] == new_chars[pref]
    {
        pref += 1;
    }

    let mut suff = 0;
    while suff < (old_chars.len() - pref)
        && suff < (new_chars.len() - pref)
        && old_chars[old_chars.len() - 1 - suff] == new_chars[new_chars.len() - 1 - suff]
    {
        suff += 1;
    }

    let base_fg = if dark_mode {
        egui::Color32::from_rgb(230, 235, 242)
    } else {
        egui::Color32::from_rgb(25, 30, 40)
    };

    let font_id = egui::FontId::new(14.5, egui::FontFamily::Proportional);
    let base_fmt = egui::TextFormat {
        font_id: font_id.clone(),
        color: base_fg,
        ..Default::default()
    };

    let mut job = egui::text::LayoutJob::default();

    if is_new_column {
        let (hl_bg, hl_fg) = if dark_mode {
            (
                egui::Color32::from_rgb(20, 95, 62),
                egui::Color32::from_rgb(145, 255, 195),
            )
        } else {
            (
                egui::Color32::from_rgb(195, 242, 215),
                egui::Color32::from_rgb(8, 95, 45),
            )
        };

        let p1: String = new_chars[..pref].iter().collect();
        let p2: String = new_chars[pref..new_chars.len() - suff].iter().collect();
        let p3: String = new_chars[new_chars.len() - suff..].iter().collect();

        if !p1.is_empty() {
            job.append(&p1, 0.0, base_fmt.clone());
        }
        if !p2.is_empty() {
            job.append(
                &p2,
                0.0,
                egui::TextFormat {
                    font_id: font_id.clone(),
                    color: hl_fg,
                    background: hl_bg,
                    ..Default::default()
                },
            );
        }
        if !p3.is_empty() {
            job.append(&p3, 0.0, base_fmt);
        }
    } else {
        let (del_bg, del_fg) = if dark_mode {
            (
                egui::Color32::from_rgb(90, 30, 35),
                egui::Color32::from_rgb(255, 155, 155),
            )
        } else {
            (
                egui::Color32::from_rgb(252, 215, 215),
                egui::Color32::from_rgb(155, 20, 25),
            )
        };

        let p1: String = old_chars[..pref].iter().collect();
        let p2: String = old_chars[pref..old_chars.len() - suff].iter().collect();
        let p3: String = old_chars[old_chars.len() - suff..].iter().collect();

        if !p1.is_empty() {
            job.append(&p1, 0.0, base_fmt.clone());
        }
        if !p2.is_empty() {
            job.append(
                &p2,
                0.0,
                egui::TextFormat {
                    font_id: font_id.clone(),
                    color: del_fg,
                    background: del_bg,
                    strikethrough: egui::Stroke::new(1.0_f32, del_fg),
                    ..Default::default()
                },
            );
        }
        if !p3.is_empty() {
            job.append(&p3, 0.0, base_fmt);
        }
    }

    job
}

fn texture_from_memory(
    ctx: &egui::Context,
    id: &str,
    bytes: &[u8],
    max_dim: u32,
) -> Option<(egui::TextureHandle, egui::Vec2)> {
    let img = image::load_from_memory(bytes).ok()?;
    let thumb = img.thumbnail(max_dim, max_dim);
    let rgba = thumb.to_rgba8();
    let tw = rgba.width() as usize;
    let th = rgba.height() as usize;
    let color_img =
        egui::ColorImage::from_rgba_unmultiplied([tw, th], rgba.as_flat_samples().as_slice());
    let tex = ctx.load_texture(id, color_img, egui::TextureOptions::LINEAR);
    Some((tex, egui::vec2(tw as f32, th as f32)))
}

fn open_in_system(path: &Path) {
    #[cfg(windows)]
    {
        let _ = Command::new("explorer").arg(path).spawn();
    }
    #[cfg(not(windows))]
    let _ = path;
}

fn reveal_in_system(path: &Path) {
    #[cfg(windows)]
    {
        let _ = Command::new("explorer")
            .arg(format!("/select,{}", path.display()))
            .spawn();
    }
    #[cfg(not(windows))]
    let _ = path;
}

fn format_disk_bytes(bytes: u64) -> String {
    let kb = bytes as f64 / 1024.0;
    let mb = kb / 1024.0;
    let gb = mb / 1024.0;
    if gb >= 1.0 {
        format!("{:.1} GB", gb)
    } else if mb >= 1.0 {
        format!("{:.0} MB", mb)
    } else {
        format!("{:.0} KB", kb)
    }
}

fn open_url_in_browser(url: &str) {
    #[cfg(windows)]
    {
        let _ = Command::new("explorer").arg(url).spawn();
    }
    #[cfg(not(windows))]
    let _ = url;
}

fn settings_file_path() -> PathBuf {
    if let Ok(appdata) = env::var("APPDATA") {
        let dir = PathBuf::from(appdata).join("ReStem");
        let _ = fs::create_dir_all(&dir);
        dir.join("restem_settings.ini")
    } else {
        PathBuf::from("restem_settings.ini")
    }
}

fn session_json_path() -> PathBuf {
    if let Ok(appdata) = env::var("APPDATA") {
        let dir = PathBuf::from(appdata).join("ReStem");
        let _ = fs::create_dir_all(&dir);
        dir.join("restem_session.json")
    } else {
        PathBuf::from("restem_session.json")
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct HotkeyBinding {
    ctrl: bool,
    alt: bool,
    shift: bool,
    key: String,
}

impl HotkeyBinding {
    fn new(ctrl: bool, alt: bool, shift: bool, key: &str) -> Self {
        Self {
            ctrl,
            alt,
            shift,
            key: key.to_string(),
        }
    }

    fn matches(&self, i: &egui::InputState) -> bool {
        if i.modifiers.ctrl != self.ctrl
            || i.modifiers.alt != self.alt
            || i.modifiers.shift != self.shift
        {
            return false;
        }
        let Some(k) = parse_egui_key(&self.key) else {
            return false;
        };
        i.key_pressed(k)
    }

    fn label(&self) -> String {
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        parts.push(&self.key);
        parts.join("+")
    }
}

fn parse_egui_key(name: &str) -> Option<egui::Key> {
    match name {
        "Q" => Some(egui::Key::Q),
        "M" => Some(egui::Key::M),
        "P" => Some(egui::Key::P),
        "K" => Some(egui::Key::K),
        "D" => Some(egui::Key::D),
        "T" => Some(egui::Key::T),
        "W" => Some(egui::Key::W),
        "R" => Some(egui::Key::R),
        "O" => Some(egui::Key::O),
        "Z" => Some(egui::Key::Z),
        "U" => Some(egui::Key::U),
        "F2" => Some(egui::Key::F2),
        "F3" => Some(egui::Key::F3),
        "F4" => Some(egui::Key::F4),
        "F5" => Some(egui::Key::F5),
        "F6" => Some(egui::Key::F6),
        "F7" => Some(egui::Key::F7),
        "F8" => Some(egui::Key::F8),
        "F9" => Some(egui::Key::F9),
        "2" => Some(egui::Key::Num2),
        "Enter" => Some(egui::Key::Enter),
        _ => None,
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct HotkeyConfig {
    #[serde(default = "hk_quick_view")]
    quick_view: HotkeyBinding,
    #[serde(default = "hk_mask")]
    mask: HotkeyBinding,
    #[serde(default = "hk_search")]
    search: HotkeyBinding,
    #[serde(default = "hk_cmd_palette")]
    cmd_palette: HotkeyBinding,
    #[serde(default = "hk_dual")]
    dual_pane: HotkeyBinding,
    #[serde(default = "hk_pack")]
    pack: HotkeyBinding,
    #[serde(default = "hk_unpack")]
    unpack: HotkeyBinding,
    #[serde(default = "hk_lister")]
    lister: HotkeyBinding,
    #[serde(default = "hk_diff")]
    diff: HotkeyBinding,
    #[serde(default = "hk_apply")]
    apply: HotkeyBinding,
}

fn hk_quick_view() -> HotkeyBinding { HotkeyBinding::new(true, false, false, "Q") }
fn hk_mask() -> HotkeyBinding { HotkeyBinding::new(true, false, false, "M") }
fn hk_search() -> HotkeyBinding { HotkeyBinding::new(false, true, false, "F7") }
fn hk_cmd_palette() -> HotkeyBinding { HotkeyBinding::new(true, false, false, "P") }
fn hk_dual() -> HotkeyBinding { HotkeyBinding::new(true, false, false, "2") }
fn hk_pack() -> HotkeyBinding { HotkeyBinding::new(false, true, false, "F5") }
fn hk_unpack() -> HotkeyBinding { HotkeyBinding::new(false, true, false, "F9") }
fn hk_lister() -> HotkeyBinding { HotkeyBinding::new(false, false, false, "F3") }
fn hk_diff() -> HotkeyBinding { HotkeyBinding::new(false, false, true, "F3") }
fn hk_apply() -> HotkeyBinding { HotkeyBinding::new(true, false, false, "Enter") }

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            quick_view: hk_quick_view(),
            mask: hk_mask(),
            search: hk_search(),
            cmd_palette: hk_cmd_palette(),
            dual_pane: hk_dual(),
            pack: hk_pack(),
            unpack: hk_unpack(),
            lister: hk_lister(),
            diff: hk_diff(),
            apply: hk_apply(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
struct FolderRule {
    #[serde(default)]
    folder_pattern: String,
    #[serde(default)]
    preset_title: String,
    #[serde(default)]
    auto_apply: bool,
}

#[derive(Serialize, Deserialize, Default)]
struct SessionState {
    #[serde(default)]
    bookmarks: Vec<PathBuf>,
    #[serde(default)]
    pane_tabs: [Vec<PathBuf>; 2],
    #[serde(default)]
    pane_active_tab: [usize; 2],
    #[serde(default)]
    active_pane: usize,
    #[serde(default)]
    folder_rules: Vec<FolderRule>,
    #[serde(default)]
    hist_find: Vec<String>,
    #[serde(default)]
    hist_replace: Vec<String>,
    #[serde(default)]
    hist_prefix: Vec<String>,
    #[serde(default)]
    hist_suffix: Vec<String>,
    #[serde(default)]
    hotkeys: HotkeyConfig,
}

struct FilePane {
    current_dir: Option<PathBuf>,
    path_input: String,
    tabs: Vec<PathBuf>,
    active_tab: usize,
    history: Vec<PathBuf>,
    history_pos: usize,
    cursor_idx: usize,
    last_clicked_idx: Option<usize>,
    disk_space: Option<(u64, u64)>,
    is_search_results: bool,

    subfolders: Vec<PathBuf>,
    all_entries: Vec<FsEntry>,
    preview_rows: Vec<PreviewRow>,
    excluded_paths: HashSet<PathBuf>,
    manual_overrides: HashMap<PathBuf, String>,
    hash_cache: HashCache,
    scan_job: Option<ScanJob>,
    folder_sizes: HashMap<PathBuf, u64>,
    folder_size_job: Option<FolderSizeJob>,

    sort_field: SortField,
    sort_asc: bool,
    folders_first: bool,

    search_query: String,
    search_regex: bool,
    search_case_sensitive: bool,
    status_filter: StatusFilter,
    recursive: bool,

    issue_count: usize,
    included_count: usize,
    changed_count: usize,
    selected_total_bytes: u64,
    compare_marks: HashMap<PathBuf, CompareStatus>,
}

impl Default for FilePane {
    fn default() -> Self {
        Self {
            current_dir: None,
            path_input: String::new(),
            tabs: Vec::new(),
            active_tab: 0,
            history: Vec::new(),
            history_pos: 0,
            cursor_idx: 0,
            last_clicked_idx: None,
            disk_space: None,
            is_search_results: false,
            subfolders: Vec::new(),
            all_entries: Vec::new(),
            preview_rows: Vec::new(),
            excluded_paths: HashSet::new(),
            manual_overrides: HashMap::new(),
            hash_cache: HashCache::new(),
            scan_job: None,
            folder_sizes: HashMap::new(),
            folder_size_job: None,
            sort_field: SortField::NaturalName,
            sort_asc: true,
            folders_first: true,
            search_query: String::new(),
            search_regex: false,
            search_case_sensitive: false,
            status_filter: StatusFilter::All,
            recursive: false,
            issue_count: 0,
            included_count: 0,
            changed_count: 0,
            selected_total_bytes: 0,
            compare_marks: HashMap::new(),
        }
    }
}

struct TransferModalState {
    mode: TransferMode,
    apply_rename_rules: bool,
    conflict_policy: ConflictPolicy,
}

struct UnpackModalState {
    archive_path: PathBuf,
    entries: Vec<ArchiveEntryInfo>,
    selected: HashSet<String>,
    selective: bool,
    load_err: Option<String>,
}

struct ListerState {
    open: bool,
    mode: ListerMode,
    encoding: ListerEncoding,
    path: Option<PathBuf>,
    raw_bytes: Vec<u8>,
    total_size: u64,
    truncated: bool,
    search_query: String,
    search_match_idx: usize,
    show_line_numbers: bool,
    syntax_highlight: bool,
    diff_left_path: Option<PathBuf>,
    diff_right_path: Option<PathBuf>,
    diff_rows: Vec<DiffRow>,
    err: Option<String>,
}

impl Default for ListerState {
    fn default() -> Self {
        Self {
            open: false,
            mode: ListerMode::Text,
            encoding: ListerEncoding::Utf8,
            path: None,
            raw_bytes: Vec::new(),
            total_size: 0,
            truncated: false,
            search_query: String::new(),
            search_match_idx: 0,
            show_line_numbers: true,
            syntax_highlight: true,
            diff_left_path: None,
            diff_right_path: None,
            diff_rows: Vec::new(),
            err: None,
        }
    }
}

struct SyncModalState {
    open: bool,
    direction: SyncDirection,
    mirror_delete: bool,
    plan: Vec<SyncPlanItem>,
}

impl Default for SyncModalState {
    fn default() -> Self {
        Self {
            open: false,
            direction: SyncDirection::LeftToRight,
            mirror_delete: false,
            plan: Vec::new(),
        }
    }
}

#[derive(Default)]
struct HashModalState {
    open: bool,
    job: Option<HashJob>,
    rows: Vec<HashResultRow>,
    compare_input: String,
    verify_results: Vec<(String, String, bool)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TimeModalTab {
    Dates,
    Attributes,
    Id3Tags,
}

enum PreviewState {
    Empty,
    Folder {
        name: String,
        items_count: usize,
    },
    Image {
        name: String,
        texture: egui::TextureHandle,
        meta: photo_meta::PhotoMeta,
        tex_size: egui::Vec2,
    },
    PhotoMetaOnly {
        name: String,
        ext_upper: String,
        meta: photo_meta::PhotoMeta,
    },
    Video {
        name: String,
        info: media_info::VideoMediaInfo,
        size_bytes: u64,
        thumb: Option<(egui::TextureHandle, egui::Vec2)>,
        loading_thumb: bool,
    },
    Audio {
        name: String,
        info: audio_info::AudioMediaInfo,
        size_bytes: u64,
        cover: Option<(egui::TextureHandle, egui::Vec2)>,
    },
    Document {
        name: String,
        ext_upper: String,
        meta: doc_info::DocMeta,
    },
    Archive {
        name: String,
        total_entries: usize,
        entries: Vec<String>,
    },
    Text {
        name: String,
        content: String,
        truncated: bool,
    },
    BinaryOrOther {
        name: String,
        info: String,
    },
}

struct ReStemApp {
    lang: Lang,
    dark_mode: bool,
    ui_scale: f32,
    inline_diff: bool,
    use_external_mediainfo: bool,
    check_updates: bool,

    dual_pane: bool,
    quick_view: bool,
    show_ext_col: bool,
    show_left_sidebar: bool,
    show_right_sidebar: bool,
    compare_active: bool,
    compare_by_content: bool,
    drives: Vec<PathBuf>,
    bookmarks: Vec<PathBuf>,

    panes: [FilePane; 2],
    active_pane: usize,

    undo_stack: Vec<UndoBatch>,
    video_thumb_rx: Option<mpsc::Receiver<(PathBuf, Option<Vec<u8>>)>>,

    selected_path: Option<PathBuf>,
    preview_state: PreviewState,

    editing_row_path: Option<PathBuf>,
    editing_row_text: String,

    confirm_trash_modal: bool,
    show_about_modal: bool,
    show_regex_help_modal: bool,
    show_list_rename_modal: bool,
    show_duplicates_modal: bool,
    transfer_modal: Option<TransferModalState>,
    mkdir_modal_open: bool,
    mkdir_name: String,

    mask_modal_open: bool,
    mask_pattern: String,
    mask_select_mode: bool,

    zip_pack_modal_open: bool,
    zip_pack_name: String,
    zip_pack_targz: bool,
    zip_unpack_modal: Option<UnpackModalState>,

    time_modal_open: bool,
    time_modal_tab: TimeModalTab,
    time_mode: TimestampMode,
    time_shift_hours: i32,
    time_shift_mins: i32,
    time_fixed_date: String,
    time_fixed_time: String,
    attr_ro_mode: i8,
    attr_hidden_mode: i8,
    attr_archive_mode: i8,
    id3_title: String,
    id3_artist: String,
    id3_album: String,
    id3_year: String,
    id3_track: String,
    id3_genre: String,
    id3_from_fn_mode: bool,
    id3_fn_pattern: String,

    lister: ListerState,
    sync_modal: SyncModalState,
    hash_modal: HashModalState,

    img_conv_modal_open: bool,
    img_conv_opts: ImgConvertOptions,
    img_conv_job: Option<ImgConvertJob>,

    split_modal_open: bool,
    split_mode_combine: bool,
    split_part_mb: u64,
    split_target: Option<PathBuf>,
    split_job: Option<SplitOpJob>,

    ext_edit_modal_open: bool,
    ext_edit_tmp_path: Option<PathBuf>,
    ext_edit_paths: Vec<PathBuf>,

    watch_enabled: bool,
    watch_modal_open: bool,
    watch_dir: Option<PathBuf>,
    watch_preset: String,
    watch_last_scan: Option<std::time::Instant>,

    hotkeys: HotkeyConfig,
    hotkeys_modal_open: bool,

    dropped_files_pending: Option<(Vec<PathBuf>, PathBuf)>,

    hist_find: Vec<String>,
    hist_replace: Vec<String>,
    hist_prefix: Vec<String>,
    hist_suffix: Vec<String>,

    cmd_palette_open: bool,
    cmd_palette_query: String,
    folder_rules: Vec<FolderRule>,
    folder_rules_modal: bool,
    folder_rule_banner: Option<(String, String)>,
    new_rule_pattern: String,
    new_rule_preset: String,
    new_rule_auto: bool,
    tasks_drawer_open: bool,
    op_logs: Vec<String>,

    search_modal_open: bool,
    search_name_pat: String,
    search_use_regex: bool,
    search_content_pat: String,
    search_min_kb: String,
    search_max_kb: String,
    search_job: Option<SearchJob>,
    search_results: Vec<FsEntry>,

    transfer_job: Option<TransferJob>,
    archive_job: Option<ArchiveJob>,

    dup_scanning: bool,
    dup_progress: (usize, usize),
    dup_cancel: Option<Arc<AtomicBool>>,
    dup_rx: Option<mpsc::Receiver<DupScanMsg>>,
    dup_groups: Vec<DuplicateGroup>,
    dup_checked: HashSet<PathBuf>,
    dup_tab: u8,
    sim_scanning: bool,
    sim_progress: (usize, usize),
    sim_threshold: u8,
    sim_job: Option<SimScanJob>,
    sim_groups: Vec<SimilarPhotoGroup>,
    sim_checked: HashSet<PathBuf>,

    update_state: UpdateCheckState,
    update_rx: Option<mpsc::Receiver<Result<Option<UpdateInfo>, String>>>,

    user_presets: Vec<FullPreset>,
    new_preset_title: String,

    include_files: bool,
    include_dirs: bool,
    hide_system_hidden: bool,

    ext_filter: String,
    ext_exclude_filter: String,
    exclude_words_filter: String,
    size_filter_mode: SizeFilterMode,
    size_min_kb: u64,
    size_max_kb: u64,

    find_str: String,
    replace_str: String,
    use_regex: bool,
    case_sensitive: bool,
    extra_replaces: Vec<ReplaceStep>,
    rule_order: Vec<RuleStage>,

    case_mode: CaseMode,
    translit_mode: TranslitMode,
    sanitize_names: bool,

    prefix: String,
    suffix: String,
    trim_start: usize,
    trim_end: usize,
    insert_text: String,
    insert_pos: usize,
    insert_from_end: bool,

    use_custom_list: bool,
    custom_list_raw: String,

    num_mode: NumMode,
    num_start: usize,
    num_step: usize,
    num_pad: usize,
    num_sep: String,
    reset_num_per_dir: bool,

    ext_mode: ExtMode,
    new_ext: String,

    auto_suffix_duplicates: bool,
    sync_sidecars: bool,
    organize_enabled: bool,
    organize_template: String,
    strip_brackets: bool,
    clean_release_tags: bool,
    swap_delimiter: String,
    num_style: NumStyle,
    condition_mode: ConditionMode,
    condition_arg: String,
    normalize_yo_e: bool,
    date_in_name_shift_days: i32,
    date_in_name_reformat: bool,

    status_msg: String,
}

impl Default for ReStemApp {
    fn default() -> Self {
        Self {
            lang: Lang::Ru,
            dark_mode: false,
            ui_scale: 1.0,
            inline_diff: true,
            use_external_mediainfo: true,
            check_updates: true,

            dual_pane: false,
            quick_view: false,
            show_ext_col: false,
            show_left_sidebar: true,
            show_right_sidebar: true,
            compare_active: false,
            compare_by_content: false,
            drives: file_ops::list_available_drives(),
            bookmarks: Vec::new(),

            panes: [FilePane::default(), FilePane::default()],
            active_pane: 0,

            undo_stack: Vec::new(),
            video_thumb_rx: None,

            selected_path: None,
            preview_state: PreviewState::Empty,

            editing_row_path: None,
            editing_row_text: String::new(),

            confirm_trash_modal: false,
            show_about_modal: false,
            show_regex_help_modal: false,
            show_list_rename_modal: false,
            show_duplicates_modal: false,
            transfer_modal: None,
            mkdir_modal_open: false,
            mkdir_name: String::new(),

            mask_modal_open: false,
            mask_pattern: "*.jpg;*.png".to_string(),
            mask_select_mode: true,

            zip_pack_modal_open: false,
            zip_pack_name: "archive.zip".to_string(),
            zip_pack_targz: false,
            zip_unpack_modal: None,

            time_modal_open: false,
            time_modal_tab: TimeModalTab::Dates,
            time_mode: TimestampMode::FromMetadata,
            time_shift_hours: 0,
            time_shift_mins: 0,
            time_fixed_date: "2026-12-01".to_string(),
            time_fixed_time: "12:00:00".to_string(),
            attr_ro_mode: 0,
            attr_hidden_mode: 0,
            attr_archive_mode: 0,
            id3_title: String::new(),
            id3_artist: String::new(),
            id3_album: String::new(),
            id3_year: String::new(),
            id3_track: String::new(),
            id3_genre: String::new(),
            id3_from_fn_mode: false,
            id3_fn_pattern: "{track}. {artist} - {title}".to_string(),

            lister: ListerState::default(),
            sync_modal: SyncModalState::default(),
            hash_modal: HashModalState::default(),

            img_conv_modal_open: false,
            img_conv_opts: ImgConvertOptions::default(),
            img_conv_job: None,

            split_modal_open: false,
            split_mode_combine: false,
            split_part_mb: 100,
            split_target: None,
            split_job: None,

            ext_edit_modal_open: false,
            ext_edit_tmp_path: None,
            ext_edit_paths: Vec::new(),

            watch_enabled: false,
            watch_modal_open: false,
            watch_dir: None,
            watch_preset: String::new(),
            watch_last_scan: None,

            hotkeys: HotkeyConfig::default(),
            hotkeys_modal_open: false,

            dropped_files_pending: None,

            hist_find: Vec::new(),
            hist_replace: Vec::new(),
            hist_prefix: Vec::new(),
            hist_suffix: Vec::new(),

            cmd_palette_open: false,
            cmd_palette_query: String::new(),
            folder_rules: Vec::new(),
            folder_rules_modal: false,
            folder_rule_banner: None,
            new_rule_pattern: String::new(),
            new_rule_preset: String::new(),
            new_rule_auto: false,
            tasks_drawer_open: false,
            op_logs: Vec::new(),

            search_modal_open: false,
            search_name_pat: "*".to_string(),
            search_use_regex: false,
            search_content_pat: String::new(),
            search_min_kb: String::new(),
            search_max_kb: String::new(),
            search_job: None,
            search_results: Vec::new(),

            transfer_job: None,
            archive_job: None,

            dup_scanning: false,
            dup_progress: (0, 0),
            dup_cancel: None,
            dup_rx: None,
            dup_groups: Vec::new(),
            dup_checked: HashSet::new(),
            dup_tab: 0,
            sim_scanning: false,
            sim_progress: (0, 0),
            sim_threshold: 90,
            sim_job: None,
            sim_groups: Vec::new(),
            sim_checked: HashSet::new(),

            update_state: UpdateCheckState::Idle,
            update_rx: None,

            user_presets: Vec::new(),
            new_preset_title: String::new(),

            include_files: true,
            include_dirs: true,
            hide_system_hidden: true,

            ext_filter: String::new(),
            ext_exclude_filter: String::new(),
            exclude_words_filter: String::new(),
            size_filter_mode: SizeFilterMode::Any,
            size_min_kb: 100,
            size_max_kb: 10240,

            find_str: String::new(),
            replace_str: String::new(),
            use_regex: false,
            case_sensitive: true,
            extra_replaces: Vec::new(),
            rule_order: default_rule_order(),

            case_mode: CaseMode::None,
            translit_mode: TranslitMode::None,
            sanitize_names: false,

            prefix: String::new(),
            suffix: String::new(),
            trim_start: 0,
            trim_end: 0,
            insert_text: String::new(),
            insert_pos: 0,
            insert_from_end: false,

            use_custom_list: false,
            custom_list_raw: String::new(),

            num_mode: NumMode::None,
            num_start: 1,
            num_step: 1,
            num_pad: 2,
            num_sep: "_".to_string(),
            reset_num_per_dir: true,

            ext_mode: ExtMode::Keep,
            new_ext: String::new(),

            auto_suffix_duplicates: false,
            sync_sidecars: false,
            organize_enabled: false,
            organize_template: String::new(),
            strip_brackets: false,
            clean_release_tags: false,
            swap_delimiter: String::new(),
            num_style: NumStyle::Digits,
            condition_mode: ConditionMode::None,
            condition_arg: String::new(),
            normalize_yo_e: false,
            date_in_name_shift_days: 0,
            date_in_name_reformat: false,

            status_msg: "Выберите папку или перетащите её мышью в окно программы.".to_string(),
        }
    }
}

impl ReStemApp {
    fn active(&self) -> &FilePane {
        &self.panes[self.active_pane]
    }

    fn active_mut(&mut self) -> &mut FilePane {
        &mut self.panes[self.active_pane]
    }

    fn opposite_idx(&self) -> usize {
        1 - self.active_pane
    }

    fn to_rename_config_for(&self, pane: &FilePane) -> RenameConfig {
        RenameConfig {
            sort_field: pane.sort_field,
            sort_asc: pane.sort_asc,
            folders_first: pane.folders_first,
            search_query: pane.search_query.clone(),
            search_regex: pane.search_regex,
            search_case_sensitive: pane.search_case_sensitive,
            status_filter: pane.status_filter,
            include_files: self.include_files,
            include_dirs: self.include_dirs,
            hide_system_hidden: self.hide_system_hidden,
            ext_filter: self.ext_filter.clone(),
            ext_exclude_filter: self.ext_exclude_filter.clone(),
            exclude_words_filter: self.exclude_words_filter.clone(),
            size_filter_mode: self.size_filter_mode,
            size_min_kb: self.size_min_kb,
            size_max_kb: self.size_max_kb,
            find_str: self.find_str.clone(),
            replace_str: self.replace_str.clone(),
            use_regex: self.use_regex,
            case_sensitive: self.case_sensitive,
            extra_replaces: self.extra_replaces.clone(),
            rule_order: self.rule_order.clone(),
            case_mode: self.case_mode,
            translit_mode: self.translit_mode,
            sanitize_names: self.sanitize_names,
            prefix: self.prefix.clone(),
            suffix: self.suffix.clone(),
            trim_start: self.trim_start,
            trim_end: self.trim_end,
            insert_text: self.insert_text.clone(),
            insert_pos: self.insert_pos,
            insert_from_end: self.insert_from_end,
            use_custom_list: self.use_custom_list,
            custom_list_raw: self.custom_list_raw.clone(),
            num_mode: self.num_mode,
            num_start: self.num_start,
            num_step: self.num_step,
            num_pad: self.num_pad,
            num_sep: self.num_sep.clone(),
            reset_num_per_dir: self.reset_num_per_dir,
            ext_mode: self.ext_mode,
            new_ext: self.new_ext.clone(),
            auto_suffix_duplicates: self.auto_suffix_duplicates,
            sync_sidecars: self.sync_sidecars,
            organize_enabled: self.organize_enabled,
            organize_template: self.organize_template.clone(),
            strip_brackets: self.strip_brackets,
            clean_release_tags: self.clean_release_tags,
            swap_delimiter: self.swap_delimiter.clone(),
            num_style: self.num_style,
            condition_mode: self.condition_mode,
            condition_arg: self.condition_arg.clone(),
            normalize_yo_e: self.normalize_yo_e,
            date_in_name_shift_days: self.date_in_name_shift_days,
            date_in_name_reformat: self.date_in_name_reformat,
        }
    }

    fn capture_full_preset(&self, title: String) -> FullPreset {
        FullPreset {
            title,
            find_str: self.find_str.clone(),
            replace_str: self.replace_str.clone(),
            use_regex: self.use_regex,
            case_sensitive: self.case_sensitive,
            extra_replaces: self.extra_replaces.clone(),
            rule_order: self.rule_order.clone(),
            case_mode: self.case_mode,
            translit_mode: self.translit_mode,
            sanitize_names: self.sanitize_names,
            prefix: self.prefix.clone(),
            suffix: self.suffix.clone(),
            trim_start: self.trim_start,
            trim_end: self.trim_end,
            insert_text: self.insert_text.clone(),
            insert_pos: self.insert_pos,
            insert_from_end: self.insert_from_end,
            num_mode: self.num_mode,
            num_start: self.num_start,
            num_step: self.num_step,
            num_pad: self.num_pad,
            num_sep: self.num_sep.clone(),
            reset_num_per_dir: self.reset_num_per_dir,
            ext_mode: self.ext_mode,
            new_ext: self.new_ext.clone(),
            ext_filter: self.ext_filter.clone(),
            ext_exclude_filter: self.ext_exclude_filter.clone(),
            exclude_words_filter: self.exclude_words_filter.clone(),
            size_filter_mode: self.size_filter_mode,
            size_min_kb: self.size_min_kb,
            size_max_kb: self.size_max_kb,
            auto_suffix_duplicates: self.auto_suffix_duplicates,
            sync_sidecars: self.sync_sidecars,
            organize_enabled: self.organize_enabled,
            organize_template: self.organize_template.clone(),
            strip_brackets: self.strip_brackets,
            clean_release_tags: self.clean_release_tags,
            swap_delimiter: self.swap_delimiter.clone(),
            num_style: self.num_style,
            condition_mode: self.condition_mode,
            condition_arg: self.condition_arg.clone(),
            normalize_yo_e: self.normalize_yo_e,
            date_in_name_shift_days: self.date_in_name_shift_days,
            date_in_name_reformat: self.date_in_name_reformat,
        }
    }

    fn apply_full_preset(&mut self, p: &FullPreset) {
        self.find_str = p.find_str.clone();
        self.replace_str = p.replace_str.clone();
        self.use_regex = p.use_regex;
        self.case_sensitive = p.case_sensitive;
        self.extra_replaces = p.extra_replaces.clone();
        self.rule_order = if p.rule_order.is_empty() {
            default_rule_order()
        } else {
            let mut order = p.rule_order.clone();
            if !order.contains(&RuleStage::CleanAndSwap) {
                order.insert(2.min(order.len()), RuleStage::CleanAndSwap);
            }
            order
        };
        self.case_mode = p.case_mode;
        self.translit_mode = p.translit_mode;
        self.sanitize_names = p.sanitize_names;
        self.prefix = p.prefix.clone();
        self.suffix = p.suffix.clone();
        self.trim_start = p.trim_start;
        self.trim_end = p.trim_end;
        self.insert_text = p.insert_text.clone();
        self.insert_pos = p.insert_pos;
        self.insert_from_end = p.insert_from_end;
        self.num_mode = p.num_mode;
        self.num_start = p.num_start;
        self.num_step = p.num_step;
        self.num_pad = p.num_pad;
        self.num_sep = p.num_sep.clone();
        self.reset_num_per_dir = p.reset_num_per_dir;
        self.ext_mode = p.ext_mode;
        self.new_ext = p.new_ext.clone();
        self.ext_filter = p.ext_filter.clone();
        self.ext_exclude_filter = p.ext_exclude_filter.clone();
        self.exclude_words_filter = p.exclude_words_filter.clone();
        self.size_filter_mode = p.size_filter_mode;
        self.size_min_kb = p.size_min_kb;
        self.size_max_kb = p.size_max_kb;
        self.auto_suffix_duplicates = p.auto_suffix_duplicates;
        self.sync_sidecars = p.sync_sidecars;
        self.organize_enabled = p.organize_enabled;
        self.organize_template = p.organize_template.clone();
        self.strip_brackets = p.strip_brackets;
        self.clean_release_tags = p.clean_release_tags;
        self.swap_delimiter = p.swap_delimiter.clone();
        self.num_style = p.num_style;
        self.condition_mode = p.condition_mode;
        self.condition_arg = p.condition_arg.clone();
        self.normalize_yo_e = p.normalize_yo_e;
        self.date_in_name_shift_days = p.date_in_name_shift_days;
        self.date_in_name_reformat = p.date_in_name_reformat;
    }

    fn save_settings(&self) {
        let lines = vec![
            format!("lang={}", if self.lang == Lang::Ru { "ru" } else { "en" }),
            format!("dark_mode={}", self.dark_mode),
            format!("ui_scale={:.2}", self.ui_scale),
            format!("inline_diff={}", self.inline_diff),
            format!("use_external_mediainfo={}", self.use_external_mediainfo),
            format!("check_updates={}", self.check_updates),
            format!("dual_pane={}", self.dual_pane),
            format!("show_ext_col={}", self.show_ext_col),
            format!("show_left_sidebar={}", self.show_left_sidebar),
            format!("show_right_sidebar={}", self.show_right_sidebar),
            format!("hide_system_hidden={}", self.hide_system_hidden),
        ];
        let _ = fs::write(settings_file_path(), lines.join("\n"));
        save_presets_json(&self.user_presets);
        self.save_session();
    }

    fn save_session(&self) {
        let state = SessionState {
            bookmarks: self.bookmarks.clone(),
            pane_tabs: [self.panes[0].tabs.clone(), self.panes[1].tabs.clone()],
            pane_active_tab: [self.panes[0].active_tab, self.panes[1].active_tab],
            active_pane: self.active_pane,
            folder_rules: self.folder_rules.clone(),
            hist_find: self.hist_find.clone(),
            hist_replace: self.hist_replace.clone(),
            hist_prefix: self.hist_prefix.clone(),
            hist_suffix: self.hist_suffix.clone(),
            hotkeys: self.hotkeys.clone(),
        };
        if let Ok(json) = serde_json::to_string_pretty(&state) {
            let _ = fs::write(session_json_path(), json);
        }
    }

    fn load_session(&mut self, ctx: &egui::Context) {
        let Ok(raw) = fs::read_to_string(session_json_path()) else {
            return;
        };
        let Ok(sess) = serde_json::from_str::<SessionState>(&raw) else {
            return;
        };
        self.bookmarks = sess.bookmarks;
        self.folder_rules = sess.folder_rules;
        self.hist_find = sess.hist_find;
        self.hist_replace = sess.hist_replace;
        self.hist_prefix = sess.hist_prefix;
        self.hist_suffix = sess.hist_suffix;
        self.hotkeys = sess.hotkeys;
        self.active_pane = sess.active_pane.min(1);
        for pane_idx in 0..2 {
            let valid_tabs: Vec<PathBuf> = sess.pane_tabs[pane_idx]
                .iter()
                .filter(|p| p.is_dir())
                .cloned()
                .collect();
            if !valid_tabs.is_empty() {
                let at = sess.pane_active_tab[pane_idx].min(valid_tabs.len() - 1);
                let dir = valid_tabs[at].clone();
                self.panes[pane_idx].tabs = valid_tabs;
                self.panes[pane_idx].active_tab = at;
                if pane_idx == 0 || self.dual_pane {
                    self.open_dir_in_pane_internal(pane_idx, dir, true, false, false, ctx);
                } else {
                    self.panes[pane_idx].current_dir = Some(dir.clone());
                    self.panes[pane_idx].path_input = dir.display().to_string();
                }
            }
        }
    }

    fn load_settings(&mut self) {
        self.user_presets = load_presets_json();

        let Ok(content) = fs::read_to_string(settings_file_path()) else {
            return;
        };
        let mut migrated = false;
        for line in content.lines() {
            if let Some(val) = line.strip_prefix("lang=") {
                self.lang = if val.trim() == "en" { Lang::En } else { Lang::Ru };
            } else if let Some(val) = line.strip_prefix("dark_mode=") {
                self.dark_mode = val.trim() == "true";
            } else if let Some(val) = line.strip_prefix("ui_scale=") {
                if let Ok(sc) = val.trim().parse::<f32>() {
                    self.ui_scale = sc.clamp(0.85, 1.5);
                }
            } else if let Some(val) = line.strip_prefix("inline_diff=") {
                self.inline_diff = val.trim() == "true";
            } else if let Some(val) = line.strip_prefix("use_external_mediainfo=") {
                self.use_external_mediainfo = val.trim() != "false";
            } else if let Some(val) = line.strip_prefix("check_updates=") {
                self.check_updates = val.trim() != "false";
            } else if let Some(val) = line.strip_prefix("dual_pane=") {
                self.dual_pane = val.trim() == "true";
            } else if let Some(val) = line.strip_prefix("show_ext_col=") {
                self.show_ext_col = val.trim() == "true";
            } else if let Some(val) = line.strip_prefix("show_left_sidebar=") {
                self.show_left_sidebar = val.trim() != "false";
            } else if let Some(val) = line.strip_prefix("show_right_sidebar=") {
                self.show_right_sidebar = val.trim() != "false";
            } else if let Some(val) = line.strip_prefix("hide_system_hidden=") {
                self.hide_system_hidden = val.trim() != "false";
            } else if let Some(val) = line.strip_prefix("preset=") {
                if self.user_presets.is_empty() {
                    let parts: Vec<&str> = val.split('\t').collect();
                    if parts.len() == 9 {
                        let translit_mode = match parts[6] {
                            "1" => TranslitMode::RuToLat,
                            "2" => TranslitMode::LatToRu,
                            _ => TranslitMode::None,
                        };
                        let case_mode = match parts[7] {
                            "1" => CaseMode::Lower,
                            "2" => CaseMode::Upper,
                            "3" => CaseMode::Capitalize,
                            "4" => CaseMode::Title,
                            _ => CaseMode::None,
                        };
                        let mut fp = FullPreset::default();
                        fp.title = parts[0].to_string();
                        fp.find_str = parts[1].to_string();
                        fp.replace_str = parts[2].to_string();
                        fp.use_regex = parts[3] == "true";
                        fp.prefix = parts[4].to_string();
                        fp.suffix = parts[5].to_string();
                        fp.translit_mode = translit_mode;
                        fp.case_mode = case_mode;
                        fp.sanitize_names = parts[8] == "true";
                        self.user_presets.push(fp);
                        migrated = true;
                    }
                }
            }
        }
        if migrated {
            save_presets_json(&self.user_presets);
        }
    }

    fn export_presets_json_dialog(&mut self) {
        if let Some(save_path) = rfd::FileDialog::new()
            .set_file_name("restem_presets.json")
            .add_filter("JSON Presets (.json)", &["json"])
            .save_file()
        {
            if let Ok(json) = serde_json::to_string_pretty(&self.user_presets) {
                if fs::write(&save_path, json).is_ok() {
                    self.status_msg = match self.lang {
                        Lang::Ru => format!("Пресеты сохранены: {}", save_path.display()),
                        Lang::En => format!("Presets exported: {}", save_path.display()),
                    };
                }
            }
        }
    }

    fn import_presets_json_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("JSON Presets (.json)", &["json"])
            .pick_file()
        {
            if let Ok(raw) = fs::read_to_string(&path) {
                let imported: Vec<FullPreset> =
                    if let Ok(list) = serde_json::from_str::<Vec<FullPreset>>(&raw) {
                        list
                    } else if let Ok(single) = serde_json::from_str::<FullPreset>(&raw) {
                        vec![single]
                    } else {
                        Vec::new()
                    };

                if !imported.is_empty() {
                    let count = imported.len();
                    for p in imported {
                        if let Some(existing) =
                            self.user_presets.iter_mut().find(|e| e.title == p.title)
                        {
                            *existing = p;
                        } else {
                            self.user_presets.push(p);
                        }
                    }
                    save_presets_json(&self.user_presets);
                    self.status_msg = match self.lang {
                        Lang::Ru => format!("Импортировано пресетов: {}", count),
                        Lang::En => format!("Imported presets: {}", count),
                    };
                }
            }
        }
    }

    fn trigger_update_check(&mut self, ctx: &egui::Context) {
        self.update_state = UpdateCheckState::Checking;
        self.update_rx = Some(updater::start_update_check(
            APP_VERSION,
            GITHUB_REPO_URL,
            ctx.clone(),
        ));
    }

    fn register_explorer_context_menu(&mut self, install: bool) {
        #[cfg(not(windows))]
        let _ = install;
        #[cfg(windows)]
        {
            if install {
                if let Ok(exe_path) = env::current_exe() {
                    let exe_str = exe_path.display().to_string();
                    let cmd_str = format!("\"{}\" \"%1\"", exe_str);
                    let title = self.lang.tr("Открыть в ReStem", "Open in ReStem");

                    let _ = Command::new("reg")
                        .args([
                            "add",
                            r"HKCU\Software\Classes\Directory\shell\ReStem",
                            "/ve",
                            "/d",
                            title,
                            "/f",
                        ])
                        .output();
                    let _ = Command::new("reg")
                        .args([
                            "add",
                            r"HKCU\Software\Classes\Directory\shell\ReStem",
                            "/v",
                            "Icon",
                            "/d",
                            &exe_str,
                            "/f",
                        ])
                        .output();
                    let status = Command::new("reg")
                        .args([
                            "add",
                            r"HKCU\Software\Classes\Directory\shell\ReStem\command",
                            "/ve",
                            "/d",
                            &cmd_str,
                            "/f",
                        ])
                        .status();

                    if status.map(|s| s.success()).unwrap_or(false) {
                        self.status_msg = self
                            .lang
                            .tr(
                                "Пункт «Открыть в ReStem» успешно добавлен в меню Проводника Windows!",
                                "'Open in ReStem' successfully added to Windows Explorer context menu!",
                            )
                            .to_string();
                    }
                }
            } else {
                let _ = Command::new("reg")
                    .args([
                        "delete",
                        r"HKCU\Software\Classes\Directory\shell\ReStem",
                        "/f",
                    ])
                    .output();
                self.status_msg = self
                    .lang
                    .tr(
                        "Пункт «Открыть в ReStem» удалён из контекстного меню Проводника.",
                        "'Open in ReStem' removed from Windows Explorer context menu.",
                    )
                    .to_string();
            }
        }
    }

    fn export_rollback_script(&mut self) {
        let Some(last_batch) = self.undo_stack.last() else {
            return;
        };
        if let Some(save_path) = rfd::FileDialog::new()
            .set_file_name("restem_rollback.bat")
            .add_filter("Batch Script (.bat)", &["bat"])
            .save_file()
        {
            let content = build_rollback_bat(last_batch);
            if fs::write(&save_path, content).is_ok() {
                self.status_msg = match self.lang {
                    Lang::Ru => format!("Скрипт отката сохранён: {}", save_path.display()),
                    Lang::En => format!("Rollback script saved: {}", save_path.display()),
                };
            }
        }
    }

    fn format_size(bytes: u64, is_dir: bool) -> String {
        if is_dir {
            return "—".to_string();
        }
        if bytes < 1024 {
            format!("{} B", bytes)
        } else if bytes < 1024 * 1024 {
            format!("{:.1} KB", bytes as f64 / 1024.0)
        } else {
            format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
        }
    }

    fn select_for_preview(&mut self, path: PathBuf, ctx: &egui::Context) {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        self.selected_path = Some(path.clone());
        self.video_thumb_rx = None;

        if path.is_dir() {
            let count = fs::read_dir(&path)
                .map(|rd| rd.flatten().count())
                .unwrap_or(0);
            self.preview_state = PreviewState::Folder {
                name,
                items_count: count,
            };
            return;
        }

        let ext = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();

        if photo_meta::is_previewable_image_ext(&ext) {
            let meta = self
                .panes
                .iter()
                .flat_map(|p| p.all_entries.iter())
                .find(|e| e.path == path)
                .and_then(|e| e.photo_meta.clone())
                .unwrap_or_else(|| photo_meta::extract_photo_meta(&path, &ext));

            match image::open(&path) {
                Ok(img) => {
                    let mut final_meta = meta;
                    if final_meta.width.is_none() || final_meta.height.is_none() {
                        final_meta.width = Some(img.width());
                        final_meta.height = Some(img.height());
                    }
                    let thumb = img.thumbnail(320, 320);
                    let rgba = thumb.to_rgba8();
                    let tw = rgba.width() as usize;
                    let th = rgba.height() as usize;
                    let color_img = egui::ColorImage::from_rgba_unmultiplied(
                        [tw, th],
                        rgba.as_flat_samples().as_slice(),
                    );
                    let texture = ctx.load_texture(
                        "item_preview_img",
                        color_img,
                        egui::TextureOptions::LINEAR,
                    );
                    self.preview_state = PreviewState::Image {
                        name,
                        texture,
                        meta: final_meta,
                        tex_size: egui::vec2(tw as f32, th as f32),
                    };
                }
                Err(e) => {
                    self.preview_state = PreviewState::BinaryOrOther {
                        name,
                        info: format!("Ошибка чтения изображения: {}", e),
                    };
                }
            }
            return;
        }

        if photo_meta::is_photo_meta_ext(&ext) {
            let meta = self
                .panes
                .iter()
                .flat_map(|p| p.all_entries.iter())
                .find(|e| e.path == path)
                .and_then(|e| e.photo_meta.clone())
                .unwrap_or_else(|| photo_meta::extract_photo_meta(&path, &ext));
            self.preview_state = PreviewState::PhotoMetaOnly {
                name,
                ext_upper: ext.to_uppercase(),
                meta,
            };
            return;
        }

        if media_info::is_video_ext(&ext) {
            let size_bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let info = self
                .panes
                .iter()
                .flat_map(|p| p.all_entries.iter())
                .find(|e| e.path == path)
                .and_then(|e| e.video_info.clone())
                .or_else(|| {
                    media_info::extract_video_info(&path, size_bytes, self.use_external_mediainfo)
                })
                .unwrap_or_default();

            let loading_thumb = media_info::has_ffmpeg();
            if loading_thumb {
                let (tx, rx) = mpsc::channel();
                let p_clone = path.clone();
                let dur = info.duration_secs;
                let ctx_clone = ctx.clone();
                std::thread::spawn(move || {
                    let png = media_info::extract_video_thumbnail_png(&p_clone, dur);
                    let _ = tx.send((p_clone, png));
                    ctx_clone.request_repaint();
                });
                self.video_thumb_rx = Some(rx);
            }

            self.preview_state = PreviewState::Video {
                name,
                info,
                size_bytes,
                thumb: None,
                loading_thumb,
            };
            return;
        }

        if audio_info::is_audio_ext(&ext) {
            let size_bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let info = self
                .panes
                .iter()
                .flat_map(|p| p.all_entries.iter())
                .find(|e| e.path == path)
                .and_then(|e| e.audio_info.clone())
                .or_else(|| audio_info::extract_audio_info(&path, size_bytes))
                .unwrap_or_default();
            let cover = audio_info::extract_audio_cover(&path)
                .and_then(|bytes| texture_from_memory(ctx, "item_preview_cover", &bytes, 240));
            self.preview_state = PreviewState::Audio {
                name,
                info,
                size_bytes,
                cover,
            };
            return;
        }

        if archive_ops::is_supported_archive_path(&path) {
            match archive_ops::list_zip_entries(&path, 60) {
                Ok((total_entries, entries)) => {
                    self.preview_state = PreviewState::Archive {
                        name,
                        total_entries,
                        entries,
                    };
                }
                Err(e) => {
                    self.preview_state = PreviewState::BinaryOrOther {
                        name,
                        info: format!("Archive error: {}", e),
                    };
                }
            }
            return;
        }

        if ext == "pdf" || ext == "docx" {
            let meta = self
                .panes
                .iter()
                .flat_map(|p| p.all_entries.iter())
                .find(|e| e.path == path)
                .and_then(|e| e.doc_meta.clone())
                .or_else(|| doc_info::extract_doc_meta(&path, &ext))
                .unwrap_or_default();
            self.preview_state = PreviewState::Document {
                name,
                ext_upper: ext.to_uppercase(),
                meta,
            };
            return;
        }

        match fs::File::open(&path) {
            Ok(file) => {
                let mut buf = Vec::with_capacity(4096);
                let mut chunk = file.take(4096);
                if chunk.read_to_end(&mut buf).is_ok() {
                    if buf.is_empty() {
                        self.preview_state = PreviewState::Text {
                            name,
                            content: self.lang.tr("(Пустой файл)", "(Empty file)").to_string(),
                            truncated: false,
                        };
                    } else if buf.iter().take(512).any(|&b| b == 0) {
                        self.preview_state = PreviewState::BinaryOrOther {
                            name,
                            info: self
                                .lang
                                .tr(
                                    "Бинарный файл (предпросмотр текста недоступен)",
                                    "Binary file (text preview unavailable)",
                                )
                                .to_string(),
                        };
                    } else {
                        let truncated = buf.len() == 4096;
                        let text = String::from_utf8_lossy(&buf).to_string();
                        self.preview_state = PreviewState::Text {
                            name,
                            content: text,
                            truncated,
                        };
                    }
                } else {
                    self.preview_state = PreviewState::BinaryOrOther {
                        name,
                        info: self
                            .lang
                            .tr("Не удалось прочитать файл", "Failed to read file")
                            .to_string(),
                    };
                }
            }
            Err(e) => {
                self.preview_state = PreviewState::BinaryOrOther {
                    name,
                    info: format!("Ошибка доступа: {}", e),
                };
            }
        }
    }

    fn delete_paths_to_trash(&mut self, targets: Vec<PathBuf>, ctx: &egui::Context) {
        if targets.is_empty() {
            return;
        }
        let count = targets.len();
        match trash::delete_all(&targets) {
            Ok(()) => {
                for p in &targets {
                    for pane in &mut self.panes {
                        pane.excluded_paths.remove(p);
                        pane.manual_overrides.remove(p);
                        pane.hash_cache.remove(p);
                    }
                    if self.selected_path.as_ref() == Some(p) {
                        self.selected_path = None;
                        self.preview_state = PreviewState::Empty;
                    }
                }
                self.reload_visible_panes(ctx);
                self.status_msg = match self.lang {
                    Lang::Ru => format!("Перемещено в Корзину объектов: {}", count),
                    Lang::En => format!("Moved to Recycle Bin: {} items", count),
                };
            }
            Err(e) => {
                self.status_msg = match self.lang {
                    Lang::Ru => format!("Ошибка удаления в Корзину: {}", e),
                    Lang::En => format!("Failed to move to Recycle Bin: {}", e),
                };
            }
        }
    }

    fn start_duplicate_scan(&mut self, ctx: &egui::Context) {
        if let Some(c) = &self.dup_cancel {
            c.store(true, Ordering::Relaxed);
        }
        let candidates: Vec<(PathBuf, u64)> = self
            .active()
            .all_entries
            .iter()
            .filter(|e| !e.is_dir && e.size > 0)
            .map(|e| (e.path.clone(), e.size))
            .collect();

        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_worker = Arc::clone(&cancel);
        let ctx_clone = ctx.clone();

        self.dup_scanning = true;
        self.dup_progress = (0, candidates.len());
        self.dup_cancel = Some(cancel);
        self.dup_rx = Some(rx);
        self.dup_groups.clear();
        self.dup_checked.clear();

        std::thread::spawn(move || {
            let groups = hash_utils::find_duplicates_bg(candidates, cancel_worker, |done, total| {
                if done == 1 || done == total || done % 4 == 0 {
                    let _ = tx.send(DupScanMsg::Progress { done, total });
                    ctx_clone.request_repaint();
                }
            });
            let _ = tx.send(DupScanMsg::Done(groups));
            ctx_clone.request_repaint();
        });
    }

    fn open_dir_in_pane(&mut self, pane_idx: usize, root_dir: PathBuf, ctx: &egui::Context) {
        self.open_dir_in_pane_internal(pane_idx, root_dir, true, true, true, ctx);
    }

    fn open_dir_in_pane_internal(
        &mut self,
        pane_idx: usize,
        root_dir: PathBuf,
        record_history: bool,
        sync_tab: bool,
        persist_session: bool,
        ctx: &egui::Context,
    ) {
        let pane = &mut self.panes[pane_idx];
        let dir_changed = pane.current_dir.as_ref() != Some(&root_dir);
        if dir_changed || pane.is_search_results {
            pane.excluded_paths.clear();
            pane.manual_overrides.clear();
            pane.hash_cache.clear();
            pane.compare_marks.clear();
            pane.folder_sizes.clear();
            if let Some(fsj) = pane.folder_size_job.take() {
                fsj.cancel.store(true, Ordering::Relaxed);
            }
            pane.cursor_idx = 0;
            pane.last_clicked_idx = None;
            if pane_idx == self.active_pane {
                self.selected_path = None;
                self.preview_state = PreviewState::Empty;
                self.editing_row_path = None;
            }
            if pane_idx == 0 {
                self.dup_groups.clear();
                self.dup_checked.clear();
            }
        }
        pane.is_search_results = false;
        pane.disk_space = file_ops::disk_space_info(&root_dir);

        if sync_tab {
            if pane.tabs.is_empty() {
                pane.tabs.push(root_dir.clone());
                pane.active_tab = 0;
            } else {
                let idx = pane.active_tab.min(pane.tabs.len() - 1);
                pane.active_tab = idx;
                pane.tabs[idx] = root_dir.clone();
            }
        }

        if record_history && pane.history.get(pane.history_pos) != Some(&root_dir) {
            if pane.history_pos + 1 < pane.history.len() {
                pane.history.truncate(pane.history_pos + 1);
            }
            pane.history.push(root_dir.clone());
            if pane.history.len() > 40 {
                pane.history.remove(0);
            }
            pane.history_pos = pane.history.len().saturating_sub(1);
        }

        let check_dir = root_dir.clone();
        self.reload_pane_with_dir(pane_idx, root_dir, ctx);
        if pane_idx == self.active_pane {
            self.check_folder_rules_on_enter(&check_dir);
        }
        if persist_session {
            self.save_session();
        }
    }

    fn push_log(&mut self, msg: String) {
        if self.op_logs.len() >= 60 {
            self.op_logs.remove(0);
        }
        self.op_logs.push(msg);
    }

    fn active_bg_job_count(&self) -> usize {
        let mut n = 0usize;
        for p in &self.panes {
            if p.scan_job.is_some() {
                n += 1;
            }
            if p.folder_size_job.is_some() {
                n += 1;
            }
        }
        if self.transfer_job.is_some() {
            n += 1;
        }
        if self.archive_job.is_some() {
            n += 1;
        }
        if self.search_job.is_some() {
            n += 1;
        }
        if self.hash_modal.job.is_some() {
            n += 1;
        }
        if self.dup_scanning {
            n += 1;
        }
        if self.sim_scanning {
            n += 1;
        }
        if self.img_conv_job.is_some() {
            n += 1;
        }
        if self.split_job.is_some() {
            n += 1;
        }
        n
    }

    fn check_folder_rules_on_enter(&mut self, dir: &Path) {
        let dir_low = dir.to_string_lossy().to_ascii_lowercase();
        let matched = self
            .folder_rules
            .iter()
            .find(|r| {
                let pat = r.folder_pattern.trim().to_ascii_lowercase();
                !pat.is_empty() && (dir_low == pat || dir_low.contains(&pat))
            })
            .cloned();

        let Some(rule) = matched else {
            self.folder_rule_banner = None;
            return;
        };
        let Some(preset) = self
            .user_presets
            .iter()
            .find(|p| p.title.eq_ignore_ascii_case(&rule.preset_title))
            .cloned()
        else {
            self.folder_rule_banner = None;
            return;
        };

        if rule.auto_apply {
            self.apply_full_preset(&preset);
            self.recalculate_all_panes();
            self.folder_rule_banner = None;
            let msg = match self.lang {
                Lang::Ru => format!("Автопресет «{}» применён для {}", preset.title, dir.display()),
                Lang::En => format!("Auto-applied preset '{}' for {}", preset.title, dir.display()),
            };
            self.status_msg = msg.clone();
            self.push_log(msg);
        } else {
            self.folder_rule_banner = Some((preset.title, dir.display().to_string()));
        }
    }

    fn open_lister_on(&mut self, path: PathBuf) {
        if path.is_dir() {
            return;
        }
        self.lister.open = true;
        self.lister.path = Some(path.clone());
        self.lister.search_query.clear();
        self.lister.search_match_idx = 0;
        self.lister.err = None;
        match lister_ops::load_file_head_bytes(&path, 2 * 1024 * 1024) {
            Ok((bytes, total_size, truncated)) => {
                let is_bin = bytes.iter().take(512).any(|&b| b == 0);
                self.lister.mode = if is_bin {
                    ListerMode::Hex
                } else {
                    ListerMode::Text
                };
                self.lister.raw_bytes = bytes;
                self.lister.total_size = total_size;
                self.lister.truncated = truncated;
            }
            Err(e) => {
                self.lister.raw_bytes.clear();
                self.lister.total_size = 0;
                self.lister.truncated = false;
                self.lister.err = Some(e);
            }
        }
    }

    fn open_diff_lister(&mut self) {
        let mut candidates: Vec<PathBuf> = self
            .active()
            .preview_rows
            .iter()
            .filter(|r| r.included && !r.is_dir)
            .take(2)
            .map(|r| r.old_path.clone())
            .collect();

        if candidates.len() < 2 && self.dual_pane {
            let p0 = self.panes[0]
                .preview_rows
                .iter()
                .find(|r| r.included && !r.is_dir)
                .map(|r| r.old_path.clone())
                .or_else(|| {
                    self.panes[0]
                        .preview_rows
                        .get(self.panes[0].cursor_idx)
                        .filter(|r| !r.is_dir)
                        .map(|r| r.old_path.clone())
                });
            let p1 = self.panes[1]
                .preview_rows
                .iter()
                .find(|r| r.included && !r.is_dir)
                .map(|r| r.old_path.clone())
                .or_else(|| {
                    self.panes[1]
                        .preview_rows
                        .get(self.panes[1].cursor_idx)
                        .filter(|r| !r.is_dir)
                        .map(|r| r.old_path.clone())
                });
            if let (Some(a), Some(b)) = (p0, p1) {
                candidates = vec![a, b];
            }
        }

        if candidates.len() < 2 {
            self.status_msg = self
                .lang
                .tr(
                    "Для Diff отметьте 2 файла в панели (или по 1 файлу в левой и правой панелях).",
                    "Select 2 files in the pane (or 1 file in each pane) to run Diff.",
                )
                .to_string();
            return;
        }

        let left_p = candidates[0].clone();
        let right_p = candidates[1].clone();
        let l_bytes = lister_ops::load_file_head_bytes(&left_p, 1024 * 1024)
            .map(|(b, _, _)| b)
            .unwrap_or_default();
        let r_bytes = lister_ops::load_file_head_bytes(&right_p, 1024 * 1024)
            .map(|(b, _, _)| b)
            .unwrap_or_default();
        let l_txt = lister_ops::decode_bytes(&l_bytes, self.lister.encoding);
        let r_txt = lister_ops::decode_bytes(&r_bytes, self.lister.encoding);

        self.lister.diff_left_path = Some(left_p);
        self.lister.diff_right_path = Some(right_p);
        self.lister.diff_rows = lister_ops::compute_line_diff(&l_txt, &r_txt);
        self.lister.mode = ListerMode::Diff;
        self.lister.open = true;
    }

    fn open_unpack_modal(&mut self, archive_path: PathBuf) {
        match archive_ops::list_archive_detailed(&archive_path) {
            Ok(entries) => {
                let selected: HashSet<String> =
                    entries.iter().map(|e| e.name.clone()).collect();
                self.zip_unpack_modal = Some(UnpackModalState {
                    archive_path,
                    entries,
                    selected,
                    selective: false,
                    load_err: None,
                });
            }
            Err(e) => {
                self.zip_unpack_modal = Some(UnpackModalState {
                    archive_path,
                    entries: Vec::new(),
                    selected: HashSet::new(),
                    selective: false,
                    load_err: Some(e),
                });
            }
        }
    }

    fn refresh_sync_plan(&mut self) {
        if !self.dual_pane {
            self.sync_modal.plan.clear();
            return;
        }
        let (Some(ldir), Some(rdir)) = (
            self.panes[0].current_dir.as_deref(),
            self.panes[1].current_dir.as_deref(),
        ) else {
            self.sync_modal.plan.clear();
            return;
        };
        let (l_marks, r_marks) = file_ops::compute_pane_comparison(
            &self.panes[0].all_entries,
            &self.panes[1].all_entries,
        );
        self.panes[0].compare_marks = l_marks.clone();
        self.panes[1].compare_marks = r_marks.clone();
        self.sync_modal.plan = file_ops::build_sync_plan(
            &self.panes[0].all_entries,
            &self.panes[1].all_entries,
            &l_marks,
            &r_marks,
            ldir,
            rdir,
            self.sync_modal.direction,
            self.sync_modal.mirror_delete,
        );
    }

    fn open_sync_modal(&mut self) {
        if !self.dual_pane
            || self.panes[0].current_dir.is_none()
            || self.panes[1].current_dir.is_none()
        {
            self.status_msg = self
                .lang
                .tr(
                    "Откройте папки в обеих панелях для синхронизации.",
                    "Open folders in both panes to sync.",
                )
                .to_string();
            return;
        }
        self.compare_active = true;
        self.sync_modal.direction = if self.active_pane == 0 {
            SyncDirection::LeftToRight
        } else {
            SyncDirection::RightToLeft
        };
        self.refresh_sync_plan();
        self.sync_modal.open = true;
    }

    fn start_folder_sizes_for_active_pane(&mut self, ctx: &egui::Context) {
        let ap = self.active_pane;
        if let Some(prev) = self.panes[ap].folder_size_job.take() {
            prev.cancel.store(true, Ordering::Relaxed);
        }
        let dirs: Vec<PathBuf> = self.panes[ap]
            .all_entries
            .iter()
            .filter(|e| e.is_dir)
            .map(|e| e.path.clone())
            .collect();
        if dirs.is_empty() {
            return;
        }
        self.panes[ap].folder_sizes.clear();
        self.panes[ap].folder_size_job = Some(file_ops::start_folder_size_job(dirs, ctx.clone()));
    }

    fn invert_selection_in_active_pane(&mut self) {
        let pane_idx = self.active_pane;
        let paths: Vec<PathBuf> = self.panes[pane_idx]
            .preview_rows
            .iter()
            .map(|r| r.old_path.clone())
            .collect();
        for p in paths {
            if self.panes[pane_idx].excluded_paths.contains(&p) {
                self.panes[pane_idx].excluded_paths.remove(&p);
            } else {
                self.panes[pane_idx].excluded_paths.insert(p);
            }
        }
        self.recalculate_pane(pane_idx);
    }

    fn select_same_ext_in_active_pane(&mut self) {
        let ap = self.active_pane;
        let target_ext = self
            .selected_path
            .as_ref()
            .and_then(|sp| sp.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()))
            .or_else(|| {
                self.panes[ap]
                    .preview_rows
                    .get(self.panes[ap].cursor_idx)
                    .filter(|r| !r.is_dir)
                    .and_then(|r| {
                        Path::new(&r.old_name)
                            .extension()
                            .map(|e| e.to_string_lossy().to_ascii_lowercase())
                    })
            });
        let Some(ext) = target_ext else {
            return;
        };
        let mut matched = 0usize;
        let paths: Vec<PathBuf> = self.panes[ap]
            .preview_rows
            .iter()
            .filter(|r| {
                !r.is_dir
                    && Path::new(&r.old_name)
                        .extension()
                        .map(|e| e.to_string_lossy().to_ascii_lowercase() == ext)
                        .unwrap_or(false)
            })
            .map(|r| r.old_path.clone())
            .collect();
        for p in paths {
            self.panes[ap].excluded_paths.remove(&p);
            matched += 1;
        }
        self.recalculate_pane(ap);
        self.status_msg = match self.lang {
            Lang::Ru => format!("Выделено .{} файлов: {} шт.", ext, matched),
            Lang::En => format!("Selected .{} files: {}", ext, matched),
        };
    }

    fn export_table_dialog(&mut self, as_csv: bool) {
        let default_name = if as_csv {
            "restem_preview.csv"
        } else {
            "restem_preview.txt"
        };
        let (filter_name, ext) = if as_csv {
            ("CSV (.csv)", "csv")
        } else {
            ("Text (.txt)", "txt")
        };
        if let Some(save_path) = rfd::FileDialog::new()
            .set_file_name(default_name)
            .add_filter(filter_name, &[ext])
            .save_file()
        {
            let content = if as_csv {
                rename_engine::export_preview_csv(&self.active().preview_rows)
            } else {
                rename_engine::export_preview_txt(&self.active().preview_rows)
            };
            if fs::write(&save_path, content).is_ok() {
                let msg = match self.lang {
                    Lang::Ru => format!("Таблица экспортирована: {}", save_path.display()),
                    Lang::En => format!("Table exported: {}", save_path.display()),
                };
                self.status_msg = msg.clone();
                self.push_log(msg);
            }
        }
    }

    fn active_selected_or_cursor_paths(&self) -> Vec<PathBuf> {
        let p = self.active();
        let checked: Vec<PathBuf> = p
            .preview_rows
            .iter()
            .filter(|r| r.included)
            .map(|r| r.old_path.clone())
            .collect();
        if !checked.is_empty() {
            return checked;
        }
        if let Some(sel) = &self.selected_path {
            return vec![sel.clone()];
        }
        p.preview_rows
            .get(p.cursor_idx)
            .map(|r| vec![r.old_path.clone()])
            .unwrap_or_default()
    }

    fn clipboard_copy_selected(&mut self, cut: bool) {
        let paths = self.active_selected_or_cursor_paths();
        if paths.is_empty() {
            return;
        }
        match file_ops::clipboard_set_files(&paths, cut) {
            Ok(()) => {
                let msg = match self.lang {
                    Lang::Ru => format!(
                        "{} в системный буфер: {} шт.",
                        if cut { "Вырезано" } else { "Скопировано" },
                        paths.len()
                    ),
                    Lang::En => format!(
                        "{} to system clipboard: {} items",
                        if cut { "Cut" } else { "Copied" },
                        paths.len()
                    ),
                };
                self.status_msg = msg.clone();
                self.push_log(msg);
            }
            Err(e) => self.status_msg = e,
        }
    }

    fn clipboard_paste_to_active_pane(&mut self, ctx: &egui::Context) {
        let Some(dst_dir) = self.active().current_dir.clone() else {
            return;
        };
        if self.transfer_job.is_some() {
            return;
        }
        match file_ops::clipboard_get_files() {
            Ok((paths, is_cut)) => {
                if paths.is_empty() {
                    return;
                }
                let items: Vec<file_ops::TransferItem> = paths
                    .into_iter()
                    .filter(|p| p.exists())
                    .map(|src| {
                        let is_dir = src.is_dir();
                        let size = if is_dir {
                            0
                        } else {
                            fs::metadata(&src).map(|m| m.len()).unwrap_or(0)
                        };
                        let name = src.file_name().unwrap_or_default().to_os_string();
                        file_ops::TransferItem {
                            src,
                            dst: dst_dir.join(name),
                            is_dir,
                            size,
                        }
                    })
                    .collect();
                if !items.is_empty() {
                    let mode = if is_cut {
                        TransferMode::Move
                    } else {
                        TransferMode::Copy
                    };
                    self.transfer_job = Some(file_ops::start_transfer_job(
                        items,
                        mode,
                        ConflictPolicy::AutoSuffix,
                        ctx.clone(),
                    ));
                }
            }
            Err(e) => self.status_msg = e,
        }
    }

    fn start_hash_calc_for_active(&mut self, ctx: &egui::Context) {
        let paths: Vec<PathBuf> = self
            .active_selected_or_cursor_paths()
            .into_iter()
            .filter(|p| p.is_file())
            .collect();
        if paths.is_empty() {
            self.hash_modal.open = true;
            return;
        }
        if let Some(prev) = self.hash_modal.job.take() {
            prev.cancel.store(true, Ordering::Relaxed);
        }
        self.hash_modal.rows.clear();
        self.hash_modal.verify_results.clear();
        self.hash_modal.job = Some(hash_utils::start_hash_job(paths, ctx.clone()));
        self.hash_modal.open = true;
    }

    fn history_back(&mut self, pane_idx: usize, ctx: &egui::Context) {
        let pane = &mut self.panes[pane_idx];
        if pane.history_pos > 0 && pane.history_pos < pane.history.len() {
            pane.history_pos -= 1;
            let dir = pane.history[pane.history_pos].clone();
            self.open_dir_in_pane_internal(pane_idx, dir, false, true, true, ctx);
        }
    }

    fn history_forward(&mut self, pane_idx: usize, ctx: &egui::Context) {
        let pane = &mut self.panes[pane_idx];
        if pane.history_pos + 1 < pane.history.len() {
            pane.history_pos += 1;
            let dir = pane.history[pane.history_pos].clone();
            self.open_dir_in_pane_internal(pane_idx, dir, false, true, true, ctx);
        }
    }

    fn new_tab_in_pane(&mut self, pane_idx: usize, ctx: &egui::Context) {
        let dir = self.panes[pane_idx]
            .current_dir
            .clone()
            .or_else(|| self.drives.first().cloned());
        if let Some(d) = dir {
            let pane = &mut self.panes[pane_idx];
            if pane.tabs.is_empty() {
                pane.tabs.push(d.clone());
            }
            pane.tabs.push(d.clone());
            pane.active_tab = pane.tabs.len() - 1;
            self.open_dir_in_pane_internal(pane_idx, d, true, false, true, ctx);
        }
    }

    fn switch_tab_in_pane(&mut self, pane_idx: usize, tab_idx: usize, ctx: &egui::Context) {
        if tab_idx < self.panes[pane_idx].tabs.len() {
            self.panes[pane_idx].active_tab = tab_idx;
            let dir = self.panes[pane_idx].tabs[tab_idx].clone();
            self.open_dir_in_pane_internal(pane_idx, dir, true, false, true, ctx);
        }
    }

    fn close_tab_in_pane(&mut self, pane_idx: usize, tab_idx: usize, ctx: &egui::Context) {
        let pane = &mut self.panes[pane_idx];
        if pane.tabs.len() <= 1 || tab_idx >= pane.tabs.len() {
            return;
        }
        let closing_active = pane.active_tab == tab_idx;
        pane.tabs.remove(tab_idx);
        if pane.active_tab >= pane.tabs.len() {
            pane.active_tab = pane.tabs.len() - 1;
        } else if !closing_active && tab_idx < pane.active_tab {
            pane.active_tab -= 1;
        }
        if closing_active {
            let dir = pane.tabs[pane.active_tab].clone();
            self.open_dir_in_pane_internal(pane_idx, dir, true, false, true, ctx);
        } else {
            self.save_session();
        }
    }

    fn toggle_bookmark_current(&mut self) {
        let Some(dir) = self.active().current_dir.clone() else {
            return;
        };
        if let Some(pos) = self.bookmarks.iter().position(|b| b == &dir) {
            self.bookmarks.remove(pos);
            self.status_msg = match self.lang {
                Lang::Ru => format!("Удалено из избранного: {}", dir.display()),
                Lang::En => format!("Removed bookmark: {}", dir.display()),
            };
        } else {
            self.bookmarks.push(dir.clone());
            self.status_msg = match self.lang {
                Lang::Ru => format!("Добавлено в избранное: {}", dir.display()),
                Lang::En => format!("Bookmarked: {}", dir.display()),
            };
        }
        self.save_session();
    }

    fn apply_mask_selection(&mut self, select: bool) {
        let pat = self.mask_pattern.clone();
        let pane = self.active_mut();
        let mut matched = 0usize;
        for row in &pane.preview_rows {
            if search_ops::wildcard_matches(&row.old_name, &pat) {
                matched += 1;
                if select {
                    pane.excluded_paths.remove(&row.old_path);
                } else {
                    pane.excluded_paths.insert(row.old_path.clone());
                }
            }
        }
        let pane_idx = self.active_pane;
        self.recalculate_pane(pane_idx);
        self.status_msg = match self.lang {
            Lang::Ru => format!(
                "{} по маске «{}»: {} шт.",
                if select { "Выбрано" } else { "Снято" },
                pat,
                matched
            ),
            Lang::En => format!(
                "{} matching '{}': {} items",
                if select { "Selected" } else { "Deselected" },
                pat,
                matched
            ),
        };
    }

    fn load_search_results_to_pane(&mut self, results: Vec<FsEntry>) {
        let idx = self.active_pane;
        let count = results.len();
        {
            let pane = &mut self.panes[idx];
            if let Some(prev) = &pane.scan_job {
                prev.cancel.store(true, Ordering::Relaxed);
            }
            pane.scan_job = None;
            pane.excluded_paths.clear();
            pane.manual_overrides.clear();
            pane.hash_cache.clear();
            pane.compare_marks.clear();
            pane.cursor_idx = 0;
            pane.is_search_results = true;
            pane.all_entries = results;
        }
        self.recalculate_pane(idx);
        self.status_msg = match self.lang {
            Lang::Ru => format!("Результаты поиска выведены на панель: {} шт.", count),
            Lang::En => format!("Loaded search results to pane: {} items", count),
        };
    }

    fn reload_pane(&mut self, pane_idx: usize, ctx: &egui::Context) {
        if let Some(dir) = self.panes[pane_idx].current_dir.clone() {
            self.reload_pane_with_dir(pane_idx, dir, ctx);
        }
    }

    fn reload_visible_panes(&mut self, ctx: &egui::Context) {
        self.reload_pane(0, ctx);
        if self.dual_pane {
            self.reload_pane(1, ctx);
        }
    }

    fn reload_pane_with_dir(&mut self, pane_idx: usize, root_dir: PathBuf, ctx: &egui::Context) {
        let pane = &mut self.panes[pane_idx];
        if let Some(prev) = &pane.scan_job {
            prev.cancel.store(true, Ordering::Relaxed);
        }
        pane.path_input = root_dir.display().to_string();
        pane.current_dir = Some(root_dir.clone());
        pane.scan_job = Some(scanner::start_background_scan(
            root_dir,
            pane.recursive,
            self.hide_system_hidden,
            self.use_external_mediainfo,
            ctx.clone(),
        ));
    }

    fn refresh_comparison(&mut self) {
        if self.dual_pane && self.compare_active {
            let (l_marks, r_marks) = file_ops::compute_pane_comparison_with_hash(
                &self.panes[0].all_entries,
                &self.panes[1].all_entries,
                self.compare_by_content,
            );
            self.panes[0].compare_marks = l_marks;
            self.panes[1].compare_marks = r_marks;
        } else {
            self.panes[0].compare_marks.clear();
            self.panes[1].compare_marks.clear();
        }
    }

    fn start_sim_photo_scan(&mut self, ctx: &egui::Context) {
        if let Some(prev) = self.sim_job.take() {
            prev.cancel.store(true, Ordering::Relaxed);
        }
        let img_paths: Vec<PathBuf> = self
            .active()
            .all_entries
            .iter()
            .filter(|e| !e.is_dir && e.is_image)
            .map(|e| e.path.clone())
            .collect();
        self.sim_scanning = true;
        self.sim_progress = (0, img_paths.len());
        self.sim_groups.clear();
        self.sim_checked.clear();
        self.sim_job = Some(image_ops::start_sim_photo_scan(
            img_paths,
            self.sim_threshold,
            ctx.clone(),
        ));
    }

    fn start_external_editor_for_active(&mut self) {
        let mut paths = Vec::new();
        let mut lines = Vec::new();
        for row in &self.active().preview_rows {
            if row.included {
                paths.push(row.old_path.clone());
                lines.push(row.new_name.clone());
            }
        }
        if paths.is_empty() {
            self.status_msg = self
                .lang
                .tr("Отметьте файлы для правки во внешнем редакторе.", "Check items to edit externally.")
                .to_string();
            return;
        }
        let tmp_path = env::temp_dir().join(format!("restem_names_{}.txt", std::process::id()));
        if fs::write(&tmp_path, lines.join("\r\n")).is_ok() {
            open_in_system(&tmp_path);
            self.ext_edit_paths = paths;
            self.ext_edit_tmp_path = Some(tmp_path);
            self.ext_edit_modal_open = true;
        }
    }

    fn run_watch_folder_tick(&mut self, ctx: &egui::Context) {
        if !self.watch_enabled {
            return;
        }
        let Some(dir) = self.watch_dir.clone() else {
            return;
        };
        if !dir.is_dir() {
            return;
        }
        let now_inst = std::time::Instant::now();
        if let Some(last) = self.watch_last_scan {
            if now_inst.duration_since(last) < std::time::Duration::from_secs(3) {
                return;
            }
        }
        self.watch_last_scan = Some(now_inst);

        let now_sys = std::time::SystemTime::now();
        let Ok(rd) = fs::read_dir(&dir) else {
            return;
        };
        let mut entries = Vec::new();
        for item in rd.flatten() {
            let p = item.path();
            if p.is_dir() {
                continue;
            }
            let Ok(meta) = fs::metadata(&p) else {
                continue;
            };
            // Only pick files settled for >= 2 seconds
            if let Ok(mod_t) = meta.modified() {
                if let Ok(age) = now_sys.duration_since(mod_t) {
                    if age < std::time::Duration::from_secs(2) {
                        continue;
                    }
                }
            }
            if let Some(entry) = scanner::build_fs_entry(
                &dir,
                &p,
                0,
                Some(&meta),
                self.use_external_mediainfo,
            ) {
                entries.push(entry);
            }
        }
        if entries.is_empty() {
            return;
        }
        let cfg = if !self.watch_preset.is_empty() {
            if let Some(fp) = self.user_presets.iter().find(|p| p.title == self.watch_preset) {
                RenameConfig::from(fp)
            } else {
                self.to_rename_config_for(self.active())
            }
        } else {
            self.to_rename_config_for(self.active())
        };
        let excluded = HashSet::new();
        let overrides = HashMap::new();
        let mut hc = HashMap::new();
        let summary = compute_preview(
            Some(dir.as_path()),
            &entries,
            &excluded,
            &overrides,
            &cfg,
            &mut hc,
        );
        let ready: Vec<PreviewRow> = summary
            .rows
            .into_iter()
            .filter(|r| r.included && r.changed && r.issue == RowIssue::None)
            .collect();
        if !ready.is_empty() {
            if let Ok(batch) = execute_rename_batch(&ready, self.lang) {
                let cnt = batch.moves.len();
                if cnt > 0 {
                    let msg = match self.lang {
                        Lang::Ru => format!("👁 Watch-папка: переименовано {} файлов", cnt),
                        Lang::En => format!("👁 Watch Folder: renamed {} files", cnt),
                    };
                    self.status_msg = msg.clone();
                    self.push_log(msg);
                    if self.active().current_dir.as_ref() == Some(&dir) {
                        let ap = self.active_pane;
                        self.reload_pane(ap, ctx);
                    }
                }
            }
        }
    }

    fn recalculate_pane(&mut self, pane_idx: usize) {
        let cfg = self.to_rename_config_for(&self.panes[pane_idx]);
        let pane = &mut self.panes[pane_idx];
        let summary = compute_preview(
            pane.current_dir.as_deref(),
            &pane.all_entries,
            &pane.excluded_paths,
            &pane.manual_overrides,
            &cfg,
            &mut pane.hash_cache,
        );
        pane.preview_rows = summary.rows;
        pane.issue_count = summary.issue_count;
        pane.included_count = summary.included_count;
        pane.changed_count = summary.changed_count;
        pane.selected_total_bytes = pane
            .preview_rows
            .iter()
            .filter(|r| r.included && !r.is_dir)
            .map(|r| r.size)
            .sum();
        if pane.preview_rows.is_empty() {
            pane.cursor_idx = 0;
        } else if pane.cursor_idx >= pane.preview_rows.len() {
            pane.cursor_idx = pane.preview_rows.len() - 1;
        }

        if pane_idx == self.active_pane {
            self.update_status_summary();
        }
    }

    fn recalculate_all_panes(&mut self) {
        self.recalculate_pane(0);
        if self.dual_pane {
            self.recalculate_pane(1);
        }
        self.refresh_comparison();
        self.update_status_summary();
    }

    fn update_status_summary(&mut self) {
        let p = self.active();
        let sel_sz = Self::format_size(p.selected_total_bytes, false);
        let disk_str = p
            .disk_space
            .map(|(avail, _)| format!("  •  💾 {}", format_disk_bytes(avail)))
            .unwrap_or_default();
        let msg = match self.lang {
            Lang::Ru => format!(
                "Показано: {} (из {})  •  Выбрано: {} ({})  •  К переименованию: {}{}{}",
                p.preview_rows.len(),
                p.all_entries.len(),
                p.included_count,
                sel_sz,
                p.changed_count,
                if p.issue_count > 0 {
                    format!("  •  ⚠ Конфликты: {}", p.issue_count)
                } else {
                    String::new()
                },
                disk_str
            ),
            Lang::En => format!(
                "Shown: {} (of {})  •  Selected: {} ({})  •  Ready to rename: {}{}{}",
                p.preview_rows.len(),
                p.all_entries.len(),
                p.included_count,
                sel_sz,
                p.changed_count,
                if p.issue_count > 0 {
                    format!("  •  ⚠ Issues: {}", p.issue_count)
                } else {
                    String::new()
                },
                disk_str
            ),
        };
        self.status_msg = msg;
    }

    fn poll_background_tasks(&mut self, ctx: &egui::Context) {
        for pane_idx in 0..2 {
            let mut finished_scan: Option<ScanMsg> = None;
            if let Some(job) = &mut self.panes[pane_idx].scan_job {
                while let Ok(msg) = job.rx.try_recv() {
                    match msg {
                        ScanMsg::Progress {
                            scanned,
                            current_name,
                        } => {
                            job.scanned = scanned;
                            job.current_name = current_name;
                        }
                        done @ ScanMsg::Done { .. } => {
                            finished_scan = Some(done);
                        }
                    }
                }
            }
            if let Some(ScanMsg::Done {
                root_dir,
                entries,
                subfolders,
                cancelled,
            }) = finished_scan
            {
                self.panes[pane_idx].scan_job = None;
                if !cancelled {
                    self.panes[pane_idx].disk_space = file_ops::disk_space_info(&root_dir);
                    self.panes[pane_idx].path_input = root_dir.display().to_string();
                    self.panes[pane_idx].current_dir = Some(root_dir);
                    self.panes[pane_idx].subfolders = subfolders;
                    self.panes[pane_idx].all_entries = entries;
                    self.recalculate_pane(pane_idx);
                    self.refresh_comparison();
                } else if pane_idx == self.active_pane {
                    self.status_msg = self
                        .lang
                        .tr("Сканирование отменено пользователем.", "Scan cancelled.")
                        .to_string();
                }
            }
        }

        let mut transfer_done: Option<TransferMsg> = None;
        if let Some(job) = &mut self.transfer_job {
            while let Ok(msg) = job.rx.try_recv() {
                match msg {
                    TransferMsg::Progress {
                        done_items,
                        total_items,
                        done_bytes,
                        total_bytes,
                        current_name,
                    } => {
                        job.done_items = done_items;
                        job.total_items = total_items;
                        job.done_bytes = done_bytes;
                        job.total_bytes = total_bytes;
                        job.current_name = current_name;
                    }
                    done @ TransferMsg::Done { .. } => {
                        transfer_done = Some(done);
                    }
                }
            }
        }
        if let Some(TransferMsg::Done {
            mode,
            succeeded,
            skipped,
            errors,
            cancelled,
        }) = transfer_done
        {
            self.transfer_job = None;
            self.reload_visible_panes(ctx);
            let op_ru = if mode == TransferMode::Copy {
                "Скопировано"
            } else {
                "Перемещено"
            };
            let op_en = if mode == TransferMode::Copy {
                "Copied"
            } else {
                "Moved"
            };
            self.status_msg = if cancelled {
                match self.lang {
                    Lang::Ru => format!("Операция отменена ({}: {})", op_ru, succeeded),
                    Lang::En => format!("Operation cancelled ({}: {})", op_en, succeeded),
                }
            } else if !errors.is_empty() {
                match self.lang {
                    Lang::Ru => format!(
                        "{}: {} • Пропущено: {} • Ошибки ({}): {}",
                        op_ru, succeeded, skipped, errors.len(), errors[0]
                    ),
                    Lang::En => format!(
                        "{}: {} • Skipped: {} • Errors ({}): {}",
                        op_en, succeeded, skipped, errors.len(), errors[0]
                    ),
                }
            } else {
                match self.lang {
                    Lang::Ru => format!("{}: {}  •  Пропущено: {}", op_ru, succeeded, skipped),
                    Lang::En => format!("{}: {}  •  Skipped: {}", op_en, succeeded, skipped),
                }
            };
        }

        if let Some(rx) = &self.video_thumb_rx {
            if let Ok((target_path, png_opt)) = rx.try_recv() {
                self.video_thumb_rx = None;
                if self.selected_path.as_ref() == Some(&target_path) {
                    if let PreviewState::Video {
                        thumb,
                        loading_thumb,
                        ..
                    } = &mut self.preview_state
                    {
                        *loading_thumb = false;
                        if let Some(bytes) = png_opt {
                            *thumb =
                                texture_from_memory(ctx, "item_preview_video_frame", &bytes, 320);
                        }
                    }
                }
            }
        }

        let mut dup_done: Option<Vec<DuplicateGroup>> = None;
        if let Some(rx) = &self.dup_rx {
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    DupScanMsg::Progress { done, total } => {
                        self.dup_progress = (done, total);
                    }
                    DupScanMsg::Done(groups) => {
                        dup_done = Some(groups);
                    }
                }
            }
        }
        if let Some(groups) = dup_done {
            self.dup_scanning = false;
            self.dup_rx = None;
            self.dup_cancel = None;
            self.dup_groups = groups;
        }

        if let Some(rx) = &self.update_rx {
            if let Ok(res) = rx.try_recv() {
                self.update_rx = None;
                self.update_state = match res {
                    Ok(Some(info)) => UpdateCheckState::Available(info),
                    Ok(None) => UpdateCheckState::UpToDate,
                    Err(_) => UpdateCheckState::Failed,
                };
            }
        }

        let mut archive_done: Option<ArchiveMsg> = None;
        if let Some(job) = &mut self.archive_job {
            while let Ok(msg) = job.rx.try_recv() {
                match msg {
                    ArchiveMsg::Progress {
                        done,
                        total,
                        current,
                    } => {
                        job.done = done;
                        job.total = total;
                        job.current = current;
                    }
                    done @ ArchiveMsg::Done { .. } => {
                        archive_done = Some(done);
                    }
                }
            }
        }
        if let Some(ArchiveMsg::Done {
            is_pack,
            count,
            errors,
            cancelled,
        }) = archive_done
        {
            self.archive_job = None;
            self.reload_visible_panes(ctx);
            self.status_msg = if cancelled {
                self.lang
                    .tr("Операция с архивом отменена.", "Archive operation cancelled.")
                    .to_string()
            } else if !errors.is_empty() {
                format!("ZIP ({}): {}", errors.len(), errors[0])
            } else if is_pack {
                match self.lang {
                    Lang::Ru => format!("Упаковано в ZIP файлов: {}", count),
                    Lang::En => format!("Packed into ZIP: {} files", count),
                }
            } else {
                match self.lang {
                    Lang::Ru => format!("Распаковано из ZIP файлов: {}", count),
                    Lang::En => format!("Extracted from ZIP: {} files", count),
                }
            };
        }

        let mut search_done: Option<(Vec<FsEntry>, bool)> = None;
        if let Some(job) = &mut self.search_job {
            while let Ok(msg) = job.rx.try_recv() {
                match msg {
                    SearchMsg::Progress {
                        scanned,
                        found,
                        current,
                    } => {
                        job.scanned = scanned;
                        job.found = found;
                        job.current = current;
                    }
                    SearchMsg::Done { results, cancelled } => {
                        search_done = Some((results, cancelled));
                    }
                }
            }
        }
        if let Some((results, cancelled)) = search_done {
            self.search_job = None;
            self.search_results = results;
            if cancelled {
                self.status_msg = self
                    .lang
                    .tr("Поиск остановлен пользователем.", "Search cancelled.")
                    .to_string();
            }
        }

        for pane_idx in 0..2 {
            let mut fs_done = false;
            if let Some(job) = &mut self.panes[pane_idx].folder_size_job {
                while let Ok(msg) = job.rx.try_recv() {
                    match msg {
                        FolderSizeMsg::Item { dir, size } => {
                            job.done += 1;
                            self.panes[pane_idx].folder_sizes.insert(dir, size);
                        }
                        FolderSizeMsg::Done => {
                            fs_done = true;
                        }
                    }
                }
            }
            if fs_done {
                self.panes[pane_idx].folder_size_job = None;
            }
        }

        let mut hash_done = false;
        if let Some(job) = &mut self.hash_modal.job {
            while let Ok(msg) = job.rx.try_recv() {
                match msg {
                    HashJobMsg::Progress { done, total, row } => {
                        job.done = done;
                        job.total = total;
                        self.hash_modal.rows.push(row);
                    }
                    HashJobMsg::Done { .. } => {
                        hash_done = true;
                    }
                }
            }
        }
        if hash_done {
            self.hash_modal.job = None;
        }

        let mut sim_done: Option<Vec<SimilarPhotoGroup>> = None;
        if let Some(job) = &self.sim_job {
            while let Ok(msg) = job.rx.try_recv() {
                match msg {
                    SimScanMsg::Progress { done, total } => {
                        self.sim_progress = (done, total);
                    }
                    SimScanMsg::Done(groups) => {
                        sim_done = Some(groups);
                    }
                }
            }
        }
        if let Some(groups) = sim_done {
            self.sim_scanning = false;
            self.sim_job = None;
            self.sim_groups = groups;
        }

        let mut conv_done: Option<(usize, Vec<String>, bool)> = None;
        if let Some(job) = &mut self.img_conv_job {
            while let Ok(msg) = job.rx.try_recv() {
                match msg {
                    ImgConvertMsg::Progress {
                        done,
                        total,
                        current,
                    } => {
                        job.done = done;
                        job.total = total;
                        job.current = current;
                    }
                    ImgConvertMsg::Done {
                        succeeded,
                        errors,
                        cancelled,
                    } => {
                        conv_done = Some((succeeded, errors, cancelled));
                    }
                }
            }
        }
        if let Some((cnt, errs, canc)) = conv_done {
            self.img_conv_job = None;
            self.reload_visible_panes(ctx);
            let msg = if canc {
                self.lang.tr("Конвертация фото отменена.", "Image conversion cancelled.").to_string()
            } else if !errs.is_empty() {
                format!("Convert ({}): {}", errs.len(), errs[0])
            } else {
                match self.lang {
                    Lang::Ru => format!("Конвертировано фото: {}", cnt),
                    Lang::En => format!("Converted images: {}", cnt),
                }
            };
            self.status_msg = msg.clone();
            self.push_log(msg);
        }

        let mut split_done: Option<(String, Option<String>, bool)> = None;
        if let Some(job) = &mut self.split_job {
            while let Ok(msg) = job.rx.try_recv() {
                match msg {
                    SplitOpMsg::Progress {
                        done_bytes,
                        total_bytes,
                        current,
                    } => {
                        job.done_bytes = done_bytes;
                        job.total_bytes = total_bytes;
                        job.current = current;
                    }
                    SplitOpMsg::Done {
                        message,
                        err,
                        cancelled,
                    } => {
                        split_done = Some((message, err, cancelled));
                    }
                }
            }
        }
        if let Some((summary, err, cancelled)) = split_done {
            self.split_job = None;
            self.reload_visible_panes(ctx);
            let msg = if cancelled {
                self.lang
                    .tr("Разбиение/склейка отменены.", "Split/Combine cancelled.")
                    .to_string()
            } else if let Some(e) = err {
                format!("Split/Combine error: {}", e)
            } else {
                summary
            };
            self.status_msg = msg.clone();
            self.push_log(msg);
        }

        if self.watch_enabled {
            self.run_watch_folder_tick(ctx);
            ctx.request_repaint_after(std::time::Duration::from_secs(2));
        }
    }

    fn reset_rules(&mut self) {
        self.find_str.clear();
        self.replace_str.clear();
        self.use_regex = false;
        self.case_sensitive = true;
        self.extra_replaces.clear();
        self.rule_order = default_rule_order();
        self.case_mode = CaseMode::None;
        self.translit_mode = TranslitMode::None;
        self.sanitize_names = false;
        self.prefix.clear();
        self.suffix.clear();
        self.trim_start = 0;
        self.trim_end = 0;
        self.insert_text.clear();
        self.insert_pos = 0;
        self.insert_from_end = false;
        self.use_custom_list = false;
        self.num_mode = NumMode::None;
        self.num_start = 1;
        self.num_step = 1;
        self.num_pad = 2;
        self.num_sep = "_".to_string();
        self.ext_mode = ExtMode::Keep;
        self.new_ext.clear();
        self.ext_filter.clear();
        self.ext_exclude_filter.clear();
        self.exclude_words_filter.clear();
        self.size_filter_mode = SizeFilterMode::Any;
        self.auto_suffix_duplicates = false;
        self.sync_sidecars = false;
        self.organize_enabled = false;
        self.organize_template.clear();
        self.strip_brackets = false;
        self.clean_release_tags = false;
        self.swap_delimiter.clear();
        self.num_style = NumStyle::Digits;
        self.condition_mode = ConditionMode::None;
        self.condition_arg.clear();
        self.normalize_yo_e = false;
        self.date_in_name_shift_days = 0;
        self.date_in_name_reformat = false;
        for p in &mut self.panes {
            p.status_filter = StatusFilter::All;
            p.manual_overrides.clear();
        }
        self.editing_row_path = None;
        self.recalculate_all_panes();
    }

    fn push_input_history(hist: &mut Vec<String>, val: &str) {
        let trimmed = val.trim();
        if trimmed.is_empty() {
            return;
        }
        hist.retain(|x| x != trimmed);
        hist.insert(0, trimmed.to_string());
        if hist.len() > 10 {
            hist.truncate(10);
        }
    }

    fn apply_rename(&mut self, ctx: &egui::Context) {
        Self::push_input_history(&mut self.hist_find, &self.find_str);
        Self::push_input_history(&mut self.hist_replace, &self.replace_str);
        Self::push_input_history(&mut self.hist_prefix, &self.prefix);
        Self::push_input_history(&mut self.hist_suffix, &self.suffix);
        self.save_session();

        let active_idx = self.active_pane;
        match execute_rename_batch(&self.panes[active_idx].preview_rows, self.lang) {
            Ok(batch) => {
                let count = batch.moves.len();
                if count > 0 {
                    if self.undo_stack.len() >= 20 {
                        self.undo_stack.remove(0);
                    }
                    self.undo_stack.push(batch);
                }
                self.panes[active_idx].manual_overrides.clear();
                self.editing_row_path = None;
                self.reload_visible_panes(ctx);
                let msg = match self.lang {
                    Lang::Ru => format!("Успешно переименовано объектов: {}", count),
                    Lang::En => format!("Successfully renamed items: {}", count),
                };
                self.status_msg = msg.clone();
                self.push_log(msg);
            }
            Err(err) => {
                self.status_msg = err.clone();
                self.push_log(err);
            }
        }
    }

    fn undo_rename(&mut self, ctx: &egui::Context) {
        let Some(last_batch) = self.undo_stack.pop() else {
            return;
        };
        let (restored, err) = execute_undo_batch(last_batch);
        self.reload_visible_panes(ctx);
        let msg = if let Some(e) = err {
            format!("Undo partial ({}): {}", restored, e)
        } else {
            match self.lang {
                Lang::Ru => format!(
                    "Откат выполнен: возвращено {} имён (осталось шагов в истории: {})",
                    restored,
                    self.undo_stack.len()
                ),
                Lang::En => format!(
                    "Undo complete: restored {} names ({} steps left in history)",
                    restored,
                    self.undo_stack.len()
                ),
            }
        };
        self.status_msg = msg.clone();
        self.push_log(msg);
    }

    fn open_transfer_modal(&mut self, mode: TransferMode) {
        let opp_idx = self.opposite_idx();
        if self.panes[opp_idx].current_dir.is_none() {
            self.status_msg = self
                .lang
                .tr(
                    "Откройте целевую папку в противоположной панели.",
                    "Open a destination folder in the opposite pane first.",
                )
                .to_string();
            return;
        }
        let has_items = self.active().preview_rows.iter().any(|r| r.included);
        if !has_items {
            self.status_msg = self
                .lang
                .tr(
                    "Отметьте файлы или папки в активной панели.",
                    "Check files or folders in the active pane first.",
                )
                .to_string();
            return;
        }
        let default_rename = self.active().changed_count > 0;
        self.transfer_modal = Some(TransferModalState {
            mode,
            apply_rename_rules: default_rename,
            conflict_policy: ConflictPolicy::AutoSuffix,
        });
    }

    fn trigger_inline_rename_selected(&mut self) {
        let target = self
            .selected_path
            .as_ref()
            .and_then(|sel| {
                self.active()
                    .preview_rows
                    .iter()
                    .find(|r| &r.old_path == sel)
            })
            .or_else(|| self.active().preview_rows.iter().find(|r| r.included))
            .map(|row| (row.old_path.clone(), row.new_name.clone()));

        if let Some((path, name)) = target {
            self.editing_row_path = Some(path);
            self.editing_row_text = name;
        }
    }

    fn toggle_dual_pane(&mut self, ctx: &egui::Context) {
        self.dual_pane = !self.dual_pane;
        if self.dual_pane {
            if self.panes[1].current_dir.is_none() {
                if let Some(dir) = self.panes[0].current_dir.clone() {
                    self.open_dir_in_pane(1, dir, ctx);
                }
            } else {
                self.recalculate_pane(1);
                self.refresh_comparison();
            }
        } else {
            self.active_pane = 0;
            self.compare_active = false;
            self.refresh_comparison();
        }
        self.save_settings();
    }

    fn handle_keyboard_shortcuts(&mut self, ctx: &egui::Context) -> ShortcutFlags {
        let mut flags = ShortcutFlags::default();
        let wants_kb = ctx.wants_keyboard_input();

        ctx.input(|i| {
            if self.hotkeys.dual_pane.matches(i) {
                flags.toggle_dual = true;
            }
            if self.hotkeys.quick_view.matches(i) && !wants_kb {
                flags.toggle_quick_view = true;
            }
            if i.modifiers.ctrl && i.key_pressed(egui::Key::R) {
                flags.reload = true;
            }
            if i.modifiers.ctrl && i.key_pressed(egui::Key::T) {
                flags.new_tab = true;
            }
            if i.modifiers.ctrl && i.key_pressed(egui::Key::W) {
                flags.close_tab = true;
            }
            if i.modifiers.ctrl && i.key_pressed(egui::Key::D) {
                flags.toggle_bookmark = true;
            }
            if self.hotkeys.mask.matches(i) && !wants_kb {
                flags.open_mask = true;
            }
            if (self.hotkeys.cmd_palette.matches(i)
                || (i.modifiers.ctrl && i.key_pressed(egui::Key::K)))
                && !wants_kb
            {
                flags.open_cmd_palette = true;
            }
            if i.modifiers.alt && i.modifiers.shift && i.key_pressed(egui::Key::Enter) {
                flags.calc_folder_sizes = true;
            }
            if i.modifiers.alt && i.key_pressed(egui::Key::Equals) && !wants_kb {
                flags.select_same_ext = true;
            }
            if i.modifiers.ctrl && !wants_kb {
                if i.key_pressed(egui::Key::C) {
                    flags.clip_copy = true;
                }
                if i.key_pressed(egui::Key::X) {
                    flags.clip_cut = true;
                }
                if i.key_pressed(egui::Key::V) {
                    flags.clip_paste = true;
                }
            }
            if self.hotkeys.diff.matches(i) && !wants_kb {
                flags.open_diff = true;
            } else if self.hotkeys.lister.matches(i) && !wants_kb {
                flags.view = true;
            }
            if i.modifiers.alt && i.key_pressed(egui::Key::ArrowLeft) {
                flags.history_back = true;
            }
            if i.modifiers.alt && i.key_pressed(egui::Key::ArrowRight) {
                flags.history_forward = true;
            }
            if self.hotkeys.search.matches(i) && !wants_kb {
                flags.open_search = true;
            }
            if self.hotkeys.pack.matches(i) && !wants_kb {
                flags.zip_pack = true;
            }
            if self.hotkeys.unpack.matches(i) && !wants_kb {
                flags.zip_unpack = true;
            }
            if i.key_pressed(egui::Key::F5) && !i.modifiers.alt {
                if self.dual_pane && !wants_kb {
                    flags.copy = true;
                } else if !self.dual_pane {
                    flags.reload = true;
                }
            }
            if i.modifiers.ctrl && i.key_pressed(egui::Key::Z) && !wants_kb {
                flags.undo = true;
            }
            if self.hotkeys.apply.matches(i) && !wants_kb {
                flags.apply = true;
            }
            if i.modifiers.ctrl && i.key_pressed(egui::Key::O) {
                if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                    flags.open_folder = Some(folder);
                }
            }
            if i.key_pressed(egui::Key::Delete) && !wants_kb {
                if self.active().preview_rows.iter().any(|r| r.included) {
                    flags.trash = true;
                }
            }

            if !wants_kb {
                if i.key_pressed(egui::Key::Backspace) {
                    flags.go_up = true;
                }
                if i.key_pressed(egui::Key::ArrowDown) {
                    flags.cursor_delta = 1;
                }
                if i.key_pressed(egui::Key::ArrowUp) {
                    flags.cursor_delta = -1;
                }
                if i.key_pressed(egui::Key::Space) || i.key_pressed(egui::Key::Insert) {
                    flags.cursor_toggle = true;
                }
                if i.key_pressed(egui::Key::Enter) && !i.modifiers.ctrl && !i.modifiers.alt {
                    flags.cursor_open = true;
                }
            }

            if self.dual_pane && !wants_kb {
                if i.key_pressed(egui::Key::Tab) {
                    flags.switch_pane = true;
                }
                if i.modifiers.ctrl && i.key_pressed(egui::Key::U) {
                    flags.swap_panes = true;
                }
                if i.modifiers.ctrl && i.key_pressed(egui::Key::Equals) {
                    flags.mirror_pane = true;
                }
                if i.key_pressed(egui::Key::F3) {
                    flags.view = true;
                }
                if i.key_pressed(egui::Key::F6) {
                    if i.modifiers.shift {
                        flags.inline_rename = true;
                    } else {
                        flags.move_items = true;
                    }
                }
                if i.key_pressed(egui::Key::F7) && !i.modifiers.alt {
                    flags.mkdir = true;
                }
                if i.key_pressed(egui::Key::F8) && self.active().preview_rows.iter().any(|r| r.included)
                {
                    flags.trash = true;
                }
            }
        });

        flags
    }

    fn handle_drag_and_drop(&mut self, ctx: &egui::Context) {
        let dropped_files = ctx.input(|i| i.raw.dropped_files.clone());
        if !dropped_files.is_empty() {
            let paths: Vec<PathBuf> = dropped_files.into_iter().filter_map(|f| f.path).collect();
            if paths.len() == 1 && paths[0].is_dir() {
                let target_pane = self.active_pane;
                self.open_dir_in_pane(target_pane, paths[0].clone(), ctx);
                self.dropped_files_pending = None;
            } else if !paths.is_empty() {
                if let Some(first_dir) = paths.iter().find(|p| p.is_dir()) {
                    let target_pane = self.active_pane;
                    self.open_dir_in_pane(target_pane, first_dir.clone(), ctx);
                    self.dropped_files_pending = None;
                } else if let Some(parent) = paths[0].parent().map(|p| p.to_path_buf()) {
                    self.dropped_files_pending = Some((paths, parent));
                }
            }
        }

        let is_hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
        if is_hovering {
            let lang = self.lang;
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("drag_and_drop_overlay"),
            ));
            let screen_rect = ctx.screen_rect();
            painter.rect_filled(screen_rect, 0.0, egui::Color32::from_black_alpha(185));
            painter.text(
                screen_rect.center(),
                egui::Align2::CENTER_CENTER,
                lang.tr(
                    "Отпустите мышь, чтобы открыть папку в активной панели ReStem",
                    "Drop folder here to open in active ReStem pane",
                ),
                egui::FontId::proportional(24.0),
                egui::Color32::from_rgb(30, 200, 160),
            );
        }
    }
}

#[derive(Default)]
struct ShortcutFlags {
    reload: bool,
    undo: bool,
    apply: bool,
    toggle_dual: bool,
    toggle_quick_view: bool,
    switch_pane: bool,
    swap_panes: bool,
    mirror_pane: bool,
    view: bool,
    copy: bool,
    move_items: bool,
    inline_rename: bool,
    mkdir: bool,
    trash: bool,
    new_tab: bool,
    close_tab: bool,
    history_back: bool,
    history_forward: bool,
    go_up: bool,
    toggle_bookmark: bool,
    open_mask: bool,
    zip_pack: bool,
    zip_unpack: bool,
    open_search: bool,
    open_cmd_palette: bool,
    open_diff: bool,
    calc_folder_sizes: bool,
    select_same_ext: bool,
    clip_copy: bool,
    clip_cut: bool,
    clip_paste: bool,
    cursor_delta: isize,
    cursor_toggle: bool,
    cursor_open: bool,
    open_folder: Option<PathBuf>,
}

#[derive(Default)]
struct PaneActions {
    make_active: bool,
    navigate_to: Option<PathBuf>,
    reload: bool,
    needs_recalc: bool,
    history_back: bool,
    history_forward: bool,
    new_tab: bool,
    switch_tab: Option<usize>,
    close_tab: Option<usize>,
    exit_search_view: bool,
    toggle_all: Option<bool>,
    toggled_item: Option<(PathBuf, bool)>,
    shift_range_to: Option<usize>,
    set_cursor: Option<usize>,
    clicked_sort_col: Option<SortField>,
    inspect_target: Option<PathBuf>,
    open_sys_target: Option<PathBuf>,
    reveal_target: Option<PathBuf>,
    copy_text: Option<String>,
    clip_copy_paths: Option<(Vec<PathBuf>, bool)>,
    clip_paste_here: bool,
    unpack_zip_target: Option<PathBuf>,
    lister_target: Option<PathBuf>,
    trash_target: Option<PathBuf>,
    start_inline_edit: Option<(PathBuf, String)>,
    commit_inline_edit: Option<(PathBuf, String)>,
    cancel_inline_edit: bool,
    clear_manual_override: Option<PathBuf>,
}

#[allow(clippy::too_many_arguments)]
fn render_file_pane_ui(
    ui: &mut egui::Ui,
    pane_idx: usize,
    pane: &mut FilePane,
    dual_pane: bool,
    is_active: bool,
    is_dark: bool,
    lang: Lang,
    use_diff: bool,
    organize_enabled: bool,
    compare_active: bool,
    show_ext_col: bool,
    drives: &[PathBuf],
    selected_path: &Option<PathBuf>,
    editing_row_path: &Option<PathBuf>,
    editing_buf: &mut String,
) -> PaneActions {
    let mut actions = PaneActions::default();

    let frame_resp = pane_card_frame(is_dark, is_active, dual_pane).show(ui, |ui| {
        // Вкладки панели + навигация (доступны в одно- и двухпанельном режимах)
        ui.horizontal_wrapped(|ui| {
            if dual_pane {
                let pane_title = if pane_idx == 0 {
                    lang.tr("◀ Лев.", "◀ Left")
                } else {
                    lang.tr("▶ Прав.", "▶ Right")
                };
                if ui
                    .selectable_label(is_active, egui::RichText::new(pane_title).strong())
                    .clicked()
                {
                    actions.make_active = true;
                }
            }

            if !pane.tabs.is_empty() {
                let tab_count = pane.tabs.len();
                for (ti, tp) in pane.tabs.iter().enumerate() {
                    let lbl = tp
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| tp.display().to_string());
                    let is_t_act = ti == pane.active_tab;
                    if ui.selectable_label(is_t_act, format!("📑 {}", lbl)).clicked() {
                        actions.make_active = true;
                        actions.switch_tab = Some(ti);
                    }
                    if tab_count > 1 && ui.small_button("×").clicked() {
                        actions.make_active = true;
                        actions.close_tab = Some(ti);
                    }
                }
            }
            if ui
                .small_button("+")
                .on_hover_text(lang.tr("Новая вкладка (Ctrl+T)", "New tab (Ctrl+T)"))
                .clicked()
            {
                actions.make_active = true;
                actions.new_tab = true;
            }

            ui.separator();

            let can_back = pane.history_pos > 0 && !pane.history.is_empty();
            let can_fwd = pane.history_pos + 1 < pane.history.len();
            if ui
                .add_enabled(can_back, egui::Button::new("◀").small())
                .on_hover_text(lang.tr("Назад (Alt+←)", "Back (Alt+Left)"))
                .clicked()
            {
                actions.make_active = true;
                actions.history_back = true;
            }
            if ui
                .add_enabled(can_fwd, egui::Button::new("▶").small())
                .on_hover_text(lang.tr("Вперёд (Alt+→)", "Forward (Alt+Right)"))
                .clicked()
            {
                actions.make_active = true;
                actions.history_forward = true;
            }

            if let Some(curr) = &pane.current_dir {
                if let Some(parent) = curr.parent() {
                    if ui
                        .small_button("⬆ ..")
                        .on_hover_text(lang.tr("На уровень вверх (Backspace)", "Up one level (Backspace)"))
                        .clicked()
                    {
                        actions.make_active = true;
                        actions.navigate_to = Some(parent.to_path_buf());
                    }
                }
            }

            for drv in drives {
                let lbl = drv
                    .to_string_lossy()
                    .trim_end_matches(['\\', '/'])
                    .to_string();
                let is_cur_drv = pane
                    .current_dir
                    .as_ref()
                    .map(|d| d.starts_with(drv))
                    .unwrap_or(false);
                if ui.selectable_label(is_cur_drv, lbl).clicked() {
                    actions.make_active = true;
                    actions.navigate_to = Some(drv.clone());
                }
            }

            if let Some((avail, total)) = pane.disk_space {
                ui.weak(format!(
                    "💾 {} / {}",
                    format_disk_bytes(avail),
                    format_disk_bytes(total)
                ));
            }

            if dual_pane {
                if ui
                    .small_button("📁")
                    .on_hover_text(lang.tr("Выбрать папку...", "Choose folder..."))
                    .clicked()
                {
                    actions.make_active = true;
                    if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                        actions.navigate_to = Some(folder);
                    }
                }
                if ui
                    .small_button("🔄")
                    .on_hover_text(lang.tr("Обновить панель (Ctrl+R)", "Refresh pane (Ctrl+R)"))
                    .clicked()
                {
                    actions.make_active = true;
                    actions.reload = true;
                }
            }
        });

        if dual_pane {
            ui.horizontal(|ui| {
                let path_edit = ui.add(
                    egui::TextEdit::singleline(&mut pane.path_input)
                        .hint_text(lang.tr("Путь к папке...", "Folder path..."))
                        .desired_width((ui.available_width() - 140.0).max(110.0)),
                );
                if path_edit.gained_focus() {
                    actions.make_active = true;
                }
                if path_edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    let cand = PathBuf::from(pane.path_input.trim());
                    if cand.is_dir() {
                        actions.navigate_to = Some(cand);
                    }
                }
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut pane.search_query)
                            .hint_text(lang.tr("Фильтр...", "Filter..."))
                            .desired_width(115.0),
                    )
                    .changed()
                {
                    actions.make_active = true;
                    actions.needs_recalc = true;
                }
            });
            ui.add_space(3.0);
        }

        if pane.is_search_results {
            ui.horizontal(|ui| {
                ui.colored_label(
                    egui::Color32::from_rgb(35, 195, 145),
                    lang.tr(
                        "🔍 Показаны результаты поиска («На панель»)",
                        "🔍 Showing Search Results ('Feed to Listbox')",
                    ),
                );
                if ui
                    .small_button(lang.tr("✖ Вернуться к папке", "✖ Exit Search View"))
                    .clicked()
                {
                    actions.make_active = true;
                    actions.exit_search_view = true;
                }
            });
        }

        let all_included =
            !pane.preview_rows.is_empty() && pane.preview_rows.iter().all(|r| r.included);

        let arrow = if pane.sort_asc { "▲" } else { "▼" };
        let col_type_title = if pane.sort_field == SortField::Extension {
            format!("{} {}", lang.tr("Тип", "Type"), arrow)
        } else {
            lang.tr("Тип", "Type").to_string()
        };
        let col_orig_title = if pane.sort_field == SortField::NaturalName
            || pane.sort_field == SortField::AlphaName
        {
            format!("{} {}", lang.tr("Текущее имя", "Original Name"), arrow)
        } else {
            lang.tr("Текущее имя", "Original Name").to_string()
        };
        let col_new_title = lang.tr("Новое имя (предпросмотр)", "New Name (Preview)");
        let col_status_title = lang.tr("Статус", "Status");
        let col_size_title = if pane.sort_field == SortField::Size {
            format!("{} {}", lang.tr("Размер", "Size"), arrow)
        } else {
            lang.tr("Размер", "Size").to_string()
        };
        let col_date_title = if pane.sort_field == SortField::ModifiedDate {
            format!("{} {}", lang.tr("Изменён", "Modified"), arrow)
        } else {
            lang.tr("Изменён", "Modified").to_string()
        };

        let status_ready = lang.tr("Готов", "Ready");
        let status_changed = lang.tr("Изменится", "Preview");
        let status_skipped = lang.tr("Пропущен", "Skipped");
        let label_folder = lang.tr("📁 Папка", "📁 Folder");
        let label_video = lang.tr("🎬 Видео", "🎬 Video");
        let label_audio = lang.tr("🎵 Аудио", "🎵 Audio");
        let label_sidecar = lang.tr("📎 Парный", "📎 Sidecar");
        let label_file = lang.tr("📄 Файл", "📄 File");

        let show_rename_cols = !dual_pane || is_active;

        ui.push_id(format!("pane_table_{}", pane_idx), |ui| {
            let mut tb = TableBuilder::new(ui)
                .striped(true)
                .resizable(true)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(Column::exact(32.0))
                .column(Column::initial(if dual_pane { 76.0 } else { 95.0 }).resizable(true));

            if show_ext_col {
                tb = tb.column(Column::initial(58.0).resizable(true));
            }

            if show_rename_cols {
                tb = tb
                    .column(Column::initial(if dual_pane { 170.0 } else { 215.0 }).resizable(true))
                    .column(Column::initial(if dual_pane { 185.0 } else { 250.0 }).resizable(true))
                    .column(Column::initial(if dual_pane { 90.0 } else { 105.0 }).resizable(true))
                    .column(Column::initial(78.0).resizable(true))
                    .column(Column::remainder());
            } else {
                tb = tb
                    .column(Column::initial(220.0).resizable(true))
                    .column(Column::initial(78.0).resizable(true))
                    .column(Column::remainder());
            }

            tb.header(28.0, |mut header| {
                header.col(|ui| {
                    let mut master = all_included;
                    if ui.checkbox(&mut master, "").changed() {
                        actions.make_active = true;
                        actions.toggle_all = Some(master);
                    }
                });
                header.col(|ui| {
                    if ui.button(egui::RichText::new(col_type_title).strong()).clicked() {
                        actions.make_active = true;
                        actions.clicked_sort_col = Some(SortField::Extension);
                    }
                });
                if show_ext_col {
                    header.col(|ui| {
                        if ui
                            .button(egui::RichText::new(".ext").strong())
                            .clicked()
                        {
                            actions.make_active = true;
                            actions.clicked_sort_col = Some(SortField::Extension);
                        }
                    });
                }
                header.col(|ui| {
                    if ui.button(egui::RichText::new(col_orig_title).strong()).clicked() {
                        actions.make_active = true;
                        actions.clicked_sort_col = Some(SortField::NaturalName);
                    }
                });
                if show_rename_cols {
                    header.col(|ui| {
                        ui.strong(col_new_title);
                    });
                    header.col(|ui| {
                        ui.strong(col_status_title);
                    });
                }
                header.col(|ui| {
                    if ui.button(egui::RichText::new(col_size_title).strong()).clicked() {
                        actions.make_active = true;
                        actions.clicked_sort_col = Some(SortField::Size);
                    }
                });
                header.col(|ui| {
                    if ui.button(egui::RichText::new(col_date_title).strong()).clicked() {
                        actions.make_active = true;
                        actions.clicked_sort_col = Some(SortField::ModifiedDate);
                    }
                });
            })
            .body(|body| {
                let max_folder_sz = pane
                    .folder_sizes
                    .values()
                    .copied()
                    .max()
                    .unwrap_or(0);
                body.rows(28.0, pane.preview_rows.len(), |mut row| {
                    let row_idx = row.index();
                    let item = &pane.preview_rows[row_idx];
                    let muted = if is_dark {
                        egui::Color32::from_gray(115)
                    } else {
                        egui::Color32::from_gray(135)
                    };
                    let is_selected = selected_path.as_ref() == Some(&item.old_path);
                    let is_cursor = is_active && row_idx == pane.cursor_idx;
                    let highlight = is_selected || is_cursor;
                    let cmp_status = if compare_active {
                        pane.compare_marks.get(&item.old_path).copied()
                    } else {
                        None
                    };

                    row.col(|ui| {
                        let mut inc = item.included;
                        if ui.checkbox(&mut inc, "").changed() {
                            actions.make_active = true;
                            if ui.input(|i| i.modifiers.shift) && pane.last_clicked_idx.is_some() {
                                actions.shift_range_to = Some(row_idx);
                            } else {
                                actions.toggled_item = Some((item.old_path.clone(), inc));
                            }
                            actions.set_cursor = Some(row_idx);
                        }
                    });

                    row.col(|ui| {
                        let kind_str = if item.is_dir {
                            label_folder
                        } else if item.is_sidecar {
                            label_sidecar
                        } else if item.is_video {
                            label_video
                        } else if item.is_audio {
                            label_audio
                        } else {
                            label_file
                        };
                        if !item.included {
                            ui.colored_label(muted, kind_str);
                        } else if item.is_dir {
                            let folder_col = if is_dark {
                                egui::Color32::from_rgb(245, 180, 65)
                            } else {
                                egui::Color32::from_rgb(195, 115, 10)
                            };
                            ui.colored_label(folder_col, kind_str);
                        } else if item.is_video {
                            let video_col = if is_dark {
                                egui::Color32::from_rgb(95, 195, 255)
                            } else {
                                egui::Color32::from_rgb(15, 105, 190)
                            };
                            ui.colored_label(video_col, kind_str);
                        } else if item.is_audio {
                            let audio_col = if is_dark {
                                egui::Color32::from_rgb(195, 145, 255)
                            } else {
                                egui::Color32::from_rgb(125, 50, 190)
                            };
                            ui.colored_label(audio_col, kind_str);
                        } else if item.is_sidecar {
                            let sc_col = if is_dark {
                                egui::Color32::from_rgb(120, 225, 180)
                            } else {
                                egui::Color32::from_rgb(20, 130, 90)
                            };
                            ui.colored_label(sc_col, kind_str);
                        } else {
                            ui.label(kind_str);
                        }
                    });

                    if show_ext_col {
                        row.col(|ui| {
                            if item.is_dir {
                                ui.weak("DIR");
                            } else {
                                let ext = item
                                    .old_name
                                    .rsplit_once('.')
                                    .map(|(_, e)| e.to_ascii_lowercase())
                                    .unwrap_or_default();
                                if ext.is_empty() {
                                    ui.weak("—");
                                } else {
                                    ui.weak(format!(".{}", ext));
                                }
                            }
                        });
                    }

                    row.col(|ui| {
                        let cmp_prefix = match cmp_status {
                            Some(CompareStatus::Unique) => "★ ",
                            Some(CompareStatus::Newer) => "▲ ",
                            Some(CompareStatus::Older) => "▼ ",
                            Some(CompareStatus::DiffSize) => "≠ ",
                            Some(CompareStatus::DiffContent) => "≠ ",
                            _ => "",
                        };
                        let cmp_color = match cmp_status {
                            Some(CompareStatus::Unique) => Some(if is_dark {
                                egui::Color32::from_rgb(100, 195, 255)
                            } else {
                                egui::Color32::from_rgb(15, 100, 200)
                            }),
                            Some(CompareStatus::Newer) => Some(if is_dark {
                                egui::Color32::from_rgb(95, 230, 145)
                            } else {
                                egui::Color32::from_rgb(15, 135, 65)
                            }),
                            Some(CompareStatus::Older) => Some(if is_dark {
                                egui::Color32::from_rgb(245, 185, 85)
                            } else {
                                egui::Color32::from_rgb(185, 105, 10)
                            }),
                            Some(CompareStatus::DiffSize) => Some(egui::Color32::from_rgb(230, 115, 70)),
                            Some(CompareStatus::DiffContent) => Some(egui::Color32::from_rgb(235, 75, 75)),
                            _ => None,
                        };

                        let cursor_prefix = if is_cursor && !is_selected { "▸ " } else { "" };
                        let resp = if show_rename_cols
                            && item.included
                            && item.changed
                            && use_diff
                            && !pane.recursive
                            && cmp_status.is_none()
                        {
                            let job = build_diff_layout_job(
                                &item.old_name,
                                &item.new_name,
                                false,
                                is_dark,
                            );
                            ui.selectable_label(highlight, job)
                        } else {
                            let display_orig = if pane.recursive && item.rel_parent != "." {
                                format!(
                                    "{}{}{}\\{}",
                                    cursor_prefix, cmp_prefix, item.rel_parent, item.old_name
                                )
                            } else {
                                format!("{}{}{}", cursor_prefix, cmp_prefix, item.old_name)
                            };
                            let mut text = egui::RichText::new(display_orig);
                            if !item.included {
                                text = text.color(muted);
                            } else if let Some(col) = cmp_color {
                                text = text.color(col);
                            }
                            ui.selectable_label(highlight, text)
                        };

                        if resp.clicked() {
                            actions.make_active = true;
                            if ui.input(|i| i.modifiers.shift) && pane.last_clicked_idx.is_some() {
                                actions.shift_range_to = Some(row_idx);
                            }
                            actions.set_cursor = Some(row_idx);
                            actions.inspect_target = Some(item.old_path.clone());
                        }
                        if resp.double_clicked() {
                            actions.make_active = true;
                            if item.is_dir {
                                actions.navigate_to = Some(item.old_path.clone());
                            } else {
                                actions.open_sys_target = Some(item.old_path.clone());
                            }
                        }
                        resp.context_menu(|ui| {
                            if ui
                                .button(lang.tr("📋 Копировать имя", "📋 Copy name"))
                                .clicked()
                            {
                                actions.copy_text = Some(item.old_name.clone());
                                ui.close_menu();
                            }
                            if ui
                                .button(lang.tr("📋 Копировать путь", "📋 Copy full path"))
                                .clicked()
                            {
                                actions.copy_text = Some(item.old_path.display().to_string());
                                ui.close_menu();
                            }
                            if ui
                                .button(lang.tr("📂 Показать в Проводнике", "📂 Reveal in Explorer"))
                                .clicked()
                            {
                                actions.reveal_target = Some(item.old_path.clone());
                                ui.close_menu();
                            }
                            if ui
                                .button(lang.tr("✏ Переименовать (Shift+F6)", "✏ Inline Rename (Shift+F6)"))
                                .clicked()
                            {
                                actions.make_active = true;
                                actions.start_inline_edit =
                                    Some((item.old_path.clone(), item.new_name.clone()));
                                ui.close_menu();
                            }
                            if !item.is_dir {
                                if ui
                                    .button(lang.tr("👁 Просмотр Lister (F3)", "👁 View in Lister (F3)"))
                                    .clicked()
                                {
                                    actions.lister_target = Some(item.old_path.clone());
                                    ui.close_menu();
                                }
                            }
                            if ui
                                .button(lang.tr("📄 Копировать файл (Ctrl+C)", "📄 Copy file (Ctrl+C)"))
                                .clicked()
                            {
                                actions.clip_copy_paths = Some((vec![item.old_path.clone()], false));
                                ui.close_menu();
                            }
                            if ui
                                .button(lang.tr("✂ Вырезать файл (Ctrl+X)", "✂ Cut file (Ctrl+X)"))
                                .clicked()
                            {
                                actions.clip_copy_paths = Some((vec![item.old_path.clone()], true));
                                ui.close_menu();
                            }
                            if ui
                                .button(lang.tr("📥 Вставить в папку (Ctrl+V)", "📥 Paste here (Ctrl+V)"))
                                .clicked()
                            {
                                actions.make_active = true;
                                actions.clip_paste_here = true;
                                ui.close_menu();
                            }
                            if !item.is_dir && archive_ops::is_supported_archive_path(&item.old_path) {
                                if ui
                                    .button(lang.tr("📦 Распаковать архив (Alt+F9)", "📦 Unpack archive (Alt+F9)"))
                                    .clicked()
                                {
                                    actions.unpack_zip_target = Some(item.old_path.clone());
                                    ui.close_menu();
                                }
                            }
                            ui.separator();
                            if ui
                                .button(lang.tr("🗑 В корзину", "🗑 Move to Trash"))
                                .clicked()
                            {
                                actions.trash_target = Some(item.old_path.clone());
                                ui.close_menu();
                            }
                        });
                    });

                    if show_rename_cols {
                        row.col(|ui| {
                            if editing_row_path.as_ref() == Some(&item.old_path) {
                                ui.horizontal(|ui| {
                                    let ed = ui.add(
                                        egui::TextEdit::singleline(editing_buf).desired_width(
                                            (ui.available_width() - 48.0).max(80.0),
                                        ),
                                    );
                                    if ed.lost_focus()
                                        && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                    {
                                        actions.commit_inline_edit =
                                            Some((item.old_path.clone(), editing_buf.clone()));
                                    }
                                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                        actions.cancel_inline_edit = true;
                                    }
                                    if ui.small_button("✔").clicked() {
                                        actions.commit_inline_edit =
                                            Some((item.old_path.clone(), editing_buf.clone()));
                                    }
                                    if ui.small_button("✖").clicked() {
                                        actions.cancel_inline_edit = true;
                                    }
                                });
                            } else {
                                ui.horizontal(|ui| {
                                    if !item.included {
                                        ui.colored_label(muted, &item.old_name);
                                    } else {
                                        if organize_enabled
                                            && item.target_rel_dir != item.rel_parent
                                            && item.target_rel_dir != "."
                                        {
                                            ui.weak(format!("{}\\", item.target_rel_dir));
                                        }
                                        if item.issue != RowIssue::None {
                                            ui.colored_label(
                                                egui::Color32::from_rgb(235, 80, 70),
                                                &item.new_name,
                                            );
                                        } else if item.changed {
                                            if use_diff {
                                                let job = build_diff_layout_job(
                                                    &item.old_name,
                                                    &item.new_name,
                                                    true,
                                                    is_dark,
                                                );
                                                ui.label(job);
                                            } else {
                                                ui.strong(&item.new_name);
                                            }
                                        } else {
                                            ui.label(&item.new_name);
                                        }

                                        if ui
                                            .small_button("✏")
                                            .on_hover_text(lang.tr(
                                                "Редактировать новое имя вручную",
                                                "Edit new name manually",
                                            ))
                                            .clicked()
                                        {
                                            actions.make_active = true;
                                            actions.start_inline_edit = Some((
                                                item.old_path.clone(),
                                                item.new_name.clone(),
                                            ));
                                        }
                                        if item.has_manual_override
                                            && ui
                                                .small_button("✖")
                                                .on_hover_text(lang.tr(
                                                    "Сбросить ручную правку",
                                                    "Clear manual override",
                                                ))
                                                .clicked()
                                        {
                                            actions.make_active = true;
                                            actions.clear_manual_override =
                                                Some(item.old_path.clone());
                                        }
                                    }
                                });
                            }
                        });

                        row.col(|ui| {
                            if item.issue != RowIssue::None {
                                ui.colored_label(
                                    egui::Color32::from_rgb(235, 80, 70),
                                    egui::RichText::new(item.issue.label(lang)).strong(),
                                );
                            } else if !item.included {
                                ui.colored_label(muted, status_skipped);
                            } else if item.changed {
                                let ch_col = if is_dark {
                                    egui::Color32::from_rgb(75, 220, 145)
                                } else {
                                    egui::Color32::from_rgb(18, 140, 75)
                                };
                                ui.label(
                                    egui::RichText::new(status_changed).color(ch_col).strong(),
                                );
                            } else {
                                ui.colored_label(muted, status_ready);
                            }
                        });
                    }

                    row.col(|ui| {
                        if item.is_dir {
                            if let Some(&dir_sz) = pane.folder_sizes.get(&item.old_path) {
                                let frac = if max_folder_sz > 0 {
                                    (dir_sz as f32 / max_folder_sz as f32).clamp(0.0, 1.0)
                                } else {
                                    0.0
                                };
                                let rect = ui.available_rect_before_wrap();
                                if frac > 0.01 {
                                    let bar_w = (rect.width() * frac).max(2.0);
                                    let bar_rect = egui::Rect::from_min_size(
                                        rect.min,
                                        egui::vec2(bar_w, rect.height().min(20.0)),
                                    );
                                    let bar_col = if is_dark {
                                        egui::Color32::from_rgba_unmultiplied(45, 145, 225, 65)
                                    } else {
                                        egui::Color32::from_rgba_unmultiplied(25, 125, 215, 45)
                                    };
                                    ui.painter().rect_filled(bar_rect, 3.0, bar_col);
                                }
                                ui.label(ReStemApp::format_size(dir_sz, false));
                            } else {
                                ui.weak("—");
                            }
                        } else {
                            let size_str = ReStemApp::format_size(item.size, false);
                            ui.label(size_str);
                        }
                    });

                    row.col(|ui| {
                        let date_str = format_timestamp(item.modified_ts);
                        ui.label(date_str);
                    });
                });
            });
        });
    });

    if frame_resp.response.clicked() {
        actions.make_active = true;
    }

    actions
}

fn render_photo_meta_lines(ui: &mut egui::Ui, meta: &photo_meta::PhotoMeta, lang: Lang) {
    if let Some((w, h)) = meta.dimensions() {
        ui.label(format!("{} × {} px", w, h));
    }
    let mut line1 = Vec::new();
    if let Some(d) = &meta.exif_date {
        let dt = if let Some(t) = &meta.exif_time {
            format!("{} {}", d, t)
        } else {
            d.clone()
        };
        line1.push(format!("📅 {}", dt));
    }
    if let Some(c) = &meta.camera {
        line1.push(format!("📷 {}", c));
    }
    if !line1.is_empty() {
        ui.weak(line1.join("  •  "));
    }
    let mut line2 = Vec::new();
    if let Some(l) = &meta.lens {
        line2.push(format!("🔭 {}", l));
    }
    if let Some(iso) = meta.iso_tag() {
        line2.push(iso);
    }
    if let Some(ap) = meta.aperture_tag() {
        line2.push(ap);
    }
    if let Some(sh) = meta.shutter_display() {
        line2.push(sh);
    }
    if !line2.is_empty() {
        ui.weak(line2.join("  •  "));
    }
    if let Some(gps) = meta.gps_tag() {
        let city_part = meta
            .city_country()
            .map(|(c, cc)| format!(" ({}, {})", c, cc))
            .unwrap_or_default();
        ui.weak(format!("📍 {}{}", gps, city_part));
    }
    if !meta.has_exif() && meta.dimensions().is_none() {
        ui.weak(lang.tr("EXIF-теги не найдены.", "No EXIF metadata found."));
    }
}

fn syntax_token_color(kind: SyntaxTokenKind, is_dark: bool) -> egui::Color32 {
    match kind {
        SyntaxTokenKind::Normal => {
            if is_dark {
                egui::Color32::from_gray(220)
            } else {
                egui::Color32::from_gray(35)
            }
        }
        SyntaxTokenKind::Keyword => {
            if is_dark {
                egui::Color32::from_rgb(195, 135, 255)
            } else {
                egui::Color32::from_rgb(145, 35, 185)
            }
        }
        SyntaxTokenKind::String => {
            if is_dark {
                egui::Color32::from_rgb(145, 220, 125)
            } else {
                egui::Color32::from_rgb(25, 135, 45)
            }
        }
        SyntaxTokenKind::Comment => {
            if is_dark {
                egui::Color32::from_rgb(120, 135, 150)
            } else {
                egui::Color32::from_rgb(120, 128, 138)
            }
        }
        SyntaxTokenKind::Number => {
            if is_dark {
                egui::Color32::from_rgb(245, 175, 95)
            } else {
                egui::Color32::from_rgb(195, 95, 10)
            }
        }
        SyntaxTokenKind::Key => {
            if is_dark {
                egui::Color32::from_rgb(95, 195, 245)
            } else {
                egui::Color32::from_rgb(15, 105, 185)
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_preview_panel_body(
    ui: &mut egui::Ui,
    preview_state: &PreviewState,
    selected_path: &Option<PathBuf>,
    lang: Lang,
    is_dark: bool,
    large_mode: bool,
    nav_folder: &mut Option<PathBuf>,
    open_sys: &mut Option<PathBuf>,
    open_lister: &mut Option<PathBuf>,
    trash_item: &mut Option<PathBuf>,
) {
    let max_img_h = if large_mode { 360.0 } else { 175.0 };
    let max_txt_h = if large_mode { 420.0 } else { 150.0 };

    match preview_state {
        PreviewState::Empty => {
            ui.label(lang.tr(
                "Кликните по имени в таблице для превью (двойной клик — открыть файл).",
                "Click an item to preview (double-click to open file).",
            ));
        }
        PreviewState::Folder { name, items_count } => {
            ui.strong(format!("📁 {}", name));
            ui.label(match lang {
                Lang::Ru => format!("Объектов внутри: {}", items_count),
                Lang::En => format!("Items inside: {}", items_count),
            });
            if let Some(sel) = selected_path {
                if ui
                    .button(lang.tr("📂 Войти в эту папку", "📂 Open this folder"))
                    .clicked()
                {
                    *nav_folder = Some(sel.clone());
                }
            }
        }
        PreviewState::Image {
            name,
            texture,
            meta,
            tex_size,
        } => {
            ui.strong(format!("🖼 {}", name));
            render_photo_meta_lines(ui, meta, lang);
            let max_w = ui.available_width().max(80.0);
            let scale = (max_w / tex_size.x).min(max_img_h / tex_size.y).min(1.0);
            let draw_size = *tex_size * scale;
            let (rect, _) = ui.allocate_exact_size(draw_size, egui::Sense::hover());
            ui.painter().image(
                texture.id(),
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }
        PreviewState::PhotoMetaOnly {
            name,
            ext_upper,
            meta,
        } => {
            ui.strong(format!("📷 {}", name));
            ui.weak(format!("{} (EXIF)", ext_upper));
            render_photo_meta_lines(ui, meta, lang);
        }
        PreviewState::Video {
            name,
            info,
            size_bytes,
            thumb,
            loading_thumb,
        } => {
            ui.strong(format!("🎬 {}", name));
            if let Some((tex, tex_size)) = thumb {
                let max_w = ui.available_width().max(80.0);
                let vid_h = if large_mode { 280.0 } else { 155.0 };
                let scale = (max_w / tex_size.x).min(vid_h / tex_size.y).min(1.0);
                let draw_size = *tex_size * scale;
                let (rect, _) = ui.allocate_exact_size(draw_size, egui::Sense::hover());
                ui.painter().image(
                    tex.id(),
                    rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            } else if *loading_thumb {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.weak(lang.tr(
                        "Загрузка кадра (ffmpeg)...",
                        "Extracting video frame (ffmpeg)...",
                    ));
                });
            }
            if let Some((w, h)) = info.dimensions() {
                let res_lbl = info
                    .resolution_label()
                    .map(|r| format!(" ({})", r))
                    .unwrap_or_default();
                let hdr_lbl = info
                    .hdr
                    .as_ref()
                    .map(|h| format!(" • {}", h))
                    .unwrap_or_default();
                ui.label(format!("{} × {} px{}{}", w, h, res_lbl, hdr_lbl));
            }
            let mut video_parts = Vec::new();
            if let Some(vc) = &info.video_codec {
                video_parts.push(vc.clone());
            }
            if let Some(fps) = info.fps_tag() {
                video_parts.push(fps);
            }
            if !video_parts.is_empty() {
                ui.label(format!("{}: {}", lang.tr("Видео", "Video"), video_parts.join(" • ")));
            }
            let mut audio_parts = Vec::new();
            if let Some(ac) = &info.audio_codec {
                audio_parts.push(ac.clone());
            }
            if let Some(ch) = info.audio_channels_tag() {
                audio_parts.push(ch);
            }
            if !audio_parts.is_empty() {
                ui.label(format!("{}: {}", lang.tr("Аудио", "Audio"), audio_parts.join(" • ")));
            }
            let mut meta_parts = Vec::new();
            if let Some(dur) = info.duration_display() {
                meta_parts.push(format!("⏱ {}", dur));
            }
            if let Some(br) = info.bitrate_tag() {
                meta_parts.push(br);
            } else if *size_bytes > 0 {
                meta_parts.push(ReStemApp::format_size(*size_bytes, false));
            }
            if !meta_parts.is_empty() {
                ui.label(meta_parts.join("  •  "));
            }
            if let Some(rd) = &info.recorded_date {
                ui.weak(format!("📅 {}: {}", lang.tr("Дата записи", "Recorded"), rd));
            }
            let cont = info.container.as_deref().unwrap_or("Video");
            ui.weak(format!(
                "{}: {} ({})",
                lang.tr("Контейнер", "Container"),
                cont,
                info.source.label()
            ));
        }
        PreviewState::Audio {
            name,
            info,
            size_bytes,
            cover,
        } => {
            ui.strong(format!("🎵 {}", name));
            if let Some((tex, tex_size)) = cover {
                let max_w = ui.available_width().max(80.0);
                let aud_h = if large_mode { 260.0 } else { 150.0 };
                let scale = (max_w / tex_size.x).min(aud_h / tex_size.y).min(1.0);
                let draw_size = *tex_size * scale;
                let (rect, _) = ui.allocate_exact_size(draw_size, egui::Sense::hover());
                ui.painter().image(
                    tex.id(),
                    rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            }
            if info.artist.is_some() || info.title.is_some() {
                ui.label(format!(
                    "{} — {}",
                    info.artist.as_deref().unwrap_or("?"),
                    info.title.as_deref().unwrap_or("?")
                ));
            }
            let mut alb_parts = Vec::new();
            if let Some(al) = &info.album {
                alb_parts.push(al.clone());
            }
            if let Some(y) = &info.year {
                alb_parts.push(y.clone());
            }
            if let Some(tr) = info.track_tag() {
                alb_parts.push(format!("#{}", tr));
            }
            if !alb_parts.is_empty() {
                ui.weak(alb_parts.join("  •  "));
            }
            if let Some(g) = &info.genre {
                ui.weak(format!("{}: {}", lang.tr("Жанр", "Genre"), g));
            }
            let mut tech = Vec::new();
            if let Some(dur) = info.duration_display() {
                tech.push(format!("⏱ {}", dur));
            }
            if let Some(br) = info.bitrate_tag() {
                tech.push(br);
            }
            if let Some(sr) = info.sample_rate_tag() {
                tech.push(sr);
            }
            if let Some(fmt) = &info.format {
                tech.push(fmt.clone());
            } else if *size_bytes > 0 {
                tech.push(ReStemApp::format_size(*size_bytes, false));
            }
            if !tech.is_empty() {
                ui.label(tech.join(" • "));
            }
        }
        PreviewState::Document {
            name,
            ext_upper,
            meta,
        } => {
            ui.strong(format!("📄 {}", name));
            ui.weak(format!("{} (Doc)", ext_upper));
            if let Some(t) = &meta.title {
                ui.label(format!("{}: {}", lang.tr("Заголовок", "Title"), t));
            }
            if let Some(a) = &meta.author {
                ui.weak(format!("{}: {}", lang.tr("Автор", "Author"), a));
            }
            if let Some(p) = meta.pages {
                ui.weak(format!("{}: {}", lang.tr("Страниц", "Pages"), p));
            }
            if meta.title.is_none() && meta.author.is_none() && meta.pages.is_none() {
                ui.weak(lang.tr("Метаданные документа не найдены.", "No document metadata found."));
            }
        }
        PreviewState::Archive {
            name,
            total_entries,
            entries,
        } => {
            ui.strong(format!("🗜 {}", name));
            ui.weak(match lang {
                Lang::Ru => format!("Объектов в архиве: {}", total_entries),
                Lang::En => format!("Archive entries: {}", total_entries),
            });
            egui::ScrollArea::vertical()
                .id_salt(if large_mode { "qv_zip_scroll" } else { "zip_preview_scroll" })
                .max_height(if large_mode { 300.0 } else { 130.0 })
                .show(ui, |ui| {
                    for item_name in entries {
                        ui.weak(item_name);
                    }
                });
        }
        PreviewState::Text {
            name,
            content,
            truncated,
        } => {
            ui.strong(format!("📄 {}", name));
            if *truncated {
                ui.weak(lang.tr("Первые 4 КБ текста:", "First 4 KB of text:"));
            }
            let ext_lower = name
                .rsplit_once('.')
                .map(|(_, e)| e.to_ascii_lowercase())
                .unwrap_or_default();
            let do_hl = lister_ops::is_syntax_highlight_ext(&ext_lower);
            egui::ScrollArea::vertical()
                .id_salt(if large_mode { "qv_txt_scroll" } else { "text_preview_scroll" })
                .max_height(max_txt_h)
                .show(ui, |ui| {
                    if do_hl {
                        let mut job = egui::text::LayoutJob::default();
                        let font_id = egui::FontId::monospace(12.5);
                        for (li, line) in content.lines().take(if large_mode { 160 } else { 80 }).enumerate() {
                            if li > 0 {
                                job.append("\n", 0.0, egui::TextFormat::simple(font_id.clone(), egui::Color32::GRAY));
                            }
                            for (kind, tok) in lister_ops::highlight_line(line, &ext_lower) {
                                let col = syntax_token_color(kind, is_dark);
                                job.append(&tok, 0.0, egui::TextFormat::simple(font_id.clone(), col));
                            }
                        }
                        ui.add(egui::Label::new(job).wrap());
                    } else {
                        ui.add(
                            egui::Label::new(egui::RichText::new(content).monospace().size(12.5))
                                .wrap(),
                        );
                    }
                });
        }
        PreviewState::BinaryOrOther { name, info } => {
            ui.strong(format!("📄 {}", name));
            ui.label(info);
        }
    }

    if let Some(sel_path) = selected_path {
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button(lang.tr("🚀 Открыть", "🚀 Open")).clicked() {
                *open_sys = Some(sel_path.clone());
            }
            if sel_path.is_file()
                && ui
                    .button(lang.tr("👁 Lister (F3)", "👁 Lister (F3)"))
                    .clicked()
            {
                *open_lister = Some(sel_path.clone());
            }
            if ui.button(lang.tr("🗑 В Корзину", "🗑 Trash")).clicked() {
                *trash_item = Some(sel_path.clone());
            }
        });
    }
}

impl eframe::App for ReStemApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_background_tasks(ctx);
        self.handle_drag_and_drop(ctx);
        let kb = self.handle_keyboard_shortcuts(ctx);

        let lang = self.lang;
        let is_dark = self.dark_mode;
        let mut needs_recalc = false;
        let mut needs_reload = kb.reload;
        let mut navigate_to: Option<(usize, PathBuf)> = kb
            .open_folder
            .map(|p| (self.active_pane, p));
        let mut trigger_apply = kb.apply;
        let mut trigger_undo = kb.undo;
        let mut trigger_reset = false;
        let mut inspect_target: Option<PathBuf> = None;
        let mut open_sys_target: Option<PathBuf> = None;
        let mut open_lister_target: Option<PathBuf> = None;
        let mut single_trash_target: Option<PathBuf> = None;
        let mut settings_dirty = false;
        let mut trigger_update_check_now = false;
        let mut trigger_dup_scan = false;

        if kb.toggle_dual {
            self.toggle_dual_pane(ctx);
        }
        if kb.toggle_quick_view {
            if !self.dual_pane {
                self.dual_pane = true;
                self.quick_view = true;
                if let Some(dir) = self.panes[0].current_dir.clone() {
                    self.open_dir_in_pane(1, dir, ctx);
                }
            } else {
                self.quick_view = !self.quick_view;
            }
        }
        if kb.switch_pane && self.dual_pane {
            self.active_pane = self.opposite_idx();
            self.update_status_summary();
        }
        if kb.swap_panes && self.dual_pane {
            self.panes.swap(0, 1);
            self.active_pane = self.opposite_idx();
            self.recalculate_all_panes();
        }
        if kb.mirror_pane && self.dual_pane {
            if let Some(dir) = self.active().current_dir.clone() {
                let opp = self.opposite_idx();
                self.open_dir_in_pane(opp, dir, ctx);
            }
        }
        if kb.view {
            if let Some(sel) = self.selected_path.clone().filter(|p| p.is_file()) {
                self.open_lister_on(sel);
            } else if let Some(first) = self
                .active()
                .preview_rows
                .iter()
                .find(|r| r.included && !r.is_dir)
                .map(|r| r.old_path.clone())
            {
                self.open_lister_on(first);
            } else {
                self.show_left_sidebar = true;
            }
        }
        if kb.open_diff {
            self.open_diff_lister();
        }
        if kb.open_cmd_palette {
            self.cmd_palette_open = true;
            self.cmd_palette_query.clear();
        }
        if kb.calc_folder_sizes {
            self.start_folder_sizes_for_active_pane(ctx);
        }
        if kb.select_same_ext {
            self.select_same_ext_in_active_pane();
        }
        if kb.clip_copy {
            self.clipboard_copy_selected(false);
        }
        if kb.clip_cut {
            self.clipboard_copy_selected(true);
        }
        if kb.clip_paste {
            self.clipboard_paste_to_active_pane(ctx);
        }
        if kb.copy {
            self.open_transfer_modal(TransferMode::Copy);
        }
        if kb.move_items {
            self.open_transfer_modal(TransferMode::Move);
        }
        if kb.inline_rename {
            self.trigger_inline_rename_selected();
        }
        if kb.mkdir {
            if self.active().current_dir.is_some() {
                self.mkdir_name.clear();
                self.mkdir_modal_open = true;
            }
        }
        if kb.trash {
            self.confirm_trash_modal = true;
        }
        if kb.new_tab {
            let ap = self.active_pane;
            self.new_tab_in_pane(ap, ctx);
        }
        if kb.close_tab {
            let ap = self.active_pane;
            let at = self.panes[ap].active_tab;
            self.close_tab_in_pane(ap, at, ctx);
        }
        if kb.history_back {
            let ap = self.active_pane;
            self.history_back(ap, ctx);
        }
        if kb.history_forward {
            let ap = self.active_pane;
            self.history_forward(ap, ctx);
        }
        if kb.go_up {
            let ap = self.active_pane;
            if let Some(par) = self.panes[ap]
                .current_dir
                .as_ref()
                .and_then(|d| d.parent().map(|p| p.to_path_buf()))
            {
                self.open_dir_in_pane(ap, par, ctx);
            }
        }
        if kb.toggle_bookmark {
            self.toggle_bookmark_current();
        }
        if kb.open_mask {
            self.mask_modal_open = true;
        }
        if kb.open_search {
            self.search_modal_open = true;
        }
        if kb.zip_pack && self.active().included_count > 0 && self.archive_job.is_none() {
            self.zip_pack_modal_open = true;
        }
        if kb.zip_unpack && self.archive_job.is_none() {
            let zip_cand = self
                .selected_path
                .clone()
                .filter(|p| archive_ops::is_supported_archive_path(p))
                .or_else(|| {
                    self.active()
                        .preview_rows
                        .iter()
                        .find(|r| r.included && !r.is_dir && archive_ops::is_supported_archive_path(&r.old_path))
                        .map(|r| r.old_path.clone())
                });
            if let Some(zp) = zip_cand {
                self.open_unpack_modal(zp);
            }
        }
        if kb.cursor_delta != 0 {
            let ap = self.active_pane;
            let len = self.panes[ap].preview_rows.len();
            if len > 0 {
                let cur = self.panes[ap].cursor_idx as isize;
                let next = (cur + kb.cursor_delta).clamp(0, (len - 1) as isize) as usize;
                self.panes[ap].cursor_idx = next;
                let target = self.panes[ap].preview_rows[next].old_path.clone();
                self.select_for_preview(target, ctx);
            }
        }
        if kb.cursor_toggle {
            let ap = self.active_pane;
            let len = self.panes[ap].preview_rows.len();
            if len > 0 {
                let idx = self.panes[ap].cursor_idx.min(len - 1);
                let path = self.panes[ap].preview_rows[idx].old_path.clone();
                let is_dir = self.panes[ap].preview_rows[idx].is_dir;
                let was_inc = self.panes[ap].preview_rows[idx].included;
                if was_inc {
                    self.panes[ap].excluded_paths.insert(path.clone());
                } else {
                    self.panes[ap].excluded_paths.remove(&path);
                }
                if is_dir
                    && !self.panes[ap].folder_sizes.contains_key(&path)
                    && self.panes[ap].folder_size_job.is_none()
                {
                    self.panes[ap].folder_size_job =
                        Some(file_ops::start_folder_size_job(vec![path], ctx.clone()));
                }
                if idx + 1 < len {
                    self.panes[ap].cursor_idx = idx + 1;
                }
                self.recalculate_pane(ap);
            }
        }
        if kb.cursor_open {
            let ap = self.active_pane;
            let len = self.panes[ap].preview_rows.len();
            if len > 0 {
                let idx = self.panes[ap].cursor_idx.min(len - 1);
                let is_dir = self.panes[ap].preview_rows[idx].is_dir;
                let path = self.panes[ap].preview_rows[idx].old_path.clone();
                if is_dir {
                    self.open_dir_in_pane(ap, path, ctx);
                } else {
                    open_in_system(&path);
                }
            }
        }

        let checked_count = self.active().included_count;
        let ready_to_rename_count = self.active().changed_count;
        let active_issues = self.active().issue_count;
        let can_apply_now = ready_to_rename_count > 0 && active_issues == 0;

        // --- МОДАЛЬНОЕ ОКНО: ВЫДЕЛЕНИЕ ПО МАСКЕ (Ctrl+M) ---
        if self.mask_modal_open {
            let mut open = true;
            let mut apply_mask_now: Option<bool> = None;

            egui::Window::new(lang.tr("🎯 Выделение по маске (Ctrl+M)", "🎯 Select by Mask (Ctrl+M)"))
                .collapsible(false)
                .resizable(false)
                .default_width(390.0)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label(lang.tr(
                        "Маска имён (можно через ; , например *.jpg;*.raw):",
                        "Wildcard mask (semicolon-separated, e.g. *.jpg;*.raw):",
                    ));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.mask_pattern)
                            .desired_width(f32::INFINITY),
                    );
                    ui.horizontal_wrapped(|ui| {
                        for preset_m in ["*.jpg;*.png", "*.mp4;*.mkv", "*.mp3;*.flac", "*.pdf;*.docx", "*"] {
                            if ui.small_button(preset_m).clicked() {
                                self.mask_pattern = preset_m.to_string();
                            }
                        }
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button(lang.tr("☑ Выбрать (+)", "☑ Select (+)")).clicked() {
                            apply_mask_now = Some(true);
                        }
                        if ui.button(lang.tr("☐ Снять (-)", "☐ Deselect (-)")).clicked() {
                            apply_mask_now = Some(false);
                        }
                        if ui.button(lang.tr("Закрыть", "Close")).clicked() {
                            self.mask_modal_open = false;
                        }
                    });
                });

            if let Some(sel_mode) = apply_mask_now {
                self.mask_select_mode = sel_mode;
                self.apply_mask_selection(sel_mode);
                self.mask_modal_open = false;
            } else if !open {
                self.mask_modal_open = false;
            }
        }

        // --- МОДАЛЬНОЕ ОКНО: УПАКОВКА В ZIP (Alt+F5) ---
        if self.zip_pack_modal_open {
            let mut open = true;
            let mut start_pack = false;
            let mut cancel_pack = false;
            let opp_dir = self.panes[self.opposite_idx()]
                .current_dir
                .clone()
                .or_else(|| self.active().current_dir.clone())
                .unwrap_or_default();

            egui::Window::new(lang.tr("🗜 Упаковать в ZIP (Alt+F5)", "🗜 Pack to ZIP (Alt+F5)"))
                .collapsible(false)
                .resizable(false)
                .default_width(420.0)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label(match lang {
                        Lang::Ru => format!("Выбрано объектов: {} шт.", checked_count),
                        Lang::En => format!("Selected items: {}", checked_count),
                    });
                    ui.weak(format!("{}: {}", lang.tr("Папка", "Target folder"), opp_dir.display()));
                    ui.horizontal(|ui| {
                        ui.label(lang.tr("Формат:", "Format:"));
                        if ui.radio_value(&mut self.zip_pack_targz, false, "ZIP (.zip)").clicked() {
                            if self.zip_pack_name.to_lowercase().ends_with(".tar.gz") {
                                let base = &self.zip_pack_name[..self.zip_pack_name.len() - 7];
                                self.zip_pack_name = format!("{}.zip", base);
                            } else if self.zip_pack_name.to_lowercase().ends_with(".tgz") {
                                let base = &self.zip_pack_name[..self.zip_pack_name.len() - 4];
                                self.zip_pack_name = format!("{}.zip", base);
                            }
                        }
                        if ui.radio_value(&mut self.zip_pack_targz, true, "TAR.GZ (.tar.gz)").clicked() {
                            if self.zip_pack_name.to_lowercase().ends_with(".zip") {
                                let base = &self.zip_pack_name[..self.zip_pack_name.len() - 4];
                                self.zip_pack_name = format!("{}.tar.gz", base);
                            } else if !self.zip_pack_name.to_lowercase().ends_with(".tar.gz") {
                                self.zip_pack_name.push_str(".tar.gz");
                            }
                        }
                    });
                    ui.label(lang.tr("Имя архива:", "Archive filename:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.zip_pack_name)
                            .desired_width(f32::INFINITY),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button(lang.tr("✔ Упаковать", "✔ Pack")).clicked() {
                            start_pack = true;
                        }
                        if ui.button(lang.tr("Отмена", "Cancel")).clicked() {
                            cancel_pack = true;
                        }
                    });
                });

            if start_pack {
                let mut fname = self.zip_pack_name.trim().to_string();
                let low = fname.to_lowercase();
                if fname.is_empty() {
                    fname = if self.zip_pack_targz {
                        "archive.tar.gz".to_string()
                    } else {
                        "archive.zip".to_string()
                    };
                } else if self.zip_pack_targz {
                    if !low.ends_with(".tar.gz") && !low.ends_with(".tgz") {
                        fname.push_str(".tar.gz");
                    }
                } else if !low.ends_with(".zip") {
                    fname.push_str(".zip");
                }
                let zip_path = opp_dir.join(fname);
                let items: Vec<PathBuf> = self
                    .active()
                    .preview_rows
                    .iter()
                    .filter(|r| r.included)
                    .map(|r| r.old_path.clone())
                    .collect();
                if !items.is_empty() {
                    self.archive_job = Some(archive_ops::start_archive_job(
                        ArchiveOp::Pack { items, zip_path },
                        ctx.clone(),
                    ));
                }
                self.zip_pack_modal_open = false;
            } else if cancel_pack || !open {
                self.zip_pack_modal_open = false;
            }
        }

        // --- МОДАЛЬНОЕ ОКНО: РАСПАКОВКА АРХИВА (Alt+F9) ---
        if let Some(mut st) = self.zip_unpack_modal.take() {
            let mut open = true;
            let mut start_unpack = false;
            let mut cancel_unpack = false;
            let zip_path = st.archive_path.clone();
            let dst_dir = if self.dual_pane {
                self.panes[self.opposite_idx()]
                    .current_dir
                    .clone()
                    .or_else(|| zip_path.parent().map(|p| p.to_path_buf()))
                    .unwrap_or_default()
            } else {
                let stem = zip_path
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "extracted".to_string());
                zip_path.parent().unwrap_or_else(|| Path::new(".")).join(stem)
            };

            egui::Window::new(lang.tr("📦 Распаковать архив (Alt+F9)", "📦 Unpack Archive (Alt+F9)"))
                .collapsible(false)
                .resizable(true)
                .default_width(500.0)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label(format!("{}: {}", lang.tr("Архив", "Archive"), zip_path.display()));
                    ui.label(format!("{}: {}", lang.tr("Распаковать в", "Extract to"), dst_dir.display()));
                    if let Some(err) = &st.load_err {
                        ui.colored_label(egui::Color32::from_rgb(235, 80, 70), err);
                    } else {
                        ui.checkbox(
                            &mut st.selective,
                            lang.tr(
                                "Выборочная распаковка (отметить файлы внутри архива)",
                                "Selective extract (choose entries inside archive)",
                            ),
                        );
                        if st.selective {
                            ui.horizontal(|ui| {
                                if ui.small_button(lang.tr("☑ Все", "☑ All")).clicked() {
                                    for e in &st.entries {
                                        st.selected.insert(e.name.clone());
                                    }
                                }
                                if ui.small_button(lang.tr("☐ Ничего", "☐ None")).clicked() {
                                    st.selected.clear();
                                }
                                ui.weak(format!("{}/{}", st.selected.len(), st.entries.len()));
                            });
                            egui::ScrollArea::vertical()
                                .id_salt("unpack_entries_scroll")
                                .max_height(210.0)
                                .show(ui, |ui| {
                                    for entry in &st.entries {
                                        let mut chk = st.selected.contains(&entry.name);
                                        let lbl = if entry.is_dir {
                                            format!("📁 {}", entry.name)
                                        } else {
                                            format!(
                                                "📄 {} ({})",
                                                entry.name,
                                                Self::format_size(entry.size, false)
                                            )
                                        };
                                        if ui.checkbox(&mut chk, lbl).changed() {
                                            if chk {
                                                st.selected.insert(entry.name.clone());
                                            } else {
                                                st.selected.remove(&entry.name);
                                            }
                                        }
                                    }
                                });
                        }
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let can_go = !st.selective || !st.selected.is_empty();
                        if ui
                            .add_enabled(can_go, egui::Button::new(lang.tr("✔ Распаковать", "✔ Unpack")))
                            .clicked()
                        {
                            start_unpack = true;
                        }
                        if ui.button(lang.tr("Отмена", "Cancel")).clicked() {
                            cancel_unpack = true;
                        }
                    });
                });

            if start_unpack {
                let sel_opt = if st.selective {
                    Some(st.selected)
                } else {
                    None
                };
                self.archive_job = Some(archive_ops::start_archive_job(
                    ArchiveOp::Unpack {
                        zip_path,
                        dst_dir,
                        selected: sel_opt,
                    },
                    ctx.clone(),
                ));
            } else if !cancel_unpack && open {
                self.zip_unpack_modal = Some(st);
            }
        }

        // --- МОДАЛЬНОЕ ОКНО: ДАТЫ, АТРИБУТЫ И ID3-ТЕГИ MP3 ---
        if self.time_modal_open {
            let mut open = true;
            let mut apply_time = false;
            let mut apply_attrs = false;
            let mut apply_id3 = false;
            let mut close_time = false;

            egui::Window::new(lang.tr(
                "🕒 Даты, Атрибуты и ID3-теги MP3",
                "🕒 Dates, Attributes & MP3 ID3 Tags",
            ))
                .collapsible(false)
                .resizable(false)
                .default_width(480.0)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.selectable_value(
                            &mut self.time_modal_tab,
                            TimeModalTab::Dates,
                            lang.tr("🕒 Даты файлов", "🕒 File Dates"),
                        );
                        ui.selectable_value(
                            &mut self.time_modal_tab,
                            TimeModalTab::Attributes,
                            lang.tr("🏷 Атрибуты", "🏷 Attributes"),
                        );
                        ui.selectable_value(
                            &mut self.time_modal_tab,
                            TimeModalTab::Id3Tags,
                            lang.tr("🎵 ID3-теги MP3", "🎵 MP3 ID3"),
                        );
                    });
                    ui.separator();
                    ui.label(match lang {
                        Lang::Ru => format!("Выбрано объектов: {} шт.", checked_count),
                        Lang::En => format!("Selected items: {}", checked_count),
                    });
                    ui.add_space(4.0);

                    match self.time_modal_tab {
                        TimeModalTab::Dates => {
                            ui.radio_value(
                                &mut self.time_mode,
                                TimestampMode::FromMetadata,
                                lang.tr(
                                    "📷 Из метаданных (EXIF фото / дата записи видео → mtime)",
                                    "📷 Sync from EXIF / Video recorded date → File modified time",
                                ),
                            );
                            ui.radio_value(
                                &mut self.time_mode,
                                TimestampMode::ShiftOffset,
                                lang.tr(
                                    "⏱ Сдвинуть время (часовой пояс / ошибка часов камеры)",
                                    "⏱ Shift timestamps (timezone / camera clock offset)",
                                ),
                            );
                            if self.time_mode == TimestampMode::ShiftOffset {
                                ui.horizontal(|ui| {
                                    ui.label(lang.tr("Часы:", "Hours:"));
                                    ui.add(egui::DragValue::new(&mut self.time_shift_hours).range(-8760..=8760));
                                    ui.label(lang.tr("Минуты:", "Minutes:"));
                                    ui.add(egui::DragValue::new(&mut self.time_shift_mins).range(-59..=59));
                                });
                            }
                            ui.radio_value(
                                &mut self.time_mode,
                                TimestampMode::SetFixed,
                                lang.tr("📅 Задать точную дату и время", "📅 Set fixed date & time"),
                            );
                            if self.time_mode == TimestampMode::SetFixed {
                                ui.horizontal(|ui| {
                                    ui.label(lang.tr("Дата:", "Date:"));
                                    ui.add(egui::TextEdit::singleline(&mut self.time_fixed_date).desired_width(105.0));
                                    ui.label(lang.tr("Время:", "Time:"));
                                    ui.add(egui::TextEdit::singleline(&mut self.time_fixed_time).desired_width(85.0));
                                });
                            }
                        }
                        TimeModalTab::Attributes => {
                            let mode_lbl = |m: i8| match m {
                                1 => lang.tr("✔ Включить", "✔ Enable"),
                                -1 => lang.tr("✖ Снять", "✖ Clear"),
                                _ => lang.tr("— Не менять", "— Keep"),
                            };
                            egui::Grid::new("attr_grid").num_columns(2).show(ui, |ui| {
                                ui.label(lang.tr("Только чтение (Read-Only):", "Read-Only:"));
                                egui::ComboBox::from_id_salt("attr_ro_cb")
                                    .selected_text(mode_lbl(self.attr_ro_mode))
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(&mut self.attr_ro_mode, 0, mode_lbl(0));
                                        ui.selectable_value(&mut self.attr_ro_mode, 1, mode_lbl(1));
                                        ui.selectable_value(&mut self.attr_ro_mode, -1, mode_lbl(-1));
                                    });
                                ui.end_row();

                                ui.label(lang.tr("Скрытый (Hidden):", "Hidden:"));
                                egui::ComboBox::from_id_salt("attr_hid_cb")
                                    .selected_text(mode_lbl(self.attr_hidden_mode))
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(&mut self.attr_hidden_mode, 0, mode_lbl(0));
                                        ui.selectable_value(&mut self.attr_hidden_mode, 1, mode_lbl(1));
                                        ui.selectable_value(&mut self.attr_hidden_mode, -1, mode_lbl(-1));
                                    });
                                ui.end_row();

                                ui.label(lang.tr("Архивный (Archive):", "Archive:"));
                                egui::ComboBox::from_id_salt("attr_arch_cb")
                                    .selected_text(mode_lbl(self.attr_archive_mode))
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(&mut self.attr_archive_mode, 0, mode_lbl(0));
                                        ui.selectable_value(&mut self.attr_archive_mode, 1, mode_lbl(1));
                                        ui.selectable_value(&mut self.attr_archive_mode, -1, mode_lbl(-1));
                                    });
                                ui.end_row();
                            });
                        }
                        TimeModalTab::Id3Tags => {
                            ui.horizontal(|ui| {
                                ui.radio_value(
                                    &mut self.id3_from_fn_mode,
                                    false,
                                    lang.tr("✏ Заполнить вручную", "✏ Manual fields"),
                                );
                                ui.radio_value(
                                    &mut self.id3_from_fn_mode,
                                    true,
                                    lang.tr("📥 Из имени файла → ID3", "📥 Parse Filename → ID3"),
                                );
                            });
                            ui.add_space(4.0);
                            if self.id3_from_fn_mode {
                                ui.weak(lang.tr(
                                    "Шаблон тегов: {track}, {artist}, {title}, {album}, {year}, {genre}, {ignore}",
                                    "Pattern placeholders: {track}, {artist}, {title}, {album}, {year}, {genre}, {ignore}",
                                ));
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.id3_fn_pattern)
                                        .desired_width(f32::INFINITY),
                                );
                                ui.horizontal_wrapped(|ui| {
                                    for pat in [
                                        "{track}. {artist} - {title}",
                                        "{artist} - {title}",
                                        "{track} - {title} ({year})",
                                        "{artist} - {album} - {track} - {title}",
                                    ] {
                                        if ui.small_button(pat).clicked() {
                                            self.id3_fn_pattern = pat.to_string();
                                        }
                                    }
                                });
                                if let Some(sample_row) = self
                                    .active()
                                    .preview_rows
                                    .iter()
                                    .find(|r| r.included && !r.is_dir && r.old_name.to_lowercase().ends_with(".mp3"))
                                {
                                    let stem = sample_row
                                        .old_path
                                        .file_stem()
                                        .map(|s| s.to_string_lossy().to_string())
                                        .unwrap_or_default();
                                    if let Some(p) = audio_info::parse_tags_from_filename(&stem, &self.id3_fn_pattern) {
                                        ui.colored_label(
                                            egui::Color32::from_rgb(55, 195, 145),
                                            format!(
                                                "{}: track={:?} artist={:?} title={:?} album={:?} year={:?}",
                                                sample_row.old_name, p.track, p.artist, p.title, p.album, p.year
                                            ),
                                        );
                                    } else {
                                        ui.colored_label(
                                            egui::Color32::from_rgb(235, 150, 75),
                                            format!("{}: {}", sample_row.old_name, lang.tr("шаблон не совпал", "pattern did not match")),
                                        );
                                    }
                                }
                            } else {
                                ui.weak(lang.tr(
                                    "Заполните нужные поля (пустые поля сохранят текущие теги каждого MP3):",
                                    "Fill fields to update (blank fields preserve existing MP3 tags):",
                                ));
                                egui::Grid::new("id3_edit_grid").num_columns(2).show(ui, |ui| {
                                    ui.label(lang.tr("Название (Title):", "Title:"));
                                    ui.text_edit_singleline(&mut self.id3_title);
                                    ui.end_row();
                                    ui.label(lang.tr("Исполнитель (Artist):", "Artist:"));
                                    ui.text_edit_singleline(&mut self.id3_artist);
                                    ui.end_row();
                                    ui.label(lang.tr("Альбом (Album):", "Album:"));
                                    ui.text_edit_singleline(&mut self.id3_album);
                                    ui.end_row();
                                    ui.label(lang.tr("Год (Year):", "Year:"));
                                    ui.text_edit_singleline(&mut self.id3_year);
                                    ui.end_row();
                                    ui.label(lang.tr("Трек (Track):", "Track:"));
                                    ui.text_edit_singleline(&mut self.id3_track);
                                    ui.end_row();
                                    ui.label(lang.tr("Жанр (Genre):", "Genre:"));
                                    ui.text_edit_singleline(&mut self.id3_genre);
                                    ui.end_row();
                                });
                            }
                        }
                    }

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        match self.time_modal_tab {
                            TimeModalTab::Dates => {
                                if ui
                                    .add_enabled(
                                        checked_count > 0,
                                        egui::Button::new(lang.tr("✔ Применить даты", "✔ Apply Timestamps")),
                                    )
                                    .clicked()
                                {
                                    apply_time = true;
                                }
                            }
                            TimeModalTab::Attributes => {
                                if ui
                                    .add_enabled(
                                        checked_count > 0,
                                        egui::Button::new(lang.tr("✔ Применить атрибуты", "✔ Apply Attributes")),
                                    )
                                    .clicked()
                                {
                                    apply_attrs = true;
                                }
                            }
                            TimeModalTab::Id3Tags => {
                                if ui
                                    .add_enabled(
                                        checked_count > 0,
                                        egui::Button::new(lang.tr("✔ Записать ID3v2.3", "✔ Write ID3v2.3")),
                                    )
                                    .clicked()
                                {
                                    apply_id3 = true;
                                }
                            }
                        }
                        if ui.button(lang.tr("Отмена", "Cancel")).clicked() {
                            close_time = true;
                        }
                    });
                });

            if apply_time {
                let included_paths: HashSet<PathBuf> = self
                    .active()
                    .preview_rows
                    .iter()
                    .filter(|r| r.included && !r.is_dir)
                    .map(|r| r.old_path.clone())
                    .collect();
                let entries_refs: Vec<&FsEntry> = self
                    .active()
                    .all_entries
                    .iter()
                    .filter(|e| included_paths.contains(&e.path))
                    .collect();
                let shift_total_mins =
                    (self.time_shift_hours as i64) * 60 + (self.time_shift_mins as i64);
                let (upd, skip, errs) = time_ops::apply_timestamp_batch(
                    &entries_refs,
                    self.time_mode,
                    shift_total_mins,
                    &self.time_fixed_date,
                    &self.time_fixed_time,
                );
                let ap = self.active_pane;
                self.reload_pane(ap, ctx);
                let msg = if !errs.is_empty() {
                    format!("Даты ({}): {}", errs.len(), errs[0])
                } else {
                    match lang {
                        Lang::Ru => format!("Обновлено дат файлов: {} (пропущено: {})", upd, skip),
                        Lang::En => format!("Updated timestamps: {} (skipped: {})", upd, skip),
                    }
                };
                self.status_msg = msg.clone();
                self.push_log(msg);
                self.time_modal_open = false;
            } else if apply_attrs {
                let targets: Vec<PathBuf> = self
                    .active()
                    .preview_rows
                    .iter()
                    .filter(|r| r.included)
                    .map(|r| r.old_path.clone())
                    .collect();
                let to_opt = |m: i8| match m {
                    1 => Some(true),
                    -1 => Some(false),
                    _ => None,
                };
                let ro = to_opt(self.attr_ro_mode);
                let hid = to_opt(self.attr_hidden_mode);
                let arch = to_opt(self.attr_archive_mode);
                let mut ok_cnt = 0usize;
                let mut err_first: Option<String> = None;
                for p in targets {
                    match file_ops::set_file_attrs(&p, ro, hid, arch) {
                        Ok(()) => ok_cnt += 1,
                        Err(e) => {
                            if err_first.is_none() {
                                err_first = Some(e);
                            }
                        }
                    }
                }
                let ap = self.active_pane;
                self.reload_pane(ap, ctx);
                let msg = if let Some(e) = err_first {
                    format!("Attrs ({}): {}", ok_cnt, e)
                } else {
                    match lang {
                        Lang::Ru => format!("Обновлены атрибуты объектов: {}", ok_cnt),
                        Lang::En => format!("Updated attributes: {} items", ok_cnt),
                    }
                };
                self.status_msg = msg.clone();
                self.push_log(msg);
                self.time_modal_open = false;
            } else if apply_id3 {
                let mp3_targets: Vec<PathBuf> = self
                    .active()
                    .preview_rows
                    .iter()
                    .filter(|r| r.included && !r.is_dir && r.old_name.to_lowercase().ends_with(".mp3"))
                    .map(|r| r.old_path.clone())
                    .collect();
                fn non_empty(s: &str) -> Option<&str> {
                    let t = s.trim();
                    if t.is_empty() { None } else { Some(t) }
                }
                let mut ok_cnt = 0usize;
                let mut err_first: Option<String> = None;
                for p in mp3_targets {
                    let res = if self.id3_from_fn_mode {
                        let stem = p
                            .file_stem()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_default();
                        if let Some(parsed) =
                            audio_info::parse_tags_from_filename(&stem, &self.id3_fn_pattern)
                        {
                            audio_info::write_mp3_id3v23(
                                &p,
                                parsed.title.as_deref(),
                                parsed.artist.as_deref(),
                                parsed.album.as_deref(),
                                parsed.year.as_deref(),
                                parsed.track.as_deref(),
                                parsed.genre.as_deref(),
                            )
                        } else {
                            continue;
                        }
                    } else {
                        audio_info::write_mp3_id3v23(
                            &p,
                            non_empty(&self.id3_title),
                            non_empty(&self.id3_artist),
                            non_empty(&self.id3_album),
                            non_empty(&self.id3_year),
                            non_empty(&self.id3_track),
                            non_empty(&self.id3_genre),
                        )
                    };
                    match res {
                        Ok(()) => ok_cnt += 1,
                        Err(e) => {
                            if err_first.is_none() {
                                err_first = Some(e);
                            }
                        }
                    }
                }
                let ap = self.active_pane;
                self.reload_pane(ap, ctx);
                let msg = if let Some(e) = err_first {
                    format!("ID3 ({}): {}", ok_cnt, e)
                } else {
                    match lang {
                        Lang::Ru => format!("ID3v2.3 теги записаны для MP3: {} шт.", ok_cnt),
                        Lang::En => format!("Wrote ID3v2.3 tags to {} MP3 files", ok_cnt),
                    }
                };
                self.status_msg = msg.clone();
                self.push_log(msg);
                self.time_modal_open = false;
            } else if close_time || !open {
                self.time_modal_open = false;
            }
        }

        // --- МОДАЛЬНОЕ ОКНО: LISTER (F3) И DIFF ---
        if self.lister.open {
            let mut open = true;
            let mut run_diff_now = false;
            let title = if self.lister.mode == ListerMode::Diff {
                lang.tr("⚖ Сравнение файлов (Diff)", "⚖ File Diff Viewer")
            } else {
                lang.tr("👁 Просмотрщик Lister (F3)", "👁 Lister File Viewer (F3)")
            };
            egui::Window::new(title)
                .collapsible(false)
                .resizable(true)
                .default_width(860.0)
                .default_height(560.0)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.selectable_value(
                            &mut self.lister.mode,
                            ListerMode::Text,
                            lang.tr("📄 Текст", "📄 Text"),
                        );
                        ui.selectable_value(
                            &mut self.lister.mode,
                            ListerMode::Hex,
                            "🔢 HEX",
                        );
                        ui.selectable_value(
                            &mut self.lister.mode,
                            ListerMode::Diff,
                            "⚖ Diff (2)",
                        );
                        ui.separator();
                        let prev_enc = self.lister.encoding;
                        ui.selectable_value(&mut self.lister.encoding, ListerEncoding::Utf8, "UTF-8");
                        ui.selectable_value(&mut self.lister.encoding, ListerEncoding::Win1251, "Win-1251");
                        if self.lister.encoding != prev_enc && self.lister.mode == ListerMode::Diff {
                            run_diff_now = true;
                        }
                        if self.lister.mode == ListerMode::Text {
                            ui.checkbox(
                                &mut self.lister.show_line_numbers,
                                lang.tr("Номера строк", "Line #"),
                            );
                            ui.checkbox(
                                &mut self.lister.syntax_highlight,
                                lang.tr("🎨 Подсветка кода", "🎨 Syntax HL"),
                            );
                            ui.separator();
                            ui.label("🔍");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.lister.search_query)
                                    .hint_text(lang.tr("Найти в файле...", "Find in file..."))
                                    .desired_width(170.0),
                            );
                        }
                        if ui.button(lang.tr("⚖ Сравнить 2 выбранных", "⚖ Diff 2 selected")).clicked() {
                            run_diff_now = true;
                        }
                    });

                    if let Some(p) = &self.lister.path {
                        if self.lister.mode != ListerMode::Diff {
                            ui.weak(format!(
                                "{}  •  {}{}",
                                p.display(),
                                Self::format_size(self.lister.total_size, false),
                                if self.lister.truncated {
                                    lang.tr(" (показаны первые 2 МБ)", " (showing first 2 MB)")
                                } else {
                                    ""
                                }
                            ));
                        }
                    }
                    ui.separator();

                    if let Some(err) = &self.lister.err {
                        ui.colored_label(egui::Color32::from_rgb(235, 80, 70), err);
                    } else {
                        match self.lister.mode {
                            ListerMode::Text => {
                                let text = lister_ops::decode_bytes(&self.lister.raw_bytes, self.lister.encoding);
                                let q = self.lister.search_query.trim().to_ascii_lowercase();
                                let lines: Vec<&str> = text.lines().collect();
                                if !q.is_empty() {
                                    let match_cnt = lines
                                        .iter()
                                        .filter(|l| l.to_ascii_lowercase().contains(&q))
                                        .count();
                                    ui.weak(match lang {
                                        Lang::Ru => format!("Совпадений строк: {}", match_cnt),
                                        Lang::En => format!("Matching lines: {}", match_cnt),
                                    });
                                }
                                let ext_lower = self
                                    .lister
                                    .path
                                    .as_ref()
                                    .and_then(|p| p.extension())
                                    .map(|e| e.to_string_lossy().to_ascii_lowercase())
                                    .unwrap_or_default();
                                let use_hl = self.lister.syntax_highlight
                                    && lister_ops::is_syntax_highlight_ext(&ext_lower);
                                egui::ScrollArea::both()
                                    .id_salt("lister_text_scroll")
                                    .auto_shrink([false, false])
                                    .show_rows(ui, 18.0, lines.len().max(1), |ui, row_range| {
                                        for idx in row_range {
                                            let Some(line) = lines.get(idx) else { continue };
                                            let is_hit = !q.is_empty() && line.to_ascii_lowercase().contains(&q);
                                            if use_hl {
                                                let mut job = egui::text::LayoutJob::default();
                                                let font_id = egui::FontId::monospace(13.0);
                                                let hit_bg = if is_hit {
                                                    if is_dark {
                                                        egui::Color32::from_rgb(80, 75, 20)
                                                    } else {
                                                        egui::Color32::from_rgb(255, 242, 165)
                                                    }
                                                } else {
                                                    egui::Color32::TRANSPARENT
                                                };
                                                if self.lister.show_line_numbers {
                                                    let mut fmt_ln = egui::TextFormat::simple(
                                                        font_id.clone(),
                                                        egui::Color32::from_gray(125),
                                                    );
                                                    fmt_ln.background = hit_bg;
                                                    job.append(&format!("{:>5} | ", idx + 1), 0.0, fmt_ln);
                                                }
                                                for (kind, tok) in lister_ops::highlight_line(line, &ext_lower) {
                                                    let mut fmt = egui::TextFormat::simple(
                                                        font_id.clone(),
                                                        syntax_token_color(kind, is_dark),
                                                    );
                                                    fmt.background = hit_bg;
                                                    job.append(&tok, 0.0, fmt);
                                                }
                                                ui.label(job);
                                            } else {
                                                let disp = if self.lister.show_line_numbers {
                                                    format!("{:>5} | {}", idx + 1, line)
                                                } else {
                                                    (*line).to_string()
                                                };
                                                let mut rt = egui::RichText::new(disp).monospace().size(13.0);
                                                if is_hit {
                                                    rt = rt.background_color(if is_dark {
                                                        egui::Color32::from_rgb(80, 75, 20)
                                                    } else {
                                                        egui::Color32::from_rgb(255, 242, 165)
                                                    });
                                                }
                                                ui.label(rt);
                                            }
                                        }
                                    });
                            }
                            ListerMode::Hex => {
                                let hex_txt = lister_ops::format_hex_dump(&self.lister.raw_bytes, 64 * 1024);
                                egui::ScrollArea::both()
                                    .id_salt("lister_hex_scroll")
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(hex_txt).monospace().size(12.5),
                                            )
                                            .wrap_mode(egui::TextWrapMode::Extend),
                                        );
                                    });
                            }
                            ListerMode::Diff => {
                                if let (Some(lp), Some(rp)) =
                                    (&self.lister.diff_left_path, &self.lister.diff_right_path)
                                {
                                    ui.weak(format!("◀ {}   ⇄   ▶ {}", lp.display(), rp.display()));
                                }
                                let rows_len = self.lister.diff_rows.len();
                                egui::ScrollArea::vertical()
                                    .id_salt("lister_diff_scroll")
                                    .auto_shrink([false, false])
                                    .show_rows(ui, 18.0, rows_len.max(1), |ui, row_range| {
                                        for idx in row_range {
                                            let Some(dr) = self.lister.diff_rows.get(idx) else { continue };
                                            let (bg, prefix) = match dr.kind {
                                                DiffKind::Same => (None, " "),
                                                DiffKind::Added => (
                                                    Some(if is_dark {
                                                        egui::Color32::from_rgb(18, 65, 38)
                                                    } else {
                                                        egui::Color32::from_rgb(215, 248, 225)
                                                    }),
                                                    "+",
                                                ),
                                                DiffKind::Removed => (
                                                    Some(if is_dark {
                                                        egui::Color32::from_rgb(75, 24, 28)
                                                    } else {
                                                        egui::Color32::from_rgb(252, 220, 222)
                                                    }),
                                                    "-",
                                                ),
                                                DiffKind::Changed => (
                                                    Some(if is_dark {
                                                        egui::Color32::from_rgb(70, 58, 20)
                                                    } else {
                                                        egui::Color32::from_rgb(255, 244, 196)
                                                    }),
                                                    "~",
                                                ),
                                            };
                                            ui.columns(2, |cols| {
                                                let l_str = format!(
                                                    "{} {:>4} | {}",
                                                    prefix,
                                                    dr.left_line_no.map(|n| n.to_string()).unwrap_or_default(),
                                                    dr.left_text
                                                );
                                                let r_str = format!(
                                                    "{} {:>4} | {}",
                                                    prefix,
                                                    dr.right_line_no.map(|n| n.to_string()).unwrap_or_default(),
                                                    dr.right_text
                                                );
                                                let mut lt = egui::RichText::new(l_str).monospace().size(12.5);
                                                let mut rt = egui::RichText::new(r_str).monospace().size(12.5);
                                                if let Some(c) = bg {
                                                    lt = lt.background_color(c);
                                                    rt = rt.background_color(c);
                                                }
                                                cols[0].label(lt);
                                                cols[1].label(rt);
                                            });
                                        }
                                    });
                            }
                        }
                    }
                });

            if run_diff_now {
                self.open_diff_lister();
            }
            if !open {
                self.lister.open = false;
            }
        }

        // --- МОДАЛЬНОЕ ОКНО: ПРЕДПРОСМОТР СИНХРОНИЗАЦИИ И ЗЕРКАЛО ---
        if self.sync_modal.open {
            let mut open = true;
            let mut recalc_plan = false;
            let mut start_sync = false;

            egui::Window::new(lang.tr("⚡ Синхронизация папок (Предпросмотр)", "⚡ Folder Sync Preview"))
                .collapsible(false)
                .resizable(true)
                .default_width(620.0)
                .default_height(430.0)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        recalc_plan |= ui
                            .radio_value(
                                &mut self.sync_modal.direction,
                                SyncDirection::LeftToRight,
                                lang.tr("◀ Левая → Правая ▶", "◀ Left → Right ▶"),
                            )
                            .changed();
                        recalc_plan |= ui
                            .radio_value(
                                &mut self.sync_modal.direction,
                                SyncDirection::RightToLeft,
                                lang.tr("▶ Правая → Левая ◀", "▶ Right → Left ◀"),
                            )
                            .changed();
                        recalc_plan |= ui
                            .radio_value(
                                &mut self.sync_modal.direction,
                                SyncDirection::Bidirectional,
                                lang.tr("↔ Двусторонняя (новейшие)", "↔ Bidirectional (newest)"),
                            )
                            .changed();
                    });
                    if self.sync_modal.direction != SyncDirection::Bidirectional {
                        recalc_plan |= ui
                            .checkbox(
                                &mut self.sync_modal.mirror_delete,
                                lang.tr(
                                    "🪞 Режим Зеркало (удалить лишние файлы в цели в Корзину)",
                                    "🪞 Mirror mode (move extra target files to Recycle Bin)",
                                ),
                            )
                            .changed();
                    }

                    let copy_cnt = self
                        .sync_modal
                        .plan
                        .iter()
                        .filter(|i| i.kind == SyncActionKind::CopyNew)
                        .count();
                    let upd_cnt = self
                        .sync_modal
                        .plan
                        .iter()
                        .filter(|i| i.kind == SyncActionKind::UpdateNewer)
                        .count();
                    let del_cnt = self
                        .sync_modal
                        .plan
                        .iter()
                        .filter(|i| i.kind == SyncActionKind::DeleteExtra)
                        .count();
                    let total_copy_bytes: u64 = self
                        .sync_modal
                        .plan
                        .iter()
                        .filter(|i| i.kind != SyncActionKind::DeleteExtra)
                        .map(|i| i.size)
                        .sum();

                    ui.strong(match lang {
                        Lang::Ru => format!(
                            "+ Новых: {}  •  ↻ Обновить: {}  •  🗑 В корзину: {}  •  Объём: {}",
                            copy_cnt,
                            upd_cnt,
                            del_cnt,
                            Self::format_size(total_copy_bytes, false)
                        ),
                        Lang::En => format!(
                            "+ Copy: {}  •  ↻ Update: {}  •  🗑 Trash: {}  •  Volume: {}",
                            copy_cnt,
                            upd_cnt,
                            del_cnt,
                            Self::format_size(total_copy_bytes, false)
                        ),
                    });
                    ui.separator();

                    if self.sync_modal.plan.is_empty() {
                        ui.weak(lang.tr("Папки уже синхронизированы.", "Folders are already in sync."));
                    } else {
                        egui::ScrollArea::vertical()
                            .id_salt("sync_plan_scroll")
                            .max_height(240.0)
                            .show(ui, |ui| {
                                for item in &self.sync_modal.plan {
                                    let fname = item
                                        .src
                                        .file_name()
                                        .map(|n| n.to_string_lossy().to_string())
                                        .unwrap_or_default();
                                    match item.kind {
                                        SyncActionKind::CopyNew => {
                                            ui.colored_label(
                                                egui::Color32::from_rgb(70, 200, 130),
                                                format!("+ {} ({})", fname, Self::format_size(item.size, false)),
                                            );
                                        }
                                        SyncActionKind::UpdateNewer => {
                                            ui.colored_label(
                                                egui::Color32::from_rgb(90, 180, 245),
                                                format!("↻ {} ({})", fname, Self::format_size(item.size, false)),
                                            );
                                        }
                                        SyncActionKind::DeleteExtra => {
                                            ui.colored_label(
                                                egui::Color32::from_rgb(235, 90, 80),
                                                format!("🗑 {} ({})", fname, Self::format_size(item.size, false)),
                                            );
                                        }
                                    }
                                }
                            });
                    }

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                !self.sync_modal.plan.is_empty() && self.transfer_job.is_none(),
                                egui::Button::new(lang.tr("⚡ Выполнить синхронизацию", "⚡ Execute Sync")),
                            )
                            .clicked()
                        {
                            start_sync = true;
                        }
                        if ui.button(lang.tr("Закрыть", "Close")).clicked() {
                            self.sync_modal.open = false;
                        }
                    });
                });

            if recalc_plan {
                self.refresh_sync_plan();
            }
            if start_sync {
                let plan = std::mem::take(&mut self.sync_modal.plan);
                self.push_log(format!("Sync started: {} items", plan.len()));
                self.transfer_job = Some(file_ops::start_sync_plan_job(plan, ctx.clone()));
                self.sync_modal.open = false;
            } else if !open {
                self.sync_modal.open = false;
            }
        }

        // --- МОДАЛЬНОЕ ОКНО: МЕНЕДЖЕР КОНТРОЛЬНЫХ СУММ (CRC32 / SHA-256 / .sfv) ---
        if self.hash_modal.open {
            let mut open = true;
            let mut calc_now = false;
            let mut save_sha_now = false;
            let mut save_sfv_now = false;
            let mut verify_file_now = false;

            egui::Window::new(lang.tr("🔐 Контрольные суммы (CRC32 / SHA-256)", "🔐 Checksums (CRC32 / SHA-256)"))
                .collapsible(false)
                .resizable(true)
                .default_width(680.0)
                .default_height(460.0)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if self.hash_modal.job.is_none() {
                            if ui
                                .button(lang.tr("▶ Посчитать для выбранных", "▶ Calculate Selected"))
                                .clicked()
                            {
                                calc_now = true;
                            }
                        } else if let Some(job) = &self.hash_modal.job {
                            ui.spinner();
                            ui.label(format!("{}/{}", job.done, job.total));
                            if ui.button(lang.tr("✖ Отмена", "✖ Cancel")).clicked() {
                                job.cancel.store(true, Ordering::Relaxed);
                            }
                        }
                        if ui
                            .add_enabled(
                                !self.hash_modal.rows.is_empty(),
                                egui::Button::new("💾 .sha256"),
                            )
                            .clicked()
                        {
                            save_sha_now = true;
                        }
                        if ui
                            .add_enabled(
                                !self.hash_modal.rows.is_empty(),
                                egui::Button::new("💾 .sfv"),
                            )
                            .clicked()
                        {
                            save_sfv_now = true;
                        }
                        if ui
                            .button(lang.tr("✔ Проверить .sha256 / .sfv...", "✔ Verify .sha256 / .sfv..."))
                            .clicked()
                        {
                            verify_file_now = true;
                        }
                    });

                    ui.horizontal(|ui| {
                        ui.label(lang.tr("Сравнить с хешем:", "Compare hash:"));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.hash_modal.compare_input)
                                .hint_text(lang.tr("Вставьте SHA-256 или CRC32...", "Paste SHA-256 or CRC32..."))
                                .desired_width(360.0),
                        );
                    });
                    ui.separator();

                    let cmp_clean = self.hash_modal.compare_input.trim().to_ascii_lowercase();
                    egui::ScrollArea::vertical()
                        .id_salt("hash_rows_scroll")
                        .max_height(260.0)
                        .show(ui, |ui| {
                            for r in &self.hash_modal.rows {
                                let matched = !cmp_clean.is_empty()
                                    && (r.sha256.eq_ignore_ascii_case(&cmp_clean)
                                        || r.crc32.eq_ignore_ascii_case(&cmp_clean));
                                card_frame(is_dark).show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        if matched {
                                            ui.colored_label(
                                                egui::Color32::from_rgb(55, 220, 125),
                                                format!("✔ {} — MATCH!", r.name),
                                            );
                                        } else {
                                            ui.strong(&r.name);
                                        }
                                        ui.weak(Self::format_size(r.size, false));
                                        if ui.small_button("📋 SHA256").clicked() {
                                            ctx.copy_text(r.sha256.clone());
                                        }
                                        if ui.small_button("📋 CRC32").clicked() {
                                            ctx.copy_text(r.crc32.clone());
                                        }
                                    });
                                    ui.monospace(format!("CRC32: {}  |  SHA256: {}", r.crc32, r.sha256));
                                });
                                ui.add_space(3.0);
                            }

                            if !self.hash_modal.verify_results.is_empty() {
                                ui.separator();
                                ui.strong(lang.tr("Результаты проверки файла контрольных сумм:", "Checksum verification results:"));
                                for (fname, expected, ok) in &self.hash_modal.verify_results {
                                    let col = if *ok {
                                        egui::Color32::from_rgb(55, 210, 125)
                                    } else {
                                        egui::Color32::from_rgb(235, 80, 70)
                                    };
                                    ui.colored_label(
                                        col,
                                        format!("{} {} ({})", if *ok { "✔ OK" } else { "✖ FAIL" }, fname, expected),
                                    );
                                }
                            }
                        });
                });

            if calc_now {
                self.start_hash_calc_for_active(ctx);
            }
            if save_sha_now {
                if let Some(p) = rfd::FileDialog::new()
                    .set_file_name("checksums.sha256")
                    .add_filter("SHA-256", &["sha256"])
                    .save_file()
                {
                    let _ = fs::write(&p, hash_utils::format_sha256_file(&self.hash_modal.rows));
                }
            }
            if save_sfv_now {
                if let Some(p) = rfd::FileDialog::new()
                    .set_file_name("checksums.sfv")
                    .add_filter("SFV", &["sfv"])
                    .save_file()
                {
                    let _ = fs::write(&p, hash_utils::format_sfv_file(&self.hash_modal.rows));
                }
            }
            if verify_file_now {
                if let Some(cf) = rfd::FileDialog::new()
                    .add_filter("Checksums", &["sha256", "sfv", "txt"])
                    .pick_file()
                {
                    if let Ok(content) = fs::read_to_string(&cf) {
                        let base_dir = cf
                            .parent()
                            .map(|p| p.to_path_buf())
                            .or_else(|| self.active().current_dir.clone())
                            .unwrap_or_default();
                        let pairs = hash_utils::parse_checksum_file(&content);
                        let mut vres = Vec::new();
                        for (fname, expected) in pairs {
                            let target = base_dir.join(&fname);
                            let ok = if expected.len() == 8 {
                                hash_utils::file_crc32_hex(&target)
                                    .map(|c| c.eq_ignore_ascii_case(&expected))
                                    .unwrap_or(false)
                            } else {
                                hash_utils::file_sha256_hex(&target)
                                    .map(|s| s.eq_ignore_ascii_case(&expected))
                                    .unwrap_or(false)
                            };
                            vres.push((fname, expected, ok));
                        }
                        self.hash_modal.verify_results = vres;
                    }
                }
            }
            if !open {
                self.hash_modal.open = false;
            }
        }

        // --- МОДАЛЬНОЕ ОКНО: АВТОПРЕСЕТЫ ДЛЯ ПАПОК ---
        if self.folder_rules_modal {
            let mut open = true;
            let mut add_rule_now = false;
            let mut remove_rule_idx: Option<usize> = None;
            let cur_dir_opt = self.active().current_dir.clone();
            let preset_titles: Vec<String> = self.user_presets.iter().map(|p| p.title.clone()).collect();
            let selected_preset_lbl = if self.new_rule_preset.is_empty() {
                lang.tr("Выберите пресет...", "Select preset...").to_string()
            } else {
                self.new_rule_preset.clone()
            };

            egui::Window::new(lang.tr("📁 Автопресеты для папок", "📁 Folder Preset Rules"))
                .collapsible(false)
                .resizable(true)
                .default_width(560.0)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.weak(lang.tr(
                        "При открытии папки, содержащей указанный путь/фрагмент, ReStem применит или предложит выбранный пресет.",
                        "When opening a folder matching the pattern, ReStem will apply or suggest the linked preset.",
                    ));
                    ui.separator();

                    egui::Grid::new("new_frule_grid").num_columns(2).show(ui, |ui| {
                        ui.label(lang.tr("Путь или фрагмент папки:", "Folder path or pattern:"));
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.new_rule_pattern)
                                    .hint_text("Downloads")
                                    .desired_width(220.0),
                            );
                            if let Some(cur) = &cur_dir_opt {
                                if ui.small_button(lang.tr("Текущая", "Current")).clicked() {
                                    self.new_rule_pattern = cur.display().to_string();
                                }
                            }
                        });
                        ui.end_row();

                        ui.label(lang.tr("Пресет:", "Preset:"));
                        egui::ComboBox::from_id_salt("frule_preset_cb")
                            .width(220.0)
                            .selected_text(selected_preset_lbl)
                            .show_ui(ui, |ui| {
                                for title in &preset_titles {
                                    ui.selectable_value(&mut self.new_rule_preset, title.clone(), title);
                                }
                            });
                        ui.end_row();
                    });
                    ui.checkbox(
                        &mut self.new_rule_auto,
                        lang.tr("Применять автоматически без подтверждения", "Auto-apply immediately on enter"),
                    );
                    if ui
                        .add_enabled(
                            !self.new_rule_pattern.trim().is_empty() && !self.new_rule_preset.is_empty(),
                            egui::Button::new(lang.tr("➕ Добавить правило", "➕ Add Rule")),
                        )
                        .clicked()
                    {
                        add_rule_now = true;
                    }

                    ui.separator();
                    egui::ScrollArea::vertical()
                        .id_salt("frule_list_scroll")
                        .max_height(200.0)
                        .show(ui, |ui| {
                            for (idx, r) in self.folder_rules.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    ui.strong(&r.folder_pattern);
                                    ui.label("→");
                                    ui.label(format!("⭐ {}", r.preset_title));
                                    if r.auto_apply {
                                        ui.weak(lang.tr("(Авто)", "(Auto)"));
                                    }
                                    if ui.small_button("✖").clicked() {
                                        remove_rule_idx = Some(idx);
                                    }
                                });
                            }
                        });
                });

            if add_rule_now {
                self.folder_rules.push(FolderRule {
                    folder_pattern: self.new_rule_pattern.trim().to_string(),
                    preset_title: self.new_rule_preset.clone(),
                    auto_apply: self.new_rule_auto,
                });
                self.new_rule_pattern.clear();
                self.save_session();
            }
            if let Some(ri) = remove_rule_idx {
                if ri < self.folder_rules.len() {
                    self.folder_rules.remove(ri);
                    self.save_session();
                }
            }
            if !open {
                self.folder_rules_modal = false;
            }
        }

        // --- МОДАЛЬНОЕ ОКНО: ОЧЕРЕДЬ ЗАДАЧ И ЖУРНАЛ ОПЕРАЦИЙ ---
        if self.tasks_drawer_open {
            let mut open = true;
            egui::Window::new(lang.tr("📋 Фоновые задачи и журнал", "📋 Background Tasks & Log"))
                .collapsible(false)
                .resizable(true)
                .default_width(500.0)
                .default_height(380.0)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.strong(lang.tr("Активные фоновые задачи:", "Active background tasks:"));
                    let active_cnt = self.active_bg_job_count();
                    if active_cnt == 0 {
                        ui.weak(lang.tr("Нет активных фоновых задач.", "No active background tasks."));
                    } else {
                        for (pi, p) in self.panes.iter().enumerate() {
                            if let Some(sj) = &p.scan_job {
                                ui.horizontal(|ui| {
                                    ui.spinner();
                                    ui.label(format!("Scan Pane #{}: {} ({})", pi + 1, sj.scanned, sj.current_name));
                                    if ui.small_button("✖").clicked() {
                                        sj.cancel.store(true, Ordering::Relaxed);
                                    }
                                });
                            }
                            if let Some(fsj) = &p.folder_size_job {
                                ui.horizontal(|ui| {
                                    ui.spinner();
                                    ui.label(format!("Folder Sizes Pane #{}: {}/{}", pi + 1, fsj.done, fsj.total));
                                    if ui.small_button("✖").clicked() {
                                        fsj.cancel.store(true, Ordering::Relaxed);
                                    }
                                });
                            }
                        }
                        if let Some(tj) = &self.transfer_job {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(format!("Transfer: {}/{} ({})", tj.done_items, tj.total_items, tj.current_name));
                                if ui.small_button("✖").clicked() {
                                    tj.cancel.store(true, Ordering::Relaxed);
                                }
                            });
                        }
                        if let Some(aj) = &self.archive_job {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(format!("Archive: {}/{} ({})", aj.done, aj.total, aj.current));
                                if ui.small_button("✖").clicked() {
                                    aj.cancel.store(true, Ordering::Relaxed);
                                }
                            });
                        }
                        if let Some(hj) = &self.hash_modal.job {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(format!("Hashes: {}/{}", hj.done, hj.total));
                                if ui.small_button("✖").clicked() {
                                    hj.cancel.store(true, Ordering::Relaxed);
                                }
                            });
                        }
                    }

                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.strong(lang.tr("Журнал операций:", "Operation Log:"));
                        if ui.small_button(lang.tr("Очистить", "Clear")).clicked() {
                            self.op_logs.clear();
                        }
                    });
                    egui::ScrollArea::vertical()
                        .id_salt("op_logs_scroll")
                        .max_height(210.0)
                        .show(ui, |ui| {
                            if self.op_logs.is_empty() {
                                ui.weak(lang.tr("Журнал пока пуст.", "Log is empty."));
                            } else {
                                for line in self.op_logs.iter().rev() {
                                    ui.label(line);
                                }
                            }
                        });
                });
            if !open {
                self.tasks_drawer_open = false;
            }
        }

        // --- МОДАЛЬНОЕ ОКНО: ПАЛИТРА КОМАНД (Ctrl+P / Ctrl+K) ---
        if self.cmd_palette_open {
            let mut open = true;
            let mut exec_cmd: Option<String> = None;

            egui::Window::new(lang.tr("⌘ Палитра команд (Ctrl+P)", "⌘ Command Palette (Ctrl+P)"))
                .collapsible(false)
                .resizable(false)
                .default_width(480.0)
                .anchor(egui::Align2::CENTER_TOP, [0.0, 60.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    let q_edit = ui.add(
                        egui::TextEdit::singleline(&mut self.cmd_palette_query)
                            .hint_text(lang.tr("Введите команду или пресет...", "Type command or preset..."))
                            .desired_width(f32::INFINITY),
                    );
                    q_edit.request_focus();

                    let mut commands: Vec<(&'static str, String)> = vec![
                        ("dual", lang.tr("◫ Переключить 2 панели (Ctrl+2)", "◫ Toggle Dual Pane (Ctrl+2)").to_string()),
                        ("quick_view", lang.tr("👁 Быстрый просмотр (Ctrl+Q)", "👁 Quick View (Ctrl+Q)").to_string()),
                        ("apply", lang.tr("✔ Применить переименование (Ctrl+Enter)", "✔ Apply Rename (Ctrl+Enter)").to_string()),
                        ("undo", lang.tr("↺ Откат переименования (Ctrl+Z)", "↺ Undo Rename (Ctrl+Z)").to_string()),
                        ("lister", lang.tr("👁 Открыть Lister F3", "👁 Open Lister F3").to_string()),
                        ("diff", lang.tr("⚖ Сравнить 2 файла (Diff, Shift+F3)", "⚖ Diff 2 Files (Shift+F3)").to_string()),
                        ("compare", lang.tr("⇄ Сравнить папки", "⇄ Compare Folders").to_string()),
                        ("sync", lang.tr("⚡ Синхронизация и Зеркало папок", "⚡ Folder Sync & Mirror").to_string()),
                        ("sizes", lang.tr("📊 Посчитать размеры папок (Alt+Shift+Enter)", "📊 Calculate Folder Sizes").to_string()),
                        ("hashes", lang.tr("🔐 Менеджер хешей CRC32 / SHA-256", "🔐 Hash & Checksum Manager").to_string()),
                        ("dups", lang.tr("🧬 Дубликаты и похожие фото", "🧬 Duplicates & Similar Photos").to_string()),
                        ("img_conv", lang.tr("🖼 Конвертер фото и ресайз", "🖼 Batch Image Converter & Resize").to_string()),
                        ("split", lang.tr("✂ Разбить / Склеить файлы", "✂ Split / Combine Large Files").to_string()),
                        ("ext_edit", lang.tr("✏ Редактор имён (внешний .txt)", "✏ External Name Editor").to_string()),
                        ("watch", lang.tr("👁 Мониторинг папки (Watch Mode)", "👁 Watch Folder Mode").to_string()),
                        ("hotkeys", lang.tr("⌨ Настройка горячих клавиш", "⌨ Customize Hotkeys").to_string()),
                        ("search", lang.tr("🔍 Поиск файлов (Alt+F7)", "🔍 Search Files (Alt+F7)").to_string()),
                        ("mask", lang.tr("🎯 Выделение по маске (Ctrl+M)", "🎯 Select by Mask (Ctrl+M)").to_string()),
                        ("invert", lang.tr("☑ Инвертировать выделение", "☑ Invert Selection").to_string()),
                        ("same_ext", lang.tr("📄 Выделить с тем же расширением (Alt+=)", "📄 Select Same Extension").to_string()),
                        ("dates", lang.tr("🕒 Даты, Атрибуты и ID3-теги", "🕒 Dates, Attributes & MP3 ID3").to_string()),
                        ("zip_pack", lang.tr("🗜 Упаковать в ZIP / TAR.GZ (Alt+F5)", "🗜 Pack to ZIP / TAR.GZ (Alt+F5)").to_string()),
                        ("term", lang.tr(">_ Открыть терминал в папке", ">_ Open Terminal Here").to_string()),
                        ("csv", lang.tr("📄 Экспорт таблицы в CSV", "📄 Export Preview CSV").to_string()),
                        ("frules", lang.tr("📁 Настроить автопресеты папок", "📁 Folder Preset Rules").to_string()),
                        ("tasks", lang.tr("📋 Фоновые задачи и журнал", "📋 Background Tasks & Log").to_string()),
                        ("theme", lang.tr("☀/🌙 Переключить тему", "☀/🌙 Toggle Light/Dark Theme").to_string()),
                        ("lang", lang.tr("🌐 Сменить язык RU / EN", "🌐 Switch Language RU / EN").to_string()),
                    ];
                    for p in &self.user_presets {
                        commands.push(("preset", format!("⭐ {}: {}", lang.tr("Пресет", "Preset"), p.title)));
                    }

                    let q_low = self.cmd_palette_query.trim().to_ascii_lowercase();
                    let filtered: Vec<(String, String)> = commands
                        .into_iter()
                        .filter(|(_, label)| q_low.is_empty() || label.to_ascii_lowercase().contains(&q_low))
                        .map(|(id, label)| {
                            let full_id = if id == "preset" {
                                format!("preset:{}", label.split(": ").nth(1).unwrap_or(""))
                            } else {
                                id.to_string()
                            };
                            (full_id, label)
                        })
                        .collect();

                    if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        if let Some((first_id, _)) = filtered.first() {
                            exec_cmd = Some(first_id.clone());
                        }
                    }

                    ui.separator();
                    egui::ScrollArea::vertical()
                        .id_salt("cmd_pal_scroll")
                        .max_height(260.0)
                        .show(ui, |ui| {
                            for (cid, label) in &filtered {
                                if ui.selectable_label(false, label).clicked() {
                                    exec_cmd = Some(cid.clone());
                                }
                            }
                        });
                });

            if let Some(cid) = exec_cmd {
                self.cmd_palette_open = false;
                if let Some(pname) = cid.strip_prefix("preset:") {
                    if let Some(p) = self.user_presets.iter().find(|x| x.title == pname).cloned() {
                        self.apply_full_preset(&p);
                        needs_recalc = true;
                    }
                } else {
                    match cid.as_str() {
                        "dual" => self.toggle_dual_pane(ctx),
                        "quick_view" => {
                            if !self.dual_pane {
                                self.toggle_dual_pane(ctx);
                            }
                            self.quick_view = !self.quick_view;
                        }
                        "img_conv" => self.img_conv_modal_open = true,
                        "split" => self.split_modal_open = true,
                        "ext_edit" => self.start_external_editor_for_active(),
                        "watch" => {
                            if self.watch_dir.is_none() {
                                self.watch_dir = self.active().current_dir.clone();
                            }
                            self.watch_modal_open = true;
                        }
                        "hotkeys" => self.hotkeys_modal_open = true,
                        "apply" => trigger_apply = true,
                        "undo" => trigger_undo = true,
                        "lister" => {
                            if let Some(p) = self.selected_path.clone().filter(|p| p.is_file()) {
                                self.open_lister_on(p);
                            }
                        }
                        "diff" => self.open_diff_lister(),
                        "compare" => {
                            if !self.dual_pane {
                                self.toggle_dual_pane(ctx);
                            }
                            self.compare_active = !self.compare_active;
                            self.refresh_comparison();
                        }
                        "sync" => self.open_sync_modal(),
                        "sizes" => self.start_folder_sizes_for_active_pane(ctx),
                        "hashes" => self.start_hash_calc_for_active(ctx),
                        "dups" => self.show_duplicates_modal = true,
                        "search" => self.search_modal_open = true,
                        "mask" => self.mask_modal_open = true,
                        "invert" => self.invert_selection_in_active_pane(),
                        "same_ext" => self.select_same_ext_in_active_pane(),
                        "dates" => self.time_modal_open = true,
                        "zip_pack" => self.zip_pack_modal_open = true,
                        "term" => {
                            if let Some(dir) = &self.active().current_dir {
                                let _ = file_ops::open_terminal_in(dir);
                            }
                        }
                        "csv" => self.export_table_dialog(true),
                        "frules" => self.folder_rules_modal = true,
                        "tasks" => self.tasks_drawer_open = true,
                        "theme" => {
                            self.dark_mode = !self.dark_mode;
                            apply_theme_and_style(ctx, self.dark_mode);
                            settings_dirty = true;
                        }
                        "lang" => {
                            self.lang = if self.lang == Lang::Ru { Lang::En } else { Lang::Ru };
                            settings_dirty = true;
                            needs_recalc = true;
                        }
                        _ => {}
                    }
                }
            } else if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.cmd_palette_open = false;
            }
        }

        // --- МОДАЛЬНОЕ ОКНО: ПОИСК ФАЙЛОВ (Alt+F7) ---
        if self.search_modal_open {
            let mut open = true;
            let mut start_search = false;
            let mut feed_to_pane = false;
            let mut cancel_search = false;
            let active_root = self.active().current_dir.clone();

            egui::Window::new(lang.tr("🔍 Поиск файлов (Alt+F7)", "🔍 Search Files (Alt+F7)"))
                .collapsible(false)
                .resizable(true)
                .default_width(600.0)
                .default_height(430.0)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    if let Some(root) = &active_root {
                        ui.weak(format!("{}: {}", lang.tr("Где искать", "Search in"), root.display()));
                    } else {
                        ui.colored_label(
                            egui::Color32::from_rgb(235, 90, 75),
                            lang.tr("Сначала откройте папку в активной панели.", "Open a folder in the active pane first."),
                        );
                    }

                    egui::Grid::new("search_files_grid").num_columns(2).show(ui, |ui| {
                        ui.label(lang.tr("Маска имени:", "Name mask:"));
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut self.search_name_pat).desired_width(240.0));
                            ui.checkbox(&mut self.search_use_regex, "Regex");
                        });
                        ui.end_row();

                        ui.label(lang.tr("Содержит текст:", "Contains text:"));
                        ui.add(egui::TextEdit::singleline(&mut self.search_content_pat).desired_width(300.0));
                        ui.end_row();

                        ui.label(lang.tr("Размер (КБ):", "Size (KB):"));
                        ui.horizontal(|ui| {
                            ui.label(lang.tr("от", "min"));
                            ui.add(egui::TextEdit::singleline(&mut self.search_min_kb).desired_width(70.0));
                            ui.label(lang.tr("до", "max"));
                            ui.add(egui::TextEdit::singleline(&mut self.search_max_kb).desired_width(70.0));
                        });
                        ui.end_row();
                    });

                    ui.horizontal(|ui| {
                        if self.search_job.is_none() {
                            if ui
                                .add_enabled(
                                    active_root.is_some(),
                                    egui::Button::new(lang.tr("🔍 Начать поиск", "🔍 Start Search")),
                                )
                                .clicked()
                            {
                                start_search = true;
                            }
                        } else if ui.button(lang.tr("✖ Стоп", "✖ Stop")).clicked() {
                            cancel_search = true;
                        }

                        if !self.search_results.is_empty() {
                            let feed_btn = egui::Button::new(
                                egui::RichText::new(lang.tr("📋 На панель (Feed to List)", "📋 Feed to Pane"))
                                    .color(egui::Color32::WHITE)
                                    .strong(),
                            )
                            .fill(egui::Color32::from_rgb(16, 148, 92));
                            if ui.add(feed_btn).clicked() {
                                feed_to_pane = true;
                            }
                        }
                    });

                    if let Some(job) = &self.search_job {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.weak(format!(
                                "{}: {}  •  {}: {} ({})",
                                lang.tr("Проверено", "Scanned"),
                                job.scanned,
                                lang.tr("Найдено", "Found"),
                                job.found,
                                job.current
                            ));
                        });
                    }

                    ui.separator();
                    ui.strong(match lang {
                        Lang::Ru => format!("Найдено объектов: {}", self.search_results.len()),
                        Lang::En => format!("Results: {}", self.search_results.len()),
                    });

                    egui::ScrollArea::vertical()
                        .id_salt("search_results_scroll")
                        .max_height(210.0)
                        .show(ui, |ui| {
                            for e in self.search_results.iter().take(200) {
                                let icon = if e.is_dir { "📁" } else { "📄" };
                                ui.horizontal(|ui| {
                                    ui.label(format!("{} {}", icon, e.name));
                                    ui.weak(format!("({})", e.rel_parent));
                                });
                            }
                        });
                });

            if cancel_search {
                if let Some(job) = &self.search_job {
                    job.cancel.store(true, Ordering::Relaxed);
                }
            }
            if start_search {
                if let Some(root_dir) = active_root {
                    let q = SearchQuery {
                        root_dir,
                        name_pattern: self.search_name_pat.clone(),
                        use_regex: self.search_use_regex,
                        content_query: self.search_content_pat.clone(),
                        min_size_kb: self.search_min_kb.trim().parse::<u64>().ok(),
                        max_size_kb: self.search_max_kb.trim().parse::<u64>().ok(),
                        hide_system_hidden: self.hide_system_hidden,
                        use_external_mediainfo: self.use_external_mediainfo,
                    };
                    self.search_results.clear();
                    self.search_job = Some(search_ops::start_search_job(q, ctx.clone()));
                }
            }
            if feed_to_pane {
                let res = self.search_results.clone();
                self.load_search_results_to_pane(res);
                self.search_modal_open = false;
            } else if !open {
                self.search_modal_open = false;
            }
        }

        // --- МОДАЛЬНОЕ ОКНО: КОПИРОВАНИЕ / ПЕРЕМЕЩЕНИЕ (F5 / F6) ---
        if let Some(mut modal) = self.transfer_modal.take() {
            let mut open = true;
            let mut start_now = false;
            let mut close_now = false;

            let title = if modal.mode == TransferMode::Copy {
                lang.tr("📋 Копировать в противоположную панель (F5)", "📋 Copy to Opposite Pane (F5)")
            } else {
                lang.tr("📦 Переместить в противоположную панель (F6)", "📦 Move to Opposite Pane (F6)")
            };
            let dst_dir = self.panes[self.opposite_idx()]
                .current_dir
                .clone()
                .unwrap_or_default();

            egui::Window::new(title)
                .collapsible(false)
                .resizable(false)
                .default_width(470.0)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label(match lang {
                        Lang::Ru => format!("Выбрано объектов: {} шт.", checked_count),
                        Lang::En => format!("Selected items: {}", checked_count),
                    });
                    ui.weak(format!(
                        "{}: {}",
                        lang.tr("Папка назначения", "Destination"),
                        dst_dir.display()
                    ));
                    ui.add_space(6.0);

                    ui.checkbox(
                        &mut modal.apply_rename_rules,
                        lang.tr(
                            "✨ Применить правила переименования ReStem (теги, чистка, раскладка)",
                            "✨ Apply ReStem rename rules (tags, sanitize, organize)",
                        ),
                    );

                    ui.add_space(4.0);
                    ui.label(lang.tr("При совпадении имён:", "If target already exists:"));
                    ui.horizontal_wrapped(|ui| {
                        ui.radio_value(
                            &mut modal.conflict_policy,
                            ConflictPolicy::AutoSuffix,
                            lang.tr("Автосуффикс (_1, _2)", "Auto-suffix (_1, _2)"),
                        );
                        ui.radio_value(
                            &mut modal.conflict_policy,
                            ConflictPolicy::Skip,
                            lang.tr("Пропустить", "Skip"),
                        );
                        ui.radio_value(
                            &mut modal.conflict_policy,
                            ConflictPolicy::Overwrite,
                            lang.tr("Перезаписать", "Overwrite"),
                        );
                    });

                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        let ok_lbl = if modal.mode == TransferMode::Copy {
                            lang.tr("✔ Копировать", "✔ Copy")
                        } else {
                            lang.tr("✔ Переместить", "✔ Move")
                        };
                        let ok_btn = egui::Button::new(
                            egui::RichText::new(ok_lbl).color(egui::Color32::WHITE).strong(),
                        )
                        .fill(egui::Color32::from_rgb(16, 148, 92));
                        if ui.add(ok_btn).clicked() {
                            start_now = true;
                        }
                        if ui.button(lang.tr("Отмена", "Cancel")).clicked() {
                            close_now = true;
                        }
                    });
                });

            if start_now {
                let items = file_ops::build_transfer_items(
                    &self.active().preview_rows,
                    &dst_dir,
                    modal.apply_rename_rules,
                    self.organize_enabled,
                );
                if !items.is_empty() {
                    self.transfer_job = Some(file_ops::start_transfer_job(
                        items,
                        modal.mode,
                        modal.conflict_policy,
                        ctx.clone(),
                    ));
                }
            } else if open && !close_now {
                self.transfer_modal = Some(modal);
            }
        }

        // --- МОДАЛЬНОЕ ОКНО: НОВАЯ ПАПКА (F7) ---
        if self.mkdir_modal_open {
            let mut open = true;
            let mut create_now = false;
            let mut cancel_now = false;

            egui::Window::new(lang.tr("📁 Создать папку (F7)", "📁 New Folder (F7)"))
                .collapsible(false)
                .resizable(false)
                .default_width(360.0)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label(lang.tr("Имя новой папки:", "New folder name:"));
                    let ed = ui.add(
                        egui::TextEdit::singleline(&mut self.mkdir_name)
                            .desired_width(f32::INFINITY),
                    );
                    if ed.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        create_now = true;
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button(lang.tr("✔ Создать", "✔ Create")).clicked() {
                            create_now = true;
                        }
                        if ui.button(lang.tr("Отмена", "Cancel")).clicked() {
                            cancel_now = true;
                        }
                    });
                });

            if create_now {
                let clean = self.mkdir_name.trim().to_string();
                if !clean.is_empty() {
                    if let Some(base) = self.active().current_dir.clone() {
                        let new_dir = base.join(&clean);
                        match fs::create_dir_all(&new_dir) {
                            Ok(()) => {
                                let pane_idx = self.active_pane;
                                self.reload_pane(pane_idx, ctx);
                                self.status_msg = match lang {
                                    Lang::Ru => format!("Создана папка: {}", clean),
                                    Lang::En => format!("Created folder: {}", clean),
                                };
                            }
                            Err(e) => {
                                self.status_msg = format!("Error: {}", e);
                            }
                        }
                    }
                }
                self.mkdir_modal_open = false;
            } else if cancel_now || !open {
                self.mkdir_modal_open = false;
            }
        }

        // --- МОДАЛЬНОЕ ОКНО: ШПАРГАЛКА REGEX ---
        if self.show_regex_help_modal {
            let mut open = true;
            egui::Window::new(lang.tr("🧩 Шпаргалка по Regex", "🧩 Regex Cheat Sheet"))
                .collapsible(false)
                .resizable(false)
                .default_width(420.0)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label(lang.tr(
                        "Нажмите на шаблон, чтобы сразу подставить его в «Поиск и замену»:",
                        "Click a template to insert it directly into Find & Replace:",
                    ));
                    ui.add_space(6.0);

                    let templates = [
                        (
                            lang.tr(
                                "Убрать номер копии в скобках: « (1)», « (2)»",
                                "Remove copy numbers: ' (1)', ' (2)'",
                            ),
                            r"\s*\(\d+\)",
                            "",
                        ),
                        (
                            lang.tr(
                                "Убрать текст в квадратных скобках [тег]",
                                "Remove bracketed tags [tag]",
                            ),
                            r"\s*\[[^\]]*\]",
                            "",
                        ),
                        (
                            lang.tr(
                                "Переставить дату ДД.ММ.ГГГГ → ГГГГ-ММ-ДД",
                                "Swap date DD.MM.YYYY → YYYY-MM-DD",
                            ),
                            r"(\d{2})\.(\d{2})\.(\d{4})",
                            "$3-$2-$1",
                        ),
                        (
                            lang.tr("Удалить все цифры из имени", "Remove all digits from name"),
                            r"\d+",
                            "",
                        ),
                        (
                            lang.tr("Оставить только цифры", "Keep digits only"),
                            r"[^\d]+",
                            "",
                        ),
                        (
                            lang.tr(
                                "Поменять местами 2 слова через дефис (А-Б → Б-А)",
                                "Swap two hyphenated words (A-B → B-A)",
                            ),
                            r"^([^-]+)-(.+)$",
                            "$2-$1",
                        ),
                    ];

                    for (title, f_pat, r_pat) in templates {
                        if ui.button(format!("🔹 {}", title)).clicked() {
                            self.find_str = f_pat.to_string();
                            self.replace_str = r_pat.to_string();
                            self.use_regex = true;
                            needs_recalc = true;
                            self.show_regex_help_modal = false;
                        }
                    }

                    ui.separator();
                    ui.weak(lang.tr(
                        "Обозначения: \\d — цифра, \\s — пробел, .+ — любые символы, $1 / $2 — найденные группы в скобках.",
                        "Tokens: \\d = digit, \\s = space, .+ = any chars, $1 / $2 = capture groups in parentheses.",
                    ));
                });
            if !open {
                self.show_regex_help_modal = false;
            }
        }

        // --- МОДАЛЬНОЕ ОКНО: ПЕРЕИМЕНОВАНИЕ ПО СПИСКУ ---
        if self.show_list_rename_modal {
            let mut open = true;
            egui::Window::new(lang.tr("📋 Переименование по списку", "📋 Rename from List"))
                .collapsible(false)
                .resizable(true)
                .default_width(450.0)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    needs_recalc |= ui
                        .checkbox(
                            &mut self.use_custom_list,
                            lang.tr(
                                "Включить переименование по списку (1 строка = 1 файл)",
                                "Enable list renaming (1 line = 1 file)",
                            ),
                        )
                        .changed();

                    ui.horizontal(|ui| {
                        if ui
                            .button(lang.tr("📂 Загрузить из .txt / .csv", "📂 Load from .txt / .csv"))
                            .clicked()
                        {
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("Text / CSV", &["txt", "csv"])
                                .pick_file()
                            {
                                if let Ok(txt) = fs::read_to_string(path) {
                                    self.custom_list_raw = txt;
                                    self.use_custom_list = true;
                                    needs_recalc = true;
                                }
                            }
                        }
                        if ui.button(lang.tr("🧹 Очистить список", "🧹 Clear list")).clicked() {
                            self.custom_list_raw.clear();
                            needs_recalc = true;
                        }
                    });

                    ui.label(lang.tr(
                        "Вставьте список новых имён (по одному на строку):",
                        "Paste new filenames (one per line):",
                    ));
                    if ui
                        .add(
                            egui::TextEdit::multiline(&mut self.custom_list_raw)
                                .desired_rows(10)
                                .desired_width(f32::INFINITY),
                        )
                        .changed()
                    {
                        needs_recalc = true;
                    }
                });
            if !open {
                self.show_list_rename_modal = false;
            }
        }

        // --- МОДАЛЬНОЕ ОКНО: ПОИСК ДУБЛИКАТОВ И ПОХОЖИХ ФОТО ---
        if self.show_duplicates_modal {
            let mut open = true;
            let mut trash_dups_now = false;
            let mut trash_sim_now = false;
            let mut trigger_sim_scan = false;

            egui::Window::new(lang.tr("🧬 Дубликаты и похожие фото", "🧬 Duplicates & Similar Photos"))
                .collapsible(false)
                .resizable(true)
                .default_width(620.0)
                .default_height(460.0)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.selectable_value(
                            &mut self.dup_tab,
                            0,
                            lang.tr("🧬 Точные копии (SHA-256)", "🧬 Exact Copies (SHA-256)"),
                        );
                        ui.selectable_value(
                            &mut self.dup_tab,
                            1,
                            lang.tr("🖼 Похожие фото (dHash)", "🖼 Similar Photos (dHash)"),
                        );
                    });
                    ui.separator();

                    if self.dup_tab == 0 {
                        ui.horizontal_wrapped(|ui| {
                            if !self.dup_scanning {
                                if ui
                                    .add_enabled(
                                        !self.active().all_entries.is_empty(),
                                        egui::Button::new(lang.tr(
                                            "🔍 Сканировать дубликаты (Размер + SHA-256)",
                                            "🔍 Scan for Duplicates (Size + SHA-256)",
                                        )),
                                    )
                                    .clicked()
                                {
                                    trigger_dup_scan = true;
                                }
                            } else if ui.button(lang.tr("✖ Отмена", "✖ Cancel")).clicked() {
                                if let Some(c) = &self.dup_cancel {
                                    c.store(true, Ordering::Relaxed);
                                }
                            }

                            if !self.dup_groups.is_empty() {
                                if ui
                                    .button(lang.tr(
                                        "☑ Отметить копии (оставить по 1)",
                                        "☑ Select copies (keep 1st)",
                                    ))
                                    .clicked()
                                {
                                    self.dup_checked.clear();
                                    for g in &self.dup_groups {
                                        for p in g.paths.iter().skip(1) {
                                            self.dup_checked.insert(p.clone());
                                        }
                                    }
                                }
                                if ui.button(lang.tr("🧹 Снять отметки", "🧹 Clear selection")).clicked()
                                {
                                    self.dup_checked.clear();
                                }
                            }
                        });

                        if self.dup_scanning {
                            let (done, total) = self.dup_progress;
                            let frac = if total > 0 { done as f32 / total as f32 } else { 0.0 };
                            ui.add(
                                egui::ProgressBar::new(frac).text(format!(
                                    "{} {}/{}",
                                    lang.tr("Проверка файлов:", "Checking files:"),
                                    done,
                                    total
                                )),
                            );
                        }

                        ui.separator();

                        if self.dup_groups.is_empty() && !self.dup_scanning {
                            ui.weak(lang.tr(
                                "Дубликаты не найдены или сканирование ещё не запускалось.",
                                "No duplicates found yet, or scan has not been run.",
                            ));
                        } else if !self.dup_groups.is_empty() {
                            let total_waste: u64 = self
                                .dup_groups
                                .iter()
                                .map(|g| g.file_size.saturating_mul((g.paths.len() - 1) as u64))
                                .sum();
                            ui.strong(match lang {
                                Lang::Ru => format!(
                                    "Найдено групп: {}  •  Лишний объём: {}",
                                    self.dup_groups.len(),
                                    Self::format_size(total_waste, false)
                                ),
                                Lang::En => format!(
                                    "Duplicate groups: {}  •  Wasted space: {}",
                                    self.dup_groups.len(),
                                    Self::format_size(total_waste, false)
                                ),
                            });

                            let active_root = self.active().current_dir.clone();
                            egui::ScrollArea::vertical()
                                .id_salt("dup_groups_scroll")
                                .max_height(260.0)
                                .show(ui, |ui| {
                                    for (idx, g) in self.dup_groups.iter().enumerate() {
                                        card_frame(is_dark).show(ui, |ui| {
                                            ui.set_min_width(ui.available_width());
                                            ui.strong(format!(
                                                "#{} • {} • {} {} • SHA256:{}",
                                                idx + 1,
                                                Self::format_size(g.file_size, false),
                                                g.paths.len(),
                                                lang.tr("файла(ов)", "files"),
                                                &g.sha256[..8.min(g.sha256.len())]
                                            ));
                                            for p in &g.paths {
                                                let mut is_chk = self.dup_checked.contains(p);
                                                let disp = if let Some(root) = &active_root {
                                                    p.strip_prefix(root)
                                                        .map(|rp| rp.display().to_string())
                                                        .unwrap_or_else(|_| p.display().to_string())
                                                } else {
                                                    p.display().to_string()
                                                };
                                                if ui.checkbox(&mut is_chk, disp).changed() {
                                                    if is_chk {
                                                        self.dup_checked.insert(p.clone());
                                                    } else {
                                                        self.dup_checked.remove(p);
                                                    }
                                                }
                                            }
                                        });
                                        ui.add_space(4.0);
                                    }
                                });

                            ui.add_space(6.0);
                            let del_cnt = self.dup_checked.len();
                            let del_lbl = match lang {
                                Lang::Ru => format!("🗑 В корзину выбранные копии ({})", del_cnt),
                                Lang::En => format!("🗑 Move selected copies to Trash ({})", del_cnt),
                            };
                            let btn = egui::Button::new(
                                egui::RichText::new(del_lbl).color(egui::Color32::WHITE),
                            )
                            .fill(if del_cnt > 0 {
                                egui::Color32::from_rgb(205, 55, 55)
                            } else {
                                egui::Color32::from_gray(95)
                            });
                            if ui.add_enabled(del_cnt > 0, btn).clicked() {
                                trash_dups_now = true;
                            }
                        }
                    } else {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(lang.tr("Порог схожести (%):", "Similarity threshold (%):"));
                            ui.add(egui::Slider::new(&mut self.sim_threshold, 70..=99));
                            if !self.sim_scanning {
                                if ui
                                    .add_enabled(
                                        !self.active().all_entries.is_empty(),
                                        egui::Button::new(lang.tr(
                                            "🔍 Найти похожие фото",
                                            "🔍 Find Similar Photos",
                                        )),
                                    )
                                    .clicked()
                                {
                                    trigger_sim_scan = true;
                                }
                            } else if ui.button(lang.tr("✖ Отмена", "✖ Cancel")).clicked() {
                                if let Some(job) = &self.sim_job {
                                    job.cancel.store(true, Ordering::Relaxed);
                                }
                            }
                            if !self.sim_groups.is_empty() {
                                if ui
                                    .button(lang.tr(
                                        "☑ Отметить дубли (оставить по 1)",
                                        "☑ Select copies (keep 1st)",
                                    ))
                                    .clicked()
                                {
                                    self.sim_checked.clear();
                                    for g in &self.sim_groups {
                                        for p in g.paths.iter().skip(1) {
                                            self.sim_checked.insert(p.clone());
                                        }
                                    }
                                }
                                if ui.button(lang.tr("🧹 Снять отметки", "🧹 Clear selection")).clicked()
                                {
                                    self.sim_checked.clear();
                                }
                            }
                        });

                        if self.sim_scanning {
                            let (done, total) = self.sim_progress;
                            let frac = if total > 0 { done as f32 / total as f32 } else { 0.0 };
                            ui.add(
                                egui::ProgressBar::new(frac).text(format!(
                                    "{} {}/{}",
                                    lang.tr("Анализ изображений (dHash):", "Hashing images (dHash):"),
                                    done,
                                    total
                                )),
                            );
                        }

                        ui.separator();

                        if self.sim_groups.is_empty() && !self.sim_scanning {
                            ui.weak(lang.tr(
                                "Нажмите «Найти похожие фото» (работает на JPG/PNG/WebP/BMP даже разного размера).",
                                "Click 'Find Similar Photos' (detects resized/recompressed JPG/PNG/WebP/BMP pairs).",
                            ));
                        } else if !self.sim_groups.is_empty() {
                            ui.strong(match lang {
                                Lang::Ru => format!("Найдено групп похожих фото: {}", self.sim_groups.len()),
                                Lang::En => format!("Similar photo groups: {}", self.sim_groups.len()),
                            });
                            let active_root = self.active().current_dir.clone();
                            egui::ScrollArea::vertical()
                                .id_salt("sim_groups_scroll")
                                .max_height(250.0)
                                .show(ui, |ui| {
                                    for (idx, g) in self.sim_groups.iter().enumerate() {
                                        card_frame(is_dark).show(ui, |ui| {
                                            ui.set_min_width(ui.available_width());
                                            ui.strong(format!(
                                                "#{} • ~{}% {} • {} {}",
                                                idx + 1,
                                                g.min_similarity_pct,
                                                lang.tr("схожесть", "similarity"),
                                                g.paths.len(),
                                                lang.tr("фото", "photos")
                                            ));
                                            for p in &g.paths {
                                                let mut is_chk = self.sim_checked.contains(p);
                                                let disp = if let Some(root) = &active_root {
                                                    p.strip_prefix(root)
                                                        .map(|rp| rp.display().to_string())
                                                        .unwrap_or_else(|_| p.display().to_string())
                                                } else {
                                                    p.display().to_string()
                                                };
                                                if ui.checkbox(&mut is_chk, disp).changed() {
                                                    if is_chk {
                                                        self.sim_checked.insert(p.clone());
                                                    } else {
                                                        self.sim_checked.remove(p);
                                                    }
                                                }
                                            }
                                        });
                                        ui.add_space(4.0);
                                    }
                                });

                            ui.add_space(6.0);
                            let del_cnt = self.sim_checked.len();
                            let del_lbl = match lang {
                                Lang::Ru => format!("🗑 В корзину выбранные ({})", del_cnt),
                                Lang::En => format!("🗑 Move selected to Trash ({})", del_cnt),
                            };
                            let btn = egui::Button::new(
                                egui::RichText::new(del_lbl).color(egui::Color32::WHITE),
                            )
                            .fill(if del_cnt > 0 {
                                egui::Color32::from_rgb(205, 55, 55)
                            } else {
                                egui::Color32::from_gray(95)
                            });
                            if ui.add_enabled(del_cnt > 0, btn).clicked() {
                                trash_sim_now = true;
                            }
                        }
                    }
                });

            if trigger_sim_scan {
                self.start_sim_photo_scan(ctx);
            }
            if trash_dups_now {
                let targets: Vec<PathBuf> = self.dup_checked.iter().cloned().collect();
                for p in &targets {
                    self.dup_checked.remove(p);
                    for g in &mut self.dup_groups {
                        g.paths.retain(|gp| gp != p);
                    }
                }
                self.dup_groups.retain(|g| g.paths.len() >= 2);
                self.delete_paths_to_trash(targets, ctx);
            }
            if trash_sim_now {
                let targets: Vec<PathBuf> = self.sim_checked.iter().cloned().collect();
                for p in &targets {
                    self.sim_checked.remove(p);
                    for g in &mut self.sim_groups {
                        g.paths.retain(|gp| gp != p);
                    }
                }
                self.sim_groups.retain(|g| g.paths.len() >= 2);
                self.delete_paths_to_trash(targets, ctx);
            }
            if !open {
                self.show_duplicates_modal = false;
            }
        }

        // --- МОДАЛЬНОЕ ОКНО: КОНВЕРТЕР ФОТО И РЕСАЙЗ ---
        if self.img_conv_modal_open {
            let mut open = true;
            let mut start_conv = false;
            let img_files: Vec<PathBuf> = self
                .active()
                .preview_rows
                .iter()
                .filter(|r| {
                    if !r.included || r.is_dir {
                        return false;
                    }
                    let low = r.old_name.to_ascii_lowercase();
                    low.ends_with(".jpg")
                        || low.ends_with(".jpeg")
                        || low.ends_with(".png")
                        || low.ends_with(".webp")
                        || low.ends_with(".bmp")
                })
                .map(|r| r.old_path.clone())
                .collect();

            egui::Window::new(lang.tr("🖼 Конвертер фото и ресайз", "🖼 Batch Image Converter & Resize"))
                .collapsible(false)
                .resizable(false)
                .default_width(460.0)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label(match lang {
                        Lang::Ru => format!("Выбрано изображений для обработки: {}", img_files.len()),
                        Lang::En => format!("Selected images to convert: {}", img_files.len()),
                    });
                    egui::Grid::new("img_conv_grid").num_columns(2).show(ui, |ui| {
                        ui.label(lang.tr("Формат вывода:", "Output format:"));
                        ui.horizontal(|ui| {
                            ui.radio_value(&mut self.img_conv_opts.format, ImgConvertFormat::Keep, lang.tr("Исходный", "Keep"));
                            ui.radio_value(&mut self.img_conv_opts.format, ImgConvertFormat::Jpg, "JPG");
                            ui.radio_value(&mut self.img_conv_opts.format, ImgConvertFormat::Png, "PNG");
                            ui.radio_value(&mut self.img_conv_opts.format, ImgConvertFormat::Webp, "WebP");
                            ui.radio_value(&mut self.img_conv_opts.format, ImgConvertFormat::Bmp, "BMP");
                        });
                        ui.end_row();

                        ui.label(lang.tr("Макс. размер (px):", "Max dimension (px):"));
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut self.img_conv_opts.max_dim).range(0..=16000));
                            for d in [0u32, 1280, 1920, 3840] {
                                let lbl = if d == 0 { lang.tr("Без ресайза", "Original") } else { match d { 1280 => "1280", 1920 => "1920", _ => "4K" } };
                                if ui.small_button(lbl).clicked() {
                                    self.img_conv_opts.max_dim = d;
                                }
                            }
                        });
                        ui.end_row();

                        ui.label(lang.tr("Качество JPEG:", "JPEG Quality:"));
                        ui.add(egui::Slider::new(&mut self.img_conv_opts.jpeg_quality, 30..=100));
                        ui.end_row();

                        ui.label(lang.tr("Подпапка вывода:", "Output subfolder:"));
                        ui.text_edit_singleline(&mut self.img_conv_opts.out_subfolder);
                        ui.end_row();
                    });
                    ui.checkbox(
                        &mut self.img_conv_opts.auto_orient,
                        lang.tr(
                            "↻ Автоповорот по EXIF Orientation и очистка тега поворота",
                            "↻ Auto-orient pixels by EXIF Orientation",
                        ),
                    );
                    if let Some(job) = &self.img_conv_job {
                        let frac = if job.total > 0 { job.done as f32 / job.total as f32 } else { 0.0 };
                        ui.add(egui::ProgressBar::new(frac).text(format!("{}/{} ({})", job.done, job.total, job.current)));
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                !img_files.is_empty() && self.img_conv_job.is_none(),
                                egui::Button::new(lang.tr("▶ Запустить конвертацию", "▶ Start Conversion")),
                            )
                            .clicked()
                        {
                            start_conv = true;
                        }
                        if ui.button(lang.tr("Закрыть", "Close")).clicked() {
                            self.img_conv_modal_open = false;
                        }
                    });
                });

            if start_conv {
                self.img_conv_job = Some(image_ops::start_img_convert_job(
                    img_files,
                    self.img_conv_opts.clone(),
                    ctx.clone(),
                ));
            } else if !open {
                self.img_conv_modal_open = false;
            }
        }

        // --- МОДАЛЬНОЕ ОКНО: РАЗБИЕНИЕ / СКЛЕЙКА БОЛЬШИХ ФАЙЛОВ ---
        if self.split_modal_open {
            let mut open = true;
            let mut run_split = false;
            let mut run_combine = false;

            if self.split_target.is_none() {
                self.split_target = self
                    .selected_path
                    .clone()
                    .filter(|p| p.is_file())
                    .or_else(|| {
                        self.active()
                            .preview_rows
                            .iter()
                            .find(|r| r.included && !r.is_dir)
                            .map(|r| r.old_path.clone())
                    });
            }
            let out_dir = self
                .panes[self.opposite_idx()]
                .current_dir
                .clone()
                .filter(|_| self.dual_pane)
                .or_else(|| self.active().current_dir.clone())
                .unwrap_or_default();

            egui::Window::new(lang.tr("✂ Разбить / Склеить файлы (.001 + .crc)", "✂ Split / Combine Files (.001 + .crc)"))
                .collapsible(false)
                .resizable(false)
                .default_width(480.0)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut self.split_mode_combine, false, lang.tr("✂ Разбить файл", "✂ Split File"));
                        ui.radio_value(&mut self.split_mode_combine, true, lang.tr("🧩 Склеить части (.001/.crc)", "🧩 Combine Parts (.001/.crc)"));
                    });
                    ui.separator();

                    let cur_lbl = self
                        .split_target
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| lang.tr("Файл не выбран", "No file selected").to_string());
                    ui.label(format!("{}: {}", lang.tr("Файл", "File"), cur_lbl));
                    if ui.button(lang.tr("📂 Выбрать файл...", "📂 Browse File...")).clicked() {
                        if let Some(p) = rfd::FileDialog::new().pick_file() {
                            self.split_target = Some(p);
                        }
                    }
                    ui.weak(format!("{}: {}", lang.tr("Папка назначения", "Output dir"), out_dir.display()));

                    if !self.split_mode_combine {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(lang.tr("Размер части (МБ):", "Part size (MB):"));
                            ui.add(egui::DragValue::new(&mut self.split_part_mb).range(1..=65536));
                            for mb in [10u64, 50, 100, 700, 4096] {
                                if ui.small_button(format!("{} MB", mb)).clicked() {
                                    self.split_part_mb = mb;
                                }
                            }
                        });
                    } else {
                        ui.weak(lang.tr(
                            "Выберите файл .001 или .crc — все части соберутся обратно с проверкой CRC32.",
                            "Select a .001 or .crc file — parts will be reassembled and verified by CRC32.",
                        ));
                    }

                    if let Some(job) = &self.split_job {
                        let frac = if job.total_bytes > 0 {
                            (job.done_bytes as f32 / job.total_bytes as f32).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        ui.add(egui::ProgressBar::new(frac).text(job.current.clone()));
                    }

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let has_target = self.split_target.as_ref().map(|p| p.is_file()).unwrap_or(false);
                        if !self.split_mode_combine {
                            if ui
                                .add_enabled(has_target && self.split_job.is_none(), egui::Button::new(lang.tr("✂ Разбить", "✂ Split")))
                                .clicked()
                            {
                                run_split = true;
                            }
                        } else if ui
                            .add_enabled(has_target && self.split_job.is_none(), egui::Button::new(lang.tr("🧩 Склеить + Проверить", "🧩 Combine + Verify")))
                            .clicked()
                        {
                            run_combine = true;
                        }
                        if ui.button(lang.tr("Закрыть", "Close")).clicked() {
                            self.split_modal_open = false;
                        }
                    });
                });

            if run_split {
                if let Some(src) = self.split_target.clone() {
                    let bytes = self.split_part_mb.max(1) * 1024 * 1024;
                    self.split_job = Some(split_ops::start_split_job(src, out_dir, bytes, ctx.clone()));
                }
            } else if run_combine {
                if let Some(part0) = self.split_target.clone() {
                    self.split_job = Some(split_ops::start_combine_job(part0, out_dir, ctx.clone()));
                }
            } else if !open {
                self.split_modal_open = false;
            }
        }

        // --- МОДАЛЬНОЕ ОКНО: ВНЕШНИЙ РЕДАКТОР ИМЁН ---
        if self.ext_edit_modal_open {
            let mut open = true;
            let mut reload_from_txt = false;
            let tmp_disp = self
                .ext_edit_tmp_path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default();

            egui::Window::new(lang.tr("✏ Внешний редактор имён", "✏ External Name Editor"))
                .collapsible(false)
                .resizable(false)
                .default_width(470.0)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label(lang.tr(
                        "Отредактируйте имена в открытом текстовом файле (1 строка = 1 объект) и нажмите «Загрузить обратно»:",
                        "Edit filenames in the opened text file (1 line = 1 item), save it, then click Reload:",
                    ));
                    ui.weak(tmp_disp);
                    ui.label(match lang {
                        Lang::Ru => format!("Ожидается строк: {}", self.ext_edit_paths.len()),
                        Lang::En => format!("Expected lines: {}", self.ext_edit_paths.len()),
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui
                            .button(lang.tr("📥 Загрузить отредактированные имена", "📥 Reload Edited Lines"))
                            .clicked()
                        {
                            reload_from_txt = true;
                        }
                        if ui.button(lang.tr("🔄 Открыть .txt снова", "🔄 Reopen .txt")).clicked() {
                            if let Some(p) = &self.ext_edit_tmp_path {
                                open_in_system(p);
                            }
                        }
                        if ui.button(lang.tr("Закрыть", "Close")).clicked() {
                            self.ext_edit_modal_open = false;
                        }
                    });
                });

            if reload_from_txt {
                if let Some(tmp_p) = &self.ext_edit_tmp_path {
                    if let Ok(raw) = fs::read_to_string(tmp_p) {
                        let new_lines: Vec<String> = raw
                            .lines()
                            .map(|l| l.trim().to_string())
                            .collect();
                        let ap = self.active_pane;
                        let count = new_lines.len().min(self.ext_edit_paths.len());
                        for i in 0..count {
                            if !new_lines[i].is_empty() {
                                self.panes[ap]
                                    .manual_overrides
                                    .insert(self.ext_edit_paths[i].clone(), new_lines[i].clone());
                            }
                        }
                        self.recalculate_pane(ap);
                        self.status_msg = match lang {
                            Lang::Ru => format!("Загружено имён из внешнего редактора: {}", count),
                            Lang::En => format!("Loaded names from external editor: {}", count),
                        };
                    }
                }
                self.ext_edit_modal_open = false;
            } else if !open {
                self.ext_edit_modal_open = false;
            }
        }

        // --- МОДАЛЬНОЕ ОКНО: МОНИТОРИНГ ПАПКИ (WATCH MODE) ---
        if self.watch_modal_open {
            let mut open = true;
            egui::Window::new(lang.tr("👁 Авто-мониторинг папки (Watch Mode)", "👁 Watch Folder Mode"))
                .collapsible(false)
                .resizable(false)
                .default_width(470.0)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.weak(lang.tr(
                        "Каждые 3 секунды проверяет выбранную папку и автоматически переименовывает новые файлы (>2 сек после записи).",
                        "Checks the target folder every 3 seconds and auto-renames newly arrived files (>2s after write).",
                    ));
                    ui.add_space(4.0);
                    let wdir_txt = self
                        .watch_dir
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| lang.tr("Папка не выбрана", "No folder chosen").to_string());
                    ui.label(format!("{}: {}", lang.tr("Папка", "Folder"), wdir_txt));
                    if ui.button(lang.tr("📂 Выбрать папку...", "📂 Choose Watch Folder...")).clicked() {
                        if let Some(d) = rfd::FileDialog::new().pick_folder() {
                            self.watch_dir = Some(d);
                        }
                    }

                    ui.horizontal(|ui| {
                        ui.label(lang.tr("Пресет:", "Preset:"));
                        let cur_p = if self.watch_preset.is_empty() {
                            lang.tr("(Текущие правила панели)", "(Active right-panel rules)").to_string()
                        } else {
                            self.watch_preset.clone()
                        };
                        egui::ComboBox::from_id_salt("watch_preset_cb")
                            .selected_text(cur_p)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.watch_preset,
                                    String::new(),
                                    lang.tr("(Текущие правила панели)", "(Active right-panel rules)"),
                                );
                                for p in &self.user_presets {
                                    ui.selectable_value(&mut self.watch_preset, p.title.clone(), p.title.as_str());
                                }
                            });
                    });

                    ui.add_space(6.0);
                    let watch_lbl = if self.watch_enabled {
                        lang.tr("▶ Мониторинг АКТИВЕН", "▶ Watch Mode ACTIVE")
                    } else {
                        lang.tr("⏸ Включить авто-мониторинг", "⏸ Enable Watch Mode")
                    };
                    ui.checkbox(
                        &mut self.watch_enabled,
                        egui::RichText::new(watch_lbl).strong(),
                    );
                    if ui.button(lang.tr("Закрыть", "Close")).clicked() {
                        self.watch_modal_open = false;
                    }
                });
            if !open {
                self.watch_modal_open = false;
            }
        }

        // --- МОДАЛЬНОЕ ОКНО: НАСТРОЙКА ГОРЯЧИХ КЛАВИШ ---
        if self.hotkeys_modal_open {
            let mut open = true;
            let mut save_hk = false;
            let keys = [
                "Q", "M", "P", "K", "D", "T", "W", "R", "O", "Z", "U",
                "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "2", "Enter",
            ];
            let row_editor = |ui: &mut egui::Ui, id: &str, title: &str, b: &mut HotkeyBinding| {
                ui.label(title);
                ui.horizontal(|ui| {
                    ui.checkbox(&mut b.ctrl, "Ctrl");
                    ui.checkbox(&mut b.alt, "Alt");
                    ui.checkbox(&mut b.shift, "Shift");
                    egui::ComboBox::from_id_salt(id)
                        .width(78.0)
                        .selected_text(b.key.as_str())
                        .show_ui(ui, |ui| {
                            for k in keys {
                                ui.selectable_value(&mut b.key, k.to_string(), k);
                            }
                        });
                });
                ui.end_row();
            };

            egui::Window::new(lang.tr("⌨ Горячие клавиши", "⌨ Customize Hotkeys"))
                .collapsible(false)
                .resizable(false)
                .default_width(500.0)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    egui::Grid::new("hotkeys_grid").num_columns(2).striped(true).show(ui, |ui| {
                        row_editor(ui, "hk_qv", lang.tr("Быстрый просмотр (Quick View)", "Quick View"), &mut self.hotkeys.quick_view);
                        row_editor(ui, "hk_dp", lang.tr("Двухпанельный режим", "Dual Pane Mode"), &mut self.hotkeys.dual_pane);
                        row_editor(ui, "hk_mk", lang.tr("Выделение по маске", "Select by Mask"), &mut self.hotkeys.mask);
                        row_editor(ui, "hk_sr", lang.tr("Поиск файлов", "Search Files"), &mut self.hotkeys.search);
                        row_editor(ui, "hk_cp", lang.tr("Палитра команд", "Command Palette"), &mut self.hotkeys.cmd_palette);
                        row_editor(ui, "hk_ls", lang.tr("Просмотр Lister", "View in Lister"), &mut self.hotkeys.lister);
                        row_editor(ui, "hk_df", lang.tr("Сравнение 2 файлов (Diff)", "Diff 2 Files"), &mut self.hotkeys.diff);
                        row_editor(ui, "hk_pk", lang.tr("Упаковать в архив", "Pack to Archive"), &mut self.hotkeys.pack);
                        row_editor(ui, "hk_up", lang.tr("Распаковать архив", "Unpack Archive"), &mut self.hotkeys.unpack);
                        row_editor(ui, "hk_ap", lang.tr("Применить переименование", "Apply Rename"), &mut self.hotkeys.apply);
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button(lang.tr("💾 Сохранить", "💾 Save")).clicked() {
                            save_hk = true;
                            self.hotkeys_modal_open = false;
                        }
                        if ui.button(lang.tr("↺ Сброс по умолчанию", "↺ Reset Defaults")).clicked() {
                            self.hotkeys = HotkeyConfig::default();
                            save_hk = true;
                        }
                        if ui.button(lang.tr("Закрыть", "Close")).clicked() {
                            self.hotkeys_modal_open = false;
                        }
                    });
                });

            if save_hk {
                self.save_session();
            }
            if !open {
                self.hotkeys_modal_open = false;
            }
        }

        // --- МОДАЛЬНОЕ ОКНО: ПОИСК ДУБЛИКАТОВ --- (legacy marker removed)
        if false {
            let mut open = true;
            let mut trash_dups_now = false;
            if false {
                let _ = &mut open;
                let _ = &mut trash_dups_now;
            }
        }

        // --- МОДАЛЬНОЕ ОКНО «О ПРОГРАММЕ» ---
        if self.show_about_modal {
            let mut open = true;
            let mut close_about = false;
            let mut reg_action: Option<bool> = None;

            egui::Window::new(lang.tr("ℹ О программе ReStem", "ℹ About ReStem"))
                .collapsible(false)
                .resizable(false)
                .default_width(460.0)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(48.0, 48.0), egui::Sense::hover());
                        ui.painter()
                            .rect_filled(rect, 10.0, egui::Color32::from_rgb(20, 30, 48));
                        ui.painter().text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "R",
                            egui::FontId::proportional(28.0),
                            egui::Color32::from_rgb(35, 205, 175),
                        );
                        ui.add_space(6.0);
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new("ReStem").strong().size(20.0));
                            ui.label(lang.tr(
                                "Пакетное переименование файлов и папок",
                                "Fast Bulk File & Folder Renamer",
                            ));
                            ui.colored_label(
                                egui::Color32::from_rgb(24, 150, 105),
                                format!(
                                    "{}: v{} • {}",
                                    lang.tr("Версия", "Version"),
                                    APP_VERSION,
                                    APP_LICENSE
                                ),
                            );
                        });
                    });

                    ui.add_space(8.0);
                    card_frame(is_dark).show(ui, |ui| {
                        ui.set_min_width(420.0);
                        ui.label(lang.tr(
                            "• Двухпанельный режим (Total Commander): вкладки, избранное (Ctrl+D), синхронизация, ZIP (Alt+F5/F9), поиск (Alt+F7)\n\
                             • Стрелки/Space/Insert/Backspace/ПКМ-меню + массовое изменение дат файлов\n\
                             • Рекурсивный асинхронный скан + раскладка в подпапки по шаблону\n\
                             • Фото EXIF: {exif_date}, {exif_time}, {camera}, {lens}, {iso}, {aperture}, {shutter}\n\
                             • Видео MediaInfo: {res}, {vcodec}, {acodec}, {ach}, {fps}, {duration}, {bitrate}, {hdr}, {media_date}\n\
                             • Аудио-теги: {artist}, {album}, {title}, {track}, {audio_year}, {genre} • Документы: {doc_title}, {doc_author}, {pages}\n\
                             • Хеши и ID: {crc32}, {sha256_8}, {rand4}, {uuid8}, {size}; парные (.srt/.xmp); дубликаты; JSON-пресеты и CLI",
                            "• Dual-Pane Mode (Total Commander): Tabs, Bookmarks (Ctrl+D), Folder Sync, ZIP (Alt+F5/F9), Search (Alt+F7)\n\
                             • Keyboard nav (Arrows/Space/Insert/Backspace/Context Menu) + Bulk File Timestamp Editor\n\
                             • Async recursive scan & template subfolder organization\n\
                             • Photo EXIF: {exif_date}, {exif_time}, {camera}, {lens}, {iso}, {aperture}, {shutter}\n\
                             • Video MediaInfo: {res}, {vcodec}, {acodec}, {ach}, {fps}, {duration}, {bitrate}, {hdr}, {media_date}\n\
                             • Audio tags: {artist}, {album}, {title}, {track}, {audio_year}, {genre} • Docs: {doc_title}, {doc_author}, {pages}\n\
                             • Hashes & IDs: {crc32}, {sha256_8}, {rand4}, {uuid8}, {size}; sidecar sync; duplicates; JSON presets & CLI",
                        ));

                        ui.separator();
                        ui.strong(lang.tr(
                            "Официальный репозиторий GitHub и обновления:",
                            "Official GitHub Repository & Updates:",
                        ));
                        ui.weak(GITHUB_REPO_URL);
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .button(lang.tr("🌐 Открыть GitHub", "🌐 Open GitHub Repo"))
                                .clicked()
                            {
                                open_url_in_browser(GITHUB_REPO_URL);
                            }
                            if ui
                                .button(lang.tr("🔄 Проверить обновления", "🔄 Check Updates"))
                                .clicked()
                            {
                                trigger_update_check_now = true;
                            }
                            if ui
                                .button(lang.tr("⬇ Страница Releases", "⬇ Releases Page"))
                                .clicked()
                            {
                                let rel_url = format!(
                                    "{}/releases/latest",
                                    GITHUB_REPO_URL.trim_end_matches('/')
                                );
                                open_url_in_browser(&rel_url);
                            }
                        });

                        if ui
                            .checkbox(
                                &mut self.check_updates,
                                lang.tr(
                                    "Проверять обновления при запуске программы",
                                    "Check for updates on startup",
                                ),
                            )
                            .changed()
                        {
                            settings_dirty = true;
                        }

                        match &self.update_state {
                            UpdateCheckState::Checking => {
                                ui.weak(lang.tr("Проверка обновлений...", "Checking for updates..."));
                            }
                            UpdateCheckState::UpToDate => {
                                ui.colored_label(
                                    egui::Color32::from_rgb(24, 150, 105),
                                    lang.tr("✔ Установлена актуальная версия.", "✔ You are up to date."),
                                );
                            }
                            UpdateCheckState::Available(info) => {
                                ui.horizontal_wrapped(|ui| {
                                    ui.colored_label(
                                        egui::Color32::from_rgb(35, 190, 115),
                                        format!(
                                            "{} v{}",
                                            lang.tr("Доступна новая версия:", "New version available:"),
                                            info.latest_version
                                        ),
                                    );
                                    if ui.small_button(lang.tr("Скачать", "Download")).clicked() {
                                        open_url_in_browser(&info.release_url);
                                    }
                                });
                            }
                            UpdateCheckState::Failed => {
                                ui.weak(lang.tr(
                                    "Не удалось проверить обновления.",
                                    "Failed to check for updates.",
                                ));
                            }
                            UpdateCheckState::Idle => {}
                        }

                        ui.separator();
                        ui.strong(lang.tr(
                            "Интеграция в контекстное меню Проводника Windows:",
                            "Windows Explorer Context Menu Integration:",
                        ));
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .button(lang.tr(
                                    "➕ Добавить «Открыть в ReStem»",
                                    "➕ Add 'Open in ReStem'",
                                ))
                                .clicked()
                            {
                                reg_action = Some(true);
                            }
                            if ui
                                .button(lang.tr("✖ Удалить из меню", "✖ Remove from menu"))
                                .clicked()
                            {
                                reg_action = Some(false);
                            }
                        });
                        ui.separator();
                        ui.weak(lang.tr(
                            "CLI: restem <ПАПКА> --preset <ИМЯ> [--dry-run | --apply]",
                            "CLI: restem <DIR> --preset <NAME> [--dry-run | --apply]",
                        ));
                        ui.horizontal_wrapped(|ui| {
                            ui.weak(lang.tr("Горячие клавиши:", "Shortcuts:"));
                            ui.label("Ctrl+2 • Tab • F5/F6/F7/F8 • Ctrl+O • Ctrl+Z • Ctrl+Enter");
                        });
                    });

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui
                            .button(lang.tr("📋 Скопировать версию", "📋 Copy version info"))
                            .clicked()
                        {
                            ctx.copy_text(format!(
                                "ReStem v{} ({}) — {}",
                                APP_VERSION, APP_LICENSE, GITHUB_REPO_URL
                            ));
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button(lang.tr("Закрыть", "Close")).clicked() {
                                close_about = true;
                            }
                        });
                    });
                });

            if let Some(install) = reg_action {
                self.register_explorer_context_menu(install);
            }
            if close_about || !open {
                self.show_about_modal = false;
            }
        }

        // --- МОДАЛЬНОЕ ОКНО ПОДТВЕРЖДЕНИЯ УДАЛЕНИЯ В КОРЗИНУ ---
        if self.confirm_trash_modal {
            let mut open = true;
            let mut confirm_now = false;
            let mut close_now = false;

            egui::Window::new(lang.tr("🗑 Удаление в Корзину", "🗑 Move to Recycle Bin"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.add_space(4.0);
                    let msg = match lang {
                        Lang::Ru => format!(
                            "Переместить отмеченные галочками объекты ({} шт.) в Корзину Windows?",
                            checked_count
                        ),
                        Lang::En => format!(
                            "Move checked items ({} total) to the Windows Recycle Bin?",
                            checked_count
                        ),
                    };
                    ui.label(msg);
                    ui.weak(lang.tr(
                        "Вы сможете восстановить их из стандартной Корзины Windows.",
                        "You can restore them anytime from the Windows Recycle Bin.",
                    ));
                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| {
                        let del_btn = egui::Button::new(
                            egui::RichText::new(lang.tr(
                                "🗑 Да, переместить в Корзину",
                                "🗑 Yes, Move to Recycle Bin",
                            ))
                            .color(egui::Color32::WHITE),
                        )
                        .fill(egui::Color32::from_rgb(205, 55, 55));

                        if ui.add(del_btn).clicked() {
                            confirm_now = true;
                        }
                        if ui.button(lang.tr("Отмена", "Cancel")).clicked() {
                            close_now = true;
                        }
                    });
                });

            if confirm_now {
                let targets: Vec<PathBuf> = self
                    .active()
                    .preview_rows
                    .iter()
                    .filter(|r| r.included)
                    .map(|r| r.old_path.clone())
                    .collect();
                self.confirm_trash_modal = false;
                self.delete_paths_to_trash(targets, ctx);
            } else if close_now || !open {
                self.confirm_trash_modal = false;
            }
        }

        // --- ВЕРХНЯЯ ПАНЕЛЬ ИНСТРУМЕНТОВ ---
        egui::TopBottomPanel::top("top_toolbar").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(rect, 6.0, egui::Color32::from_rgb(20, 30, 48));
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "R",
                    egui::FontId::proportional(17.0),
                    egui::Color32::from_rgb(35, 205, 175),
                );
                ui.strong(egui::RichText::new("ReStem").size(17.0));
                ui.weak(format!("v{}", APP_VERSION));

                if let UpdateCheckState::Available(info) = &self.update_state {
                    let upd_btn = egui::Button::new(
                        egui::RichText::new(format!("⬆ v{}", info.latest_version))
                            .color(egui::Color32::WHITE)
                            .strong(),
                    )
                    .fill(egui::Color32::from_rgb(16, 150, 92));
                    if ui
                        .add(upd_btn)
                        .on_hover_text(lang.tr(
                            "Доступна новая версия на GitHub — нажмите для скачивания",
                            "New release available on GitHub — click to download",
                        ))
                        .clicked()
                    {
                        open_url_in_browser(&info.release_url);
                    }
                }

                ui.separator();

                let dual_btn_lbl = lang.tr("◫ 2 панели", "◫ Dual Pane");
                if ui
                    .selectable_label(self.dual_pane, dual_btn_lbl)
                    .on_hover_text(lang.tr(
                        "Переключить двухпанельный режим (Total Commander) • Ctrl+2",
                        "Toggle Total Commander Dual-Pane mode • Ctrl+2",
                    ))
                    .clicked()
                {
                    self.toggle_dual_pane(ctx);
                }

                if ui
                    .selectable_label(self.show_left_sidebar, "👁")
                    .on_hover_text(lang.tr(
                        "Показать/скрыть левую панель (Папки, Превью, Пресеты)",
                        "Toggle left sidebar (Explorer, Preview, Presets)",
                    ))
                    .clicked()
                {
                    self.show_left_sidebar = !self.show_left_sidebar;
                    settings_dirty = true;
                }
                if ui
                    .selectable_label(self.show_right_sidebar, "🛠")
                    .on_hover_text(lang.tr(
                        "Показать/скрыть правую панель правил",
                        "Toggle right Rename Rules panel",
                    ))
                    .clicked()
                {
                    self.show_right_sidebar = !self.show_right_sidebar;
                    settings_dirty = true;
                }

                if self.dual_pane {
                    if ui
                        .selectable_label(
                            self.compare_active,
                            lang.tr("⇄ Сравнить", "⇄ Compare"),
                        )
                        .on_hover_text(lang.tr(
                            "Сравнить файлы в левой и правой панели (★ Уник., ▲ Новее, ▼ Старее, ≠ Размер/SHA)",
                            "Compare files across panes (★ Unique, ▲ Newer, ▼ Older, ≠ Size/SHA)",
                        ))
                        .clicked()
                    {
                        self.compare_active = !self.compare_active;
                        self.refresh_comparison();
                    }
                    if self.compare_active {
                        if ui
                            .selectable_label(self.compare_by_content, "SHA-256")
                            .on_hover_text(lang.tr(
                                "Сравнивать файлы по содержимому (SHA-256)",
                                "Compare files by byte content (SHA-256)",
                            ))
                            .clicked()
                        {
                            self.compare_by_content = !self.compare_by_content;
                            self.refresh_comparison();
                        }
                        if self.transfer_job.is_none() {
                            if ui
                                .button(lang.tr("⚡ Синхр. →", "⚡ Sync →"))
                                .on_hover_text(lang.tr(
                                    "Открыть предпросмотр синхронизации и зеркалирования папок",
                                    "Open folder sync & mirror preview",
                                ))
                                .clicked()
                            {
                                self.open_sync_modal();
                            }
                        }
                    }
                    if ui
                        .selectable_label(self.quick_view, lang.tr("👁 QuickView", "👁 QuickView"))
                        .on_hover_text(lang.tr(
                            "Быстрый просмотр выбранного файла в противоположной панели (Ctrl+Q)",
                            "Quick View preview in opposite pane (Ctrl+Q)",
                        ))
                        .clicked()
                    {
                        self.quick_view = !self.quick_view;
                    }
                    if ui
                        .button(lang.tr("⇆ Поменять", "⇆ Swap"))
                        .on_hover_text("Ctrl+U")
                        .clicked()
                    {
                        self.panes.swap(0, 1);
                        self.active_pane = self.opposite_idx();
                        self.recalculate_all_panes();
                    }
                    if ui
                        .button("=")
                        .on_hover_text(lang.tr(
                            "Открыть текущую папку в противоположной панели (Ctrl+=)",
                            "Mirror active folder to opposite pane (Ctrl+=)",
                        ))
                        .clicked()
                    {
                        if let Some(dir) = self.active().current_dir.clone() {
                            let opp = self.opposite_idx();
                            navigate_to = Some((opp, dir));
                        }
                    }
                }

                ui.separator();

                let mut toggle_bm_now = false;
                let mut remove_bm_idx: Option<usize> = None;
                let cur_dir_snap = self.active().current_dir.clone();
                let is_bookmarked = cur_dir_snap
                    .as_ref()
                    .map(|d| self.bookmarks.contains(d))
                    .unwrap_or(false);
                ui.menu_button(
                    if is_bookmarked { "★" } else { "☆" },
                    |ui| {
                        if let Some(cd) = &cur_dir_snap {
                            let lbl = if is_bookmarked {
                                lang.tr("✖ Удалить текущую папку (Ctrl+D)", "✖ Remove current bookmark (Ctrl+D)")
                            } else {
                                lang.tr("★ Добавить текущую папку (Ctrl+D)", "★ Bookmark current folder (Ctrl+D)")
                            };
                            if ui.button(lbl).clicked() {
                                toggle_bm_now = true;
                                ui.close_menu();
                            }
                            let _ = cd;
                            ui.separator();
                        }
                        if self.bookmarks.is_empty() {
                            ui.weak(lang.tr("Нет сохранённых закладок", "No saved bookmarks"));
                        } else {
                            for (bi, bm) in self.bookmarks.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    let bname = bm
                                        .file_name()
                                        .map(|n| n.to_string_lossy().to_string())
                                        .filter(|s| !s.is_empty())
                                        .unwrap_or_else(|| bm.display().to_string());
                                    if ui.button(format!("📁 {}", bname)).on_hover_text(bm.display().to_string()).clicked() {
                                        navigate_to = Some((self.active_pane, bm.clone()));
                                        ui.close_menu();
                                    }
                                    if ui.small_button("✖").clicked() {
                                        remove_bm_idx = Some(bi);
                                    }
                                });
                            }
                        }
                    },
                )
                .response
                .on_hover_text(lang.tr("Избранные папки (Ctrl+D)", "Bookmarks (Ctrl+D)"));
                if toggle_bm_now {
                    self.toggle_bookmark_current();
                }
                if let Some(ri) = remove_bm_idx {
                    if ri < self.bookmarks.len() {
                        self.bookmarks.remove(ri);
                        self.save_session();
                    }
                }

                if ui
                    .button(lang.tr("📁 Папка...", "📁 Folder..."))
                    .on_hover_text("Ctrl+O")
                    .clicked()
                {
                    if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                        navigate_to = Some((self.active_pane, folder));
                    }
                }

                if ui
                    .button(lang.tr("🔄 Обновить", "🔄 Refresh"))
                    .on_hover_text("Ctrl+R / F5")
                    .clicked()
                {
                    needs_reload = true;
                }

                ui.menu_button(lang.tr("☑ Выделение ▾", "☑ Select ▾"), |ui| {
                    if ui.button(lang.tr("☑ Инвертировать", "☑ Invert Selection")).clicked() {
                        self.invert_selection_in_active_pane();
                        ui.close_menu();
                    }
                    if ui.button(lang.tr(".ext — с тем же расширением (Alt+=)", ".ext — Same Extension (Alt+=)")).clicked() {
                        self.select_same_ext_in_active_pane();
                        ui.close_menu();
                    }
                    if ui.button(lang.tr("🎯 По маске... (Ctrl+M)", "🎯 By Mask... (Ctrl+M)")).clicked() {
                        self.mask_modal_open = true;
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui
                        .checkbox(&mut self.show_ext_col, lang.tr("🧩 Отдельная колонка .ext", "🧩 Separate .ext Column"))
                        .changed()
                    {
                        settings_dirty = true;
                    }
                });

                let mut start_sizes_now = false;
                let mut start_hashes_now = false;
                let mut open_ext_edit_now = false;
                ui.menu_button(lang.tr("🛠 Инструменты ▾", "🛠 Tools ▾"), |ui| {
                    if ui.button(lang.tr("🔍 Поиск файлов (Alt+F7)", "🔍 Search Files (Alt+F7)")).clicked() {
                        self.search_modal_open = true;
                        ui.close_menu();
                    }
                    if ui.button(lang.tr("📊 Размеры папок (Alt+Shift+Enter)", "📊 Folder Sizes (Alt+Shift+Enter)")).clicked() {
                        start_sizes_now = true;
                        ui.close_menu();
                    }
                    if ui.button(lang.tr("🕒 Даты / Атрибуты / ID3-теги MP3", "🕒 Dates / Attrs / MP3 ID3")).clicked() {
                        self.time_modal_open = true;
                        ui.close_menu();
                    }
                    if ui.button(lang.tr("🔐 Хеши CRC32 / SHA-256", "🔐 Hashes CRC32 / SHA-256")).clicked() {
                        start_hashes_now = true;
                        ui.close_menu();
                    }
                    if ui.button(lang.tr("🧬 Дубликаты и похожие фото", "🧬 Duplicates & Similar Photos")).clicked() {
                        self.show_duplicates_modal = true;
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button(lang.tr("🖼 Конвертер фото и ресайз", "🖼 Image Converter & Resize")).clicked() {
                        self.img_conv_modal_open = true;
                        ui.close_menu();
                    }
                    if ui.button(lang.tr("✂ Разбить / Склеить файлы", "✂ Split / Combine Files")).clicked() {
                        self.split_modal_open = true;
                        ui.close_menu();
                    }
                    if ui.button(lang.tr("🗜 Упаковать в ZIP / TAR.GZ (Alt+F5)", "🗜 Pack ZIP / TAR.GZ (Alt+F5)")).clicked() {
                        self.zip_pack_modal_open = true;
                        ui.close_menu();
                    }
                    if ui.button(lang.tr("✏ Внешний редактор имён", "✏ External Name Editor")).clicked() {
                        open_ext_edit_now = true;
                        ui.close_menu();
                    }
                    if ui.button(if self.watch_enabled {
                        lang.tr("👁 Watch-папка (ВКЛ)", "👁 Watch Folder (ON)")
                    } else {
                        lang.tr("👁 Мониторинг папки (Watch)", "👁 Watch Folder Mode")
                    }).clicked() {
                        if self.watch_dir.is_none() {
                            self.watch_dir = self.active().current_dir.clone();
                        }
                        self.watch_modal_open = true;
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button(lang.tr(">_ Терминал в папке", ">_ Open Terminal Here")).clicked() {
                        if let Some(dir) = &self.active().current_dir {
                            let _ = file_ops::open_terminal_in(dir);
                        }
                        ui.close_menu();
                    }
                });
                if start_sizes_now {
                    self.start_folder_sizes_for_active_pane(ctx);
                }
                if start_hashes_now {
                    self.start_hash_calc_for_active(ctx);
                }
                if open_ext_edit_now {
                    self.start_external_editor_for_active();
                }

                ui.menu_button(lang.tr("⚙ Ещё ▾", "⚙ More ▾"), |ui| {
                    if ui.button(lang.tr("👁 Quick View (Ctrl+Q)", "👁 Quick View (Ctrl+Q)")).clicked() {
                        if !self.dual_pane {
                            self.toggle_dual_pane(ctx);
                        }
                        self.quick_view = !self.quick_view;
                        ui.close_menu();
                    }
                    if ui.button(lang.tr("⌘ Палитра команд (Ctrl+P)", "⌘ Command Palette (Ctrl+P)")).clicked() {
                        self.cmd_palette_open = true;
                        self.cmd_palette_query.clear();
                        ui.close_menu();
                    }
                    if ui.button(lang.tr("📁 Автопресеты папок", "📁 Folder Rules")).clicked() {
                        self.folder_rules_modal = true;
                        ui.close_menu();
                    }
                    if ui.button(lang.tr("⌨ Горячие клавиши", "⌨ Customize Hotkeys")).clicked() {
                        self.hotkeys_modal_open = true;
                        ui.close_menu();
                    }
                });
                if self.watch_enabled {
                    ui.colored_label(egui::Color32::from_rgb(55, 205, 145), "👁 Watch");
                }
                let bg_cnt = self.active_bg_job_count();
                let tasks_lbl = if bg_cnt > 0 {
                    format!("⚙ {} ({})", lang.tr("Задачи", "Tasks"), bg_cnt)
                } else {
                    lang.tr("📋 Журнал", "📋 Log").to_string()
                };
                if ui
                    .button(tasks_lbl)
                    .on_hover_text(lang.tr(
                        "Фоновые задачи и журнал операций",
                        "Background tasks & operation log",
                    ))
                    .clicked()
                {
                    self.tasks_drawer_open = true;
                }

                let top_apply_label = if active_issues > 0 {
                    match lang {
                        Lang::Ru => format!("⚠ Конфликты ({})", active_issues),
                        Lang::En => format!("⚠ Issues ({})", active_issues),
                    }
                } else {
                    match lang {
                        Lang::Ru => format!("✔ Применить ({})", ready_to_rename_count),
                        Lang::En => format!("✔ Apply ({})", ready_to_rename_count),
                    }
                };
                let top_apply_fill = if active_issues > 0 {
                    egui::Color32::from_rgb(190, 60, 50)
                } else if ready_to_rename_count > 0 {
                    egui::Color32::from_rgb(16, 148, 92)
                } else if is_dark {
                    egui::Color32::from_rgb(42, 48, 60)
                } else {
                    egui::Color32::from_rgb(210, 216, 226)
                };
                let top_apply_fg = if can_apply_now || active_issues > 0 {
                    egui::Color32::WHITE
                } else if is_dark {
                    egui::Color32::from_gray(160)
                } else {
                    egui::Color32::from_gray(105)
                };
                let top_apply_btn = egui::Button::new(
                    egui::RichText::new(top_apply_label)
                        .color(top_apply_fg)
                        .strong(),
                )
                .fill(top_apply_fill);

                if ui
                    .add_enabled(can_apply_now, top_apply_btn)
                    .on_hover_text("Ctrl+Enter")
                    .clicked()
                {
                    trigger_apply = true;
                }

                let undo_label = match lang {
                    Lang::Ru => format!("↺ Откат ({})", self.undo_stack.len()),
                    Lang::En => format!("↺ Undo ({})", self.undo_stack.len()),
                };
                if ui
                    .add_enabled(!self.undo_stack.is_empty(), egui::Button::new(undo_label))
                    .on_hover_text("Ctrl+Z")
                    .clicked()
                {
                    trigger_undo = true;
                }

                if ui
                    .add_enabled(
                        !self.undo_stack.is_empty(),
                        egui::Button::new(lang.tr("💾 .bat", "💾 .bat")),
                    )
                    .on_hover_text(lang.tr(
                        "Экспортировать .bat-скрипт для отката",
                        "Export .bat rollback script",
                    ))
                    .clicked()
                {
                    self.export_rollback_script();
                }

                let trash_label = match lang {
                    Lang::Ru => format!("🗑 В корзину ({})", checked_count),
                    Lang::En => format!("🗑 Trash ({})", checked_count),
                };
                if ui
                    .add_enabled(checked_count > 0, egui::Button::new(trash_label))
                    .on_hover_text("Delete / F8")
                    .clicked()
                {
                    self.confirm_trash_modal = true;
                }

                ui.separator();

                let theme_label = if self.dark_mode {
                    lang.tr("🌙 Тёмная", "🌙 Dark")
                } else {
                    lang.tr("☀ Светлая", "☀ Light")
                };
                if ui.button(theme_label).clicked() {
                    self.dark_mode = !self.dark_mode;
                    apply_theme_and_style(ctx, self.dark_mode);
                    settings_dirty = true;
                }

                if ui
                    .small_button("A-")
                    .on_hover_text(lang.tr("Уменьшить масштаб", "Zoom Out"))
                    .clicked()
                {
                    self.ui_scale = (self.ui_scale - 0.1).max(0.85);
                    ctx.set_pixels_per_point(self.ui_scale);
                    settings_dirty = true;
                }
                if ui
                    .small_button(format!("{:.0}%", self.ui_scale * 100.0))
                    .on_hover_text(lang.tr("Сбросить масштаб на 100%", "Reset scale to 100%"))
                    .clicked()
                {
                    self.ui_scale = 1.0;
                    ctx.set_pixels_per_point(self.ui_scale);
                    settings_dirty = true;
                }
                if ui
                    .small_button("A+")
                    .on_hover_text(lang.tr("Увеличить масштаб", "Zoom In"))
                    .clicked()
                {
                    self.ui_scale = (self.ui_scale + 0.1).min(1.5);
                    ctx.set_pixels_per_point(self.ui_scale);
                    settings_dirty = true;
                }

                if ui.selectable_label(self.lang == Lang::Ru, "RU").clicked() {
                    self.lang = Lang::Ru;
                    settings_dirty = true;
                    needs_recalc = true;
                }
                if ui.selectable_label(self.lang == Lang::En, "EN").clicked() {
                    self.lang = Lang::En;
                    settings_dirty = true;
                    needs_recalc = true;
                }

                if ui
                    .button("🌐 GitHub")
                    .on_hover_text(GITHUB_REPO_URL)
                    .clicked()
                {
                    open_url_in_browser(GITHUB_REPO_URL);
                }
                if ui
                    .button(lang.tr("ℹ О программе", "ℹ About"))
                    .clicked()
                {
                    self.show_about_modal = true;
                }
            });

            ui.separator();

            // Ряд 2: Фильтрация, Diff-режим и сортировка активной панели
            ui.horizontal_wrapped(|ui| {
                ui.label("🔍");
                let search_hint = lang.tr("Поиск...", "Filter...");
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut self.active_mut().search_query)
                            .hint_text(search_hint)
                            .desired_width(115.0),
                    )
                    .changed()
                {
                    needs_recalc = true;
                }
                let sc_sens = self.active().search_case_sensitive;
                if ui
                    .selectable_label(sc_sens, "Aa")
                    .on_hover_text(lang.tr("Учитывать регистр", "Case-sensitive"))
                    .clicked()
                {
                    self.active_mut().search_case_sensitive = !sc_sens;
                    needs_recalc = true;
                }
                let s_reg = self.active().search_regex;
                if ui
                    .selectable_label(s_reg, ".*")
                    .on_hover_text("Regex")
                    .clicked()
                {
                    self.active_mut().search_regex = !s_reg;
                    needs_recalc = true;
                }
                if !self.active().search_query.is_empty() && ui.small_button("✖").clicked() {
                    self.active_mut().search_query.clear();
                    needs_recalc = true;
                }

                ui.separator();

                needs_recalc |= ui
                    .checkbox(&mut self.include_files, lang.tr("Файлы", "Files"))
                    .changed();
                needs_recalc |= ui
                    .checkbox(&mut self.include_dirs, lang.tr("Папки", "Folders"))
                    .changed();
                if ui
                    .checkbox(
                        &mut self.active_mut().recursive,
                        lang.tr("Вложенные", "Recursive"),
                    )
                    .changed()
                {
                    needs_reload = true;
                }
                if ui
                    .checkbox(
                        &mut self.hide_system_hidden,
                        lang.tr("Скрыть .git/сист.", "Hide .git/sys"),
                    )
                    .on_hover_text(lang.tr(
                        "Скрывать служебные папки (.git, .svn, .hg, node_modules) и скрытые/системные объекты Windows. Обычные папки с точкой (.github, .config и др.) показываются всегда.",
                        "Hide VCS/system folders (.git, .svn, .hg, node_modules) and Windows hidden/system items. Normal dot-folders (.github, .config, etc.) remain visible.",
                    ))
                    .changed()
                {
                    settings_dirty = true;
                    needs_reload = true;
                }

                ui.separator();

                if ui
                    .checkbox(
                        &mut self.inline_diff,
                        lang.tr("🎨 Diff-буквы", "🎨 Inline Diff"),
                    )
                    .changed()
                {
                    settings_dirty = true;
                }

                ui.separator();

                ui.label(lang.tr("Показать:", "Show:"));
                let mut cur_status_filter = self.active().status_filter;
                egui::ComboBox::from_id_salt("status_filter_cb")
                    .width(145.0)
                    .selected_text(match cur_status_filter {
                        StatusFilter::All => lang.tr("Все объекты", "All items"),
                        StatusFilter::OnlyChanged => lang.tr("Только изменяемые", "Only changing"),
                        StatusFilter::OnlyIncluded => lang.tr("Только выбранные ☑", "Only checked ☑"),
                        StatusFilter::OnlyUnchanged => lang.tr("Без изменений", "Unchanged only"),
                        StatusFilter::OnlyIssues => lang.tr("⚠ Конфликты / Ошибки", "⚠ Issues only"),
                    })
                    .show_ui(ui, |ui| {
                        let mut changed = false;
                        changed |= ui
                            .selectable_value(
                                &mut cur_status_filter,
                                StatusFilter::All,
                                lang.tr("Все объекты", "All items"),
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut cur_status_filter,
                                StatusFilter::OnlyChanged,
                                lang.tr("Только изменяемые", "Only changing"),
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut cur_status_filter,
                                StatusFilter::OnlyIncluded,
                                lang.tr("Только выбранные ☑", "Only checked ☑"),
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut cur_status_filter,
                                StatusFilter::OnlyUnchanged,
                                lang.tr("Без изменений", "Unchanged only"),
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut cur_status_filter,
                                StatusFilter::OnlyIssues,
                                lang.tr("⚠ Конфликты / Ошибки", "⚠ Issues only"),
                            )
                            .changed();
                        if changed {
                            self.active_mut().status_filter = cur_status_filter;
                            needs_recalc = true;
                        }
                    });

                ui.separator();

                ui.strong(lang.tr("Сортировка:", "Sort:"));
                let mut cur_sort_field = self.active().sort_field;
                egui::ComboBox::from_id_salt("sort_field_cb")
                    .width(165.0)
                    .selected_text(match cur_sort_field {
                        SortField::NaturalName => {
                            lang.tr("Умная по имени (1, 2, 10)", "Natural Name (1, 2, 10)")
                        }
                        SortField::AlphaName => lang.tr("По алфавиту (А–Я)", "Alphabetical (A–Z)"),
                        SortField::ModifiedDate => lang.tr("По дате изменения", "Modified Date"),
                        SortField::Size => lang.tr("По размеру файла", "File Size"),
                        SortField::Extension => lang.tr("По расширению", "Extension / Type"),
                        SortField::FolderPath => lang.tr("По расположению", "Folder Path"),
                    })
                    .show_ui(ui, |ui| {
                        let mut changed = false;
                        changed |= ui
                            .selectable_value(
                                &mut cur_sort_field,
                                SortField::NaturalName,
                                lang.tr("Умная по имени (1, 2, 10)", "Natural Name (1, 2, 10)"),
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut cur_sort_field,
                                SortField::AlphaName,
                                lang.tr("По алфавиту (А–Я)", "Alphabetical (A–Z)"),
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut cur_sort_field,
                                SortField::ModifiedDate,
                                lang.tr("По дате изменения", "Modified Date"),
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut cur_sort_field,
                                SortField::Size,
                                lang.tr("По размеру файла", "File Size"),
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut cur_sort_field,
                                SortField::Extension,
                                lang.tr("По расширению", "Extension / Type"),
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut cur_sort_field,
                                SortField::FolderPath,
                                lang.tr("По расположению", "Folder Path"),
                            )
                            .changed();
                        if changed {
                            self.active_mut().sort_field = cur_sort_field;
                            needs_recalc = true;
                        }
                    });

                let dir_btn_label = if self.active().sort_asc {
                    lang.tr("▲ По возр.", "▲ Asc")
                } else {
                    lang.tr("▼ По убыв.", "▼ Desc")
                };
                if ui.button(dir_btn_label).clicked() {
                    let cur = self.active().sort_asc;
                    self.active_mut().sort_asc = !cur;
                    needs_recalc = true;
                }

                needs_recalc |= ui
                    .checkbox(
                        &mut self.active_mut().folders_first,
                        lang.tr("Папки сверху", "Folders first"),
                    )
                    .changed();
            });
            ui.add_space(3.0);
        });

        // --- НИЖНЯЯ ПАНЕЛЬ TOTAL COMMANDER + СТАТУС ---
        if self.dual_pane {
            egui::TopBottomPanel::bottom("tc_fn_bar").show(ctx, |ui| {
                ui.add_space(3.0);
                let has_both =
                    self.panes[0].current_dir.is_some() && self.panes[1].current_dir.is_some();
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button(lang.tr("F3 Просмотр", "F3 View"))
                        .clicked()
                    {
                        if let Some(sel) = self.selected_path.clone().filter(|p| p.is_file()) {
                            self.open_lister_on(sel);
                        } else if let Some(first) = self
                            .active()
                            .preview_rows
                            .iter()
                            .find(|r| r.included && !r.is_dir)
                            .map(|r| r.old_path.clone())
                        {
                            self.open_lister_on(first);
                        }
                    }
                    if ui
                        .button("⚖ Diff")
                        .on_hover_text(lang.tr("Сравнить 2 файла (Shift+F3)", "Diff 2 files (Shift+F3)"))
                        .clicked()
                    {
                        self.open_diff_lister();
                    }
                    if ui
                        .add_enabled(
                            has_both && checked_count > 0 && self.transfer_job.is_none(),
                            egui::Button::new(lang.tr("F5 Копировать", "F5 Copy")),
                        )
                        .clicked()
                    {
                        self.open_transfer_modal(TransferMode::Copy);
                    }
                    if ui
                        .add_enabled(
                            has_both && checked_count > 0 && self.transfer_job.is_none(),
                            egui::Button::new(lang.tr("F6 Переместить", "F6 Move")),
                        )
                        .clicked()
                    {
                        self.open_transfer_modal(TransferMode::Move);
                    }
                    if ui
                        .add_enabled(
                            !self.active().preview_rows.is_empty(),
                            egui::Button::new(lang.tr("Shift+F6 Переим.", "Shift+F6 Rename")),
                        )
                        .clicked()
                    {
                        self.trigger_inline_rename_selected();
                    }
                    if ui
                        .add_enabled(
                            self.active().current_dir.is_some(),
                            egui::Button::new(lang.tr("F7 Новая папка", "F7 New Folder")),
                        )
                        .clicked()
                    {
                        self.mkdir_name.clear();
                        self.mkdir_modal_open = true;
                    }
                    if ui
                        .add_enabled(
                            checked_count > 0,
                            egui::Button::new(lang.tr("F8 В корзину", "F8 Trash")),
                        )
                        .clicked()
                    {
                        self.confirm_trash_modal = true;
                    }
                    if ui
                        .add_enabled(
                            checked_count > 0 && self.archive_job.is_none(),
                            egui::Button::new(lang.tr("Alt+F5 ZIP", "Alt+F5 ZIP")),
                        )
                        .clicked()
                    {
                        self.zip_pack_modal_open = true;
                    }
                    let unpack_cand = self
                        .selected_path
                        .clone()
                        .filter(|p| archive_ops::is_supported_archive_path(p))
                        .or_else(|| {
                            self.active()
                                .preview_rows
                                .iter()
                                .find(|r| r.included && !r.is_dir && archive_ops::is_supported_archive_path(&r.old_path))
                                .map(|r| r.old_path.clone())
                        });
                    if ui
                        .add_enabled(
                            unpack_cand.is_some() && self.archive_job.is_none(),
                            egui::Button::new(lang.tr("Alt+F9 Распак.", "Alt+F9 Unpack")),
                        )
                        .clicked()
                    {
                        if let Some(ap) = unpack_cand {
                            self.open_unpack_modal(ap);
                        }
                    }
                    if ui
                        .button(lang.tr("Alt+F7 Поиск", "Alt+F7 Search"))
                        .clicked()
                    {
                        self.search_modal_open = true;
                    }
                    if ui
                        .button(lang.tr("Tab Сменить панель", "Tab Switch Pane"))
                        .clicked()
                    {
                        self.active_pane = self.opposite_idx();
                        self.update_status_summary();
                    }
                });
                ui.add_space(3.0);
            });
        }

        egui::TopBottomPanel::bottom("status_footer").show(ctx, |ui| {
            ui.add_space(2.0);
            if let Some(job) = &self.transfer_job {
                let frac = if job.total_bytes > 0 {
                    (job.done_bytes as f32 / job.total_bytes as f32).clamp(0.0, 1.0)
                } else if job.total_items > 0 {
                    (job.done_items as f32 / job.total_items as f32).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let op = if job.mode == TransferMode::Copy {
                    lang.tr("Копирование", "Copying")
                } else {
                    lang.tr("Перемещение", "Moving")
                };
                ui.horizontal(|ui| {
                    ui.add(
                        egui::ProgressBar::new(frac)
                            .desired_width(360.0)
                            .text(format!(
                                "{}: {}/{} ({})",
                                op, job.done_items, job.total_items, job.current_name
                            )),
                    );
                    if ui.small_button(lang.tr("✖ Отмена", "✖ Cancel")).clicked() {
                        job.cancel.store(true, Ordering::Relaxed);
                    }
                });
            } else if let Some(job) = &self.archive_job {
                let frac = if job.total > 0 {
                    (job.done as f32 / job.total as f32).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                ui.horizontal(|ui| {
                    ui.add(
                        egui::ProgressBar::new(frac)
                            .desired_width(360.0)
                            .text(format!(
                                "ZIP: {}/{} ({})",
                                job.done, job.total, job.current
                            )),
                    );
                    if ui.small_button(lang.tr("✖ Отмена", "✖ Cancel")).clicked() {
                        job.cancel.store(true, Ordering::Relaxed);
                    }
                });
            } else if let Some(job) = &self.active().scan_job {
                ui.horizontal_wrapped(|ui| {
                    ui.spinner();
                    ui.strong(format!(
                        "{}: {} ({})",
                        lang.tr("Сканирование", "Scanning"),
                        job.scanned,
                        job.current_name
                    ));
                    if ui.small_button(lang.tr("✖ Отмена", "✖ Cancel")).clicked() {
                        job.cancel.store(true, Ordering::Relaxed);
                    }
                });
            } else {
                let path_str = self
                    .active()
                    .current_dir
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| {
                        lang.tr("Папка не выбрана", "No folder selected").to_string()
                    });

                if ui.available_width() >= 900.0 {
                    ui.horizontal(|ui| {
                        ui.strong(&self.status_msg);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add(egui::Label::new(path_str).truncate());
                        });
                    });
                } else {
                    ui.horizontal_wrapped(|ui| {
                        ui.strong(&self.status_msg);
                        ui.separator();
                        ui.weak(path_str);
                    });
                }
            }
            ui.add_space(2.0);
        });

        let screen_w = ctx.screen_rect().width();
        let left_max_w = (screen_w * 0.27).clamp(215.0, 390.0);
        let right_max_w = (screen_w * 0.34).clamp(270.0, 460.0);

        // --- ЛЕВАЯ БОКОВАЯ ПАНЕЛЬ (СВОРАЧИВАЕМАЯ) ---
        if self.show_left_sidebar {
            egui::SidePanel::left("left_explorer_panel")
                .resizable(true)
                .default_width(275.0)
                .width_range(200.0..=left_max_w)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("left_panel_main_scroll")
                        .show(ui, |ui| {
                            ui.add_space(4.0);
                            card_frame(is_dark).show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                section_title(
                                    ui,
                                    lang.tr("📂 Навигация по папкам", "📂 Folder Explorer"),
                                    is_dark,
                                );
                                ui.add_space(4.0);

                                if let Some(curr) = &self.active().current_dir {
                                    if let Some(parent) = curr.parent() {
                                        if ui
                                            .button(lang.tr(
                                                "⬆ На уровень вверх (..)",
                                                "⬆ Up one level (..)",
                                            ))
                                            .clicked()
                                        {
                                            navigate_to =
                                                Some((self.active_pane, parent.to_path_buf()));
                                        }
                                    }
                                    let curr_name = curr
                                        .file_name()
                                        .map(|n| n.to_string_lossy().to_string())
                                        .unwrap_or_else(|| curr.display().to_string());
                                    ui.strong(format!("📁 {}", curr_name));
                                } else {
                                    ui.label(lang.tr(
                                        "Нажмите «Папка...» или перетащите каталог в окно.",
                                        "Click 'Folder...' or drag a folder into the window.",
                                    ));
                                }

                                egui::ScrollArea::vertical()
                                    .id_salt("folders_sub_scroll")
                                    .max_height(130.0)
                                    .show(ui, |ui| {
                                        for sub in &self.active().subfolders {
                                            let name = sub
                                                .file_name()
                                                .unwrap_or_default()
                                                .to_string_lossy()
                                                .to_string();
                                            if ui
                                                .selectable_label(false, format!("  📁 {}", name))
                                                .clicked()
                                            {
                                                navigate_to =
                                                    Some((self.active_pane, sub.clone()));
                                            }
                                        }
                                    });
                            });

                            ui.add_space(8.0);

                            card_frame(is_dark).show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                section_title(
                                    ui,
                                    lang.tr("👁 Предпросмотр объекта", "👁 Item Preview"),
                                    is_dark,
                                );
                                ui.add_space(4.0);
                                let mut nav_folder: Option<PathBuf> = None;
                                render_preview_panel_body(
                                    ui,
                                    &self.preview_state,
                                    &self.selected_path,
                                    lang,
                                    is_dark,
                                    false,
                                    &mut nav_folder,
                                    &mut open_sys_target,
                                    &mut open_lister_target,
                                    &mut single_trash_target,
                                );
                                if let Some(nf) = nav_folder {
                                    navigate_to = Some((self.active_pane, nf));
                                }
                            });

                            ui.add_space(8.0);

                            card_frame(is_dark).show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                section_title(
                                    ui,
                                    lang.tr("⚡ Шаблоны и свои пресеты", "⚡ Quick & Custom Presets"),
                                    is_dark,
                                );
                                ui.add_space(4.0);

                                if ui
                                    .button(lang.tr(
                                        "• Транслит (RU → LAT) + чистка",
                                        "• Translit (RU → LAT) + sanitize",
                                    ))
                                    .clicked()
                                {
                                    self.translit_mode = TranslitMode::RuToLat;
                                    self.sanitize_names = true;
                                    self.find_str = " ".to_string();
                                    self.replace_str = "_".to_string();
                                    self.use_regex = false;
                                    needs_recalc = true;
                                }
                                if ui
                                    .button(lang.tr(
                                        "• Префикс даты {date}_ в начало",
                                        "• Prepend {date}_ prefix",
                                    ))
                                    .clicked()
                                {
                                    self.prefix = "{date}_".to_string();
                                    needs_recalc = true;
                                }
                                if ui
                                    .button(lang.tr(
                                        "• Имя папки {parent}_ + счётчик",
                                        "• Folder {parent}_ + counter",
                                    ))
                                    .clicked()
                                {
                                    self.prefix = "{parent}_".to_string();
                                    self.num_mode = NumMode::Suffix;
                                    self.num_start = 1;
                                    self.num_pad = 3;
                                    needs_recalc = true;
                                }
                                if ui
                                    .button(lang.tr(
                                        "• Добавить разрешение _{w}x{h}",
                                        "• Append resolution _{w}x{h}",
                                    ))
                                    .clicked()
                                {
                                    self.suffix = "_{w}x{h}".to_string();
                                    needs_recalc = true;
                                }
                                if ui
                                    .button(lang.tr(
                                        "• Видео: _{res}_{vcodec}_{fps}",
                                        "• Video: _{res}_{vcodec}_{fps}",
                                    ))
                                    .clicked()
                                {
                                    self.suffix = "_{res}_{vcodec}_{fps}".to_string();
                                    needs_recalc = true;
                                }
                                if ui
                                    .button(lang.tr(
                                        "• Видео: {media_date}_ + _{res}_{acodec}",
                                        "• Video: {media_date}_ + _{res}_{acodec}",
                                    ))
                                    .clicked()
                                {
                                    self.prefix = "{media_date}_".to_string();
                                    self.suffix = "_{res}_{acodec}".to_string();
                                    needs_recalc = true;
                                }
                                if ui
                                    .button(lang.tr(
                                        "• Музыка: {track}_{artist} - {title}",
                                        "• Music: {track}_{artist} - {title}",
                                    ))
                                    .clicked()
                                {
                                    self.find_str = ".*".to_string();
                                    self.replace_str = "{track}_{artist} - {title}".to_string();
                                    self.use_regex = true;
                                    needs_recalc = true;
                                }
                                if ui
                                    .button(lang.tr(
                                        "• Фото по дате: {exif_date}/ + {exif_time}",
                                        "• Organize photos: {exif_date}/ + {exif_time}",
                                    ))
                                    .clicked()
                                {
                                    self.prefix = "{exif_date}_{exif_time}_".to_string();
                                    self.organize_enabled = true;
                                    self.organize_template = "{exif_date}".to_string();
                                    needs_recalc = true;
                                }

                                if !self.user_presets.is_empty() {
                                    ui.separator();
                                    ui.weak(lang.tr("Мои сохранённые пресеты:", "My saved presets:"));
                                    let mut remove_idx: Option<usize> = None;
                                    let mut apply_idx: Option<usize> = None;

                                    for (idx, p) in self.user_presets.iter().enumerate() {
                                        ui.horizontal(|ui| {
                                            if ui.button(format!("⭐ {}", p.title)).clicked() {
                                                apply_idx = Some(idx);
                                            }
                                            if ui.small_button("✖").clicked() {
                                                remove_idx = Some(idx);
                                            }
                                        });
                                    }

                                    if let Some(idx) = apply_idx {
                                        let preset = self.user_presets[idx].clone();
                                        self.apply_full_preset(&preset);
                                        needs_recalc = true;
                                    }
                                    if let Some(idx) = remove_idx {
                                        self.user_presets.remove(idx);
                                        settings_dirty = true;
                                    }
                                }

                                ui.separator();
                                ui.horizontal_wrapped(|ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.new_preset_title)
                                            .hint_text(lang.tr("Имя пресета...", "Preset name..."))
                                            .desired_width(130.0),
                                    );
                                    if ui
                                        .button(lang.tr("➕ Сохранить", "➕ Save"))
                                        .clicked()
                                        && !self.new_preset_title.trim().is_empty()
                                    {
                                        let title = self.new_preset_title.trim().to_string();
                                        let preset = self.capture_full_preset(title);
                                        self.user_presets.push(preset);
                                        self.new_preset_title.clear();
                                        settings_dirty = true;
                                    }
                                });
                                ui.horizontal_wrapped(|ui| {
                                    if ui
                                        .small_button(lang.tr("📤 Экспорт .json", "📤 Export .json"))
                                        .clicked()
                                    {
                                        self.export_presets_json_dialog();
                                    }
                                    if ui
                                        .small_button(lang.tr("📥 Импорт .json", "📥 Import .json"))
                                        .clicked()
                                    {
                                        self.import_presets_json_dialog();
                                    }
                                    if ui
                                        .small_button(lang.tr("📁 Автопресеты...", "📁 Folder Rules..."))
                                        .clicked()
                                    {
                                        self.folder_rules_modal = true;
                                    }
                                });
                            });
                        });
                });
        }

        // --- ПРАВАЯ БОКОВАЯ ПАНЕЛЬ (СВОРАЧИВАЕМАЯ) ---
        if self.show_right_sidebar {
            egui::SidePanel::right("right_rules_panel")
                .resizable(true)
                .default_width(345.0)
                .width_range(265.0..=right_max_w)
                .show(ctx, |ui| {
                    let (dock_bg, dock_border) = if active_issues > 0 {
                        if is_dark {
                            (
                                egui::Color32::from_rgb(55, 22, 24),
                                egui::Color32::from_rgb(220, 75, 65),
                            )
                        } else {
                            (
                                egui::Color32::from_rgb(252, 232, 232),
                                egui::Color32::from_rgb(205, 55, 45),
                            )
                        }
                    } else if ready_to_rename_count > 0 {
                        if is_dark {
                            (
                                egui::Color32::from_rgb(20, 38, 32),
                                egui::Color32::from_rgb(35, 185, 120),
                            )
                        } else {
                            (
                                egui::Color32::from_rgb(232, 248, 240),
                                egui::Color32::from_rgb(22, 160, 100),
                            )
                        }
                    } else if is_dark {
                        (
                            egui::Color32::from_rgb(25, 29, 38),
                            egui::Color32::from_rgb(52, 60, 76),
                        )
                    } else {
                        (
                            egui::Color32::from_rgb(236, 240, 246),
                            egui::Color32::from_rgb(205, 212, 224),
                        )
                    };

                    let sticky_frame = egui::Frame::none()
                        .fill(dock_bg)
                        .stroke(egui::Stroke::new(1.5_f32, dock_border))
                        .inner_margin(egui::Margin::symmetric(10.0, 8.0));

                    egui::TopBottomPanel::bottom("right_sticky_apply_bar")
                        .frame(sticky_frame)
                        .show_inside(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                if active_issues > 0 {
                                    ui.colored_label(
                                        egui::Color32::from_rgb(235, 85, 75),
                                        match lang {
                                            Lang::Ru => {
                                                format!("⚠ Конфликты / Ошибки: {} шт.", active_issues)
                                            }
                                            Lang::En => {
                                                format!("⚠ Conflicts / Issues: {}", active_issues)
                                            }
                                        },
                                    );
                                } else if ready_to_rename_count > 0 {
                                    let badge_col = if is_dark {
                                        egui::Color32::from_rgb(95, 235, 160)
                                    } else {
                                        egui::Color32::from_rgb(12, 120, 65)
                                    };
                                    ui.colored_label(
                                        badge_col,
                                        match lang {
                                            Lang::Ru => format!(
                                                "⚡ К переименованию: {} шт.",
                                                ready_to_rename_count
                                            ),
                                            Lang::En => format!(
                                                "⚡ Ready to rename: {} items",
                                                ready_to_rename_count
                                            ),
                                        },
                                    );
                                } else {
                                    ui.weak(lang.tr("Задайте правила выше", "Adjust rules above"));
                                }

                                if ui
                                    .small_button(lang.tr("✖ Сброс правил", "✖ Reset Rules"))
                                    .clicked()
                                {
                                    trigger_reset = true;
                                }
                            });

                            ui.add_space(4.0);

                            let main_btn_label = if active_issues > 0 {
                                lang.tr(
                                    "⚠ Исправьте конфликты или включите автосуффикс",
                                    "⚠ Resolve conflicts or enable auto-suffix",
                                )
                                .to_string()
                            } else if ready_to_rename_count > 0 {
                                match lang {
                                    Lang::Ru => {
                                        format!("✔ Применить изменения ({})", ready_to_rename_count)
                                    }
                                    Lang::En => {
                                        format!("✔ Apply Changes ({})", ready_to_rename_count)
                                    }
                                }
                            } else {
                                lang.tr(
                                    "✔ Применить изменения (Ctrl+Enter)",
                                    "✔ Apply Changes (Ctrl+Enter)",
                                )
                                .to_string()
                            };

                            let btn_fill = if active_issues > 0 {
                                egui::Color32::from_rgb(175, 55, 50)
                            } else if ready_to_rename_count > 0 {
                                egui::Color32::from_rgb(16, 150, 92)
                            } else {
                                egui::Color32::from_rgb(18, 118, 215)
                            };

                            let btn_text = egui::RichText::new(main_btn_label)
                                .color(egui::Color32::WHITE)
                                .strong()
                                .size(14.5);

                            let apply_btn = egui::Button::new(btn_text)
                                .fill(btn_fill)
                                .rounding(7.0)
                                .min_size(egui::vec2(ui.available_width(), 42.0));

                            if ui.add_enabled(can_apply_now, apply_btn).clicked() {
                                trigger_apply = true;
                            }
                        });

                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.heading(lang.tr("Правила", "Rename Rules"));
                        let list_btn_txt = if self.use_custom_list {
                            lang.tr("📋 По списку (ВКЛ)", "📋 From List (ON)")
                        } else {
                            lang.tr("📋 По списку...", "📋 From List...")
                        };
                        if ui.button(list_btn_txt).clicked() {
                            self.show_list_rename_modal = true;
                        }
                        if ui
                            .small_button("📄 CSV")
                            .on_hover_text(lang.tr(
                                "Экспорт таблицы предпросмотра в .csv",
                                "Export preview table to .csv",
                            ))
                            .clicked()
                        {
                            self.export_table_dialog(true);
                        }
                        if ui
                            .small_button("📄 TXT")
                            .on_hover_text(lang.tr(
                                "Экспорт списка переименований в .txt",
                                "Export rename list to .txt",
                            ))
                            .clicked()
                        {
                            self.export_table_dialog(false);
                        }
                    });
                    ui.add_space(4.0);

                    egui::ScrollArea::vertical()
                        .id_salt("rules_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let combo_w = (ui.available_width() - 24.0).max(160.0);

                            // 0. Условное применение (If/Else)
                            card_frame(is_dark).show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                section_title(
                                    ui,
                                    lang.tr("🎯 Условие правила (If)", "🎯 Rule Condition (If)"),
                                    is_dark,
                                );
                                ui.add_space(4.0);
                                egui::ComboBox::from_id_salt("cond_mode_cb")
                                    .width(combo_w)
                                    .selected_text(match self.condition_mode {
                                        ConditionMode::None => lang.tr("Для всех отмеченных", "All checked items"),
                                        ConditionMode::ExtIs => lang.tr("Если расширение равно", "If extension is"),
                                        ConditionMode::NameContains => lang.tr("Если имя содержит", "If name contains"),
                                        ConditionMode::NameMatchesRegex => lang.tr("Если имя подходит под Regex", "If name matches Regex"),
                                        ConditionMode::SizeGreaterKb => lang.tr("Если размер >= КБ", "If size >= KB"),
                                        ConditionMode::SizeLessKb => lang.tr("Если размер <= КБ", "If size <= KB"),
                                        ConditionMode::OnlyFiles => lang.tr("Только файлы", "Only files"),
                                        ConditionMode::OnlyDirs => lang.tr("Только папки", "Only folders"),
                                    })
                                    .show_ui(ui, |ui| {
                                        needs_recalc |= ui.selectable_value(&mut self.condition_mode, ConditionMode::None, lang.tr("Для всех отмеченных", "All checked items")).changed();
                                        needs_recalc |= ui.selectable_value(&mut self.condition_mode, ConditionMode::ExtIs, lang.tr("Если расширение равно", "If extension is")).changed();
                                        needs_recalc |= ui.selectable_value(&mut self.condition_mode, ConditionMode::NameContains, lang.tr("Если имя содержит", "If name contains")).changed();
                                        needs_recalc |= ui.selectable_value(&mut self.condition_mode, ConditionMode::NameMatchesRegex, lang.tr("Если имя подходит под Regex", "If name matches Regex")).changed();
                                        needs_recalc |= ui.selectable_value(&mut self.condition_mode, ConditionMode::SizeGreaterKb, lang.tr("Если размер >= КБ", "If size >= KB")).changed();
                                        needs_recalc |= ui.selectable_value(&mut self.condition_mode, ConditionMode::SizeLessKb, lang.tr("Если размер <= КБ", "If size <= KB")).changed();
                                        needs_recalc |= ui.selectable_value(&mut self.condition_mode, ConditionMode::OnlyFiles, lang.tr("Только файлы", "Only files")).changed();
                                        needs_recalc |= ui.selectable_value(&mut self.condition_mode, ConditionMode::OnlyDirs, lang.tr("Только папки", "Only folders")).changed();
                                    });
                                if !matches!(self.condition_mode, ConditionMode::None | ConditionMode::OnlyFiles | ConditionMode::OnlyDirs) {
                                    needs_recalc |= ui
                                        .add(
                                            egui::TextEdit::singleline(&mut self.condition_arg)
                                                .hint_text(lang.tr("Значение условия...", "Condition value...")),
                                        )
                                        .changed();
                                }
                            });

                            ui.add_space(8.0);

                            // 1. Поиск и замена + доп. шаги
                            card_frame(is_dark).show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.horizontal_wrapped(|ui| {
                                    section_title(
                                        ui,
                                        lang.tr("1. Поиск и замена", "1. Find & Replace"),
                                        is_dark,
                                    );
                                    if ui.small_button("[?] Regex").clicked() {
                                        self.show_regex_help_modal = true;
                                    }
                                    if ui.small_button(lang.tr("➕ Шаг", "➕ Step")).clicked() {
                                        self.extra_replaces.push(ReplaceStep {
                                            find: String::new(),
                                            replace: String::new(),
                                            use_regex: false,
                                            case_sensitive: true,
                                        });
                                    }
                                });
                                ui.add_space(4.0);
                                ui.label(lang.tr("Найти текст:", "Find text:"));
                                ui.horizontal(|ui| {
                                    needs_recalc |= ui
                                        .add(egui::TextEdit::singleline(&mut self.find_str).desired_width((ui.available_width() - 32.0).max(110.0)))
                                        .changed();
                                    if !self.hist_find.is_empty() {
                                        ui.menu_button("🕘", |ui| {
                                            for h in &self.hist_find {
                                                if ui.button(h.as_str()).clicked() {
                                                    self.find_str = h.clone();
                                                    needs_recalc = true;
                                                    ui.close_menu();
                                                }
                                            }
                                        });
                                    }
                                });
                                ui.label(lang.tr("Заменить на:", "Replace with:"));
                                ui.horizontal(|ui| {
                                    needs_recalc |= ui
                                        .add(egui::TextEdit::singleline(&mut self.replace_str).desired_width((ui.available_width() - 32.0).max(110.0)))
                                        .changed();
                                    if !self.hist_replace.is_empty() {
                                        ui.menu_button("🕘", |ui| {
                                            for h in &self.hist_replace {
                                                if ui.button(h.as_str()).clicked() {
                                                    self.replace_str = h.clone();
                                                    needs_recalc = true;
                                                    ui.close_menu();
                                                }
                                            }
                                        });
                                    }
                                });
                                needs_recalc |= ui
                                    .checkbox(
                                        &mut self.use_regex,
                                        lang.tr(
                                            "Регулярные выражения (Regex)",
                                            "Use Regular Expressions",
                                        ),
                                    )
                                    .changed();
                                needs_recalc |= ui
                                    .checkbox(
                                        &mut self.case_sensitive,
                                        lang.tr("Учитывать регистр", "Case Sensitive"),
                                    )
                                    .changed();

                                let mut rm_step: Option<usize> = None;
                                for (idx, step) in self.extra_replaces.iter_mut().enumerate() {
                                    ui.separator();
                                    ui.push_id(format!("extra_rep_{}", idx), |ui| {
                                        ui.horizontal(|ui| {
                                            ui.weak(format!(
                                                "{} #{}",
                                                lang.tr("Шаг", "Step"),
                                                idx + 2
                                            ));
                                            if ui.small_button("✖").clicked() {
                                                rm_step = Some(idx);
                                            }
                                        });
                                        needs_recalc |= ui
                                            .add(
                                                egui::TextEdit::singleline(&mut step.find)
                                                    .hint_text(lang.tr("Найти...", "Find...")),
                                            )
                                            .changed();
                                        needs_recalc |= ui
                                            .add(
                                                egui::TextEdit::singleline(&mut step.replace)
                                                    .hint_text(lang.tr(
                                                        "Заменить на...",
                                                        "Replace...",
                                                    )),
                                            )
                                            .changed();
                                        ui.horizontal(|ui| {
                                            needs_recalc |=
                                                ui.checkbox(&mut step.use_regex, "Regex").changed();
                                            needs_recalc |= ui
                                                .checkbox(
                                                    &mut step.case_sensitive,
                                                    lang.tr("Регистр", "Case"),
                                                )
                                                .changed();
                                        });
                                    });
                                }
                                if let Some(idx) = rm_step {
                                    self.extra_replaces.remove(idx);
                                    needs_recalc = true;
                                }
                            });

                            ui.add_space(8.0);

                            // 2. Регистр, транслит и чистка
                            card_frame(is_dark).show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                section_title(
                                    ui,
                                    lang.tr(
                                        "2. Регистр, транслит и чистка",
                                        "2. Case, Translit & Clean",
                                    ),
                                    is_dark,
                                );
                                ui.add_space(4.0);
                                egui::ComboBox::from_id_salt("case_cb")
                                    .width(combo_w)
                                    .selected_text(match self.case_mode {
                                        CaseMode::None => {
                                            lang.tr("Не менять регистр", "Default (No change)")
                                        }
                                        CaseMode::Lower => lang.tr("все строчные", "lowercase"),
                                        CaseMode::Upper => lang.tr("ВСЕ ПРОПИСНЫЕ", "UPPERCASE"),
                                        CaseMode::Capitalize => lang.tr(
                                            "Первая буква заглавная",
                                            "Capitalize first letter",
                                        ),
                                        CaseMode::Title => {
                                            lang.tr("Каждое Слово С Заглавной", "Title Case Words")
                                        }
                                    })
                                    .show_ui(ui, |ui| {
                                        needs_recalc |= ui
                                            .selectable_value(
                                                &mut self.case_mode,
                                                CaseMode::None,
                                                lang.tr("Не менять регистр", "Default (No change)"),
                                            )
                                            .changed();
                                        needs_recalc |= ui
                                            .selectable_value(
                                                &mut self.case_mode,
                                                CaseMode::Lower,
                                                lang.tr("все строчные", "lowercase"),
                                            )
                                            .changed();
                                        needs_recalc |= ui
                                            .selectable_value(
                                                &mut self.case_mode,
                                                CaseMode::Upper,
                                                lang.tr("ВСЕ ПРОПИСНЫЕ", "UPPERCASE"),
                                            )
                                            .changed();
                                        needs_recalc |= ui
                                            .selectable_value(
                                                &mut self.case_mode,
                                                CaseMode::Capitalize,
                                                lang.tr(
                                                    "Первая буква заглавная",
                                                    "Capitalize first letter",
                                                ),
                                            )
                                            .changed();
                                        needs_recalc |= ui
                                            .selectable_value(
                                                &mut self.case_mode,
                                                CaseMode::Title,
                                                lang.tr(
                                                    "Каждое Слово С Заглавной",
                                                    "Title Case Words",
                                                ),
                                            )
                                            .changed();
                                    });

                                ui.add_space(4.0);
                                ui.label(lang.tr("Транслитерация:", "Transliteration:"));
                                egui::ComboBox::from_id_salt("translit_cb")
                                    .width(combo_w)
                                    .selected_text(match self.translit_mode {
                                        TranslitMode::None => lang.tr("Выключена", "Disabled"),
                                        TranslitMode::RuToLat => lang.tr(
                                            "Кириллица → Латиница (RU → LAT)",
                                            "Cyrillic → Latin (RU → LAT)",
                                        ),
                                        TranslitMode::LatToRu => lang.tr(
                                            "Латиница → Кириллица (LAT → RU)",
                                            "Latin → Cyrillic (LAT → RU)",
                                        ),
                                    })
                                    .show_ui(ui, |ui| {
                                        needs_recalc |= ui
                                            .selectable_value(
                                                &mut self.translit_mode,
                                                TranslitMode::None,
                                                lang.tr("Выключена", "Disabled"),
                                            )
                                            .changed();
                                        needs_recalc |= ui
                                            .selectable_value(
                                                &mut self.translit_mode,
                                                TranslitMode::RuToLat,
                                                lang.tr(
                                                    "Кириллица → Латиница (RU → LAT)",
                                                    "Cyrillic → Latin (RU → LAT)",
                                                ),
                                            )
                                            .changed();
                                        needs_recalc |= ui
                                            .selectable_value(
                                                &mut self.translit_mode,
                                                TranslitMode::LatToRu,
                                                lang.tr(
                                                    "Латиница → Кириллица (LAT → RU)",
                                                    "Latin → Cyrillic (LAT → RU)",
                                                ),
                                            )
                                            .changed();
                                    });

                                ui.add_space(4.0);
                                needs_recalc |= ui
                                    .checkbox(
                                        &mut self.sanitize_names,
                                        lang.tr(
                                            "Чистка имён (двойные пробелы и спецсимволы)",
                                            "Sanitize names (collapse spaces & bad chars)",
                                        ),
                                    )
                                    .changed();
                                needs_recalc |= ui
                                    .checkbox(
                                        &mut self.strip_brackets,
                                        lang.tr(
                                            "✂ Удалить текст в скобках (...) и [...]",
                                            "✂ Strip bracketed blocks (...) & [...]",
                                        ),
                                    )
                                    .changed();
                                needs_recalc |= ui
                                    .checkbox(
                                        &mut self.clean_release_tags,
                                        lang.tr(
                                            "🧹 Очистить торрент/релиз-теги (1080p, WEB-DL, x264...)",
                                            "🧹 Clean release tags (1080p, WEB-DL, x264, dots...)",
                                        ),
                                    )
                                    .changed();
                                needs_recalc |= ui
                                    .checkbox(
                                        &mut self.normalize_yo_e,
                                        lang.tr(
                                            "🔤 Ё → Е и типографика («» — … → \" - ...)",
                                            "🔤 Normalize Ё→Е & quotes/dashes",
                                        ),
                                    )
                                    .changed();
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(lang.tr("📅 Даты в имени:", "📅 Dates in name:"));
                                    ui.label(lang.tr("±дн:", "±days:"));
                                    needs_recalc |= ui
                                        .add(egui::DragValue::new(&mut self.date_in_name_shift_days).range(-3650..=3650))
                                        .changed();
                                    needs_recalc |= ui
                                        .checkbox(&mut self.date_in_name_reformat, "→ YYYY-MM-DD")
                                        .changed();
                                });
                                ui.horizontal(|ui| {
                                    ui.label(lang.tr("⇄ Обмен по разд.:", "⇄ Swap by delim:"));
                                    needs_recalc |= ui
                                        .add(
                                            egui::TextEdit::singleline(&mut self.swap_delimiter)
                                                .hint_text(" - ")
                                                .desired_width(60.0),
                                        )
                                        .changed();
                                    if ui.small_button(" - ").clicked() {
                                        self.swap_delimiter = if self.swap_delimiter == " - " {
                                            String::new()
                                        } else {
                                            " - ".to_string()
                                        };
                                        needs_recalc = true;
                                    }
                                });
                            });

                            ui.add_space(8.0);

                            // 3. Вставка, обрезка и Умные теги
                            card_frame(is_dark).show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                section_title(
                                    ui,
                                    lang.tr(
                                        "3. Вставка, обрезка и Умные теги",
                                        "3. Add, Trim & Smart Tags",
                                    ),
                                    is_dark,
                                );
                                ui.add_space(4.0);
                                egui::Grid::new("prefix_grid").num_columns(2).show(ui, |ui| {
                                    ui.label(lang.tr("Префикс:", "Prefix:"));
                                    ui.horizontal(|ui| {
                                        needs_recalc |= ui
                                            .add(egui::TextEdit::singleline(&mut self.prefix).desired_width((ui.available_width() - 32.0).max(90.0)))
                                            .changed();
                                        if !self.hist_prefix.is_empty() {
                                            ui.menu_button("🕘", |ui| {
                                                for h in &self.hist_prefix {
                                                    if ui.button(h.as_str()).clicked() {
                                                        self.prefix = h.clone();
                                                        needs_recalc = true;
                                                        ui.close_menu();
                                                    }
                                                }
                                            });
                                        }
                                    });
                                    ui.end_row();

                                    ui.label(lang.tr("Суффикс:", "Suffix:"));
                                    ui.horizontal(|ui| {
                                        needs_recalc |= ui
                                            .add(egui::TextEdit::singleline(&mut self.suffix).desired_width((ui.available_width() - 32.0).max(90.0)))
                                            .changed();
                                        if !self.hist_suffix.is_empty() {
                                            ui.menu_button("🕘", |ui| {
                                                for h in &self.hist_suffix {
                                                    if ui.button(h.as_str()).clicked() {
                                                        self.suffix = h.clone();
                                                        needs_recalc = true;
                                                        ui.close_menu();
                                                    }
                                                }
                                            });
                                        }
                                    });
                                    ui.end_row();

                                    ui.label(lang.tr("Вставить текст:", "Insert text:"));
                                    needs_recalc |=
                                        ui.text_edit_singleline(&mut self.insert_text).changed();
                                    ui.end_row();

                                    ui.label(lang.tr("На позицию:", "At index:"));
                                    ui.horizontal(|ui| {
                                        needs_recalc |= ui
                                            .add(
                                                egui::DragValue::new(&mut self.insert_pos)
                                                    .range(0..=200),
                                            )
                                            .changed();
                                        needs_recalc |= ui
                                            .checkbox(
                                                &mut self.insert_from_end,
                                                lang.tr("с конца", "from end"),
                                            )
                                            .changed();
                                    });
                                    ui.end_row();

                                    ui.label(lang.tr("Срезать слева:", "Trim left:"));
                                    needs_recalc |= ui
                                        .add(
                                            egui::DragValue::new(&mut self.trim_start)
                                                .range(0..=100),
                                        )
                                        .changed();
                                    ui.end_row();

                                    ui.label(lang.tr("Срезать справа:", "Trim right:"));
                                    needs_recalc |= ui
                                        .add(
                                            egui::DragValue::new(&mut self.trim_end)
                                                .range(0..=100),
                                        )
                                        .changed();
                                    ui.end_row();
                                });

                                ui.add_space(4.0);
                                ui.weak(lang.tr(
                                    "Фото EXIF, даты, размеры и хеши (в Префикс):",
                                    "Photo EXIF, dates, size & hashes (to Prefix):",
                                ));
                                ui.horizontal_wrapped(|ui| {
                                    for (tag, tip) in [
                                        ("{date}_", lang.tr("Дата изменения файла", "Modified date")),
                                        ("{exif_date}_", lang.tr("Дата съёмки фото EXIF", "EXIF capture date")),
                                        ("{exif_time}_", lang.tr("Время съёмки EXIF", "EXIF capture time")),
                                        ("{camera}_", lang.tr("Модель камеры EXIF", "EXIF camera model")),
                                        ("{lens}_", lang.tr("Модель объектива EXIF", "EXIF lens model")),
                                        ("{iso}_", lang.tr("Чувствительность ISO", "EXIF ISO")),
                                        ("{aperture}_", lang.tr("Диафрагма (f2.8)", "Aperture")),
                                        ("{shutter}_", lang.tr("Выдержка (1-500s)", "Shutter speed")),
                                        ("{parent}_", lang.tr("Родительская папка", "Parent folder")),
                                        ("{w}x{h}_", lang.tr("Разрешение фото/видео", "Photo/Video dimensions")),
                                        ("{size}_", lang.tr("Размер файла (15MB)", "File size tag")),
                                        ("{crc32}_", lang.tr("Контрольная сумма CRC32", "CRC32 hash")),
                                        ("{sha256_8}_", lang.tr("Первые 8 симв. SHA-256", "First 8 chars of SHA-256")),
                                        ("{city}_", lang.tr("Ближайший город по GPS EXIF", "Nearest city from EXIF GPS")),
                                        ("{country}_", lang.tr("Код страны по GPS EXIF", "Country code from EXIF GPS")),
                                        ("{gps}_", lang.tr("Координаты GPS", "GPS coordinates")),
                                        ("{exif_date|media_date|date}_", lang.tr("Fallback: дата EXIF → видео → файла", "Fallback: EXIF → media → file date")),
                                    ] {
                                        if ui.small_button(tag).on_hover_text(tip).clicked() {
                                            self.prefix.push_str(tag);
                                            needs_recalc = true;
                                        }
                                    }
                                });

                                ui.add_space(4.0);
                                ui.weak(lang.tr(
                                    "🎬 Видео-теги MediaInfo (в Суффикс):",
                                    "🎬 Video MediaInfo tags (to Suffix):",
                                ));
                                ui.horizontal_wrapped(|ui| {
                                    for (tag, tip) in [
                                        ("_{res}", lang.tr("Качество: 1080p, 2160p", "Quality tier")),
                                        ("_{vcodec}", lang.tr("Видеокодек: H264, HEVC, AV1", "Video codec")),
                                        ("_{fps}", lang.tr("Кадров/сек: 24fps, 60fps", "Frame rate")),
                                        ("_{acodec}", lang.tr("Аудиокодек: AAC, AC3, Opus", "Audio codec")),
                                        ("_{ach}", lang.tr("Каналы: 2.0, 5.1, 7.1", "Audio channels")),
                                        ("_{duration}", lang.tr("Длительность (04m35s)", "Duration")),
                                        ("_{bitrate}", lang.tr("Битрейт (12Mbps)", "Bitrate")),
                                        ("_{hdr}", lang.tr("HDR-формат (HDR10, HLG, DV)", "HDR format")),
                                        ("_{media_date}", lang.tr("Дата записи видео", "Video recorded date")),
                                        ("_{s_ep}", lang.tr("Сезон и серия (S01E05)", "Series tag (S01E05)")),
                                        ("_S{season}E{episode}", lang.tr("Сезон/серия раздельно", "Season & Episode")),
                                    ] {
                                        if ui.small_button(tag).on_hover_text(tip).clicked() {
                                            self.suffix.push_str(tag);
                                            needs_recalc = true;
                                        }
                                    }
                                });

                                ui.add_space(4.0);
                                ui.weak(lang.tr(
                                    "🎵 Аудио-теги (в Суффикс):",
                                    "🎵 Audio tags (to Suffix):",
                                ));
                                ui.horizontal_wrapped(|ui| {
                                    for (tag, tip) in [
                                        ("_{track}", lang.tr("Номер трека (01, 02)", "Track number")),
                                        ("_{artist}", lang.tr("Исполнитель", "Artist")),
                                        ("_{title}", lang.tr("Название трека", "Track title")),
                                        ("_{album}", lang.tr("Альбом", "Album")),
                                        ("_{audio_year}", lang.tr("Год релиза", "Release year")),
                                        ("_{genre}", lang.tr("Жанр", "Genre")),
                                        ("_{audio_bitrate}", lang.tr("Битрейт аудио", "Audio bitrate")),
                                        ("_{sample_rate}", lang.tr("Частота (44.1kHz)", "Sample rate")),
                                    ] {
                                        if ui.small_button(tag).on_hover_text(tip).clicked() {
                                            self.suffix.push_str(tag);
                                            needs_recalc = true;
                                        }
                                    }
                                });

                                ui.add_space(4.0);
                                ui.weak(lang.tr(
                                    "📄 Документы и ID (в Суффикс):",
                                    "📄 Document & ID tags (to Suffix):",
                                ));
                                ui.horizontal_wrapped(|ui| {
                                    for (tag, tip) in [
                                        ("_{doc_title}", lang.tr("Заголовок PDF/DOCX/MD", "Document title")),
                                        ("_{doc_author}", lang.tr("Автор документа", "Document author")),
                                        ("_{pages}p", lang.tr("Число страниц PDF/DOCX", "Page count")),
                                        ("_{rand4}", lang.tr("Уникальный 4-симв. ID файла", "4-char file ID")),
                                        ("_{uuid8}", lang.tr("Уникальный 8-симв. ID файла", "8-char file ID")),
                                    ] {
                                        if ui.small_button(tag).on_hover_text(tip).clicked() {
                                            self.suffix.push_str(tag);
                                            needs_recalc = true;
                                        }
                                    }
                                });
                            });

                            ui.add_space(8.0);

                            // 4. Нумерация
                            card_frame(is_dark).show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                section_title(
                                    ui,
                                    lang.tr(
                                        "4. Нумерация (по сортировке)",
                                        "4. Numbering (follows sort)",
                                    ),
                                    is_dark,
                                );
                                ui.add_space(4.0);
                                egui::ComboBox::from_id_salt("num_cb")
                                    .width(combo_w)
                                    .selected_text(match self.num_mode {
                                        NumMode::None => lang.tr("Выключена", "Disabled"),
                                        NumMode::Suffix => lang.tr(
                                            "В конец имени (Суффикс)",
                                            "Append to end (Suffix)",
                                        ),
                                        NumMode::Prefix => lang.tr(
                                            "В начало имени (Префикс)",
                                            "Prepend to start (Prefix)",
                                        ),
                                    })
                                    .show_ui(ui, |ui| {
                                        needs_recalc |= ui
                                            .selectable_value(
                                                &mut self.num_mode,
                                                NumMode::None,
                                                lang.tr("Выключена", "Disabled"),
                                            )
                                            .changed();
                                        needs_recalc |= ui
                                            .selectable_value(
                                                &mut self.num_mode,
                                                NumMode::Suffix,
                                                lang.tr(
                                                    "В конец имени (Суффикс)",
                                                    "Append to end (Suffix)",
                                                ),
                                            )
                                            .changed();
                                        needs_recalc |= ui
                                            .selectable_value(
                                                &mut self.num_mode,
                                                NumMode::Prefix,
                                                lang.tr(
                                                    "В начало имени (Префикс)",
                                                    "Prepend to start (Prefix)",
                                                ),
                                            )
                                            .changed();
                                    });

                                ui.horizontal_wrapped(|ui| {
                                    ui.label(lang.tr("Стиль:", "Style:"));
                                    egui::ComboBox::from_id_salt("num_style_cb")
                                        .width((combo_w - 60.0).max(120.0))
                                        .selected_text(match self.num_style {
                                            NumStyle::Digits => lang.tr("001, 002 (Цифры)", "001, 002 (Digits)"),
                                            NumStyle::AlphaUpper => "A, B, C ... Z, AA",
                                            NumStyle::AlphaLower => "a, b, c ... z, aa",
                                            NumStyle::RomanUpper => lang.tr("I, II, III, IV (Римские)", "I, II, III, IV (Roman)"),
                                        })
                                        .show_ui(ui, |ui| {
                                            needs_recalc |= ui.selectable_value(&mut self.num_style, NumStyle::Digits, lang.tr("001, 002 (Цифры)", "001, 002 (Digits)")).changed();
                                            needs_recalc |= ui.selectable_value(&mut self.num_style, NumStyle::AlphaUpper, "A, B, C ... Z, AA").changed();
                                            needs_recalc |= ui.selectable_value(&mut self.num_style, NumStyle::AlphaLower, "a, b, c ... z, aa").changed();
                                            needs_recalc |= ui.selectable_value(&mut self.num_style, NumStyle::RomanUpper, lang.tr("I, II, III, IV (Римские)", "I, II, III, IV (Roman)")).changed();
                                        });
                                });

                                ui.horizontal_wrapped(|ui| {
                                    ui.label(lang.tr("Старт:", "Start:"));
                                    needs_recalc |= ui
                                        .add(
                                            egui::DragValue::new(&mut self.num_start)
                                                .range(0..=99999),
                                        )
                                        .changed();
                                    ui.label(lang.tr("Шаг:", "Step:"));
                                    needs_recalc |= ui
                                        .add(
                                            egui::DragValue::new(&mut self.num_step).range(1..=1000),
                                        )
                                        .changed();
                                });

                                ui.horizontal_wrapped(|ui| {
                                    ui.label(lang.tr("Цифр (001):", "Zero pad:"));
                                    needs_recalc |= ui
                                        .add(egui::DragValue::new(&mut self.num_pad).range(1..=10))
                                        .changed();
                                    ui.label(lang.tr("Раздел.:", "Sep:"));
                                    needs_recalc |= ui
                                        .add(
                                            egui::TextEdit::singleline(&mut self.num_sep)
                                                .desired_width(38.0),
                                        )
                                        .changed();
                                });

                                needs_recalc |= ui
                                    .checkbox(
                                        &mut self.reset_num_per_dir,
                                        lang.tr(
                                            "Сброс счётчика в подпапках",
                                            "Reset counter per folder",
                                        ),
                                    )
                                    .changed();
                            });

                            ui.add_space(8.0);

                            // 5. Расширения файлов
                            card_frame(is_dark).show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                section_title(
                                    ui,
                                    lang.tr("5. Расширения файлов", "5. File Extensions"),
                                    is_dark,
                                );
                                ui.add_space(4.0);
                                egui::ComboBox::from_id_salt("ext_mode_cb")
                                    .width(combo_w)
                                    .selected_text(match self.ext_mode {
                                        ExtMode::Keep => lang.tr("Не менять", "Keep original"),
                                        ExtMode::Lower => {
                                            lang.tr("в строчные (.jpg)", "lowercase (.jpg)")
                                        }
                                        ExtMode::Upper => {
                                            lang.tr("В ПРОПИСНЫЕ (.JPG)", "UPPERCASE (.JPG)")
                                        }
                                        ExtMode::Remove => {
                                            lang.tr("Удалить расширение", "Remove extension")
                                        }
                                    })
                                    .show_ui(ui, |ui| {
                                        needs_recalc |= ui
                                            .selectable_value(
                                                &mut self.ext_mode,
                                                ExtMode::Keep,
                                                lang.tr("Не менять", "Keep original"),
                                            )
                                            .changed();
                                        needs_recalc |= ui
                                            .selectable_value(
                                                &mut self.ext_mode,
                                                ExtMode::Lower,
                                                lang.tr("в строчные (.jpg)", "lowercase (.jpg)"),
                                            )
                                            .changed();
                                        needs_recalc |= ui
                                            .selectable_value(
                                                &mut self.ext_mode,
                                                ExtMode::Upper,
                                                lang.tr("В ПРОПИСНЫЕ (.JPG)", "UPPERCASE (.JPG)"),
                                            )
                                            .changed();
                                        needs_recalc |= ui
                                            .selectable_value(
                                                &mut self.ext_mode,
                                                ExtMode::Remove,
                                                lang.tr("Удалить расширение", "Remove extension"),
                                            )
                                            .changed();
                                    });

                                ui.label(lang.tr(
                                    "Заменить расширение на (напр. jpg):",
                                    "Replace extension with (e.g. jpg):",
                                ));
                                needs_recalc |= ui.text_edit_singleline(&mut self.new_ext).changed();
                            });

                            ui.add_space(8.0);

                            // 6. Фильтры и исключения
                            card_frame(is_dark).show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                section_title(
                                    ui,
                                    lang.tr("6. Фильтры и исключения", "6. Advanced Filters"),
                                    is_dark,
                                );
                                ui.add_space(4.0);

                                ui.label(lang.tr(
                                    "Только расширения (jpg, png):",
                                    "Include extensions (jpg, png):",
                                ));
                                needs_recalc |=
                                    ui.text_edit_singleline(&mut self.ext_filter).changed();

                                ui.label(lang.tr(
                                    "Исключить расширения (tmp, bak):",
                                    "Exclude extensions (tmp, bak):",
                                ));
                                needs_recalc |= ui
                                    .text_edit_singleline(&mut self.ext_exclude_filter)
                                    .changed();

                                ui.label(lang.tr(
                                    "Исключить слова в имени (через запятую):",
                                    "Exclude words in name (comma-sep):",
                                ));
                                needs_recalc |= ui
                                    .text_edit_singleline(&mut self.exclude_words_filter)
                                    .changed();

                                ui.label(lang.tr("Фильтр по размеру:", "File size filter:"));
                                egui::ComboBox::from_id_salt("size_filter_cb")
                                    .width(combo_w)
                                    .selected_text(match self.size_filter_mode {
                                        SizeFilterMode::Any => lang.tr("Любой размер", "Any size"),
                                        SizeFilterMode::GreaterThanKB => {
                                            lang.tr("Больше чем (КБ)", "Greater than (KB)")
                                        }
                                        SizeFilterMode::LessThanKB => {
                                            lang.tr("Меньше чем (КБ)", "Less than (KB)")
                                        }
                                        SizeFilterMode::BetweenKB => {
                                            lang.tr("Диапазон (от / до КБ)", "Between (min / max KB)")
                                        }
                                    })
                                    .show_ui(ui, |ui| {
                                        needs_recalc |= ui
                                            .selectable_value(
                                                &mut self.size_filter_mode,
                                                SizeFilterMode::Any,
                                                lang.tr("Любой размер", "Any size"),
                                            )
                                            .changed();
                                        needs_recalc |= ui
                                            .selectable_value(
                                                &mut self.size_filter_mode,
                                                SizeFilterMode::GreaterThanKB,
                                                lang.tr("Больше чем (КБ)", "Greater than (KB)"),
                                            )
                                            .changed();
                                        needs_recalc |= ui
                                            .selectable_value(
                                                &mut self.size_filter_mode,
                                                SizeFilterMode::LessThanKB,
                                                lang.tr("Меньше чем (КБ)", "Less than (KB)"),
                                            )
                                            .changed();
                                        needs_recalc |= ui
                                            .selectable_value(
                                                &mut self.size_filter_mode,
                                                SizeFilterMode::BetweenKB,
                                                lang.tr(
                                                    "Диапазон (от / до КБ)",
                                                    "Between (min / max KB)",
                                                ),
                                            )
                                            .changed();
                                    });

                                if self.size_filter_mode != SizeFilterMode::Any {
                                    ui.horizontal_wrapped(|ui| {
                                        if self.size_filter_mode == SizeFilterMode::GreaterThanKB
                                            || self.size_filter_mode == SizeFilterMode::BetweenKB
                                        {
                                            ui.label(lang.tr("От (КБ):", "Min (KB):"));
                                            needs_recalc |= ui
                                                .add(
                                                    egui::DragValue::new(&mut self.size_min_kb)
                                                        .range(0..=10_000_000),
                                                )
                                                .changed();
                                        }
                                        if self.size_filter_mode == SizeFilterMode::LessThanKB
                                            || self.size_filter_mode == SizeFilterMode::BetweenKB
                                        {
                                            ui.label(lang.tr("До (КБ):", "Max (KB):"));
                                            needs_recalc |= ui
                                                .add(
                                                    egui::DragValue::new(&mut self.size_max_kb)
                                                        .range(1..=10_000_000),
                                                )
                                                .changed();
                                        }
                                    });
                                }
                            });

                            ui.add_space(8.0);

                            // 7. Безопасность, парные файлы, раскладка и порядок правил
                            card_frame(is_dark).show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                section_title(
                                    ui,
                                    lang.tr(
                                        "7. Безопасность, парные и раскладка",
                                        "7. Safety, Sidecars & Organize",
                                    ),
                                    is_dark,
                                );
                                ui.add_space(4.0);

                                needs_recalc |= ui
                                    .checkbox(
                                        &mut self.auto_suffix_duplicates,
                                        lang.tr(
                                            "🔢 Автосуффикс при дубликатах (_1, _2)",
                                            "🔢 Auto-suffix duplicate names (_1, _2)",
                                        ),
                                    )
                                    .changed();

                                needs_recalc |= ui
                                    .checkbox(
                                        &mut self.sync_sidecars,
                                        lang.tr(
                                            "📎 Парные файлы (.srt, .ass, .vtt, .xmp)",
                                            "📎 Sync sidecar files (.srt, .ass, .vtt, .xmp)",
                                        ),
                                    )
                                    .changed();

                                needs_recalc |= ui
                                    .checkbox(
                                        &mut self.organize_enabled,
                                        lang.tr(
                                            "📂 Раскладка файлов по подпапкам",
                                            "📂 Move files into subfolders (Organize)",
                                        ),
                                    )
                                    .changed();

                                if self.organize_enabled {
                                    ui.label(lang.tr("Шаблон подпапок:", "Subfolder template:"));
                                    needs_recalc |= ui
                                        .add(
                                            egui::TextEdit::singleline(&mut self.organize_template)
                                                .hint_text("{year}/{month}"),
                                        )
                                        .changed();
                                    ui.horizontal_wrapped(|ui| {
                                        for pat in [
                                            "{year}/{month}",
                                            "{exif_date}",
                                            "{media_date}/{res}",
                                            "{artist}/{album}",
                                        ] {
                                            if ui.small_button(pat).clicked() {
                                                self.organize_template = pat.to_string();
                                                needs_recalc = true;
                                            }
                                        }
                                    });
                                }

                                ui.add_space(4.0);
                                ui.collapsing(
                                    lang.tr("⚙ Порядок этапов (Pipeline)", "⚙ Rule Pipeline Order"),
                                    |ui| {
                                        let len = self.rule_order.len();
                                        let mut swap_pair: Option<(usize, usize)> = None;
                                        for i in 0..len {
                                            let stage = self.rule_order[i];
                                            ui.push_id(format!("pipe_stage_{}", i), |ui| {
                                                ui.horizontal(|ui| {
                                                    ui.label(format!(
                                                        "{}. {}",
                                                        i + 1,
                                                        stage.label(lang)
                                                    ));
                                                    if ui
                                                        .add_enabled(
                                                            i > 0,
                                                            egui::Button::new("▲").small(),
                                                        )
                                                        .clicked()
                                                    {
                                                        swap_pair = Some((i, i - 1));
                                                    }
                                                    if ui
                                                        .add_enabled(
                                                            i + 1 < len,
                                                            egui::Button::new("▼").small(),
                                                        )
                                                        .clicked()
                                                    {
                                                        swap_pair = Some((i, i + 1));
                                                    }
                                                });
                                            });
                                        }
                                        if let Some((a, b)) = swap_pair {
                                            self.rule_order.swap(a, b);
                                            needs_recalc = true;
                                        }
                                        if ui
                                            .small_button(lang.tr("↺ По умолчанию", "↺ Reset order"))
                                            .clicked()
                                        {
                                            self.rule_order = default_rule_order();
                                            needs_recalc = true;
                                        }
                                    },
                                );
                            });
                            ui.add_space(6.0);
                        });
                });
        }

        // --- ЦЕНТРАЛЬНАЯ ОБЛАСТЬ (1 ИЛИ 2 ПАНЕЛИ) ---
        egui::CentralPanel::default().show(ctx, |ui| {
            if settings_dirty {
                self.save_settings();
            }
            if trigger_update_check_now {
                self.trigger_update_check(ctx);
            }
            if trigger_dup_scan {
                self.start_duplicate_scan(ctx);
            }
            if let Some(target) = single_trash_target.take() {
                self.delete_paths_to_trash(vec![target], ctx);
            }
            if let Some(lt) = open_lister_target.take() {
                self.open_lister_on(lt);
            }
            if let Some((pane_idx, folder)) = navigate_to.take() {
                self.open_dir_in_pane(pane_idx, folder, ctx);
            } else if needs_reload {
                let active_idx = self.active_pane;
                self.reload_pane(active_idx, ctx);
            } else if needs_recalc {
                self.recalculate_all_panes();
            }

            if trigger_reset {
                self.reset_rules();
            }
            if trigger_apply && can_apply_now {
                self.apply_rename(ctx);
            }
            if trigger_undo {
                self.undo_rename(ctx);
            }

            if let Some((preset_name, folder_str)) = self.folder_rule_banner.clone() {
                card_frame(is_dark).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(
                            egui::Color32::from_rgb(55, 195, 150),
                            match lang {
                                Lang::Ru => format!(
                                    "💡 Для папки «{}» настроен пресет «{}»",
                                    folder_str, preset_name
                                ),
                                Lang::En => format!(
                                    "💡 Folder rule matched '{}' → Preset '{}'",
                                    folder_str, preset_name
                                ),
                            },
                        );
                        if ui
                            .small_button(lang.tr("⚡ Применить пресет", "⚡ Apply Preset"))
                            .clicked()
                        {
                            if let Some(p) = self
                                .user_presets
                                .iter()
                                .find(|x| x.title.eq_ignore_ascii_case(&preset_name))
                                .cloned()
                            {
                                self.apply_full_preset(&p);
                                self.recalculate_all_panes();
                            }
                            self.folder_rule_banner = None;
                        }
                        if ui.small_button("✖").clicked() {
                            self.folder_rule_banner = None;
                        }
                    });
                });
                ui.add_space(4.0);
            }

            if let Some((files, parent)) = self.dropped_files_pending.clone() {
                card_frame(is_dark).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(
                            egui::Color32::from_rgb(80, 195, 245),
                            match lang {
                                Lang::Ru => format!("📥 Перетащено файлов: {} шт.", files.len()),
                                Lang::En => format!("📥 Dropped files: {}", files.len()),
                            },
                        );
                        if ui
                            .small_button(lang.tr("📄 Загрузить только эти файлы", "📄 Load only dropped files"))
                            .clicked()
                        {
                            let use_mi = self.use_external_mediainfo;
                            let entries: Vec<FsEntry> = files
                                .iter()
                                .filter_map(|p| {
                                    scanner::build_fs_entry(&parent, p, 0, None, use_mi)
                                })
                                .collect();
                            self.load_search_results_to_pane(entries);
                            self.dropped_files_pending = None;
                        }
                        if ui
                            .small_button(lang.tr("📂 Открыть всю папку", "📂 Open parent folder"))
                            .clicked()
                        {
                            let ap = self.active_pane;
                            self.open_dir_in_pane(ap, parent, ctx);
                            self.dropped_files_pending = None;
                        }
                        if ui.small_button("✖").clicked() {
                            self.dropped_files_pending = None;
                        }
                    });
                });
                ui.add_space(4.0);
            }

            ui.horizontal_wrapped(|ui| {
                ui.heading(lang.tr("Файлы и папки для переименования", "Files to Rename"));
                ui.weak(if self.dual_pane {
                    lang.tr(
                        "• Клик — превью • Двойной клик по папке — войти • F5/F6 — копировать/перенести",
                        "• Click to preview • Double-click folder to open • F5/F6 copy/move",
                    )
                } else {
                    lang.tr(
                        "• Клик — превью • ✏ — правка строки • Двойной клик — открыть",
                        "• Click to preview • ✏ edit row • Double-click to open",
                    )
                });
            });
            ui.add_space(4.0);

            let use_diff = self.inline_diff;
            let organize_enabled = self.organize_enabled;
            let compare_active = self.compare_active;
            let show_ext_col = self.show_ext_col;
            let quick_view = self.quick_view;
            let dual_pane = self.dual_pane;
            let cur_active = self.active_pane;
            let selected_path_snap = self.selected_path.clone();
            let editing_path_snap = self.editing_row_path.clone();
            let mut editing_buf = self.editing_row_text.clone();
            let drives_snap = self.drives.clone();

            let mut all_actions: Vec<(usize, PaneActions)> = Vec::new();
            let mut qv_nav: Option<PathBuf> = None;
            let mut qv_open: Option<PathBuf> = None;
            let mut qv_lister: Option<PathBuf> = None;
            let mut qv_trash: Option<PathBuf> = None;

            if dual_pane {
                let preview_ref = &self.preview_state;
                let (left_slice, right_slice) = self.panes.split_at_mut(1);
                let left_pane = &mut left_slice[0];
                let right_pane = &mut right_slice[0];

                ui.columns(2, |cols| {
                    if quick_view && cur_active == 1 {
                        pane_card_frame(is_dark, false, true).show(&mut cols[0], |ui| {
                            section_title(ui, lang.tr("👁 Quick View (Ctrl+Q)", "👁 Quick View (Ctrl+Q)"), is_dark);
                            ui.separator();
                            render_preview_panel_body(
                                ui,
                                preview_ref,
                                &selected_path_snap,
                                lang,
                                is_dark,
                                true,
                                &mut qv_nav,
                                &mut qv_open,
                                &mut qv_lister,
                                &mut qv_trash,
                            );
                        });
                    } else {
                        let a0 = render_file_pane_ui(
                            &mut cols[0],
                            0,
                            left_pane,
                            true,
                            cur_active == 0,
                            is_dark,
                            lang,
                            use_diff,
                            organize_enabled,
                            compare_active,
                            show_ext_col,
                            &drives_snap,
                            &selected_path_snap,
                            &editing_path_snap,
                            &mut editing_buf,
                        );
                        all_actions.push((0, a0));
                    }

                    if quick_view && cur_active == 0 {
                        pane_card_frame(is_dark, false, true).show(&mut cols[1], |ui| {
                            section_title(ui, lang.tr("👁 Quick View (Ctrl+Q)", "👁 Quick View (Ctrl+Q)"), is_dark);
                            ui.separator();
                            render_preview_panel_body(
                                ui,
                                preview_ref,
                                &selected_path_snap,
                                lang,
                                is_dark,
                                true,
                                &mut qv_nav,
                                &mut qv_open,
                                &mut qv_lister,
                                &mut qv_trash,
                            );
                        });
                    } else {
                        let a1 = render_file_pane_ui(
                            &mut cols[1],
                            1,
                            right_pane,
                            true,
                            cur_active == 1,
                            is_dark,
                            lang,
                            use_diff,
                            organize_enabled,
                            compare_active,
                            show_ext_col,
                            &drives_snap,
                            &selected_path_snap,
                            &editing_path_snap,
                            &mut editing_buf,
                        );
                        all_actions.push((1, a1));
                    }
                });
            } else {
                let a0 = render_file_pane_ui(
                    ui,
                    0,
                    &mut self.panes[0],
                    false,
                    true,
                    is_dark,
                    lang,
                    use_diff,
                    organize_enabled,
                    false,
                    show_ext_col,
                    &drives_snap,
                    &selected_path_snap,
                    &editing_path_snap,
                    &mut editing_buf,
                );
                all_actions.push((0, a0));
            }

            if let Some(d) = qv_nav {
                self.open_dir_in_pane(cur_active, d, ctx);
            }
            if let Some(t) = qv_open {
                open_in_system(&t);
            }
            if let Some(t) = qv_lister {
                self.open_lister_on(t);
            }
            if let Some(t) = qv_trash {
                self.delete_paths_to_trash(vec![t], ctx);
            }

            if editing_path_snap.is_some() {
                self.editing_row_text = editing_buf;
            }

            for (pane_idx, act) in all_actions {
                if act.make_active && self.active_pane != pane_idx {
                    self.active_pane = pane_idx;
                    self.recalculate_pane(pane_idx);
                }
                if let Some(cidx) = act.set_cursor {
                    self.panes[pane_idx].cursor_idx = cidx;
                    self.panes[pane_idx].last_clicked_idx = Some(cidx);
                }
                if let Some(to_idx) = act.shift_range_to {
                    if let Some(from_idx) = self.panes[pane_idx].last_clicked_idx {
                        let lo = from_idx.min(to_idx);
                        let hi = from_idx.max(to_idx).min(self.panes[pane_idx].preview_rows.len().saturating_sub(1));
                        let paths: Vec<PathBuf> = self.panes[pane_idx].preview_rows[lo..=hi]
                            .iter()
                            .map(|r| r.old_path.clone())
                            .collect();
                        for p in paths {
                            self.panes[pane_idx].excluded_paths.remove(&p);
                        }
                        self.recalculate_pane(pane_idx);
                    }
                }
                if let Some(txt) = act.copy_text {
                    ctx.copy_text(txt);
                }
                if let Some((paths, is_cut)) = act.clip_copy_paths {
                    let _ = file_ops::clipboard_set_files(&paths, is_cut);
                }
                if act.clip_paste_here {
                    self.active_pane = pane_idx;
                    self.clipboard_paste_to_active_pane(ctx);
                }
                if let Some(lt) = act.lister_target {
                    self.open_lister_on(lt);
                }
                if let Some(rev) = act.reveal_target {
                    reveal_in_system(&rev);
                }
                if let Some(zp) = act.unpack_zip_target {
                    self.open_unpack_modal(zp);
                }
                if let Some(tp) = act.trash_target {
                    self.delete_paths_to_trash(vec![tp], ctx);
                }
                if act.history_back {
                    self.history_back(pane_idx, ctx);
                    continue;
                }
                if act.history_forward {
                    self.history_forward(pane_idx, ctx);
                    continue;
                }
                if act.new_tab {
                    self.new_tab_in_pane(pane_idx, ctx);
                    continue;
                }
                if let Some(ti) = act.switch_tab {
                    self.switch_tab_in_pane(pane_idx, ti, ctx);
                    continue;
                }
                if let Some(ti) = act.close_tab {
                    self.close_tab_in_pane(pane_idx, ti, ctx);
                    continue;
                }
                if act.exit_search_view {
                    if let Some(cur) = self.panes[pane_idx].current_dir.clone() {
                        self.open_dir_in_pane_internal(pane_idx, cur, false, true, false, ctx);
                    }
                    continue;
                }
                if let Some((p, txt)) = act.start_inline_edit {
                    self.editing_row_path = Some(p);
                    self.editing_row_text = txt;
                } else if let Some((p, txt)) = act.commit_inline_edit {
                    self.editing_row_path = None;
                    let clean = txt.trim().to_string();
                    if !clean.is_empty() {
                        self.panes[pane_idx].manual_overrides.insert(p, clean);
                    } else {
                        self.panes[pane_idx].manual_overrides.remove(&p);
                    }
                    self.recalculate_pane(pane_idx);
                } else if act.cancel_inline_edit {
                    self.editing_row_path = None;
                } else if let Some(p) = act.clear_manual_override {
                    self.panes[pane_idx].manual_overrides.remove(&p);
                    self.recalculate_pane(pane_idx);
                }

                if let Some(target) = act.open_sys_target {
                    open_sys_target = Some(target);
                }
                if let Some(target_path) = act.inspect_target {
                    inspect_target = Some(target_path);
                }
                if let Some(folder) = act.navigate_to {
                    self.open_dir_in_pane(pane_idx, folder, ctx);
                } else if act.reload {
                    self.reload_pane(pane_idx, ctx);
                } else if let Some(col_field) = act.clicked_sort_col {
                    if self.panes[pane_idx].sort_field == col_field {
                        self.panes[pane_idx].sort_asc = !self.panes[pane_idx].sort_asc;
                    } else {
                        self.panes[pane_idx].sort_field = col_field;
                        self.panes[pane_idx].sort_asc = true;
                    }
                    self.recalculate_pane(pane_idx);
                } else if let Some(select_all) = act.toggle_all {
                    let row_paths: Vec<PathBuf> = self.panes[pane_idx]
                        .preview_rows
                        .iter()
                        .map(|r| r.old_path.clone())
                        .collect();
                    if select_all {
                        for rp in row_paths {
                            self.panes[pane_idx].excluded_paths.remove(&rp);
                        }
                    } else {
                        for rp in row_paths {
                            self.panes[pane_idx].excluded_paths.insert(rp);
                        }
                    }
                    self.recalculate_pane(pane_idx);
                } else if let Some((path, include)) = act.toggled_item {
                    if include {
                        self.panes[pane_idx].excluded_paths.remove(&path);
                    } else {
                        self.panes[pane_idx].excluded_paths.insert(path);
                    }
                    self.recalculate_pane(pane_idx);
                } else if act.needs_recalc {
                    self.recalculate_pane(pane_idx);
                }
            }

            if let Some(target) = open_sys_target.take() {
                open_in_system(&target);
            }
            if let Some(target_path) = inspect_target.take() {
                self.select_for_preview(target_path, ctx);
            }
        });
    }
}
