//! Milestone 16: Persistent User Settings (`saves/settings.cfg`),
//! In-Game Pause Menu (`Esc`), Audio/Video/Gameplay Settings Modal,
//! Clickable Bottom Quick-Action Dock, and Underwater/Wading HUD Veil.

use crate::rpg_ui::{
    RpgUiAssets, COL_BORDER, COL_CREAM, COL_CYAN, COL_GOLD, COL_GREEN, COL_HIGHLIGHT, COL_MUTED,
    COL_PANEL_BG, COL_PANEL_DARK,
};
use std::fs;
use std::path::Path;
use wiz8_render::ui2d::{Ui2dRenderer, UiDrawCall, UiTheme, VIRTUAL_HEIGHT, VIRTUAL_WIDTH};

pub const SETTINGS_PATH: &str = "saves/settings.cfg";
pub const SETTINGS_ROW_COUNT: usize = 13;
const SETTINGS_ROW_Y0: f32 = 64.0;
const SETTINGS_ROW_STEP: f32 = 25.5;

pub const PAUSE_MENU_ITEMS: [&str; 6] = [
    "Resume Adventure",
    "Save / Load Game  [F8]",
    "Settings (Audio, Video & Controls)",
    "Controls & Keybindings  [H]",
    "Return to Main Menu",
    "Quit WizRusty8",
];

/// Compact clickable Quick-Action Dock along the bottom of the 3D HUD.
pub const ACTION_DOCK_BUTTONS: [(&str, &str); 10] = [
    ("Inv", "E"),
    ("Spl", "B"),
    ("Map", "V"),
    ("Frm", "Y"),
    ("Qst", "L"),
    ("Alc", "X"),
    ("Skl", "Z"),
    ("Rst", "R"),
    ("Sav", "F8"),
    ("Mnu", "Esc"),
];

#[derive(Debug, Clone)]
pub struct UserSettings {
    pub master_volume: f32,
    pub music_volume: f32,
    pub sfx_volume: f32,
    pub ambient_volume: f32,
    pub fov_deg: f32,
    pub fog_enabled: bool,
    pub day_night_cycle: bool,
    pub ui_theme: UiTheme,
    pub mouse_sensitivity: f32,
    pub invert_y: bool,
    pub head_bob: bool,
    pub show_minimap: bool,
    pub show_action_bar: bool,
}

impl Default for UserSettings {
    fn default() -> Self {
        Self {
            master_volume: 0.70,
            music_volume: 0.60,
            sfx_volume: 0.80,
            ambient_volume: 0.45,
            fov_deg: 65.0,
            fog_enabled: true,
            day_night_cycle: true,
            ui_theme: UiTheme::Vector,
            mouse_sensitivity: 1.0,
            invert_y: false,
            head_bob: true,
            show_minimap: true,
            show_action_bar: true,
        }
    }
}

impl UserSettings {
    pub fn load() -> Self {
        Self::load_from_path(Path::new(SETTINGS_PATH))
    }

