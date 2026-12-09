//! The stock screen's Personal page (`InfoScreen::Stock`, Personal tab) drawn on the notepad of
//! the `stockdtl.win` art, as the original's `0x4c40e0` does: the shown player's portrait, name,
//! cash, stocks and total (and the purchasing power when margin trading is on), the small
//! portraits of the players in the game (a click shows that player's holdings), then one row per
//! company with its logo, price, shares owned, their value and the Buy / Sell / View links, a page
//! of 4 to 6 rows at a time with Previous / Next.
//!
//! Positions are the original's, in frame pixels relative to the notepad (`Image 1900`).

use rt2_ui::{Align, Anchor, Color, Fill, Fit, Kind, Layout, Ui, game_font};

use super::AppState;
use super::Screen;
use crate::info::money;

pub(super) const A_SL_BUY: u32 = 6400;
pub(super) const A_SL_SELL: u32 = 6410;
pub(super) const A_SL_VIEW: u32 = 6420;
pub(super) const A_SL_ROW: u32 = 6430;
pub(super) const A_SL_PERSON: u32 = 6440;
pub(super) const A_SL_PREV: u32 = 6480;
pub(super) const A_SL_NEXT: u32 = 6481;

const INK: Color = Color::rgb(0x24, 0x1c, 0x12);
/// `[C5]`: a negative figure.
const INK_NEG: Color = Color::rgb(0x98, 0x1c, 0x18);
/// The links' olive (Buy / Sell / View, Previous / Next).
const LINK: Color = Color::rgb(0x5a, 0x50, 0x10);

/// Width of the notepad the page is laid out on (`Image 1900`).
const PAD_W: f32 = 577.0;
const PAD_H: f32 = 446.0;
/// A text line of the page's script face.
const LINE: f32 = 19.0;
/// Row pitch of the company rows.
const ROW: f32 = 41.0;

fn label(text: String, size: f32, color: Color, align: Align) -> Kind {
    Kind::Label {
        text,
        font: game_font(7).with_size(size),
        color,
        align,
        wrap: false,
    }
}

/// Estimated advance of a line in the script face (no text measuring in the UI kit).
fn script_width(text: &str, size: f32) -> f32 {
    text.chars().count() as f32 * size * 0.43
}

/// Rows a page holds (`0x4c5581`): 6, or 5 with margin trading or more than 16 players, 4 with
/// more than 24.
pub(super) fn rows_per_page(players: usize, margin: bool) -> usize {
    match players {
        0..=16 if margin => 5,
        0..=16 => 6,
        17..=24 => 5,
        _ => 4,
    }
}

/// Height of the header above the column titles (`0x4c40e0`): 90, 131 with margin trading or
/// more than 16 players (a third row of portraits), 172 with more than 24.
pub(super) fn header_height(players: usize, margin: bool) -> f32 {
    match players {
        0..=16 if margin => 131.0,
        0..=16 => 90.0,
        17..=24 => 131.0,
        _ => 172.0,
    }
}

/// Top left of small portrait `i` of `n`: up to 8 a row, 37 apart, the rows centred over x 264
/// to 560 and 40 apart, one row 20 lower than the first of several.
pub(super) fn portrait_at(i: usize, n: usize) -> (f32, f32) {
    let rows = n.saturating_sub(1) / 8 + 1;
    let per_row = n.saturating_sub(1) / rows + 1;
    let x = ((8 - per_row.min(8)) * 37 / 2 + 264 + (i % per_row) * 37) as f32;
    let y = (if rows == 1 { 20 } else { 0 } + 8 + (i / per_row) * 40) as f32;
    (x, y)
}

/// `0x475da0` style 1, width 11: thousands as "$146K", millions once that is too long.
fn money_k(v: f64) -> String {
    use rt2_sim::scenario::engine::number_text;
    let neg = v < 0.0;
    let a = v.abs();
    let mut t = number_text(a * 0.001, 999) + "K";
    if t.len() > 11 - usize::from(neg) - 1 {
        t = number_text(a * 1e-6, 999) + "M";
    }
    format!("{}${t}", if neg { "-" } else { "" })
}

