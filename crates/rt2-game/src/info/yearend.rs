//! The year-end report book (`0x4eb370`): Overview (`0x4e9f70`), Status (`0x4e9ec0`), Industry
//! Comparison (`0x4ea870`) and Player Comparison (`0x4eae60`). Every page reads the yearly
//! record that `history_snapshot` (`0x4e9770`) leaves at state offset `0x59A`; the original
//! saves it with the game, so a save made after a year end shows the same book.

use super::*;
use rt2_sim::fp::ftol;

/// State offset and size of the record (`0x570a82`, `0xca0` dwords + 3 bytes).
const HIST_BASE: usize = 0x59A;
const HIST_SIZE: usize = 0x3283;
/// The value stored for the years before a company existed (`0x40c81b8000000000`).
const NOT_FOUNDED: f64 = 12343.0;
/// Rows on one sub-page of the comparison pages (`0x4ea870`, `0x4eae60`).
pub const ROWS_PER_PAGE: usize = 6;

/// One row of a comparison page: a company or a person and its last ten years, `history[j]`
/// being year `year - j` (`None` before the company existed).
#[derive(Clone, Debug, PartialEq)]
pub struct Ranked {
    pub slot: u32,
    pub history: Vec<Option<f64>>,
}

/// The record of the year that ended.
#[derive(Clone, Debug, PartialEq)]
pub struct YearReport {
    pub year: i32,
    /// Years the graphs show: `min(year - start + 1, 9)`.
    pub years: usize,
    /// The player's company (0: none).
    pub company: u32,
    pub revenue: f64,
    pub profit: f64,
    /// Investor rating step 0..=12 (`0x43c730`).
    pub mood: u32,
    pub salary: f64,
    pub bonus: f64,
    pub economy: u8,
    pub load_miles: f64,
    pub revenue_per_mile: f64,
    pub speed: u16,
    pub salary_change: f64,
    /// The two managers on offer, recorded in odd years only.
    pub managers: Option<(u8, u8)>,
    /// The player holds every share.
    pub sole_owner: bool,
    /// Texts of the scenario's status rules (trigger 7).
    pub status: String,
    /// Companies best first by revenue (`[0]`) and by profit (`[1]`).
    pub companies: [Vec<Ranked>; 2],
    /// Persons best first by net worth.
    pub players: Vec<Ranked>,
}

/// One page of the book: its blocks, and the lines of its graph (comparison pages).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BookPage {
    pub title: String,
    pub blocks: Vec<Block>,
    /// `(name, own row, (year, value) points)` in row order.
    pub lines: Vec<(String, bool, Vec<(i32, f64)>)>,
}

/// `ftol(v * 0.001) * 1000`: the book's money figures drop to the thousand (`0x4ea0ab`).
fn thousands(v: f64) -> f64 {
    f64::from(ftol(v * 0.001)) * 1000.0
}

/// The record of the year that ended in a state block, if it holds one (`+0` is 1 once written).
pub fn year_report_of(state: &[u8]) -> Option<YearReport> {
    {
        let s = state.get(HIST_BASE..HIST_BASE + HIST_SIZE)?;
        let u32_at = |o: usize| u32::from_le_bytes(s[o..o + 4].try_into().unwrap());
        let f64_at = |o: usize| f64::from_le_bytes(s[o..o + 8].try_into().unwrap());
        if u32_at(0) == 0 {
            return None;
        }
        let year = u32_at(4) as i32;
        let ranked = |ids: usize, values: usize, n: usize| -> Vec<Ranked> {
            (0..n)
                .map(|r| Ranked {
                    slot: u32_at(ids + 4 * r),
                    history: (0..10)
                        .map(|j| {
                            let v = f64_at(values + 8 * (r * 10 + j));
                            (v != NOT_FOUNDED).then_some(v)
                        })
                        .collect(),
                })
                .collect()
        };
        let nc = (u32_at(0x105b) as usize).min(0x24);
        let np = (u32_at(0x27ff) as usize).min(0x10);
        let status_end = s[0x56..0x105b]
            .iter()
            .position(|&b| b == 0)
            .map_or(0x105b, |n| 0x56 + n);
        Some(YearReport {
            year,
            years: (u32_at(8) as usize).clamp(1, 10),
            company: u32_at(0xc),
            revenue: f64_at(0x10),
            profit: f64_at(0x18),
            mood: u32_at(0x20).min(12),
            salary: f64_at(0x24),
            bonus: f64_at(0x2c),
            economy: s[0x38],
            load_miles: f64_at(0x39),
            revenue_per_mile: f64_at(0x41),
            speed: u16::from_le_bytes([s[0x49], s[0x4a]]),
            salary_change: f64_at(0x4b),
            managers: (s[0x53] != 0xff).then_some((s[0x53], s[0x54])),
            sole_owner: s[0x55] != 0,
            status: s[0x56..status_end].iter().map(|&b| char::from(b)).collect(),
            companies: [
                ranked(0x105f, 0x117f, nc),
                ranked(0x105f + 4 * 0x24, 0x117f + 8 * 10 * 0x24, nc),
            ],
            players: ranked(0x2803, 0x2883, np),
        })
    }
}

