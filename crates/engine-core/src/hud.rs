//! The match display of `--fighter` mode (spec 007, T-643): damage and
//! lives per player, and the result when the match is over.

use imgui::{DrawListMut, FontId, Ui};

/// One player's part of the display.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerHud {
    pub player: u8,
    pub damage: f32,
    pub stocks: u8,
    /// Lives at the start, so lost ones show as empty.
    pub max_stocks: u8,
}

/// What to show this frame.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Hud {
    pub players: Vec<PlayerHud>,
    /// Large text in the middle: the countdown, or the result.
    pub banner: Option<String>,
    /// A press now starts a rematch.
    pub can_rematch: bool,
}

type Color = [f32; 4];

/// Design height: sizes below are pixels in a window this tall.
const DESIGN_HEIGHT: f32 = 1080.0;
const PANEL: [f32; 2] = [270.0, 150.0];
const PANEL_GAP: f32 = 120.0;
const MARGIN: f32 = 30.0;
pub const PLAYER_COLORS: [Color; 4] = [
    [0.95, 0.35, 0.30, 1.0],
    [0.35, 0.60, 1.00, 1.0],
    [0.98, 0.80, 0.25, 1.0],
    [0.40, 0.85, 0.45, 1.0],
];

/// White at 0%, through yellow at 60%, to red from 150%.
pub fn damage_color(damage: f32) -> Color {
    const YELLOW: [f32; 3] = [1.0, 0.85, 0.2];
    const RED: [f32; 3] = [0.9, 0.1, 0.1];
    let (from, to, t) = if damage < 60.0 {
        ([1.0; 3], YELLOW, damage / 60.0)
    } else {
        (YELLOW, RED, (damage - 60.0) / 90.0)
    };
    let t = t.clamp(0.0, 1.0);
    let c = |i: usize| from[i] + (to[i] - from[i]) * t;
    [c(0), c(1), c(2), 1.0]
}

/// The left edge of panel `i` of `n`, centred in a window `width` wide.
pub fn panel_x(i: usize, n: usize, width: f32, scale: f32) -> f32 {
    let step = (PANEL[0] + PANEL_GAP) * scale;
    let total = step * n as f32 - PANEL_GAP * scale;
    (width - total) / 2.0 + step * i as f32
}

/// The font whose size is nearest to `size` pixels.
fn nearest_font(fonts: &[(f32, FontId)], size: f32) -> Option<FontId> {
    fonts
        .iter()
        .min_by(|a, b| (a.0 - size).abs().total_cmp(&(b.0 - size).abs()))
        .map(|f| f.1)
}

/// Text with a dark outline, readable over any background; `x` is its
/// centre.
fn text(ui: &Ui, draw: &DrawListMut<'_>, font: Option<FontId>, x: f32, y: f32, c: Color, s: &str) {
    let _font = font.map(|f| ui.push_font(f));
    let [w, h] = ui.calc_text_size(s);
    let (x, y) = ((x - w / 2.0).round(), y.round());
    let o = (h / 18.0).round().max(1.0);
    for (dx, dy) in [(-o, 0.0), (o, 0.0), (0.0, -o), (0.0, o), (o, o)] {
        draw.add_text([x + dx, y + dy], [0.0, 0.0, 0.0, 0.85], s);
    }
    draw.add_text([x, y], c, s);
}

/// Draw over the scene, under the debug window.
pub fn draw(ui: &Ui, fonts: &[(f32, FontId)], hud: &Hud) {
    let [width, height] = ui.io().display_size;
    let scale = (height / DESIGN_HEIGHT).min(width / DESIGN_HEIGHT);
    let font = |size: f32| nearest_font(fonts, size * scale);
    let draw = ui.get_background_draw_list();

    for (i, p) in hud.players.iter().enumerate() {
        let x = panel_x(i, hud.players.len(), width, scale);
        let y = height - (PANEL[1] + MARGIN) * scale;
        let (w, h) = (PANEL[0] * scale, PANEL[1] * scale);
        let color = PLAYER_COLORS[p.player as usize % PLAYER_COLORS.len()];
        let centre = x + w / 2.0;
        draw.add_rect([x, y], [x + w, y + h], [0.05, 0.05, 0.10, 0.6])
            .filled(true)
            .build();
        draw.add_rect([x, y], [x + w, y + 6.0 * scale], color)
            .filled(true)
            .build();

        let out = p.stocks == 0;
        let (label, label_color) = if out {
            ("OUT".to_string(), [0.6, 0.6, 0.6, 1.0])
        } else {
            (format!("{:.0}%", p.damage.floor()), damage_color(p.damage))
        };
        // The bitmap font has no bold, so the name stays small beside it.
        text(
            ui,
            &draw,
            font(39.0),
            x + 36.0 * scale,
            y + 16.0 * scale,
            color,
            &format!("P{}", p.player + 1),
        );
        text(
            ui,
            &draw,
            font(78.0),
            centre + 24.0 * scale,
            y + 22.0 * scale,
            label_color,
            &label,
        );

        let (size, step) = (20.0 * scale, 32.0 * scale);
        let row = step * p.max_stocks as f32 - (step - size);
        for n in 0..p.max_stocks {
            let a = [
                centre - row / 2.0 + step * n as f32,
                y + h - size - 14.0 * scale,
            ];
            let b = [a[0] + size, a[1] + size];
            let fill = if n < p.stocks {
                color
            } else {
                [0.2, 0.2, 0.25, 0.8]
            };
            draw.add_rect(a, b, fill).filled(true).build();
            draw.add_rect(a, b, [0.0, 0.0, 0.0, 0.9]).build();
        }
    }

    if let Some(banner) = &hud.banner {
        let (x, y) = (width / 2.0, height * 0.28);
        // The countdown is short, so it can be larger than the result.
        let size = if banner.len() <= 3 { 208.0 } else { 104.0 };
        text(ui, &draw, font(size), x, y, [1.0, 0.95, 0.6, 1.0], banner);
        if hud.can_rematch {
            let s = "Press attack or jump to play again";
            text(ui, &draw, font(39.0), x, y + 130.0 * scale, [1.0; 4], s);
        }
    }
}

/// "3", "2", "1" for a countdown of `total` frames, `frame` of them gone.
pub fn countdown_text(frame: u16, total: u16) -> String {
    let left = total.saturating_sub(frame) as u32;
    (left * 3).div_ceil(total.max(1) as u32).max(1).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damage_goes_from_white_to_red() {
        assert_eq!(damage_color(0.0), [1.0; 4]);
        assert_eq!(damage_color(150.0), damage_color(999.0));
        let (low, high) = (damage_color(30.0), damage_color(120.0));
        assert!(low[1] > high[1] && low[0] > 0.9);
    }

    #[test]
    fn the_countdown_gives_each_number_the_same_time() {
        let shown: Vec<String> = (0..135).map(|f| countdown_text(f, 135)).collect();
        for (n, text) in ["3", "2", "1"].iter().enumerate() {
            assert!(shown[n * 45..(n + 1) * 45].iter().all(|s| s == text));
        }
    }

    #[test]
    fn panels_are_centred_and_do_not_overlap() {
        for n in 1..=4 {
            let left = panel_x(0, n, 1920.0, 1.0);
            let right = panel_x(n - 1, n, 1920.0, 1.0) + PANEL[0];
            assert!((left - (1920.0 - right)).abs() < 0.01, "{n} players");
            assert!(left >= 0.0);
        }
        assert!(panel_x(1, 2, 1920.0, 1.0) >= panel_x(0, 2, 1920.0, 1.0) + PANEL[0]);
    }
}
