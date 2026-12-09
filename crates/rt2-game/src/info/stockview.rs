//! The stock screen's view of one company (`0x4c33e0`): its per-share data and its largest
//! shareholders.

use super::*;
use rt2_sim::fp::ftol;

/// The game's set of persons (`0x46a890`): a count at state `0x28D`, then u16 slots.
const ST_PLAYER_SET_COUNT: usize = 0x28D;
const ST_PLAYER_SET_IDS: usize = 0x291;
/// At most this many shareholders are named (`0x4c3a0c`).
pub const NAMED_HOLDERS: usize = 3;

/// `0x475980(x, mode 3)` for `x >= 0`: the whole part truncated, then the tenth as
/// `ftol((x - whole + 0.05) * 10)` capped at 9; it does not round to the nearest tenth.
fn tenths_text(x: f64) -> String {
    let whole = ftol(x);
    let tenth = ftol((x - f64::from(whole) + 0.05) * 10.0).clamp(0, 9);
    format!("{}.{tenth}", int(i64::from(whole)))
}

impl Info<'_> {
    /// The persons of the game in the order the original walks them (`0x46a890`/`0x46a8a0`).
    fn person_set(&self) -> Vec<u32> {
        let st = &self.save.state;
        let Some(n) = st.get(ST_PLAYER_SET_COUNT..ST_PLAYER_SET_COUNT + 4) else {
            return Vec::new();
        };
        let n = i32::from_le_bytes(n.try_into().unwrap()).clamp(0, 36) as usize;
        (0..n)
            .filter_map(|i| {
                let o = ST_PLAYER_SET_IDS + 2 * i;
                st.get(o..o + 2)
                    .map(|b| u32::from(u16::from_le_bytes([b[0], b[1]])))
            })
            .collect()
    }

    /// The largest shareholders of `slot`, best first (`0x43aac0` with short positions): each
    /// round takes the largest holding not yet taken, the first person on a tie; persons with no
    /// shares never count. At most `0x43aa20` of them (the persons holding any) and three.
    pub fn largest_shareholders(&self, slot: u32) -> Vec<(u32, i32)> {
        let Some(idx) = self.company_set().iter().position(|&c| c as u32 == slot) else {
            return Vec::new();
        };
        let held: Vec<(u32, i32)> = self
            .person_set()
            .into_iter()
            .filter_map(|p| rec(&self.save.persons, p).map(|r| (p, r.i32(PE_HOLDINGS + 4 * idx))))
            .collect();
        let count = held.iter().filter(|h| h.1 != 0).count();
        let mut taken = vec![false; held.len()];
        let mut out = Vec::new();
        for _ in 0..count.min(NAMED_HOLDERS) {
            let mut best: Option<usize> = None;
            for (i, h) in held.iter().enumerate() {
                if taken[i] || h.1 == 0 {
                    continue;
                }
                if best.is_none_or(|b| h.1 > held[b].1) {
                    best = Some(i);
                }
            }
            let Some(b) = best else { break };
            taken[b] = true;
            out.push(held[b]);
        }
        out
    }

    /// The stock screen's company view: "Per Share Data" (LNG 231; the labels 1005..1010 with a
    /// colon, the values of `0x43a1a0`, the return in mode 3 of `x * 100` plus "%") and
    /// "Largest Shareholders" (233) / "Shares Owned" (44), then "Other Investors" (19) with the
    /// shares the named ones do not hold (short positions count as none).
    pub fn stock_view_page(&self, slot: u32) -> Page {
        let Some(r) = rec(&self.save.companies, slot) else {
            return Page {
                title: self.a("No such company."),
                ..Page::default()
            };
        };
        let d = self.detailed();
        let s = self.standing(slot, &r);
        let co = &s.co;
        let ctx = self.ctx(slot);
        let colon = |id: u32, fb: &str| format!("{}:", self.t(id, fb));
        let live = |m: usize| {
            if d && co.shares > 0 {
                let v = co.live_metric(&ctx, m);
                // The sign goes before the dollar, as in the original's money fields.
                if v < 0.0 {
                    format!("-${:.2}", -v)
                } else {
                    format!("${v:.2}")
                }
            } else {
                DASH.to_owned()
            }
        };
        let ret = match s.price {
            Some(p) if d => {
                let v = co.weighted_return(&ctx, f64::from(p)) * 100.0;
                let text = tenths_text(v.abs()) + "%";
                if v < 0.0 { format!("-{text}") } else { text }
            }
            _ => DASH.to_owned(),
        };
        let facts = vec![
            (
                colon(1005, "Share Price"),
                s.price.map_or(DASH.into(), |p| money(f64::from(p))),
            ),
            (
                colon(1006, "Book Value Per Share"),
                s.price.map_or(DASH.into(), |_| money(s.book_ps)),
            ),
            (colon(1007, "Revenue Per Share"), live(2)),
            (colon(1008, "Earnings Per Share"), live(3)),
            (
                colon(1009, "Dividend Per Share"),
                if d {
                    format!("${:.2}", co.dividend)
                } else {
                    DASH.into()
                },
            ),
            (colon(1010, "5 Year Weighted Return"), ret),
        ];
        let mut holders = Table::new(&[
            (&self.t(233, "Largest Shareholders"), 3.0, false),
            (&self.t(44, "Shares Owned"), 1.4, true),
        ]);
        let mut named = 0i64;
        for (p, n) in self.largest_shareholders(slot) {
            named += i64::from(n.max(0));
            holders.push(0, vec![self.person_name(p), int(i64::from(n))]);
        }
        holders.push(
            0,
            vec![
                self.t(19, "Other Investors"),
                int(i64::from(co.shares) - named),
            ],
        );
        Page {
            title: self.company_name(slot),
            subtitle: String::new(),
            left: vec![Block::Table {
                title: self.t(231, "Per Share Data"),
                table: {
                    let mut t = Table::new(&[("", 3.0, false), ("", 1.4, true)]);
                    for (k, v) in facts {
                        t.push(0, vec![k, v]);
                    }
                    t
                },
            }],
            right: vec![Block::Table {
                title: String::new(),
                table: holders,
            }],
        }
    }
}

