//! The stock screen's company view (`InfoScreen::StockView`) drawn on the notepad of the
//! `stockdtl.win` art, as the original's `0x4c33e0` does: the company between two logos, the six
//! per-share rows with their graph-colour boxes, the largest shareholders with portraits, the
//! graph of the ticked rows over the years (`0x46f010`) and the Previous / Next links.
//!
//! Positions are the original's, in frame pixels relative to the notepad (`Image 1900`).

use rt2_ui::{Align, Anchor, Color, Fill, Fit, Kind, Layout, NodeId, Ui, game_font};

use super::AppState;
use super::info_ui::Content;
use crate::info::stockview::{GRAPH_GROUP, StockGraph};
use crate::info::{Block, Page};
use crate::text::id as lng;

/// Graph-colour box of row `i` toggles that row's line.
pub(super) const A_STOCK_GRAPH: u32 = 6340;
pub(super) const A_STOCK_VIEW_PREV: u32 = 6350;
pub(super) const A_STOCK_VIEW_NEXT: u32 = 6351;

/// Rows drawn on a fresh view (`0x4c55a8`: share price and earnings per share).
pub(super) const GRAPH_DEFAULT: [bool; 6] = [true, false, false, true, false, false];

const INK: Color = Color::rgb(0x24, 0x1c, 0x12);
/// The links' olive (Previous / Next).
const LINK: Color = Color::rgb(0x5a, 0x50, 0x10);

/// Line colours of the six rows (`0x550050`, three 5-bit channels each).
const LINE_RGB5: [[u8; 3]; 6] = [
    [0x00, 0x00, 0x10],
    [0x00, 0x10, 0x00],
    [0x14, 0x00, 0x00],
    [0x12, 0x0c, 0x00],
    [0x10, 0x00, 0x10],
    [0x00, 0x18, 0x0e],
];
/// Horizontal grid lines (`0x4f96e0(0x14)`: grey 20 of 31).
const GRID_RGB5: u8 = 0x14;

fn rgb5(c: [u8; 3]) -> Color {
    let f = |v: u8| ((u32::from(v) * 255 + 15) / 31) as u8;
    Color::rgb(f(c[0]), f(c[1]), f(c[2]))
}

fn label(text: String, size: f32, color: Color, align: Align, wrap: bool) -> Kind {
    Kind::Label {
        text,
        font: game_font(7).with_size(size),
        color,
        align,
        wrap,
    }
}

/// Estimated advance of a line in the script face (no text measuring in the UI kit).
fn script_width(text: &str, size: f32) -> f32 {
    text.chars().count() as f32 * size * 0.43
}

/// Rows of a page table block, `(cells…)`.
fn table_rows(b: Option<&Block>) -> Vec<Vec<String>> {
    match b {
        Some(Block::Table { table, .. }) => table.rows.iter().cloned().collect(),
        _ => Vec::new(),
    }
}

/// Ticks of one axis (`0x46ee30`): the larger end of the range is brought into 10..100 by powers
/// of ten and rounded up to 16, 20, 40, 60, 80 or 100; four steps of a quarter of it, or, when the
/// range also has the other sign, two steps each way of half of it. Returns (bottom, top).
pub(super) fn axis_range(lo: f64, hi: f64) -> (f64, f64) {
    let (a, b) = (lo.abs(), hi.abs());
    let (mut big, mut small) = (a.max(b), a.min(b));
    let mut scale = 1.0;
    if big > 0.0 {
        while big <= 10.0 {
            big *= 10.0;
            small *= 10.0;
            scale *= 0.1;
        }
        while big >= 100.0 {
            big *= 0.1;
            small *= 0.1;
            scale *= 10.0;
        }
    }
    let top = match big {
        v if v > 80.0 => 100.0,
        v if v > 60.0 => 80.0,
        v if v > 40.0 => 60.0,
        v if v > 20.0 => 40.0,
        v if v > 16.0 => 20.0,
        _ => 16.0,
    };
    let mut step = top * 0.25;
    let (mut n_big, mut n_small) = (4.0, 0.0);
    if small > 0.0 {
        step *= 2.0;
        n_big = 2.0;
        n_small = 2.0;
    }
    step *= scale;
    if a <= b {
        (-n_small * step, n_big * step)
    } else {
        (-n_big * step, n_small * step)
    }
}