    pub fn load_from_path(path: &Path) -> Self {
        let mut s = Self::default();
        let Ok(text) = fs::read_to_string(path) else {
            return s;
        };
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let k = k.trim();
            let v = v.trim();
            match k {
                "master_volume" => {
                    if let Ok(x) = v.parse::<f32>() {
                        s.master_volume = x.clamp(0.0, 1.0);
                    }
                }
                "music_volume" => {
                    if let Ok(x) = v.parse::<f32>() {
                        s.music_volume = x.clamp(0.0, 1.0);
                    }
                }
                "sfx_volume" => {
                    if let Ok(x) = v.parse::<f32>() {
                        s.sfx_volume = x.clamp(0.0, 1.0);
                    }
                }
                "ambient_volume" => {
                    if let Ok(x) = v.parse::<f32>() {
                        s.ambient_volume = x.clamp(0.0, 1.0);
                    }
                }
                "fov_deg" => {
                    if let Ok(x) = v.parse::<f32>() {
                        s.fov_deg = x.clamp(55.0, 85.0);
                    }
                }
                "fog_enabled" => s.fog_enabled = v == "true" || v == "1",
                "day_night_cycle" => s.day_night_cycle = v == "true" || v == "1",
                "ui_theme" => s.ui_theme = UiTheme::from_config_key(v),
                "mouse_sensitivity" => {
                    if let Ok(x) = v.parse::<f32>() {
                        s.mouse_sensitivity = x.clamp(0.5, 2.0);
                    }
                }
                "invert_y" => s.invert_y = v == "true" || v == "1",
                "head_bob" => s.head_bob = v == "true" || v == "1",
                "show_minimap" => s.show_minimap = v == "true" || v == "1",
                "show_action_bar" => s.show_action_bar = v == "true" || v == "1",
                _ => {}
            }
        }
        s
    }

    pub fn save(&self) {
        let _ = self.save_to_path(Path::new(SETTINGS_PATH));
    }

    pub fn save_to_path(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let body = format!(
            "master_volume={:.2}\n\
             music_volume={:.2}\n\
             sfx_volume={:.2}\n\
             ambient_volume={:.2}\n\
             fov_deg={:.1}\n\
             fog_enabled={}\n\
             day_night_cycle={}\n\
             ui_theme={}\n\
             mouse_sensitivity={:.2}\n\
             invert_y={}\n\
             head_bob={}\n\
             show_minimap={}\n\
             show_action_bar={}\n",
            self.master_volume,
            self.music_volume,
            self.sfx_volume,
            self.ambient_volume,
            self.fov_deg,
            self.fog_enabled,
            self.day_night_cycle,
            self.ui_theme.config_key(),
            self.mouse_sensitivity,
            self.invert_y,
            self.head_bob,
            self.show_minimap,
            self.show_action_bar,
        );
        fs::write(path, body)
    }

    /// Adjusts setting row `0..13` by `delta` (`-1` or `+1`, or toggle for booleans).
    pub fn adjust_row(&mut self, row: usize, delta: isize) {
        let step = delta.signum() as f32;
        let dir = if delta < 0 { -1 } else { 1 };
        match row {
            0 => self.master_volume = (self.master_volume + step * 0.05).clamp(0.0, 1.0),
            1 => self.music_volume = (self.music_volume + step * 0.05).clamp(0.0, 1.0),
            2 => self.sfx_volume = (self.sfx_volume + step * 0.05).clamp(0.0, 1.0),
            3 => self.ambient_volume = (self.ambient_volume + step * 0.05).clamp(0.0, 1.0),
            4 => self.fov_deg = (self.fov_deg + step * 2.5).clamp(55.0, 85.0),
            5 => self.fog_enabled = !self.fog_enabled,
            6 => self.day_night_cycle = !self.day_night_cycle,
            7 => self.ui_theme = self.ui_theme.cycle(dir),
            8 => self.mouse_sensitivity = (self.mouse_sensitivity + step * 0.10).clamp(0.5, 2.0),
            9 => self.invert_y = !self.invert_y,
            10 => self.head_bob = !self.head_bob,
            11 => self.show_minimap = !self.show_minimap,
            12 => self.show_action_bar = !self.show_action_bar,
            _ => {}
        }
    }
}

/// Renders the centered In-Game Pause Menu (`Esc`).
pub fn build_pause_menu_modal<'a>(
    draws: &mut Vec<UiDrawCall<'a>>,
    ui: &'a Ui2dRenderer,
    assets: &'a RpgUiAssets,
    selected_row: usize,
    level_name: &str,
) {
    // Soft dark scrim behind the pause menu
    draws.push(ui.rect(0.0, 0.0, 532.0, VIRTUAL_HEIGHT, [0.02, 0.02, 0.04, 0.55]));
    ui.push_panel(draws, 118.0, 96.0, 304.0, 272.0, COL_PANEL_DARK, COL_GOLD);
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_large,
        178.0,
        108.0,
        1.0,
        COL_GOLD,
        "GAME PAUSED",
    );
    let short_lvl = level_name
        .rsplit('/')
        .next()
        .unwrap_or(level_name)
        .trim_end_matches(".PVL");
    let sub = format!("Zone: {short_lvl}   [Up/Dn + Enter | Click]");
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 134.0, 134.0, 1.0, COL_MUTED, &sub);

    for (i, label) in PAUSE_MENU_ITEMS.iter().enumerate() {
        let y = 156.0 + (i as f32) * 32.0;
        let selected = i == selected_row;
        let bg = if selected {
            COL_HIGHLIGHT
        } else {
            [0.06, 0.06, 0.10, 0.85]
        };
        let border = if selected { COL_GOLD } else { COL_BORDER };
        let txt_col = if selected { COL_GOLD } else { COL_CREAM };
        ui.push_panel(draws, 134.0, y, 272.0, 26.0, bg, border);
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 146.0, y + 7.0, 1.0, txt_col, label);
    }
}