/// Advance of a line in the original's face, wider than ours (about half the size a letter):
/// where the original breaks a line ("Isambard / Kingdom Brunel" in 130 pixels).
fn original_width(text: &str, size: f32) -> f32 {
    text.chars().count() as f32 * size * 0.5
}

/// A name split, as the original's box does, into at most two lines that fit `w`.
fn wrap_two(text: &str, size: f32, w: f32) -> Vec<String> {
    let script_width = original_width;
    if script_width(text, size) <= w {
        return vec![text.to_owned()];
    }
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.len() < 2 {
        return vec![text.to_owned()];
    }
    // The first line takes as many words as fit (at least one).
    let mut cut = 1;
    while cut < words.len() - 1 && script_width(&words[..=cut].join(" "), size) <= w {
        cut += 1;
    }
    vec![words[..cut].join(" "), words[cut..].join(" ")]
}

/// One company row of the page.
struct Row {
    slot: u32,
    name: String,
    logo: usize,
    price: i32,
    held: i32,
    /// Buy / Sell links: `None` none, `Some(false)` in parentheses (on margin / short).
    buy: Option<bool>,
    sell: Option<bool>,
}

impl AppState {
    /// The person the page shows: the chosen one if still in the game, else the human player.
    pub(super) fn stock_list_person(&self) -> Option<u32> {
        let players = self.with_info(|i| i.stock_players()).unwrap_or_default();
        self.stock_person
            .filter(|p| players.iter().any(|q| q.0 == *p))
            .or_else(|| self.human_person().map(|p| p as u32))
            .or_else(|| players.first().map(|q| q.0))
    }

    /// The company on row `k` of the current page.
    pub(super) fn stock_list_company(&self, k: usize) -> Option<u32> {
        let players = self.with_info(|i| i.stock_players()).unwrap_or_default();
        let companies = self.with_info(|i| i.stock_companies()).unwrap_or_default();
        let per = rows_per_page(players.len(), self.stock_margin_trading());
        companies.get(self.stock_page * per + k).map(|c| c.0)
    }

    pub(super) fn stock_list_pages(&self) -> usize {
        let players = self.with_info(|i| i.stock_players()).unwrap_or_default();
        let n = self.with_info(|i| i.stock_companies().len()).unwrap_or(0);
        let per = rows_per_page(players.len(), self.stock_margin_trading());
        n.saturating_sub(1) / per + 1
    }

    fn stock_margin_trading(&self) -> bool {
        let Screen::Game(g) = &self.screen else {
            return false;
        };
        let companies = self.with_info(|i| i.stock_companies()).unwrap_or_default();
        let Some(p) = self.human_person() else {
            return false;
        };
        companies
            .first()
            .and_then(|c| g.world.fin_trade_quote(p, c.0 as i32))
            .is_some_and(|q| q.margin_trading)
    }