impl YearReport {
    /// How many sub-pages the "Next" link steps through on `tab` (`0x4eb450`): the Company page
    /// has its rows six at a time by revenue, then again by profit; the Player page six at a
    /// time.
    pub fn sub_pages(&self, tab: usize) -> usize {
        let per = |n: usize| (n.max(1) - 1) / ROWS_PER_PAGE + 1;
        match tab {
            2 => 2 * per(self.companies[0].len()),
            3 => per(self.players.len()),
            _ => 1,
        }
    }
}

impl Info<'_> {
    /// The record of the year that ended, if the save holds one.
    pub fn year_report(&self) -> Option<YearReport> {
        year_report_of(&self.save.state)
    }

    /// Page `tab` (0 Overview, 1 Status, 2 Company, 3 Player) at sub-page `sub`.
    pub fn year_page(&self, r: &YearReport, tab: usize, sub: usize) -> BookPage {
        match tab {
            0 => self.year_overview(r),
            1 => BookPage {
                title: self.t(3326, "Status"),
                blocks: r
                    .status
                    .split(['\n', '\r'])
                    .filter(|l| !l.trim().is_empty())
                    .map(|l| Block::Note(l.to_owned()))
                    .collect(),
                lines: Vec::new(),
            },
            2 => self.year_companies(r, sub),
            _ => self.year_players(r, sub),
        }
    }

    /// `0x4e9f70`: five figures beside the company's logo, then the board's verdict, the salary,
    /// a bonus, the managers asking for a job (odd years) and the economy.
    fn year_overview(&self, r: &YearReport) -> BookPage {
        let title = self.t(171, "Overview");
        if r.company == 0 {
            return BookPage {
                title,
                blocks: vec![Block::Note(
                    self.t(62, "You don't control any company at the moment."),
                )],
                lines: Vec::new(),
            };
        }
        let mut blocks = vec![Block::Facts(vec![
            (self.t(34, "Revenues"), money(thousands(r.revenue))),
            (self.t(37, "Profits"), money(thousands(r.profit))),
            (self.t(401, "Load miles hauled"), int(r.load_miles as i64)),
            (
                self.t(2372, "Revenue per load mile"),
                money(r.revenue_per_mile),
            ),
            (self.t(215, "Average speed"), r.speed.to_string()),
        ])];
        blocks.push(Block::Note(if r.sole_owner {
            self.t(
                2374,
                "You have complete ownership of your company - no investors to worry about!",
            )
        } else {
            let word = self.data.image.u16(0x0055_3910 + 2 * r.mood);
            self.t(172, "Investors are %1 the chairman's performance.")
                .replace("%1", &self.t(u32::from(word), ""))
        }));
        let change = money(f64::from(ftol(r.salary_change).unsigned_abs()));
        let salary = money(r.salary);
        blocks.push(Block::Note(if r.salary_change < 0.0 {
            self.t(2375, "The board of directors cuts your salary by %1, to %2")
                .replace("%1", &change)
                .replace("%2", &salary)
        } else if r.salary_change > 0.0 {
            self.t(
                2376,
                "The board of directors increases your salary by %1, to %2",
            )
            .replace("%1", &change)
            .replace("%2", &salary)
        } else {
            self.t(173, "Your salary remains at %1.")
                .replace("%1", &salary)
        }));
        if r.bonus != 0.0 {
            blocks.push(Block::Note(
                self.t(174, "You have been awarded a bonus of %1.")
                    .replace("%1", &money(r.bonus)),
            ));
        }
        if let Some((a, b)) = r.managers {
            // Manager names: the u16 at `0x54fda8 + 0x11 m` (LNG 1456 + 2m).
            let name = |m: u8| self.t(1456 + 2 * u32::from(m), "");
            blocks.push(Block::Note(
                self.t(
                    2377,
                    "%1 and %2 have recently applied for the position of manager in your company.",
                )
                .replace("%1", &name(a))
                .replace("%2", &name(b)),
            ));
        }
        let economy = self
            .data
            .image
            .u16(0x0055_3904 + 2 * u32::from(r.economy.min(4)));
        blocks.push(Block::Note(
            self.t(2378, "Economy status - %1")
                .replace("%1", &self.t(u32::from(economy), "")),
        ));
        BookPage {
            title,
            blocks,
            lines: Vec::new(),
        }
    }

    /// `0x4ea870`: sub-page `sub` counts the revenue pages first, then the profit pages.
    fn year_companies(&self, r: &YearReport, sub: usize) -> BookPage {
        let title = self.t(177, "Industry Comparison");
        let n = r.companies[0].len();
        if n == 0 {
            return BookPage {
                title,
                blocks: vec![Block::Note(
                    self.t(176, "There are currently no active companies."),
                )],
                lines: Vec::new(),
            };
        }
        let per = (n - 1) / ROWS_PER_PAGE + 1;
        let metric = (sub / per).min(1);
        // Column heads: "Company" and the u16 at `0x553934 + 2 metric` (Revenue, Profit).
        let head = self.t(
            u32::from(self.data.image.u16(0x0055_3934 + 2 * metric as u32)),
            "",
        );
        let rows = &r.companies[metric];
        let pick = |x: &Ranked| (self.company_name(x.slot), x.slot == r.company);
        self.comparison(
            r,
            title,
            (self.t(178, "Company"), head),
            rows,
            sub % per,
            pick,
        )
    }

    /// `0x4eae60`: the persons by net worth.
    fn year_players(&self, r: &YearReport, sub: usize) -> BookPage {
        let title = self.t(179, "Player Comparison");
        let heads = (self.t(180, "Player"), self.t(181, "Net Worth"));
        let pick = |x: &Ranked| {
            let human = rec(&self.save.persons, x.slot).is_some_and(|p| p.u8(PE_HUMAN) != 0);
            (self.person_name(x.slot), human)
        };
        self.comparison(r, title, heads, &r.players, sub, pick)
    }

    fn comparison(
        &self,
        r: &YearReport,
        title: String,
        heads: (String, String),
        rows: &[Ranked],
        page: usize,
        pick: impl Fn(&Ranked) -> (String, bool),
    ) -> BookPage {
        let mut table = Table::new(&[(&heads.0, 3.0, false), (&heads.1, 1.6, true)]);
        let mut lines = Vec::new();
        for x in rows.iter().skip(page * ROWS_PER_PAGE).take(ROWS_PER_PAGE) {
            let (name, own) = pick(x);
            let now = x.history.first().copied().flatten().unwrap_or(0.0);
            table.push(
                if own { TOTAL } else { 0 },
                vec![name.clone(), money(thousands(now))],
            );
            let points = (0..r.years.min(x.history.len()))
                .rev()
                .filter_map(|j| x.history[j].map(|v| (r.year - j as i32, v)))
                .collect();
            lines.push((name, own, points));
        }
        BookPage {
            title,
            blocks: vec![Block::Table {
                title: String::new(),
                table,
            }],
            lines,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A record laid out as `history_snapshot` writes it.
    fn record(year: u32, start: u32) -> Vec<u8> {
        let mut s = vec![0u8; HIST_BASE + HIST_SIZE];
        let b = HIST_BASE;
        let p32 = |s: &mut Vec<u8>, o: usize, v: u32| {
            s[b + o..b + o + 4].copy_from_slice(&v.to_le_bytes())
        };
        let p64 = |s: &mut Vec<u8>, o: usize, v: f64| {
            s[b + o..b + o + 8].copy_from_slice(&v.to_le_bytes())
        };
        p32(&mut s, 0, 1);
        p32(&mut s, 4, year);
        p32(&mut s, 8, (year - start + 1).min(9));
        p32(&mut s, 0xc, 4);
        p64(&mut s, 0x10, 839_713.0);
        p64(&mut s, 0x4b, -1000.0);
        s[b + 0x53] = 34;
        s[b + 0x54] = 0;
        s[b + 0x38] = 4;
        p32(&mut s, 0x105b, 7);
        for r in 0..7 {
            p32(&mut s, 0x105f + 4 * r, 10 + r as u32);
            for j in 0..10 {
                let v = if j < 3 {
                    1000.0 * (r * 10 + j) as f64
                } else {
                    NOT_FOUNDED
                };
                p64(&mut s, 0x117f + 8 * (r * 10 + j), v);
            }
        }
        s
    }

    fn parse(state: Vec<u8>) -> Option<YearReport> {
        let r = year_report_of(&state)?;
        assert_eq!(r.sub_pages(2), 4, "7 companies: two pages a metric");
        assert_eq!(r.sub_pages(3), 1);
        Some(r)
    }

    #[test]
    fn the_year_book_reads_the_saved_record() {
        let r = parse(record(1875, 1870)).expect("a record");
        assert_eq!((r.year, r.years, r.company), (1875, 6, 4));
        assert_eq!(r.managers, Some((34, 0)));
        assert_eq!(r.salary_change, -1000.0);
        assert_eq!(r.companies[0].len(), 7);
        let row = &r.companies[0][1];
        assert_eq!(row.slot, 11);
        assert_eq!(
            row.history[..4],
            [Some(10_000.0), Some(11_000.0), Some(12_000.0), None]
        );
        assert_eq!(thousands(839_713.0), 839_000.0);
        assert_eq!(thousands(-81_349.0), -81_000.0);
    }

    #[test]
    fn the_year_book_is_empty_before_a_year_end() {
        let mut s = record(1875, 1870);
        s[HIST_BASE..HIST_BASE + 4].copy_from_slice(&0u32.to_le_bytes());
        assert!(parse(s).is_none());
    }
}