/// Hit-tests the Pause Menu rows (`0..6`).
pub fn hit_test_pause_menu(vx: f32, vy: f32) -> Option<usize> {
    if !(134.0..=406.0).contains(&vx) || !(156.0..=348.0).contains(&vy) {
        return None;
    }
    let idx = ((vy - 156.0) / 32.0) as usize;
    if idx < PAUSE_MENU_ITEMS.len() {
        Some(idx)
    } else {
        None
    }
}

/// Renders the Audio, Video & Gameplay Settings modal (usable both over Main Menu and in-game).
pub fn build_settings_modal<'a>(
    draws: &mut Vec<UiDrawCall<'a>>,
    ui: &'a Ui2dRenderer,
    assets: &'a RpgUiAssets,
    settings: &UserSettings,
    selected_row: usize,
    muted: bool,
    from_main_menu: bool,
) {
    let panel_x = if from_main_menu { 64.0 } else { 20.0 };
    let panel_w = 504.0;
    if from_main_menu {
        draws.push(ui.rect(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT, [0.02, 0.02, 0.04, 0.68]));
    } else {
        draws.push(ui.rect(0.0, 0.0, 532.0, VIRTUAL_HEIGHT, [0.02, 0.02, 0.04, 0.55]));
    }
    ui.push_panel(draws, panel_x, 34.0, panel_w, 412.0, COL_PANEL_DARK, COL_GOLD);
    let hdr = if muted {
        "SETTINGS  [AUDIO MUTED - Press M]   [Left/Right or Click | Esc Close]"
    } else {
        "SETTINGS (Audio, Video & Gameplay)   [Left/Right or Click | Esc Close]"
    };
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_small,
        panel_x + 12.0,
        44.0,
        1.0,
        COL_GOLD,
        hdr,
    );

    enum RowVal {
        Slider { frac: f32, text: String },
        Toggle(bool),
        Choice(&'static str),
    }

    let rows: [(&str, &str, RowVal); SETTINGS_ROW_COUNT] = [
        (
            "AUDIO",
            "Master Volume",
            RowVal::Slider {
                frac: settings.master_volume,
                text: format!("{:>3}%", (settings.master_volume * 100.0).round() as i32),
            },
        ),
        (
            "",
            "Music Volume",
            RowVal::Slider {
                frac: settings.music_volume,
                text: format!("{:>3}%", (settings.music_volume * 100.0).round() as i32),
            },
        ),
        (
            "",
            "Sound Effects (SFX)",
            RowVal::Slider {
                frac: settings.sfx_volume,
                text: format!("{:>3}%", (settings.sfx_volume * 100.0).round() as i32),
            },
        ),
        (
            "",
            "Ambient Soundscapes",
            RowVal::Slider {
                frac: settings.ambient_volume,
                text: format!("{:>3}%", (settings.ambient_volume * 100.0).round() as i32),
            },
        ),
        (
            "VIDEO",
            "Field of View (FOV)",
            RowVal::Slider {
                frac: (settings.fov_deg - 55.0) / 30.0,
                text: format!("{:.0} deg", settings.fov_deg),
            },
        ),
        ("", "Atmospheric Fog", RowVal::Toggle(settings.fog_enabled)),
        (
            "",
            "Dynamic Sky Day/Night",
            RowVal::Toggle(settings.day_night_cycle),
        ),
        (
            "",
            "HUD & UI Style",
            RowVal::Choice(settings.ui_theme.label()),
        ),
        (
            "GAME",
            "Mouse Look Sensitivity",
            RowVal::Slider {
                frac: (settings.mouse_sensitivity - 0.5) / 1.5,
                text: format!("{:.1}x", settings.mouse_sensitivity),
            },
        ),
        ("", "Invert Mouse Y-Axis", RowVal::Toggle(settings.invert_y)),
        ("", "Walking Head-Bob", RowVal::Toggle(settings.head_bob)),
        ("", "Corner Minimap", RowVal::Toggle(settings.show_minimap)),
        (
            "",
            "Bottom Action Dock",
            RowVal::Toggle(settings.show_action_bar),
        ),
    ];

    for (i, (sec, label, val)) in rows.iter().enumerate() {
        let y = SETTINGS_ROW_Y0 + (i as f32) * SETTINGS_ROW_STEP;
        let selected = i == selected_row;
        let row_bg = if selected {
            COL_HIGHLIGHT
        } else if i % 2 == 1 {
            [1.0, 1.0, 1.0, 0.03]
        } else {
            [0.0, 0.0, 0.0, 0.0]
        };
        if row_bg[3] > 0.0 {
            draws.push(ui.rect(panel_x + 8.0, y - 2.0, panel_w - 16.0, 22.0, row_bg));
        }
        if !sec.is_empty() {
            Ui2dRenderer::push_text_shadow(
                draws,
                &assets.font_small,
                panel_x + 12.0,
                y + 4.0,
                1.0,
                COL_CYAN,
                sec,
            );
        }
        let lbl_col = if selected { COL_GOLD } else { COL_CREAM };
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            panel_x + 64.0,
            y + 4.0,
            1.0,
            lbl_col,
            label,
        );

        let ctrl_x = panel_x + 270.0;
        match val {
            RowVal::Slider { frac, text } => {
                // [-] button
                ui.push_panel(draws, ctrl_x, y, 22.0, 19.0, COL_PANEL_BG, COL_BORDER);
                Ui2dRenderer::push_text_shadow(
                    draws,
                    &assets.font_small,
                    ctrl_x + 7.0,
                    y + 3.5,
                    1.0,
                    COL_GOLD,
                    "-",
                );
                // Bar
                let bar_x = ctrl_x + 26.0;
                let bar_w = 112.0;
                draws.push(ui.rect(bar_x, y + 3.5, bar_w, 12.0, [0.12, 0.13, 0.18, 0.95]));
                draws.push(ui.rect(
                    bar_x + 1.0,
                    y + 4.5,
                    (bar_w - 2.0) * frac.clamp(0.0, 1.0),
                    10.0,
                    if selected { COL_GOLD } else { COL_CYAN },
                ));
                // [+] button
                let plus_x = bar_x + bar_w + 4.0;
                ui.push_panel(draws, plus_x, y, 22.0, 19.0, COL_PANEL_BG, COL_BORDER);
                Ui2dRenderer::push_text_shadow(
                    draws,
                    &assets.font_small,
                    plus_x + 6.0,
                    y + 3.5,
                    1.0,
                    COL_GOLD,
                    "+",
                );
                // Numeric readout
                Ui2dRenderer::push_text_shadow(
                    draws,
                    &assets.font_small,
                    plus_x + 28.0,
                    y + 3.5,
                    1.0,
                    COL_CREAM,
                    text,
                );
            }
            RowVal::Toggle(on) => {
                let (bg, border, col, txt) = if *on {
                    ([0.08, 0.24, 0.12, 0.90], COL_GREEN, COL_GREEN, "ON")
                } else {
                    ([0.16, 0.10, 0.10, 0.85], COL_MUTED, COL_MUTED, "OFF")
                };
                ui.push_panel(draws, ctrl_x, y, 76.0, 19.0, bg, border);
                Ui2dRenderer::push_text_shadow(
                    draws,
                    &assets.font_small,
                    ctrl_x + 24.0,
                    y + 3.5,
                    1.0,
                    col,
                    txt,
                );
            }
            RowVal::Choice(label) => {
                // [<] button
                ui.push_panel(draws, ctrl_x, y, 22.0, 19.0, COL_PANEL_BG, COL_BORDER);
                Ui2dRenderer::push_text_shadow(
                    draws,
                    &assets.font_small,
                    ctrl_x + 7.0,
                    y + 3.5,
                    1.0,
                    COL_GOLD,
                    "<",
                );
                // Active theme pill
                let pill_x = ctrl_x + 26.0;
                let pill_w = 138.0;
                ui.push_panel(
                    draws,
                    pill_x,
                    y,
                    pill_w,
                    19.0,
                    [0.08, 0.10, 0.16, 0.92],
                    if selected { COL_GOLD } else { COL_CYAN },
                );
                Ui2dRenderer::push_text_shadow(
                    draws,
                    &assets.font_small,
                    pill_x + 8.0,
                    y + 3.5,
                    1.0,
                    if selected { COL_GOLD } else { COL_CREAM },
                    label,
                );
                // [>] button
                let next_x = pill_x + pill_w + 4.0;
                ui.push_panel(draws, next_x, y, 22.0, 19.0, COL_PANEL_BG, COL_BORDER);
                Ui2dRenderer::push_text_shadow(
                    draws,
                    &assets.font_small,
                    next_x + 7.0,
                    y + 3.5,
                    1.0,
                    COL_GOLD,
                    ">",
                );
            }
        }
    }

    // Footer buttons: [Reset Defaults] and [Save & Close]
    let fy = 410.0;
    ui.push_panel(draws, panel_x + 14.0, fy, 140.0, 24.0, COL_PANEL_BG, COL_BORDER);
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_small,
        panel_x + 26.0,
        fy + 6.0,
        1.0,
        COL_CREAM,
        "Reset Defaults",
    );
    ui.push_panel(draws, panel_x + 350.0, fy, 140.0, 24.0, [0.10, 0.22, 0.12, 0.92], COL_GREEN);
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_small,
        panel_x + 374.0,
        fy + 6.0,
        1.0,
        COL_GREEN,
        "Save & Close",
    );
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsClick {
    Adjust { row: usize, delta: isize },
    ResetDefaults,
    Close,
}