    /// Renders the Personal page; `false` when there is no game or art to draw it on.
    pub(super) fn build_stock_list_art(&mut self, ui: &mut Ui) -> bool {
        if self.dialog_art.stock.frame.is_none() {
            return false;
        }
        let Some(person) = self.stock_list_person() else {
            return false;
        };
        let human = self.human_person().map(|p| p as u32);
        let Some((players, companies)) =
            self.with_info(|i| (i.stock_players(), i.stock_companies()))
        else {
            return false;
        };
        let Screen::Game(g) = &self.screen else {
            return false;
        };
        let quotes: Vec<_> = companies
            .iter()
            .map(|c| g.world.fin_trade_quote(person as i32, c.0 as i32))
            .collect();
        let margin = quotes.iter().flatten().any(|q| q.margin_trading);
        let (mut cash, mut stocks, mut power) = (0.0f64, 0.0f64, 0.0f64);
        if let Some(q) = quotes.iter().flatten().next() {
            cash = q.cash;
            power = q.power;
        }
        for q in quotes.iter().flatten() {
            // "Stocks" is `0x4a6d00(1)`: each position at the last stored price (`+0x427e`).
            stocks += f64::from(q.held) * f64::from(q.last_price);
        }
        let per = rows_per_page(players.len(), margin);
        let pages = companies.len().saturating_sub(1) / per + 1;
        let page = self.stock_page.min(pages - 1);
        let own = Some(person) == human;
        let rows: Vec<Row> = companies
            .iter()
            .zip(&quotes)
            .skip(page * per)
            .take(per)
            .map(|((slot, name, logo), q)| {
                let (price, held) = q.as_ref().map_or((0, 0), |q| (q.price, q.held));
                let link = |plain: bool, other: bool| (own && (plain || other)).then_some(plain);
                Row {
                    slot: *slot,
                    name: name.clone(),
                    logo: *logo,
                    price,
                    held,
                    buy: q.as_ref().and_then(|q| link(q.can_buy, q.can_buy_margin)),
                    sell: q.as_ref().and_then(|q| link(q.can_sell, q.can_short)),
                }
            })
            .collect();

        let Some((root, s)) = self.stock_frame(ui) else {
            return false;
        };
        let [pad_x, pad_y, _, _] = self.dialog_art.stock.r_pad;
        let at = |x: f32, y: f32, w: f32, h: f32| {
            Layout::at(Anchor::TopLeft, w * s, h * s).offset((pad_x + x) * s, (pad_y + y) * s)
        };
        let size = (16.5 * s).round().max(9.0);
        let hline = |ui: &mut Ui, x: f32, y: f32, w: f32, c: Color| {
            ui.add(
                root,
                Kind::Panel {
                    fill: Fill::Solid(c),
                },
                at(x, y, w, 1.0),
            );
        };

        // The shown player: portrait centred on (45, 55), the text block at (100, 5, 130 x 90).
        let (pname, portrait) = players
            .iter()
            .find(|p| p.0 == person)
            .map(|p| (p.1.clone(), p.2))
            .unwrap_or_default();
        if let Some((sprite, [w, h])) =
            portrait.and_then(|p| self.icons.brand.big_portraits.get(p).copied().flatten())
        {
            ui.add(
                root,
                Kind::Image {
                    sprite,
                    fit: Fit::Contain,
                },
                at(15.0 + (60.0 - w) / 2.0, (110.0 - h) / 2.0, w, h),
            );
        }
        let mut y = 2.0;
        for l in wrap_two(&pname, size, 130.0 * s) {
            ui.add(
                root,
                label(l, size, INK, Align::Center),
                at(100.0, y, 130.0, LINE),
            );
            y += LINE;
        }
        let t = &self.texts;
        let figures = [
            (t.get(31, "Cash"), cash, false),
            (t.get(42, "Stocks"), stocks, true),
            (t.get(139, "Total"), cash + stocks, false),
        ];
        for (name, v, underline) in figures {
            let ink = if v < 0.0 { INK_NEG } else { INK };
            ui.add(
                root,
                label(format!("{name}:"), size, INK, Align::Left),
                at(100.0, y, 130.0, LINE),
            );
            let text = money_k(v);
            ui.add(
                root,
                label(text.clone(), size, ink, Align::Right),
                at(100.0, y, 128.0, LINE),
            );
            if underline {
                // `[U1]` runs under "   $456K ": three spaces before the figure, one after.
                let w = script_width(&text, size) / s + 16.0;
                hline(ui, 230.0 - w, y + LINE - 2.0, w, ink);
            }
            y += LINE;
        }
        if margin {
            ui.add(
                root,
                label(
                    format!("{}:", t.get(2261, "Purchasing Power")),
                    size,
                    INK,
                    Align::Left,
                ),
                at(5.0, 105.0, 148.0, 25.0),
            );
            ui.add(
                root,
                label(
                    money_k(power),
                    size,
                    if power < 0.0 { INK_NEG } else { INK },
                    Align::Right,
                ),
                at(159.0, 105.0, 67.0, 25.0),
            );
        }

        // The players in the game, 30 x 35 portraits; a click shows that player's holdings.
        for (i, p) in players.iter().enumerate() {
            let (x, y) = portrait_at(i, players.len());
            if let Some(sprite) =
                p.2.and_then(|r| self.icons.brand.small_portraits.get(r).copied().flatten())
            {
                ui.add(
                    root,
                    Kind::Image {
                        sprite,
                        fit: Fit::Contain,
                    },
                    at(x + 1.0, y + 1.0, 28.0, 33.0),
                );
            }
            ui.add(
                root,
                Kind::Hotspot {
                    action: A_SL_PERSON + i as u32,
                    on: false,
                    enabled: true,
                },
                at(x, y, 30.0, 35.0),
            );
        }

        // Column titles: centred, bottom-aligned in 40-high boxes, underlined (`[U2]`).
        let top = header_height(players.len(), margin);
        let titles: [(u32, &str, f32, f32); 5] = [
            (41, "Stock", 20.0, 180.0),
            (43, "Price", 208.0, 60.0),
            (44, "Shares Owned", 269.0, 68.0),
            (45, "Share Value", 340.0, 95.0),
            (46, "Actions", 448.0, 118.0),
        ];
        for (id, fb, x, w) in titles {
            let lines = wrap_two(&self.texts.get(id, fb), size, w * s);
            let mut ly = top + 25.0 - LINE * (lines.len() - 1) as f32;
            for l in lines {
                let lw = script_width(&l, size) / s;
                ui.add(root, label(l, size, INK, Align::Center), at(x, ly, w, LINE));
                hline(ui, x + (w - lw) / 2.0, ly + 17.0, lw, INK);
                ly += LINE;
            }
        }

        // The rows: 41 apart, a rule between two, logo, name, the three figures right-aligned
        // 279, 202 and 100 px short of the 477-wide box at x 54, and the links.
        let (buy_t, sell_t, view_t) = (
            self.texts.get(305, "Buy").replace('&', ""),
            self.texts.get(307, "Sell").replace('&', ""),
            self.texts.get(309, "View").replace('&', ""),
        );
        for (k, r) in rows.iter().enumerate() {
            let rt = top + 42.0 + ROW * k as f32;
            let ty = top + 54.0 + ROW * k as f32;
            if k > 0 {
                hline(ui, 10.0, rt, PAD_W - 20.0, INK);
            }
            if let Some(sprite) = self.icons.brand.small_logos.get(r.logo).copied().flatten() {
                ui.add(
                    root,
                    Kind::Image {
                        sprite,
                        fit: Fit::Contain,
                    },
                    at(9.0, rt + 3.5, 34.0, 35.0),
                );
            }
            ui.add(
                root,
                label(r.name.clone(), size, INK, Align::Left),
                at(54.0, ty - 10.0, 160.0, 39.0),
            );
            let value = f64::from(r.held) * f64::from(r.price);
            let held_ink = if r.held < 0 { INK_NEG } else { INK };
            for (text, right, ink) in [
                (money(f64::from(r.price)), 252.0, INK),
                (money(f64::from(r.held)).replace('$', ""), 329.0, held_ink),
                (money(value), 431.0, held_ink),
            ] {
                ui.add(
                    root,
                    label(text, size, ink, Align::Right),
                    at(right - 120.0, ty, 120.0, LINE),
                );
            }
            ui.add(
                root,
                Kind::Hotspot {
                    action: A_SL_ROW + k as u32,
                    on: false,
                    enabled: true,
                },
                at(11.0, rt - 3.0, 185.0, 40.0),
            );
            let links = [
                (r.buy, &buy_t, PAD_W - 140.0, A_SL_BUY),
                (r.sell, &sell_t, PAD_W - 97.0, A_SL_SELL),
                (Some(true), &view_t, PAD_W - 50.0, A_SL_VIEW),
            ];
            for (state, text, x, action) in links {
                let Some(plain) = state else {
                    continue;
                };
                let text = if plain {
                    text.clone()
                } else {
                    format!("({text})")
                };
                let lw = script_width(&text, size) / s;
                ui.add(
                    root,
                    label(text, size, LINK, Align::Center),
                    at(x, ty, 45.0, LINE),
                );
                hline(ui, x + (45.0 - lw) / 2.0, ty + 17.0, lw, LINK);
                ui.add(
                    root,
                    Kind::Hotspot {
                        action: action + k as u32,
                        on: false,
                        enabled: true,
                    },
                    at(x, ty - 2.0, 45.0, LINE + 4.0),
                );
            }
        }

        // Previous / Next pages (`0x4c50a0`): links along the bottom of the notepad.
        for (show, id, fb, x, action) in [
            (page > 0, 303, "Previous", 24.0, A_SL_PREV),
            (page + 1 < pages, 301, "Next", PAD_W / 2.0 + 54.0, A_SL_NEXT),
        ] {
            if !show {
                continue;
            }
            let text = self.texts.get(id, fb).replace('&', "");
            let w = PAD_W / 2.0 - 50.0;
            let lw = script_width(&text, size) / s;
            let y = PAD_H - 30.0;
            ui.add(
                root,
                label(text, size, LINK, Align::Center),
                at(x, y, w, LINE),
            );
            hline(ui, x + (w - lw) / 2.0, y + 17.0, lw, LINK);
            ui.add(
                root,
                Kind::Hotspot {
                    action,
                    on: false,
                    enabled: true,
                },
                at(x + (w - lw) / 2.0 - 4.0, y - 2.0, lw + 8.0, LINE + 4.0),
            );
        }

        let status = self.texts.a("Esc: close");
        self.stock_footer(ui, root, s, status);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{header_height, portrait_at, rows_per_page};

    /// The night2ex frame: two players and margin trading, so 5 rows a page under a 131-high
    /// header, and the two portraits at (784, 110) and (821, 110) on the screen.
    #[test]
    fn layout_matches_the_night2ex_frame() {
        assert_eq!(rows_per_page(2, true), 5);
        assert_eq!(header_height(2, true), 131.0);
        assert_eq!(portrait_at(0, 2), (375.0, 28.0));
        assert_eq!(portrait_at(1, 2), (412.0, 28.0));
    }

    /// The original breaks Brunel's name after "Isambard" in the 130-pixel box.
    #[test]
    fn names_break_where_the_original_does() {
        assert_eq!(
            super::wrap_two("Isambard Kingdom Brunel", 16.5, 130.0),
            ["Isambard", "Kingdom Brunel"]
        );
        assert_eq!(super::wrap_two("Price", 16.5, 60.0), ["Price"]);
        assert_eq!(
            super::wrap_two("Shares Owned", 16.5, 68.0),
            ["Shares", "Owned"]
        );
    }

    #[test]
    fn portraits_wrap_into_centred_rows_of_eight() {
        assert_eq!(rows_per_page(8, false), 6);
        assert_eq!(rows_per_page(20, false), 5);
        assert_eq!(rows_per_page(30, true), 4);
        // Nine players: two rows of five and four, the first at the top.
        assert_eq!(portrait_at(0, 9), (319.0, 8.0));
        assert_eq!(portrait_at(5, 9), (319.0, 48.0));
        // Eight in one row start at 264.
        assert_eq!(portrait_at(0, 8), (264.0, 28.0));
    }
}