/// Metric value the original stores for a year the company did not exist (`12343.0`).
const NOT_FOUNDED: f64 = 12343.0;

/// The graph of the stock screen's company view (`0x4c33e0`): for each of the six per-share rows,
/// one value a year from `first_year`, `None` where the record has no value.
#[derive(Clone, Debug, PartialEq)]
pub struct StockGraph {
    pub first_year: i32,
    pub values: [Vec<Option<f64>>; 6],
}

/// Axis group of each row (`0x4c33e0`'s table on the stack): dollars (price, book value), cents
/// (revenue, earnings), the dividend on a scale of its own, and the return in percent.
pub const GRAPH_GROUP: [u8; 6] = [0, 0, 1, 1, 2, 3];

impl Info<'_> {
    /// The years shown are `min(10, max(2, year - founded + 1))` up to this year; this year's
    /// values are the live ones (`0x43ad60`), the others the archived metrics `+0x49b6` (k years
    /// ago, `0x43a160`); the return is drawn times 100.
    pub fn stock_view_graph(&self, slot: u32) -> Option<StockGraph> {
        let r = rec(&self.save.companies, slot)?;
        let s = self.standing(slot, &r);
        let co = &s.co;
        let ctx = self.ctx(slot);
        let n = (ctx.year - co.founded + 1).clamp(2, 10);
        let first_year = ctx.year - n + 1;
        let live = |m: usize| -> Option<f64> {
            match m {
                0 => s.price.map(f64::from),
                1..=4 if co.shares > 0 => Some(co.live_metric(&ctx, m)),
                5 => s.price.map(|p| co.weighted_return(&ctx, f64::from(p))),
                _ => None,
            }
        };
        let values = std::array::from_fn(|m| {
            (0..n)
                .map(|i| {
                    let k = (n - 1 - i) as usize;
                    let v = if k == 0 {
                        live(m)
                    } else {
                        co.arch_metrics
                            .get(k)
                            .map(|row| row[m])
                            .filter(|&v| v != NOT_FOUNDED)
                    };
                    v.map(|v| if m == 5 { v * 100.0 } else { v })
                })
                .collect()
        });
        Some(StockGraph { first_year, values })
    }

    /// Previous and next company of the stock view: the game's company set in order, without
    /// wrapping (night2ex: the CSX shows only Next, the Nottingham Northern only Previous).
    pub fn stock_view_neighbours(&self, slot: u32) -> (Option<u32>, Option<u32>) {
        let set = self.company_set();
        let Some(i) = set.iter().position(|&c| c as u32 == slot) else {
            return (None, None);
        };
        (
            i.checked_sub(1).map(|j| set[j] as u32),
            set.get(i + 1).map(|&c| c as u32),
        )
    }

    /// The persons in the game, in the order of the stock list's small portraits (`0x46a8a0`):
    /// slot, name and portrait record.
    pub fn stock_players(&self) -> Vec<(u32, String, Option<usize>)> {
        self.person_set()
            .into_iter()
            .map(|p| (p, self.person_name(p), self.player_portrait(p)))
            .collect()
    }

    /// The companies of the stock list (`0x46a7f0`): slot, name and logo record.
    pub fn stock_companies(&self) -> Vec<(u32, String, usize)> {
        self.company_set()
            .into_iter()
            .map(|c| {
                let c = c as u32;
                (c, self.company_name(c), self.company_logo(c))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_return_keeps_one_truncated_tenth() {
        assert_eq!(tenths_text(28.03), "28.0");
        assert_eq!(tenths_text(39.449), "39.4");
        assert_eq!(tenths_text(1.97), "1.9");
        assert_eq!(tenths_text(1234.56), "1,234.6");
    }
}