/// Hit-tests the Settings modal.
pub fn hit_test_settings(vx: f32, vy: f32, from_main_menu: bool) -> Option<SettingsClick> {
    let panel_x = if from_main_menu { 64.0 } else { 20.0 };
    let panel_w = 504.0;
    if vx < panel_x || vx > panel_x + panel_w || !(34.0..=446.0).contains(&vy) {
        return None;
    }
    // Footer buttons
    if (410.0..=434.0).contains(&vy) {
        if vx >= panel_x + 14.0 && vx <= panel_x + 154.0 {
            return Some(SettingsClick::ResetDefaults);
        }
        if vx >= panel_x + 350.0 && vx <= panel_x + 490.0 {
            return Some(SettingsClick::Close);
        }
    }
    // Setting rows (`y = SETTINGS_ROW_Y0 + i*SETTINGS_ROW_STEP`)
    let rows_bottom = SETTINGS_ROW_Y0 + (SETTINGS_ROW_COUNT as f32) * SETTINGS_ROW_STEP;
    if (SETTINGS_ROW_Y0 - 2.0..=rows_bottom).contains(&vy) {
        let row = ((vy - (SETTINGS_ROW_Y0 - 2.0)) / SETTINGS_ROW_STEP) as usize;
        if row < SETTINGS_ROW_COUNT {
            let ctrl_x = panel_x + 270.0;
            let delta = if vx >= ctrl_x && vx <= ctrl_x + 24.0 {
                -1
            } else if row == 7 {
                // Choice row: [<] at ctrl_x..+22, pill at +26..+164, [>] at +168..+190
                if vx < ctrl_x + 24.0 { -1 } else { 1 }
            } else if vx >= ctrl_x + 140.0 && vx <= ctrl_x + 166.0 {
                1
            } else if vx >= ctrl_x + 26.0 && vx < ctrl_x + 82.0 {
                -1
            } else {
                1
            };
            return Some(SettingsClick::Adjust { row, delta });
        }
    }
    None
}