fn thousands(v: i64) -> String {
    let d = v.to_string();
    let mut out = String::new();
    for (i, c) in d.chars().enumerate() {
        if i > 0 && (d.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Axis label: dollars (`0x475da0`) for the money groups, a number and "%" for the return.
fn axis_text(v: f64, percent: bool) -> String {
    let whole = v.trunc();
    let frac = (v - whole).abs();
    let num = if frac > 0.05 {
        format!("{:.1}", v.abs())
    } else {
        thousands(whole.abs() as i64)
    };
    let sign = if v < 0.0 { "-" } else { "" };
    if percent {
        format!("{sign}{num}%")
    } else {
        format!("{sign}${num}")
    }
}

impl AppState {
    /// Renders `InfoScreen::StockView(slot)` on the stock notepad; `false` when the art is absent.
    pub(super) fn build_stock_view_art(
        &mut self,
        ui: &mut Ui,
        slot: u32,
        content: Option<&Content>,
    ) -> bool {
        let Some(Content::Page(page)) = content else {
            return false;
        };
        let (graph, logo, holders, prev, next) = self
            .with_info(|info| {
                let holders: Vec<Option<usize>> = info
                    .largest_shareholders(slot)
                    .into_iter()
                    .map(|(p, _)| info.player_portrait(p))
                    .collect();
                let (prev, next) = info.stock_view_neighbours(slot);
                (
                    info.stock_view_graph(slot),
                    info.company_logo(slot),
                    holders,
                    prev,
                    next,
                )
            })
            .unwrap_or((None, 0, Vec::new(), None, None));
        if self.dialog_art.stock.frame.is_none() {
            return false;
        }
        let Some((root, s)) = self.stock_frame(ui) else {
            return false;
        };
        let [pad_x, pad_y, _, _] = self.dialog_art.stock.r_pad;
        let at = |x: f32, y: f32, w: f32, h: f32| {
            Layout::at(Anchor::TopLeft, w * s, h * s).offset((pad_x + x) * s, (pad_y + y) * s)
        };
        let size = (16.5 * s).round().max(9.0);
        self.view_heading_and_logos(ui, root, &page, logo, &at, size, s);

        // Headings (`0x4f3180` style 4: centred on the box's last line, underlined).
        let heads: [(u32, &str, f32, f32, f32); 4] = [
            (231, "Per Share Data", 10.0, 240.0, 0.0),
            (232, "Graph Color", 224.0, 80.0, 0.0),
            (233, "Largest Shareholders", 344.0, 140.0, 0.0),
            (44, "Shares Owned", 489.0, 100.0, 0.0),
        ];
        for (id, fb, x, w, _) in heads {
            let text = self.texts.get(id, fb);
            let words: Vec<&str> = text.split_whitespace().collect();
            let lines: Vec<String> =
                if text.chars().count() as f32 * size * 0.55 <= w * s || words.len() < 2 {
                    vec![text.clone()]
                } else {
                    let cut = words.len() / 2;
                    vec![words[..cut].join(" "), words[cut..].join(" ")]
                };
            let line_h = 19.0;
            let mut y = 60.0 + 30.0 - line_h * lines.len() as f32;
            for l in &lines {
                ui.add(
                    root,
                    label(l.clone(), size, INK, Align::Center, false),
                    at(x, y, w, line_h),
                );
                let lw = script_width(l, size) / s;
                ui.add(
                    root,
                    Kind::Panel {
                        fill: Fill::Solid(INK),
                    },
                    at(x + (w - lw) / 2.0, y + line_h - 2.0, lw, 1.0),
                );
                y += line_h;
            }
        }

        // The six rows: label left, value right in one 240 x 20 box, then the colour box.
        let rows = table_rows(page.left.first());
        let ticked = self.stock_graph;
        for (i, r) in rows.iter().take(6).enumerate() {
            let y = 104.0 + 24.0 * i as f32;
            let (k, v) = (
                r.first().cloned().unwrap_or_default(),
                r.get(1).cloned().unwrap_or_default(),
            );
            ui.add(
                root,
                label(k, size, INK, Align::Left, false),
                at(10.0, y, 240.0, 20.0),
            );
            ui.add(
                root,
                label(v, size, INK, Align::Right, false),
                at(10.0, y, 240.0, 20.0),
            );
            self.view_colour_box(ui, root, i, ticked[i], &at, s);
        }

        // Largest shareholders (40 apart from y 97), then Other Investors at y 225.
        let held = table_rows(page.right.first());
        let named = held.len().saturating_sub(1);
        for (k, r) in held.iter().enumerate() {
            let (y, portrait) = if k < named {
                (97.0 + 40.0 * k as f32, holders.get(k).copied().flatten())
            } else {
                (217.0, Some(0))
            };
            if let Some(sprite) =
                portrait.and_then(|p| self.icons.brand.small_portraits.get(p).copied().flatten())
            {
                ui.add(
                    root,
                    Kind::Image {
                        sprite,
                        fit: Fit::Contain,
                    },
                    // Centred in the 40 x 40 box at (317, y - 2).
                    at(323.0, y + 1.5, 28.0, 33.0),
                );
            }
            let name = r.first().cloned().unwrap_or_default();
            let shares = r.get(1).cloned().unwrap_or_default();
            if k < named {
                // Wrapped names are top-aligned in the UI kit; one line is centred in the box.
                let one_line = script_width(&name, size) <= 135.0 * s;
                let (ny, nh) = if one_line { (y, 36.0) } else { (y + 1.0, 36.0) };
                ui.add(
                    root,
                    label(name, size, INK, Align::Left, !one_line),
                    at(357.0, ny, 135.0, nh),
                );
                ui.add(
                    root,
                    label(shares, size, INK, Align::Right, false),
                    at(502.0, y, 60.0, 36.0),
                );
            } else {
                ui.add(
                    root,
                    label(name, size, INK, Align::Left, false),
                    at(357.0, 225.0, 205.0, 20.0),
                );
                ui.add(
                    root,
                    label(shares, size, INK, Align::Right, false),
                    at(357.0, 225.0, 205.0, 20.0),
                );
            }
        }

        if let Some(g) = graph {
            self.view_graph(ui, root, &g, ticked, &at, s);
        }

        // Previous / Next: underlined links under the graph.
        for (target, id, fb, cx, action) in [
            (prev, lng::PREVIOUS, "Previous", 142.0, A_STOCK_VIEW_PREV),
            (next, 301, "Next", 461.0, A_STOCK_VIEW_NEXT),
        ] {
            if target.is_none() {
                continue;
            }
            let text = self.texts.get(id, fb).replace('&', "");
            let lw = script_width(&text, size) / s;
            ui.add(
                root,
                label(text, size, LINK, Align::Center, false),
                at(cx - 50.0, 416.0, 100.0, 20.0),
            );
            ui.add(
                root,
                Kind::Panel {
                    fill: Fill::Solid(LINK),
                },
                at(cx - lw / 2.0, 434.0, lw, 1.0),
            );
            ui.add(
                root,
                Kind::Hotspot {
                    action,
                    on: false,
                    enabled: true,
                },
                at(cx - lw / 2.0 - 4.0, 414.0, lw + 8.0, 24.0),
            );
        }

        let status = self.texts.a("Backspace: back   Esc: close");
        self.stock_footer(ui, root, s, status);
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn view_heading_and_logos(
        &self,
        ui: &mut Ui,
        root: NodeId,
        page: &Page,
        logo: usize,
        at: &dyn Fn(f32, f32, f32, f32) -> Layout,
        size: f32,
        s: f32,
    ) {
        let _ = s;
        ui.add(
            root,
            label(page.title.clone(), size, INK, Align::Center, false),
            at(190.0, 10.0, 197.0, 30.0),
        );
        if let Some(sprite) = self.icons.brand.small_logos.get(logo).copied().flatten() {
            // Centred in 40 x 40 boxes at (140, 5) and (396, 5).
            for x in [143.0, 399.0] {
                ui.add(
                    root,
                    Kind::Image {
                        sprite,
                        fit: Fit::Contain,
                    },
                    at(x, 7.5, 34.0, 35.0),
                );
            }
        }
    }

    /// A 19 x 19 box at (256, 103 + 24 i); a ticked one shows a short line of the row's colour.
    fn view_colour_box(
        &self,
        ui: &mut Ui,
        root: NodeId,
        i: usize,
        on: bool,
        at: &dyn Fn(f32, f32, f32, f32) -> Layout,
        s: f32,
    ) {
        let (x, y) = (256.0, 103.0 + 24.0 * i as f32);
        let px = 1.0_f32.max(1.0 / s);
        for (bx, by, bw, bh) in [
            (x, y, 19.0, px),
            (x, y + 19.0 - px, 19.0, px),
            (x, y, px, 19.0),
            (x + 19.0 - px, y, px, 19.0),
        ] {
            ui.add(
                root,
                Kind::Panel {
                    fill: Fill::Solid(INK),
                },
                at(bx, by, bw, bh),
            );
        }
        if on {
            let c = rgb5(LINE_RGB5[i]);
            ui.add(
                root,
                Kind::Panel {
                    fill: Fill::Solid(c),
                },
                at(x + 4.0, y + 9.0, 11.0, 1.0),
            );
            ui.add(
                root,
                Kind::Panel {
                    fill: Fill::Solid(c),
                },
                at(x + 8.0, y + 8.0, 3.0, 3.0),
            );
        }
        ui.add(
            root,
            Kind::Hotspot {
                action: A_STOCK_GRAPH + i as u32,
                on: false,
                enabled: true,
            },
            at(x, y, 19.0, 19.0),
        );
    }

    /// The graph (`0x46f010`): plot box (69, 276) to (506, 378) on the notepad, the first axis
    /// group's labels on the left with grid lines, the second's on the right, years under it.
    fn view_graph(
        &self,
        ui: &mut Ui,
        root: NodeId,
        g: &StockGraph,
        ticked: [bool; 6],
        at: &dyn Fn(f32, f32, f32, f32) -> Layout,
        s: f32,
    ) {
        const PX: f32 = 69.0;
        const PY: f32 = 276.0;
        const PW: usize = 437;
        const PH: usize = 102;
        let n = g.values[0].len();
        let size = (13.0 * s).round().max(8.0);

        // Axes: the first ticked row's group, then the next different group; a third group is
        // drawn on its own scale without labels.
        let shown: Vec<usize> = (0..6).filter(|&m| ticked[m]).collect();
        let mut axis_groups: Vec<u8> = Vec::new();
        let mut axis_of = [2usize; 6];
        for &m in &shown {
            let gr = GRAPH_GROUP[m];
            let a = match axis_groups.iter().position(|&x| x == gr) {
                Some(a) => a,
                None if axis_groups.len() < 2 => {
                    axis_groups.push(gr);
                    axis_groups.len() - 1
                }
                None => 2,
            };
            axis_of[m] = a.min(2);
        }
        // Ranges include 0 (`local_50` starts at 0).
        let mut range = [(0.0f64, 0.0f64); 2];
        for &m in &shown {
            let a = axis_of[m];
            if a < 2 {
                for v in g.values[m].iter().flatten() {
                    range[a].0 = range[a].0.min(*v);
                    range[a].1 = range[a].1.max(*v);
                }
            }
        }
        // Dollars left, cents right: the right axis is the left one times 0.1.
        let linked = axis_groups.len() == 2 && axis_groups[0] == 0 && axis_groups[1] == 1;
        if linked {
            range[0].1 = range[0].1.max(range[1].1 / 0.1);
            range[0].0 = range[0].0.min(range[1].0 / 0.1);
            range[1] = (range[0].0 * 0.1, range[0].1 * 0.1);
        }
        let mut axes = [(0.0, 1.0); 2];
        for a in 0..axis_groups.len() {
            let (mut lo, mut hi) = range[a];
            if hi - lo < 4.0 {
                lo -= 0.01;
                hi += 0.01;
            }
            axes[a] = axis_range(lo, hi);
        }
        if linked {
            axes[1] = (axes[0].0 * 0.1, axes[0].1 * 0.1);
        }

        // Raster: grid lines, the lines, a frame.
        let mut cells = vec![Color(0, 0, 0, 0); PW * PH];
        let grid = rgb5([GRID_RGB5; 3]);
        let row_of = |v: f64, (lo, hi): (f64, f64)| -> f32 {
            let t = if hi > lo { (v - lo) / (hi - lo) } else { 0.0 };
            ((1.0 - t) * (PH as f64 - 1.0)) as f32
        };
        if !axis_groups.is_empty() {
            for t in 1..4 {
                let y = (PH - 1) * t / 4;
                for x in 0..PW {
                    cells[y * PW + x] = grid;
                }
            }
        }
        let mut plot = |x0: f32, y0: f32, x1: f32, y1: f32, c: Color| {
            let steps = ((x1 - x0).abs().max((y1 - y0).abs()).ceil() as usize).max(1);
            for k in 0..=steps {
                let t = k as f32 / steps as f32;
                let (x, y) = (x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
                let (xi, yi) = (x.round() as i64, y.round() as i64);
                if (0..PW as i64).contains(&xi) && (0..PH as i64).contains(&yi) {
                    cells[yi as usize * PW + xi as usize] = c;
                }
            }
        };
        for &m in &shown {
            let a = axis_of[m];
            let scale = if a < 2 {
                axes[a]
            } else {
                let lo = g.values[m].iter().flatten().fold(0.0f64, |l, &v| l.min(v));
                let hi = g.values[m].iter().flatten().fold(0.0f64, |h, &v| h.max(v));
                (lo, if hi > lo { hi } else { lo + 1.0 })
            };
            let c = rgb5(LINE_RGB5[m]);
            let xs = |i: usize| (PW as f32 - 1.0) * i as f32 / (n.max(2) - 1) as f32;
            for i in 1..n {
                if let (Some(v0), Some(v1)) = (g.values[m][i - 1], g.values[m][i]) {
                    plot(xs(i - 1), row_of(v0, scale), xs(i), row_of(v1, scale), c);
                }
            }
        }
        for x in 0..PW {
            cells[x] = INK;
            cells[(PH - 1) * PW + x] = INK;
        }
        for y in 0..PH {
            cells[y * PW] = INK;
            cells[y * PW + PW - 1] = INK;
        }
        ui.add(
            root,
            Kind::Cells {
                cols: PW,
                rows: PH,
                colors: std::sync::Arc::new(cells),
                action: 0,
            },
            at(PX, PY, PW as f32, PH as f32),
        );

        // Axis labels: five on each axis that has a group.
        for (a, &gr) in axis_groups.iter().enumerate() {
            let (lo, hi) = axes[a];
            for t in 0..=4 {
                let v = lo + (hi - lo) * f64::from(t) / 4.0;
                let y = PY + (PH as f32 - 1.0) * (4 - t) as f32 / 4.0 - 9.0;
                let text = axis_text(v, gr == 3);
                if a == 0 {
                    ui.add(
                        root,
                        label(text, size, INK, Align::Right, false),
                        at(PX - 64.0, y, 60.0, 18.0),
                    );
                } else {
                    ui.add(
                        root,
                        label(text, size, INK, Align::Left, false),
                        at(PX + PW as f32 + 4.0, y, 60.0, 18.0),
                    );
                }
            }
        }
        // Years, one under each column, with a short tick.
        for i in 0..n {
            let x = PX + (PW as f32 - 1.0) * i as f32 / (n.max(2) - 1) as f32;
            ui.add(
                root,
                label(
                    (g.first_year + i as i32).to_string(),
                    size,
                    INK,
                    Align::Center,
                    false,
                ),
                at(x - 30.0, PY + PH as f32 + 2.0, 60.0, 15.0),
            );
            ui.add(
                root,
                Kind::Panel {
                    fill: Fill::Solid(INK),
                },
                at(x, PY + PH as f32 - 4.0, 1.0, 4.0),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axis_ranges_match_the_night2ex_frames() {
        // Nottingham Northern: price up to $54, earnings up to $7.5 (x10 = 75 on the left).
        assert_eq!(axis_range(0.0, 75.0), (0.0, 80.0));
        // CSX: earnings from about -$1 to $11 (x10): +-160 in steps of 80.
        assert_eq!(axis_range(-10.0, 110.0), (-160.0, 160.0));
        // Small values scale down.
        assert_eq!(axis_range(0.0, 3.0), (0.0, 4.0));
    }

    #[test]
    fn line_colours_are_the_tables() {
        assert_eq!(rgb5(LINE_RGB5[0]), Color::rgb(0, 0, 132));
        assert_eq!(rgb5(LINE_RGB5[3]), Color::rgb(148, 99, 0));
    }
}