/// Renders the compact clickable Bottom Quick-Action Dock on the 3D HUD.
pub fn push_action_dock<'a>(
    draws: &mut Vec<UiDrawCall<'a>>,
    ui: &'a Ui2dRenderer,
    assets: &'a RpgUiAssets,
    hovered_idx: Option<usize>,
) {
    let start_x = 10.0f32;
    let y = 454.0f32;
    let btn_w = 50.0f32;
    let gap = 2.0f32;
    if ui.theme() == UiTheme::Classic {
        if let Some(ref plate) = assets.classic_hud.textbox_back {
            draws.push(UiDrawCall::sprite(plate, 4.0, 450.0, 526.0, 28.0));
        }
    }
    for (i, (short, key)) in ACTION_DOCK_BUTTONS.iter().enumerate() {
        let x = start_x + (i as f32) * (btn_w + gap);
        let hovered = hovered_idx == Some(i);
        let bg = if hovered {
            COL_HIGHLIGHT
        } else {
            [0.04, 0.04, 0.07, 0.82]
        };
        let border = if hovered { COL_GOLD } else { COL_BORDER };
        let col = if hovered { COL_GOLD } else { COL_CREAM };
        ui.push_panel(draws, x, y, btn_w, 20.0, bg, border);
        let lbl = format!("{short}:{key}");
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, x + 3.0, y + 5.0, 1.0, col, &lbl);
    }
}

/// Hit-tests the Bottom Quick-Action Dock buttons (`0..10`).
pub fn hit_test_action_dock(vx: f32, vy: f32) -> Option<usize> {
    if !(454.0..=474.0).contains(&vy) || !(10.0..=530.0).contains(&vx) {
        return None;
    }
    let idx = ((vx - 10.0) / 52.0) as usize;
    if idx < ACTION_DOCK_BUTTONS.len() {
        Some(idx)
    } else {
        None
    }
}

/// Renders an underwater teal-blue screen tint veil and `[UNDERWATER]` / `[WADING]` HUD badge.
pub fn push_water_overlay<'a>(
    draws: &mut Vec<UiDrawCall<'a>>,
    ui: &'a Ui2dRenderer,
    assets: &'a RpgUiAssets,
    underwater: bool,
    wading: bool,
) {
    if underwater {
        draws.push(ui.rect(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT, [0.04, 0.28, 0.38, 0.24]));
        ui.push_panel(draws, 240.0, 32.0, 92.0, 20.0, [0.04, 0.16, 0.22, 0.86], COL_CYAN);
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            247.0,
            37.0,
            1.0,
            COL_CYAN,
            "UNDERWATER",
        );
    } else if wading {
        ui.push_panel(draws, 260.0, 32.0, 72.0, 20.0, [0.04, 0.14, 0.18, 0.82], COL_CYAN);
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            270.0,
            37.0,
            1.0,
            COL_CYAN,
            "WADING",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_cfg_roundtrips_cleanly() {
        let mut s = UserSettings::default();
        s.adjust_row(0, -2);
        s.adjust_row(4, 1);
        s.adjust_row(5, 1);
        s.adjust_row(7, 1); // Vector -> Classic
        s.adjust_row(10, 1); // Head-bob toggle
        let tmp = std::env::temp_dir().join("wizrusty8_test_settings.cfg");
        s.save_to_path(&tmp).expect("write settings");
        let loaded = UserSettings::load_from_path(&tmp);
        let _ = fs::remove_file(&tmp);
        assert!((loaded.master_volume - s.master_volume).abs() < 0.02);
        assert!((loaded.fov_deg - s.fov_deg).abs() < 0.2);
        assert_eq!(loaded.fog_enabled, s.fog_enabled);
        assert_eq!(loaded.ui_theme, UiTheme::Classic);
        assert_eq!(loaded.head_bob, s.head_bob);
    }
}
