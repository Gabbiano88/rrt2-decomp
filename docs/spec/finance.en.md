# Finance: company ledger, share price, bonds, dividends, bankruptcy

> English translation of [`finance.md`](finance.md). The Portuguese original is the reference; if the two disagree, it wins.

Source: `RT2_PLAT.EXE` (sha256 `510b9e44...`), read from `re/db/decomp` and the disassembler (Ghidra's decompilation loses `_ftol` arguments and f32/f64 widths; the constants below were read from `.rdata`/`.data` according to the actual x87 instruction). The manual (`docs/reference/manual-rules.md`, section 8) served only as a hint; the divergences are in section 12. Status of the evidence: **[V]** = confirmed by differential test (`crates/rt2-oracle/tests/finance.rs` and `company.rs`), **[S]** = read in the code, no test. Addresses are VAs (base `0x400000`). All calculations use x87 53-bit precision (CW `0x27F`, see `time.md`).

## 1. Company and player record (fields used by finance) [S]

List `list_companies` (`0x574c6c`, 0x4e86 bytes per record). The player/company set container (`0x46a7e0` = count, `0x46a7f0(i)` = i-th company; index `0x43a9e0(company)` = the company's position in that set, used to index the people's portfolios, maximum 36).

| Offset | Type | Contents |
|---|---|---|
| `+0x00` | i32 | company id |
| `+0x04` | char[] | name |
| `+0x23` | i32 | id of the person who is chairman (0 = no chairman) |
| `+0x2c` | i32 | shares outstanding |
| `+0x30` | f32 | annual dividend per share |
| `+0x34` | f32 | accumulated trading pressure, in shares (`trade_pressure`; x0.9 per month, 5.1) |
| `+0x38` | f32 | dividends paid in the year, per share (zeroed at year end) |
| `+0x3c` | f32 | initial share price |
| `+0x40` | i32 | number of bonds, maximum 20 |
| `+0x44` | 20 x 12 B | bonds: `{i32 principal, i32 maturity year, f32 rate}` |
| `+0x134` | i32 | chairman's annual salary (10,000 when the chairman changes, `0x438900`) |
| `+0x138` | i32 | annual overhead (5.5) |
| `+0x13c` | i32 | current manager (index into the manager table, stride 0x11; i32 salary at `0x54fdad + 0x11*i`; -1 = none) |
| `+0x140` / `+0x144` | i32 | the two manager candidates (regenerated in odd years, 13.6) |
| `+0x2b` | u8 | color/logo (0..40) |
| `+0x148` | i32 | founding year |
| `+0x46a` / `+0x474` | i32 | chairman's performance (13.1) / last bonus paid (13.3) |
| `+0x46e` / `+0x470` / `+0x472` | i16 | year of the last bonus / year the current chairman took over / year of the last dismissal warning (13.3, 15.4, 13.7) |
| `+0x479 + t*0x1ed` | blocks per territory (`t` = 0..31) | `+0` rights byte, `+1` i16 company position in the territory (13.4); `+0x4229` i32 overall position; `+0x4248` f32 revenue multiplier (13.5) |
| `+0x14c` | i32 | minute of the last failed merger attempt |
| `+0x158` | i32 | year of the last bankruptcy (used as age in the price and rating penalties) |
| `+0x160/+0x164` | date, time | moment of the last share issue |
| `+0x16e` | i32 | company active (0 = nonexistent; the routines return 0) |
| `+0x1ae` | i16[effect] | company effects (see `cargo.md`) |
| `+0x46a` | i32 | chairman's reputation/performance |
| `+0x4250` | i32 | stamp (`game_time_minutes`) of the fundamental price cache; **zeroed on every ledger posting** |
| `+0x4254` | f64 | cached fundamental price |
| `+0x425c` | i32 | minute of company creation |
| `+0x4276` | f32 | investor attitude (5.1) |
| `+0x427a` | f32 | "no dividend" price (3.1) |
| `+0x427e` / `+0x4282` | f32 | last traded price / price at the end of the last month |
| `+0x4286` | f64[13] | revenue/expense categories of the current year |
| `+0x46fe` | f64[13] | **lifetime** accumulator of the 13 categories (never zeroed; it is what the archive routines read when the "year" is 9001 = `0x2329`; LNG 2368 "Lifetime"; section 16.3) |
| `+0x42ee` | 10 x 13 f64 | annual archive of the categories (the `k-1`-th year ago, 0x68 per year) |
| `+0x4766` | f64[8] | accounts: 0 cash, 1 buildings, 2 land/stations, 3 track, 4 **trains** (`train_create` `0x4cdf80` posts here), 5 **purchased industries** (`0x43eb60` posts here; `scenarios.md` `CompanyIndustryInvestments` reads account 5), 6 **debt (negative)**, 7 **equity (negative)** |
| `+0x47a6` | 10 x 8 f64 | annual archive of the accounts |
| `+0x49b6` | 11 x 14 f64 | annual archive of the metrics (`k` years ago at `0x49b6 + 0x70*k`, `k = 1..10`; `k = 0` is the live metric) |

Categories (13 f64 at `+0x4286 + 8*i`, LNG labels 961..970): 0 Passengers, 1 Cargo, 2 Station, 3 Industry investment, 4 Miscellaneous (revenues); 5 Track, 6 Engine, 7 Car, 8 Fuel, 9 Interest, 10 Overhead, 11 Salaries, 12 Miscellaneous (issue and brokerage fees) (expenses, negative values). `revenue = Σ cat[0..4]`, `profit = Σ cat[0..12]`.

Posting **[V]** (`company_ledger_credit` `0x439970(cat, x)`): `cat[i] += x; year[i] += x` (`year` = f64[13] at `+0x46fe`, the copy used for the 9001 marker); `cash += x; account7 -= x` and zeroes the stamp `+0x4250`. `0x4398d0(account, x)` **[V]**: account 0 does cash `+= x`, `account7 -= x`; account `k != 0` does `account[k] += x; cash -= x`. Double entry: Σ accounts 0..6 + account7 = 0.

Person (list `list_persons` `0x574c68`, 0x576 B): `+0x04` active, `+0x122` human, `+0x12a` f64 cash, `+0x1d3` i32[36] shares per company (negative = short position), `+0x263` company they chair, `+0x26b` effects, `+0x52b` reputation, `+0x544` margin call deadline (minute, 0 = none). Annual archive of net worth at `+0x123`.

Metrics per company (`0x43ad60(i)`, the 14 in the archive): 0 price (`0x43b410(0,0)`), 1 equity per share (`-account7/shares`), 2 revenue per share (`0x43a440(14)/shares`), 3 profit per share (`0x43a440(13)/shares`), 4 dividend (`+0x30`), 5 5-year weighted return (`0x43abc0`), 6 credit rating (`0x43b650`), 7 `+0x38`, 8..13 counters (`+0x192`, `+0x196`, `(+0x186 + 2*+0x18a)*10`, `+0x19a/+0x196`, `+0x46a`, `+0x134`).

## 2. Annualization of the current year (`0x43a440(i)`) [V, i = 0..15; except year 9001]

```
raw = (i < 13) ? cat[i] : (i == 13) ? Σ cat[0..12] : (i == 14) ? Σ cat[0..4] : Σ cat[5..12]
if month == 12 and day == 28: return raw
f = (day + 28*month - 28) * 0.002976190476      ; stored as f32; < 0.05 -> 0.05f; > 0.95 -> 0.95f
if year <= founding: return raw / f
if i in {3, 13, 14}: raw += f * year_prev.cat[3]           ; (archive k=1)
return f*raw + (1 - f) * year_prev(i)                       ; i == 13/14 use the sums
```
Constants: `0x535580` = 1/336, `0x535470` = 0.05, `0x535570` = 0.95. The archived sum is `0x43a740(k-1, i)`.

## 3. Share price

### 3.1 Fundamental price (`0x43aea0`, cached per minute) [V]

Inputs per year `i = 0..4` (current year and four previous; only years `>= founding`): weight `w_i = i == 0 ? 5*month - 5 : (5-i)*12`; `E = Σ w_i*profit_ps_i`, `R = Σ w_i*revenue_ps_i`, `W = Σ w_i` (year 0 uses live metrics 3 and 2, the others use the archive). Dividends, `i = 1..9` with `year-i >= founding`: `v_i = 10 - i`, `F = Σ v_i*div_i`, `V = Σ v_i`, and `C = Σ v_i` over the years with `year-i-1 >= founding` (the original compares the year's dividend with itself, so the "dividend did not fall" condition is always true; faithful bug).

```
crit[0] = (E/W)*10              ; profit  (only if W != 0, else 0)
crit[1] =  R/W                  ; revenue
d = f32(F/V); d = min(d, f32((2*div_year_prev + d) * 0.3333333433))   ; only if V != 0
crit[2] = ((C/V)*0.5 + 0.6) * d * 30                                   ; dividend
crit[3] = equity_ps (live metric 1)                              ; book value
m = max(1.0f, crit[0], crit[1], crit[3]); crit[2] = min(crit[2], m*1.13)
crit[k] = max(crit[k], 0)
weight = {40, 10, 20, 30};  if year - found < 5: weight[j] *= T[year-found][j]
        T (0x550074) = {0,0,0,100} {25,25,35,100} {50,50,65,100} {75,75,85,100} {100,100,100,100}
weight[argmax crit] *= 1.25;  weight[argmin crit] *= 0.8                 ; first index on a tie; argmax first
X = Σ crit*weight, Wt = Σ weight;  Y, Wy = the same without index 2
+0x427a = f32(max(0.5, (Y/Wy) * (econ[state] + 1) * 0.5))
P = effect(0x1e, company) * ((X/Wt) * econ[state])         ; econ = 0x5504d0 {0.8,0.9,1.0,1.1,1.2}
if year - +0x158 < 10: P = ((year - +0x158)*0.025 + 0.75) * P
P = max(P, 1.0)  -> +0x4254, stamp +0x4250 = game_time_minutes
```
`efeito(0x1e)` is the "Stock Prices" row of the events (`0x46b480`, see `cargo.md`). The manual's weights 40/10/20/30 and multipliers 10/1/30/1 match; the code adds the adjustment for company age, the 10-year post-bankruptcy penalty, the floor of 1.00, the economy state factor, and the +25% boost for the best / -20% for the worst criterion.

### 3.2 Trading price (`stock_trade_price` `0x43b410(n, commit)`, thiscall) [V]

`n` = shares bought (>0) or sold (<0) in this trade, 0 to only quote.
```
Pf = 0x43aea0();  if f32(+0x3c) < Pf and year - found <= 5:
    m = min(50, (game_time - +0x425c) / 40320)               ; months
    Pf = ((50-m)*(+0x3c) + (50+m)*Pf) * 0.01                  ; blend with the initial price
x   = clamp(n / shares, -0.2, +0.2)                            ; f32 0.2 in 0x5355fc
press = (n != 0) ? (1 - x)*(+0x34) + n : +0x34               ; if commit, +0x34 = press (f32)
r = (S + 1.4 * press * (S*5e-5)^0.33 * (100/liq)) / S         ; S = shares, liq = 0x5706cd (100, "Stock Liquidity")
r: if r < 0.6: r = 0.6 + (r-0.6)/2;  if r < 0.45: 0.45 + (r-0.45)/2;  if r < 0.3: r = 0.3
   else: r > 1.7: 1.7 + (r-1.7)/2; r > 2.5: 2.5 + (r-2.5)/2; r > 4: 4 + (r-4)/2; r > 6: r = 6
price = ftol(r*Pf + 0.5)            ; if commit, +0x427e = (f32) price
```
The manual's trading modifier (minimum 30% of the fundamental) is `r` (floor 0.3, cap 6; the manual says "no cap"). The pressure decays by (1-x) on each trade and by x0.9 per month (5.1), which reproduces "the effect diminishes over time". `pow` is the CRT's `0x51bab0`.

### 3.3 Update cadence [S]

There is no "stored price" that is updated in its own step: the price is a function of the state, recomputed on demand and cached per game minute in `+0x4254` (any posting zeroes the stamp). What the game writes:
- each trade with `commit = 1` writes the last quote to `+0x427e` and the pressure to `+0x34`;
- the company's monthly step (`0x4399d0`, 5.1): `+0x34 *= 0.9`, quote with commit and `+0x4282 = +0x427e`;
- change of economy state (`0x469fb0`/`0x46a010`): quote with commit for **all** companies (`0x43b410(0,1)`);
- year end (`0x43d800`, 8): quote with commit, annual archive and possible stock split.
The players' net worth uses the **last recorded quote** (`+0x427e`) in margin calls (7.3) and the live quote (`0x43b410(0,0)`) in the displayed net worth (7.1).

### 3.4 Issuing and buying back shares [S]
- **Issue** (`0x439060(n, flag, price)`, command `0x11` with value > 0): if `flag == 0` (player): `price = ftol(0x43b410(ftol(-0.7*n), 1))`; underwriting fee `n*price*0.05` in category 12; writes date and time to `+0x160`. Then `shares += n` and cash `+= n*price` (account 0, equity receives the opposite). The network/AI game calls it with `flag != 0` and the price already computed.
- **Buy back** (`0x438f70(n)`, command `0x11` with value <= 0, n = -value): `price = ftol(0x43b410(ftol(0.7*n), 1))`; brokerage `0.03 (0x5706c9) * n * price` in category 12; `shares -= n`; cash `-= n*price + brokerage`.
- Interface restrictions (LNG messages 276..278): minimum price and minimum 5-year weighted return, one year between issues (`+0x160`). The exact values remain open (UI).

## 4. Credit rating and interest

### 4.1 Prime rate (`0x46bac0(company_id)`) [V]
`prime = ftol((effect_pct(0x20, company) * 0.01 + prime_rate + 0.001) * 100) * 0.01`, with `prime_rate` = f32 at `0x5706d1` = `0.09 - state*0.01` (`0x469fb0`/`0x46a010`; initial `0,0x3da3d70a` = 0.08 in state 2). `effect_pct(0x20)` is additive (global + company + person + territory sum, `0x46b5d0`). The result is always a whole percentage: 9, 8, 7, 6 or 5% (state 0..4) plus the effect.

### 4.2 Rating (`0x43b650(X)`, X = hypothetical additional debt; metric 6 uses X = 0) [V]
Returns an integer 0..10 (as f64): LNG 1020..1030 = F, D, C, CC, CCC, B, BB, BBB, A, AA, AAA.
```
A    = Σ_{i=1..4, year-i >= found} (5-i) * (profit_i - interest_i) / 10     ; profit_i = Σ cat13 of the year, interest_i = cat[9] (negative)
rate = Σ principal*rate / Σ principal of the bonds (0 without bonds)
est  = (account6 + X) * rate                       ; account6 is negative: X adds the opposite way (faithful bug)
if cash < 0: est += cash * (prime + 0.03)
cover  = (est == 0) ? 10 : A / (-est)
s1   = cover >= 5: 10; cover > 2: 5 + cover; cover > 1: 3 + 2*cover; cover > 0: 1 + 4*cover; else 0
if year - found < 5: s1 += (5 - age) * 0.1 * (10 - s1)
T    = ftol(Σ account[0..5]);  ratio = (T > 0) ? (-account6 + X) / T : 1
s2   = ratio <= 0.1: 10; < 0.25: 10 - 4r; < 0.5: 9 - 8(r-0.25); < 0.75: 7 - 12(r-0.5); < 1: 4 - 16(r-0.75); else 0
R    = ((s1 + s2)*0.5 + 0.2*s1*s2) / 3 * econ[state]
E    = -account7;  if E < 1e6: R -= 10 - E*1e-5
age<5: a = max(age,1); R -= (5-a)*0.5; R = min(R, a+5)
ba   = year - +0x158;  if ba < 15: R = ba*R*0.0666
rating = clamp(ftol(R + 0.5) + effect_int(0x1f), 0, 10)
```
To obtain bonds the rating must be >= `0x5706d5` = 5.0 (= "B"), ignored if `0x5748fc != 0`. Bankruptcy nearly zeroes the rating for 15 years (factor `ba/15`).

### 4.3 Rate of a new bond (`0x4392e0(X)`) [V]
`rate = prime(company) + (10 - rating(X)) * 0.01`: prime plus 1% per level below AAA (matches the manual; the manual does not say that the rating includes the new principal).

### 4.4 Issuing and repaying bonds [S]
- **Issue** (`0x439320(principal, term, rate_flag)`, command `0x14`): refuses if there are already 20 bonds or rating(0) < 5.0. Rate = 4.3 with `X = principal`. If the flag is set: underwriting fee `0.02 * principal` (category 12). Cash `+= principal`, `account6 -= principal`; writes `{principal, year + term, rate}`. The AI uses principal 500,000 and term 30; the player chooses through the interface (the $500,000 granularity comes from the manual; the code accepts the command's value).
- **Repay** (`0x4391b0(i, penalty)`, command `0x15`): `account6 += principal`, cash `-= principal`; if `penalty`: `0.02 * principal` in category 12 (LNG 288 "prepayment fee"); removes the bond (shifts the list).
- **Maturity**: at year end (8), every bond with `maturity == year + 1` is repaid without penalty.
- **Interest**: monthly on cash (5.1) and quarterly on the bonds (`average_rate * account6 * 0.25` in category 9, in months 3, 6, 9 and 12), always at the weighted average rate (not at each bond's own rate).

## 5. Company monthly step (`0x4399d0`, per active company, day 28 at 23:59; `time.md` 7.4) [S]

It does not run if `0x5748f8 != 0`. Order:
1. **Investor attitude** `+0x4276`: if there is a human chairman: `0`; otherwise `mood = mood*0.92 + ((1 - H/(shares+1)) + 1)*0.5*0.08` with `H` = shares held by human players.
2. **Track maintenance** (cat 5): `spend = account3 * -0.005` (0 if the track value is negative), times `effect(0xc)`; goes to cash and to category 5.
3. **Overhead** (cat 10): `-(+0x138)/12 * effect(0xf)`.
4. **Interest on cash** (cat 9): cash `>= 0`: `(prime - 0.04) * cash / 12`; cash `< 0`: `(prime + (10 - rating)*0.01 + 0.02) * cash / 12`.
5. **If `month % 3 == 0`** (quarter): interest on the bonds (4.4) and **dividends** (section 6).
6. **Salaries** (cat 11): `-(+0x134)/12` (and the chairman receives `ftol(+0x134/12)` in personal cash) and `-manager_salary/12 * effect(0x10)`.
7. `+0x34 *= 0.9`; `0x43b410(0, 1)`; `+0x4282 = +0x427e`.

## 6. Dividends (resolves the open item from `time.md`) [S]

Dividends are paid **quarterly: in the monthly step of March, June, September and December** (day 28 at 23:59, inside `0x4399d0`, `month % 3 == 0`), before salaries.
```
d = +0x30 (annual, per share);  paid = shares * d / 4
cash_after = cash - paid
dmax = 0x43edf0()           ; maximum sustainable annual dividend (6.1)
if d > 0 and (cash_after < -0.2*equity  or  dmax <= 0.01):  d = 0; +0x30 = 0; message LNG 2274 "dividend suspended"
else if dmax < 0.75*d:   d = dmax; +0x30 = f32(dmax); message LNG 2713 "board reduced the dividend to %1" (player's company only)
if d > 0:
    cash -= shares*d/4;  account7 += shares*d/4                 ; does not go through the income statement
    +0x38 += d/4
    for each person with shares of the company (positive or negative): person_cash += ftol(person_shares * d / 4)
```
Shares outside the people's portfolios (the public) receive the dividend from the company's cash but the money goes to no one. The player's control (command `0x12`, `0x43bfd0`) only writes `+0x30` without validating; the refusal of increases happens in the interface (LNG 2370, "refuses to let you raise the dividend", using 6.1).

### 6.1 Maximum sustainable dividend (`0x43edf0`) [V]
```
cashps = f32(cash / (shares + 1));  n = min(3, year - found)
NI = max(0, max_i profit_i), Rv = max(0, max_i revenue_i)   (i from (month == 12 ? 0 : 1) to n, i years ago;
      i = 0 uses the raw sums of the current year cat[0..12] and cat[0..4], without annualizing; i >= 1 uses archive k = i-1)
X = max(NI, Rv);  y = min(NI, 0.5*X)
if n < 2: y = max(y, shares * +0x3c * 0.05)
y = f32(min(y / (shares + 1) * 1.25, cashps))
ref = (n == 0) ? +0x3c : price at the end of the previous year (archive, metric 0)
dmax = max(0, min(ref * 0.35, y))
```
Read in the disassembler and proven: the two maxima start at 0 (`0x535340`), `X = max(NI, Rv)` only limits `y` to half of `X` (the reason for `max(NI, Rv)` is still unknown, but the calculation is proven).

## 7. Player: shares, net worth and margin

### 7.1 Personal net worth [S]
`0x4a7620`/`0x4a76b0(2)` = `cash (+0x12a) + Σ_c shares_c * 0x43b410(0,0)_c` (sum over the 36 positions; short positions count as negative).

### 7.2 Buying and selling [S]
- **Buy** (`0x4a7300(person, c, n, forced)`): if not forced it requires `0x4a6f60`; `0x43b410(n, 1)`; cost `= ftol(quote_after(0,0) * n)` and debit `ftol(cost * 1.03)` (3% brokerage from `0x5706c9`); `person_shares += n`; then `0x46bb10` (margin calls).
- **Sell** (`0x4a73d0(person, c, n, forced)`): limits `n` to the shares held (except forced/short sale); `price = ftol(0x43b410(-n, 1))` (quote **during** the sale), proceeds `ftol(0.97 * price*n)`.
- **Permissions** (`0x4a6f60`/`0x4a7190`): buying shares of another company requires `0x573d74` (advanced/expert model) or being the chairman; margin requires `0x573d72` and `0x5706c0`; short selling requires `0x573d73` and `0x5706bf`, only of a company they do not chair, up to the limit `0x43e340` (half, or a quarter with the flag, of the free float) and with a quote >= `0x535784`. Buying requires free float `0x43e580 = shares - Σ long positions of active people` >= n.
- **Lot** (`0x4a6e00(person, index, buy)`, [V] by snapshots): AI person: 1000. Human: `n = (ftol(|position| * 0.04 + 1000) / 1000) * 1000` (buy uses the signed position); buy: `ok1 = person_can_buy(index, margin = 0, 1000)`, then `n -= 1000` and `person_can_buy(index, margin = !ok1, n)` while `n > 1000` and refused; sell: `person_can_sell(index, short = (position < 1000), 0, n)` through the same loop; result `max(1000, ((n + 500) / 1000) * 1000)`.

### 7.3 Margin and margin calls (`0x4a7a40`, called from `0x46bb10` after each trade and in the monthly step) [S]
`power = cash + Σ position_c * +0x427e_c * (0.5 if long position; 1.5 if short)`. If `power >= 0` the deadline `+0x544` is zeroed. Otherwise, for the human player: first warning (LNG 2270 approximate) and deadline = `date_to_minutes(year, month, 28, 23, 59) + 0x9d7f` (28 days minus 1 min after day 28 at 23:59, that is, until the 28th of the following month); after the deadline, or immediately for the AI, the broker sells (in lots of 1000, `0x4a73d0`) or buys back short positions until `power >= 0`, in two passes (the first sparing the shares of the chairman's own company), with LNG messages 2271/2272. Afterwards, short positions in companies without free float (`0x43e340 < 0`) are forcibly covered (LNG 2273).

## 8. Company year end (`0x43d800`, from `sim_year_end`) [S]
1. Archives the 14 metrics, the categories and the accounts (shifts the archive, 10 years), zeroes the year's categories, `+0x38`, `+0x192/+0x196/+0x19a`.
2. **Overhead** `+0x138` (detailed and corrected in 16.1: integer division by `100000`; the "average" is `(0 + R_Y + R_{Y-1}) / 3`, because the zeroed year counts in the divisor): `g = sqrt(max(1, r/100000))` compressed (above 10, 15, 20 each excess halved); `+0x138 = max(1000, ftol(r*g*0.01))`.
3. Bonds with `maturity == year+1` are repaid (4.4).
4. **Stock split**: quote with commit; if `> 100`: `n = ftol(+0x427e * 0.02)`; shares, portfolios and `+0x34` `*n`; `+0x30`, `+0x38`, `+0x3c` and the archive's price, equity, revenue, profit, dividend and `+0x38` columns `/n`; then **`+0x4250 = 0` and a second quote with commit** (`0x43b410(0, 1)`, already with the new shares: rebuilds the `+0x4254` cache, the no-dividend price `+0x427a` and `+0x427e` before the people's net worth archive, step 10 of `sim_year_end`; proven in Example 30 days, company 5, 2-for-1 split in 1876); message LNG 169 ("split %2 for 1"). `0x43b410` returns 0.0 (`0x53500c`) without touching the cache or `+0x427e` when `+0x16e == 0` (nonexistent company; company 1 of #03 at the start of the scenario).
5. The board's annual evaluation `0x43c760` is **not** called from here: `sim_year_end` runs it before `company_year_end` (step 4 of `world-tick.md` 3.4, section 13).

### 8.1 Board annual evaluation (`0x43c760`) [V]
See section 13 (chairman's performance and salary, bonus, position in the territories, revenue multiplier, manager candidates, warning and dismissal, liquidation) and section 16 (overhead, archived metrics, year 9001).

## 9. Bankruptcy (`bankruptcy` `0x43bc30`, command `0x13`) [V: accounts, shares, bonds, cache; S: restrictions]
```
each bond: principal = principal/2 (truncates);  H = (Σ original principals)/2
account6 += H;  cash = (cash - H) + H (no effect, except rounding);  account7 -= H      ; half the debt disappears and becomes equity
x = cash;  if cash <= 0: x = cash*0.5            ; positive cash is confiscated whole; negative cash is cancelled by half
cash -= x;  account7 += x
shares = ftol(shares * 1.5 * 0.001) * 1000          ; +50% (the constants are 1.5 and 0.001, in this order) (network version >= 0x2332, always in local play)
0x43b410(0, 0) (requote only: the fundamental price stamp/cache is recomputed with the OLD bankruptcy year)
+0x158 = current year                                 ; penalties: price (10 years, 3.1) and rating (15 years, 4.2)
```
"New shares" go to no one. Restrictions (LNG 297, 3412: "cannot declare again", "lost money 2 years in a row") live in the interface and were not located; the AI only declares with `0x43bc30` under the conditions of 9.1.

### 9.1 AI (`0x45fbf0`, per AI company) [S, summary]
Policies (`0x5704ac+2`: 0 high dividends and aggressive buyback, 1 moderate, 2 none; LNG 3404..3409) and permissions (`0x5706ac..b1`): the AI buys back shares and repays the highest-rate bonds when it has cash (> 600,000 or 800,000*limit), issues 500,000/30-year bonds when cash falls below -250,000 and simulates 1..N issues choosing the best net gain (-8,000 per bond), declares bankruptcy if cash < -300,000, 3+ years of loss (> -20,000) and the last bankruptcy more than 4 years ago, and once a year (December) resets the dividend from the weighted average of the profits (3,2,1) with the cap `0x43edf0`. The exact values and thresholds are under "Open items".

## 10. Merger and chairmanship [V]
- **Merger** (commands `0x22`/`0x23`, proposals at `0x574ca0`, `0x48b4f0`/`0x4015a0` = `0x48b5d0`), **chairman election** (commands `0x24`/`0x25`, proposals at `0x574ca4`, `0x42ed10`/`0x42ee00`) and **chairman change** (`0x438900`): exact formulas and constants in section 15 (tested in `company.rs`). Summary: the proposer offers a price per share (u16); each AI shareholder votes by a draw with the probability from 15.1; the free float votes as a block by the fraction `C`; it passes with more than half of the target's shares; failure writes `+0x14c = game_time_minutes` (a one-year wait, LNG 388).
- Industry purchase (command `0x2d`, `0x43eb60`): price `0x40bae0`, account 5 (purchased industries) `+= price`; the sale returns half (the other half goes to category 3).

## 11. Economy state
The variable (`0x570717`, 4 bytes, 0..4) and the semiannual step are in `cargo.md` section 9. What the step does in finance: `prime_rate = 0.09 - state*0.01` (4.1), requote of all companies, and the multipliers `0x5504d0` (price, 3.1) and `0x43b650` (rating). State changes are applied by `0x469fb0` (also used by scenarios/events).

## 12. Divergences from the manual (the code wins)
- **Price weights**: the manual (40/30/20/10 and 10x/1x/1x/30x) matches, but the code adds: a +25%/-20% adjustment for the best/worst criterion, weights by company age (only book value in the first year), a cap on the dividend criterion at 1.13x the largest of the others, an economy state multiplier by table value (0.8 to 1.2; the manual says +/-10% per level, the code uses +/-10% and +/-20%), a floor of 1.00 and the post-bankruptcy penalty.
- **Trading modifier**: the manual says floor 30% and no cap; the code has floor 0.3 and cap 6.0 with compression by bands and depends on the number of shares and on "liquidity" (100).
- **Brokerage**: the manual does not mention it; the code charges 3% on players' share purchases and sales and on the company's buyback, and a 5% underwriting fee on issue.
- **Dividends**: "quarterly" matches (months 3, 6, 9, 12), but they are paid in the monthly step and the board's cap is 35% of the reference price, 1.25x profit per share and the cash per share (6.1).
- **Rating**: the manual gives the bands of the debt/assets ratio (table 5-5); the code uses piecewise linear functions of two variables (interest coverage and debt/assets), the 4-year weighted average, an economic multiplier, a penalty for equity < 1 million, age and bankruptcy (15 years), and the minimum level for bonds is "B" (5).
- **Bonds**: the rate is prime + 1% per level below AAA (matches), but the prime is a whole number (5..9%) and the new principal enters the rating calculation. The repayment penalty is 2%; the issue fee is 2%; maturity is paid automatically at the end of the year before the maturity year; maximum of 20 bonds.
- **Bankruptcy**: "half the debt disappears" matches; the code also cancels half of negative cash, confiscates positive cash, issues +50% shares (rounded to thousands) and keeps the rating low for 15 years (the manual says "ten").
- **Interest on cash**: the manual says "about 50% of prime"; the code pays `prime - 4%`.

## 13. Company annual review (`company_annual_review` `0x43c760`) [V]

Called by `sim_year_end` once per company (step 4 of `world-tick.md` 3.4), on Dec 28 23:59 and **before** `company_year_end` (`0x43d800`): the year's categories are still full and the archive `k = 0` is still the previous year. It does nothing if `+0x16e == 0` (nonexistent company) or `0x5748f8 != 0`. The live inputs come from `0x43ad60`: price `P` = metric 0 and profit per share `E` = metric 3 (section 1). Test `annual_review_matches_original` (`tests/company.rs`, 8000 cases, exact equality of all fields written, of the two people and of the RNG state).

Notation: `year` = `game_date & 0xffff`, `age = year - founding (+0x148)`, `ftol` truncates toward zero, integer `/` is C's signed division. Everything in 53-bit f64; the points where the original stores in f32 are marked.

### 13.1 Chairman's performance (`+0x46a`, the person's `+0x52b`)
```
prev = (founding == year) ? f32(+0x3c) : archive[1].metric0 ;  if prev <= 0.01: prev = 0.01
g1  = f32(P/prev - 1)  ; g1 > 1: g1 = sqrt(g1) ; g1 < -1: g1 = -sqrt(-g1) ; g1 = clamp(g1, -2, 2)   [f32]
a = E ;  b = (founding == year) ? 1.0 : archive[1].metric3 ;  (a == 0: a = 0.01 ; b == 0: b = 0.01)
g2 = a>0,b>0 : q = a/(b+1) - 1          a<0,b<0 : q = b/(a-1) - 1          a>0,b<0 : q = a/(1-b) - 1
     a<0,b>0 : -1   (no compression)     ;  q > 1: sqrt(q) ; q < -1: -sqrt(-q) ; clamp(q, -2, 2)
h2 = 0.5 * g2
mix = (g1 >= h2) ? 6*g1 + 4*h2 : 4*g1 + 6*h2                      ; the larger of the two weighs 6
v = (mix * 0.05) * 100 ;  perf = (v < 0 ? -(sqrt(-v)*7.07) : v > 0 ? sqrt(v)*7.07 : 0) * 1.8   ; |perf| <= 113.8
perf = f32(perf) ;  if 0.5 <= P < 10 and perf > 0: perf = f32(perf * P * 0.1)                   ; cheap shares yield less
w = age < 3 ? age*0.15*0.45 + 0.225 : 0.45                    ; 0.225, 0.2925, 0.36, then 0.45
+0x46a = ftol((1 - w)*+0x46a + w*perf)                            ; chairman's performance in the company (|value| <= 114)
if there is a chairman: person.+0x52b = ftol(person.+0x52b*0.55 + perf*0.45)   ; personal reputation (the chairman change limits it to >= -99, 15.4)
```
Constants: `0x535470` 0.05; `0x5351a8` 100; `0x5356f0` 7.07; `0x5356e0` 1.8; `0x5356d0` 0.15; `0x535108` 0.45; `0x5356c0` 0.225; `0x535118` 0.55.

### 13.2 Chairman's salary (`+0x134`)
```
target = ftol((sqrt(Σ cat[0..4]) + 200) * (3*(+0x46a + 40)) * 0.1)     ; revenue of the year (cat 0..4) and the new reputation
financial model = 0x574872 & 0x38:  0 (basic): s = ftol(+0x134 * 1.5) ; 8 (advanced): s = ftol(+0x134 * 1.25) ; else s = +0x134
+0x134 = max(1000, ((ftol(0.65*s + 0.35*target) + 500) / 1000) * 1000)   ; rounds to the thousand
```
The factor 1.5 / 1.25 before the mix changes the salary's equilibrium point: it converges to 14 x `target` in the basic model, 1.87 x `target` in the advanced one and 1 x `target` in the expert one (each year `s <- 0.65*k*s + 0.35*target`). Initial salary 10,000 (`0x438a10`, `0x438900`).

### 13.3 Bonus (`+0x474`, category 11)
```
if year - (i16 +0x46e) > 1 and there is a chairman:                ; at most one bonus every 2 years
    r = rng_range(20, 110)                              ; the only conditional RNG use
    if r < +0x46a:                                      ; only with reputation > 20
        b = max(5000, (+0x46a * +0x134) / 100 / 1000 + 1000)       ; integer divisions in sequence
        +0x46e = year ; person.cash += b ; posts -b to category 11 (lifetime copy included) ; cash -= b ; equity += b
        +0x474 = b
    else +0x474 = 0
else +0x474 = 0
```
The bonus goes through the ledger (zeroes the price stamp, `+0x4250`) and enters the profit of the following accounts in the same call.

### 13.4 Position in the territories (`+0x47a + t*0x1ed` i16, `+0x4229`)
Reference base `base = 5000`; if `0x573e08 != 0` (reference speed u8, `world-tick.md` 3.4 step 2): `speed = metric 11 (+0x19a / max(+0x196,1), integer)`, `base = ftol((min(speed/ref, 2.0) - 1)*2000 + 5000)` (3000..7000).

Counters of the company's stations (`+0x39 == id`, list `0x574c60`, `+0x4ad` = territory i32 0..31) accumulated in f32 per territory `t`: `B[t] += u16 +0x4b5` (lots that the industries generated for the station in the year; `industry_spawn_lot` `0x40a770` increments it) and `A[t] += u16 +0x4b9 + u16 +0x4b7` (lots received and dispatched with confirmed delivery; `0x4bf760` increments `+0x4b7` at the origin station and `+0x4b9` at the destination one). `0x4beae0` zeroes the three (and the year's revenues `+0x59`/`+0x5d`, 8 consecutive bytes) in `industry_year_reset` (`world-tick.md` 3.4 step 15), after the review. For `t = 0..31`, in order: `TA = ftol(TA + A[t])`, `TB = ftol(TB + B[t])` and, if `B[t] > 3`: `s = ftol((A[t]/B[t] - 1)*4000 + base)`, `pos[t] = ftol(0.3*s + 0.7*pos[t])`.
```
d = max(TB, 1) ;  rnd = rng_range(-200, 200)                             ; 1 draw
g = rnd + ftol((TA/d - 1)*4000 + base)
tmp = ftol(0.7*+0x4229 + 0.3*g)
for t = 0..31:  pos[t] = clamp(i16(pos[t] + rng_range(-200, 200)), -10000, 10000)     ; 32 draws, 16-bit sum
+0x4229 = clamp(tmp, 0, 10000)
```
Initial value `+0x4229 = 5000` and `pos[t] = 5000` (or `2*territ.+0x4e - 5000`; `0x43ddb0`, section 17). The use is the breakdown/accident penalty of trains (`trains.md` 5.3). **RNG per company: 33 fixed draws + 1 from the bonus + those of the candidates (13.6)**; the "68 draws in 2 of 5 companies" of `world-tick.md` were 2 x 34 (without odd years).

### 13.5 Revenue multiplier (`+0x4248`, f32; used in `cargo.md` 4 and 4.4)
```
R = Σ cat[0..4] ;  L = Σ cat[0..12]                      ; of the current year, already with the bonus of 13.3 (L includes -b)
age > 0: R += 0.7 * Σ archive[0].cat[0..4] ;  L += 0.7 * Σ archive[0].cat[0..12]
age > 1: R += 0.4 * Σ archive[1].cat[0..4] ;  L += 0.4 * Σ archive[1].cat[0..12]
R < 1: R = 1
m = 1 - (L/R - 0.2) / 3 ;  m_f32 = clamp(m, 0.8, 1.2)      ; cap/floor stored as 0x3f4ccccd / 0x3f99999a
age < 5: m_f32 = f32((age * m_f32 + (5 - age)) * 0.2)     ; blend with 1.0 in the first 5 years
chairman humano: m_f32 = f32((m_f32 + 1) * 0.5)
```
It is a rubber band: the higher the profit margin (L/R), the lower the revenue per delivery in the following year (0.8 with a profit margin of 80%, 1.2 with a loss of 40% of revenue); with a human chairman the effect is halved.

### 13.6 Manager candidates (odd years, `year & 1`)
`+0x140` and `+0x144` are regenerated: the two old ones get `use[c]++` (so they do not come out again), `+0x140 = manager_pick_candidate(-1)`, then `+0x144 = manager_pick_candidate(-1)` (already with the new `+0x140`), and the counters go back. The draws come from section 14.1 (2 or more each).

### 13.7 Chairman warning and dismissal [V; Fire scoreboard]
Only if `0x573d7a == 0` (not the editor) **and** the restriction `0x5706ba` ("Being fired as chairman", LNG 1284, table 13.9) is on; dismissal still requires `0x573d75` (financial model >= advanced) and a chairman present. `S` = shares (`+0x2c`), `held` = sum of the long positions (> 0) of the **active** people (`person.+4 != 0`) in the company (position `idx` of the company in the set `0x570729/0x57072d`).
```
if S - held > S/2:                                          ; more than 50% of shares outside the people
    n = 0 ; t = -15
    repeat: y = year - n ; exit if y < founding or y < (i16 +0x470)        ; only years under the current chairman
            R = (n == 0) ? +0x46a : archive[n].metric12 ; exit if R >= t   ; reputation below -15, -10, -5
            E' = (n == 0) ? E : archive[n].metric3 ;       exit if E' >= 1.0   ; profit per share < $1
            n += 1 ; t += 5 ; exit if t >= 0                                    ; at most 3 years
    if n >= 2:
        pct = min(100, f32(-(+0x46a) * 1.75))
        votes = ftol(pct * 0.01 * (S - held))              ; the public votes "yes" on the fraction pct
        if pct > 50:  votes += Σ long position of every AI person (+0x122 == 0) who is NOT the company's chairman
        if votes > S * 0.5:
            if (i16 +0x472) < year - 1:  warning: if the chairman is the local person (0x566ca4) and 0x570237 == 0: dialog box LNG 2277 ; +0x472 = year
            else: dismissal: LNG 2275/2276 and company_set_chairman(0) = 0x438900(company, 0)
```
Dismissal and liquidation are the **last steps** of the review (after writing reputation, salary, bonus, position and candidates): `news_post` (LNG 0x8e3/0x8e4) and `0x438900(company, 0)`; then `0x438170(company, f)` and `news_post` (LNG 0x8e7/0x8e8). The byte `0x574bc8 + 0x240` (interface option, outside the save) is 0 in the default configuration: `f = 0`. That is, **a warning in one year, dismissal in the next** (even for AI chairmen, without a message) if the company keeps doing badly. `0x438900` is in section 15.4.

### 13.8 Liquidation by creditors [V; Liquidate scoreboard]
Same gate as 13.7 (editor off, restriction `0x5706ba`), but without the `0x573d75` requirement. Counts consecutive years `n = 0, 1, 2` (price threshold `thr = 5, 7, 9`):
```
repeat: y = year - n ; exit if y < founding
        price(y) = (n == 0) ? P : archive[n].metric0 ;  exit if price >= thr
        equity(y) = (n == 0) ? -account7 : Σ account[0..5] + account6 of the account archive k = n-1 ;  exit if >= 0
        profit(y) = Σ cat[0..12] (n == 0: of the year; else archive k = n-1) ;  exit if >= -10000
        cash(y) = account0 (n == 0) or archive k = n-1 ;  exit if >= 0
        n += 1 ; thr += 2 ; exit if thr >= 11
n == 2: if the company is the local one (0x574414) and 0x570237 == 0: warning dialog box LNG 2278 (one year to improve)
n == 3: 0x438170(company, f) with f = 1 if (network version >= 0x232d, at most 1 player and byte 0x574bc8+0x240 != 0) else 0 ; LNG 2279/2280
```
Three years in a row with price < $5/7/9, negative equity, a loss > $10,000 and negative cash. `0x438170` (section 15.5) deletes the trains, releases industries and stations (the stations are left without an owner, LNG 2280), zeroes the company's column in the portfolios, releases the manager and sets `+0x16e = 0`.

### 13.9 Scenario restrictions and financial model
The bytes `0x5706a9 + i` (`i = 0..21`) are the editor's "General Restrictions" (LNG `1267 + i`, table `INTERFACE_ALLOWED_DESC`); 1 = allowed:

| `i` | Byte | Restriction | | `i` | Byte | Restriction |
|---|---|---|---|---|---|---|
| 0 | `a9` | Stock selling | | 11 | `b4` | Retiring a train |
| 1 | `aa` | Stock buying | | 12 | `b5` | Buying a train |
| 2 | `ab` | Accessing the stock market screen | | 13 | `b6` | Laying track |
| 3 | `ac` | Declaring bankruptcy | | 14 | `b7` | Building a station |
| 4 | `ad` | Issuing stock | | 15 | `b8` | Building a station support building |
| 5 | `ae` | Buying back stock | | 16 | `b9` | Buying an industrial building |
| 6 | `af` | Issuing bonds | | 17 | `ba` | **Being fired as chairman** |
| 7 | `b0` | Repaying bonds | | 18 | `bb` | Assuming chairmanship of another company |
| 8 | `b1` | Changing the dividend rate | | 19 | `bc` | Resigning as chairman |
| 9 | `b2` | Setting the throttle | | 20 | `bd` | Merging companies |
| 10 | `b3` | Replacing a train | | 21 | `be` | Starting a company |

The names in `ai.md` 1 (`b5/b6/b7`, `b9`, `ac`, `ae`, `af`, `b0`, `b1`, `be`) match; `0x5706ba` is the gate of section 13.7/13.8 and `0x5706bc` that of the LNG 2863 message ("this scenario does not allow you to resign"). The financial model (`0x574872 & 0x38`: 0 basic, 8 advanced, 0x10 expert; `0x474280`/`0x495700`) turns on `0x573d74/75` (>= advanced: buying shares of other companies, dismissal, votes) and `0x573d72/73` (expert: margin and short selling).

### 13.10 What the review does not do
There are no takeovers in the review: mergers (`0x22`) and chairmanship contests (`0x24`) arise only from player commands (the AI routines, `0x4a8800`/`0x4a8af0`/`0x436b30`, do not call `0x48b4f0` or `0x42ed10`); the AI only buys and sells shares. The votes are in section 15.

## 14. People, managers and candidates

### 14.1 `0x438450` does not generate people: it picks a manager (`manager_pick_candidate`) [V]
The name `person_generate` in `symbols.toml` is improper: the function returns the **index (0..39) of a manager** from the fixed table `0x54fdad`, and never creates a person record. `thiscall(company, forced)`, `ret 4`; `forced = -1` draws. Test `manager_pick_matches_original` (6000 cases: index, RNG and network cursor equal).
```
y = year - (month != 12)                         ; reference year (December: the year that is ending)
R = (founding <= y) ? Σ cat[0..4] of y (y == year: categories of the year; else archive k = 0) : 0      ; the original's 3 passes use the SAME y
B = R * 1.4 * 0.01 * rng_range(25, 180) * 0.01           ; target salary = 0.35% to 2.52% of revenue
if B < 8000: B = rng_range(1000, 12000)                    ; no history: random target
c = (0x5748f8 != 0) ? (0x565154 = (0x565154 + 1) % 40) : rng_range(0, 39) ;  if forced != -1: c = forced
tries = 4000 ; salary_ok = avail_ok = true ; lo = 0.8f ; hi = 1.3f
repeat:
    reject if use[c] != 0 (0x573e09[c] = company that employs c) or c == +0x140 or c == +0x144
             or (salary_ok and not (lo < salary[c]/B < hi)) or (avail_ok and available[c] == 0)     ; 0x570638[c], from the era/map
    else return c
    if (tries & 15) == 15: lo *= 0.96 ; hi *= 1.04 ; if tries <= 1000: salary_ok = false ; if tries <= 500: avail_ok = false
    next: network mode: cursor = (cursor+1) % 40 ; else tries > 60: c = rng_range(0, 39) ; else c = (c+1) % 40
    tries -= 1
```
RNG consumption: 2 (or 1) for `B`, 1 for the initial `c` (even if forced, except network mode) and 1 per rejected attempt while `tent > 60`. Callers: `company_init` (3 times), `company_set_manager` (replacement) and 13.6.

### 14.2 Manager table (`0x54fdad`, 40 records of 0x11 bytes)
`+0` annual salary i32, `+4` four pairs `(effect u8, pct i8)` (effect 0 = empty). Name = LNG `1456 + 2i`, biography `1457 + 2i` (`MANAGER_NAME`). Salaries (US$/year) by index: 0 Ames Oakes 8000, 1 F. Billings 3000, 2 E. Debs 85000, 3 J. W. Garrett 21000, 4 R. Gerwig 37000, 5 D. Gooch 44000, 6 C. M. Hays 77000, 7 J. Hopkins 41000, 8 T. Judah 29000, 9 C. Mayer 89000, 10 O. Murray 87000, 11 G. Nagelmachers 46000, 12 W. Palmer 39000, 13 G. Stephenson 43000, 14 W. Strong 11000, 15 T. Swann 6000, 16 R. Trevithick 14000, 17 G. Twitchell 4000, 18 W. Van Horne 26000, 19 G. Westinghouse 35000, 20 R. White 12000, 21 D. Willard 75000, 22 A. Robinson 19000, 23 P. Randolph 29000, 24 A. Carnegie 52000, 25 R. Diesel 3000, 26 B. Holladay 26000, 27 B. Masterson 38000, 28 H. Booth 13000, 29 A. Chapelon 36000, 30 T. Crampton 4000, 31 R. Garbe 6000, 32 H. Garratt 14000, 33 H. Giffard 20000, 34 A. MacNab 10000, 35 G. Pullman 94000, 36 W. Schmidt 22000, 37 E. Siemens 6000, 38 R. Stevens 73000, 39 J. Wootten 4000. The effects (`+4`) are used by `ai_manager_value` (`ai.md` 6) and, when hiring, add `pct` to `company.+0x1ae + 2*effect` (i16, limit +-127; `0x438710`, which subtracts when firing).

### 14.3 Hiring a manager (`company_set_manager` `0x438780(g, charge)`) [S]
Ignored if `use[g] != 0`. Fee `f = (((ftol(effect(0x10, company) * salary[g])) / 2) / 1000) * 1000`. Removes the current manager's effects and releases `use[current] = 0`; writes `+0x13c = g`, applies the effects of `g`, `use[g] = company id`; if `charge`: `-f` in category 11, in cash (`account0`) and `+f` in equity. Then regenerates (14.1, with RNG) `+0x140/+0x144` of all companies that pointed to `g`. The monthly salary is `-salary[g]/12 * effect(0x10)` (section 5, item 6).

### 14.4 Tycoons (people) [S]
- **Origin.** The 41 tycoons come from the table `ai_persona_table` `0x551e88` (`ai.md` 3; record 0x23, index 0 = generic player). Name = LNG `1539 + 2p`, biography `1540 + 2p` (fields `+0x1f`/`+0x21`, `PLAYER_NAME`); the portrait comes from byte `+1`. At the start of a game/scenario (`0x473590`) each active person gets `+0x52f = persona`, with name and biography copied from the LNG (`_strncpy` 30 and 250 bytes). A persona is chosen by `0x4a7990(hint, step, include0)`: draw `rng_range(0, 40)` (or `(step + 41 + hint) % 41`), advancing by `step` modulo 41 until a persona that no active person uses (99 attempts, then 0).
- **New record** (`0x4a6b00`, `0x4a6a60` inserts into the list `0x574c68`): `+0 id`, `+4 = 1` (active), `+0x122 = (id == 1)` (human), `+0x12a` cash = **100,000** (`0x40f86a00` in the high dword), shares zeroed, reputation `+0x52b = 0`, `+0x263 = 0` (no company), `+0x544/+0x548/+0x551/+0x555 = 0`, `+0x267 = rng_range(60, 450) * 1440` (minutes until the AI person can found a company). There is an extra draw `rng_range(0, 40)` that marks as used (`persona byte +0 = 1`) the first free persona starting from the drawn one without assigning it to the person: leftover code (it consumes RNG and exhausts the set; with all 41 used the loop does not terminate). Net worth archive `+0x133` zeroed.
- **World start** (`0x474280`): each person gets `+0x548 = rng_range(-32767, 32767)` (the AI's `rng_hash_range` seed), `+0x551 = 0` and `+0x267 = clamp(ftol((rng_range(-80,80) + 60 + (200 - StartsCompany_persona)*1.5) * 1440), 72000, 576000) + ((4 - financial_model) - industrial_model) * 80` (50 to 400 days).
- **Life cycle.** There is no aging, death or retirement in the executable: a person only disappears through `0x4a6a00` (the "defeat" scenario rule, deletion in the editor or adjustment of the list at game start), which removes the chairmanship (`0x438900(company, 0)`), zeroes the 36 positions and sets `+4 = 0`. The reputation `+0x52b` changes only in 13.1 (every year, 55/45 with the performance) and on chairman change (15.4).
- **Personal money** (`+0x12a`, f64): chairman's salary `ftol(+0x134/12)` per month (section 5), quarterly dividends (section 6), annual bonus (13.3), share purchases and sales (7.2), the 3% fee, and company founding (section 17). The net worth archive (`0x4a7880`, in `sim_year_end`, step 10) shifts 9 years of `{cash, value of shares = Σ position * live quote}` (16 bytes per year, `+0x133`).
- **Effect on the AI.** `ai_person_turn` (`0x4a8800`) uses the persona's 7 numbers (Starts Company etc., `ai.md` 3) and the reputation via 15.1/15.3.

## 15. Votes and chairman change [V]

The two proposal records live at `0x574ca0` (merger: `+4` u16 proposer, `+6` u16 target, `+8` u16 price per share, `+10 + i` "person i has answered", `+0x2a + i` vote) and `0x574ca4` (chairmanship: `+4` u16 company, `+6` u16 challenger, `+8 + i` answered, `+0x28 + i` vote). `i` = the person's position in the list. Human votes arrive by command (`0x23`, `0x25`) and the evaluation only runs when **all** people have answered (`+10+i != 0` / `+8+i != 0`); AI votes are drawn in the evaluation itself (no answer pending, no RNG before that). In a network game of version >= `0x232d`, an inactive company aborts the vote.

### 15.1 Merger (`0x48b5d0`, called by `0x4015a0`; proposals created in `0x48b4f0`) [V]
`0x48b4f0` marks on the way out: the proposer's chairman (`person.+0x263 == proposer`) and every shareholder of the target with a position > 0 vote: the proposer's chairman `yes`, the AI `no` (provisional), human pending. The evaluation, with `S` = target's shares, `F` = target's free float (`0x43e580` = `S - Σ long positions of active people`):
```
P_n = target's quote (0x43b410(0,0), f32) ; P_f = fundamental price (0x43aea0)
v   = f32((P_f + P_n) * 0.5) ;  v < 1: v = 1                    ; reference price
ef  = effect(0x22, proposer)                                   ; multiplicative effect 0x22 of the proposer (1.0 without effects)
A   = f32(((offer / ef) / v - 1) * 0.7 + 0.1)                   ; offer = u16 from the record
B   = f32((r5 - 0.1) / 3 + A)                                    ; r5 = metric 5 of the proposer (5-year weighted return, 16.2)
C   = f32(rng_range(-10, 10) * 0.01 + B)                         ; 1 draw
for each person p (in order), AI (+0x122 == 0) with position > 0 in the target:
    q = f32(C - 0.1) ;  if p is the target's chairman: q = f32(q - 0.45)
    q = f32(rng_range(-20, 20) * 0.01 + q) ;  yes if q * 100 > rng_range(0, 100)          ; 2 draws per AI
yes = Σ position of those who voted yes (humans with the stored vote, AI with the drawn one; only positions > 0)
public = (ftol(F * clamp(C, 0, 1)) / 1000) * 1000                ; the free float votes on the fraction C
passes if yes + public > S / 2                                    ; S/2 with truncated sign
```
Constants: `0x5350f8` 0.7; `0x535178` 0.1; `0x535020` 1/3; `0x5350b8` 0.01; `0x535108` 0.45; `0x535070` 100.0f; `0x535124` 0.5f.
Effect: approved => `0x43c3c0(proposer, target, offer)` and message LNG 24; rejected => `proposer.+0x14c = game_time_minutes` (a one-year wait, LNG 388) and LNG 25. The proposal is deleted (`0x466cc0`) in both cases. Test `merger_vote_matches_original` (6000 cases: votes, merger call and arguments, `+0x14c`, RNG).

### 15.2 Merger execution (`0x43c3c0(proposer, target_id, offer)`) [S]
Reassigns to the proposer: map track (`0x574c24`, owner `+2`), trains (`+0x41`, sum in `+0x27`), stations (`+0x39`, sum in `+0x172`), industries (`+0x97`), bonds (up to 20, `+0x40/+0x44`) and the 8 accounts; adds the track counters `+0x182/+0x186/+0x18a/+0x18e`. Each shareholder of the target receives `position * offer` in cash and the position disappears; the proposer pays `S * offer` (cash and equity) and the target is liquidated with `0x438170(target, 0)`. Proposer's quote recomputed (`0x43b410(0,0)`); LNG 168 ("%1 takes over %2!").

### 15.3 Chairmanship contest (`0x42ed10` creates, `0x42ee00` evaluates) [V]
`0x42ed10(company, challenger)`: the challenger votes `yes` with their shares; other AI shareholders start at `no`; humans pending. Evaluation:
```
p0 = f32((0.2 - rep_company(+0x46a) * 0.016667) + rep_challenger(+0x52b) * 0.0125)
p  = f32(rng_range(-10, 10) * 0.01 + p0) ;  p > 1: 1 ; p < 0: 0                       ; 1 draw
public = (ftol(F * p) / 1000) * 1000
for each AI person with position > 0:  if is the company's current chairman: no
        else: q = f32(rng_range(-20, 20) * 0.01 + p) ;  yes if q * 100 > rng_range(0, 100)         ; 2 draws
passes if yes + public > S / 2
```
Constants: `0x535350` 0.0125; `0x535360` 1/60 (0.016667); `0x5351c8` 0.2. Passes: `0x43c050(company, challenger)` (LNG 26/27): if the challenger already chairs another company, it is left without a chairman (`0x438900(other, 0)`), then `0x438900(company, challenger)`. Fails: LNG 28 and `challenger.+0x527 = game_time_minutes` (stamp of the last failed attempt). Deletes the proposal (`0x466cf0`). Test `chairmanship_vote_matches_original` (6000 cases).

### 15.4 Chairman change (`0x438900(company, new)`) [S]
If `new != current`: the old chairman (if any) gets `+0x52b += 0x4a8100` with a minimum of -99, where `0x4a8100(person)` = `(min(10, max(0, year - company.+0x470)) - 10) * 7` (a penalty from 0 to -70 for a short tenure; 0 without a company) and `+0x263 = 0`. Writes `+0x23 = new`; investor attitude `+0x4276`: `*0.8 + 0.2` (no human) or 0 (human); `+0x46a = new.+0x52b` (0 without a chairman); **`+0x134 = 10000`** and `+0x470 = year`; the new one gets `+0x263 = company`.

### 15.5 Liquidation (`0x438170(company, f)`) [V for f = 0: Liquidate scoreboard; f != 0: Deactivate scoreboard]
Deletes the company's trains (`0x4cdd50`), removes the owner from industries, releases the stations (`f = 0`: without an owner; `f != 0`: `0x40adb0(building, 1)` per station, which reaches `station_remove` `0x4bf4e0`, `terrain-track.md` 3.4), removes the company's column from the 36 positions of all people (shifting the following ones), releases the manager (`use[+0x13c] = 0`, `+0x13c = -1`), removes the chairman, zeroes `+0x16e` and removes the company from the set `0x570729` (`0x46a830`). Order: trains through the list from back to front (`train_nth`); industries with `+0x97 == company` and type `+7 != 0` through the list from back to front; stations (`+0x39`) from back to front (with `f = 0` the station building, `+4`, also loses `+0x97`); `0x437ab0(company, 0, f)` (the track is left without an owner); manager; positions; chairman. The cars of the deleted trains drop their lots through `0x4d0fa0` (trains.md 11). With `f != 0` (effect 189) the stations are demolished in the order above, `0x437ab0(company, 0, 1)` deletes the trains with a reservation on each of the company's pieces and removes the track (`tile_track_remove(tile, 0, company, 1)`, counters), and `0x4cb090(0, 0, W, H, 0)` rebuilds the track overlays of the whole map (in the save: `tile+6 & 0x80`, `tile+2 & 0x40` and the flags of `0x424c10`; a tile that had terrain transitions, layer 0, keeps `0x80`). No track of the company is left, so the final "no owner" pass does not exist in that case. Port: `SimState::company_liquidate(.., destroy)` (`crates/rt2-sim/src/tick/review.rs`).

## 16. Year end: overhead and archived metrics (complement to section 8)

### 16.1 Annual overhead `+0x138` (`0x43d800`, after archiving and zeroing the categories) [V]
The archive has already been shifted when the overhead is computed, and the date has not advanced yet, so the year that just ended is in `archive k = 0` but the loop sees it as "year - 1":
```
acc = 0 ; n = 0
for i = 0..2:  y = year - i ; if y >= founding:
        sum = (y == year) ? Σ cat[0..4] (the year's categories were just zeroed: 0) : Σ archive[k = i-1].cat[0..4]
        acc = ftol(acc + sum) ;  n += 1
avg = acc / n                                         ; signed integer, n >= 1 (pass i = 0 always counts)
q = avg / 100000                                       ; integer
g = sqrt(max(1.0, q)) ;  g > 10: g = (g - 10)*0.5 + 10 ;  g > 15: g = (g - 15)*0.5 + 15 ;  g > 20: g = (g - 20)*0.5 + 20
+0x138 = max(1000, ftol(avg * g * 0.01))
```
Constants: `0x535714` 10.0f; `0x535710` 15.0f; `0x535388` 20.0f; `0x535124` 0.5f; `0x5350b8` 0.01. Corrections to section 8.2: `r/100000` is an **integer** division, and the "average of the last 3 years" is `(0 + R_Y + R_{Y-1}) / 3` for companies with 2+ years (the zeroed current year counts in the divisor and archive k = 0 is the year that just ended, read as "year - 1"; year `Y-2` is left out); a company founded this year: only pass 0 counts and the overhead falls to the floor of 1000. The overhead is charged monthly (section 5, item 3): `-(+0x138)/12 * effect(0xf)`.

### 16.2 The 14 archived metrics (`0x43ad60(i)`, archive `+0x49b6 + 0x70*k`, `k = 1..10`)
Written to `k = 1` by `company_year_end` before zeroing categories and counters (the archive shifts 9 years):

| `i` | Value | Note |
|---|---|---|
| 0..4 | price, equity/share, revenue/share, profit/share, dividend `+0x30` | section 1 |
| 5 | 5-year weighted return (`0x43abc0`) | below |
| 6 | credit rating (`0x43b650(0)`) | section 4.2 |
| 7 | dividends paid in the year per share (`+0x38`) | zeroed at year end |
| 8 | loads hauled in the year (`+0x192`) | `scenarios.md` `CompanyLoadsHauledThisYear` |
| 9 | speed samples in the year (`+0x196`) | count for `+0x19a` |
| 10 | `(+0x186 + 2*+0x18a) * 10` | single track + 2 x double, in cells x 10 |
| 11 | average speed of the year: `+0x19a / max(+0x196, 1)` (integer) | feeds `0x573e08` and the position in the territories (13.4) |
| 12 | `+0x46a`, chairman's reputation | feeds the dismissal warning (13.7) |
| 13 | `+0x134`, chairman's salary | |
| other | -1.0 | |
`+0x192/+0x196/+0x19a` and the annual per-territory counters (`+0x47e`, `+0x51a[44]`, the u16 right after at `+0x572`, and `+0x60e[44]`; `+0x572` was missing in the port and showed up at the year end of the 365-day Example) are zeroed at year end; `+0x182..+0x18e` (track) and `+0x19e` (loads, lifetime) are not.

`0x43abc0` (5-year weighted return), `f_0 = month/12`, `f_i = 1` for `i >= 1` (0 if the company does not exist):
```
for i = 0..4 with year - i >= founding:
    p0 = (year - i - 1 < founding) ? f32(+0x3c) : archive[i+1].metric0          ; price at the start of year i
    pe = (i == 0) ? P : archive[i].metric0                                       ; price at the end
    d  = (i == 0) ? +0x38 : archive[i].metric7                                   ; dividends paid
    ret_i = p0 > 0 ? (d + pe - p0) / p0 : 1.0 ;  w_i = (5 - i) * f_i
r5 = Σ (5 - i)*ret_i / Σ w_i
```
The current year's return is annualized by dividing by the fraction of the year (`0x535540` = 1/12). It is metric 5 that goes into the merger vote (15.1) and into the "minimum 5-year weighted return" for issuing shares (3.4).

### 16.3 The "year 9001" (`0x2329`)
Resolved: `+0x46fe` (f64[13]) is the **lifetime accumulator** of the 13 categories (`company_ledger_credit` adds to `cat[i]` and to `+0x46fe`; only `company_init` zeroes it; `company_year_end` does not shift it). The archive routines (`0x43a0a0`, `0x43a7d0`, `0x43a6d0`, `0x445be0`...) treat the "year" `0x2329` (9001) as the pseudo-year that selects this block (`0x43a6d0(comp, i)` reads only it; the reports panel shows LNG 2368 "Lifetime" in place of the year). In `0x43c760`, `0x43d800`, `0x438450`, `0x43b650` and `0x43edf0` the tests `y == 0x2329` (with `y = year - i`) never fire in play (real years); the conditions of `scenarios.md` `CompanyRevenueLifetime`/`CompanyNetIncomeLifetime` use `0x43a6d0`.

## 17. Company founding and initial capital

### 17.1 Player preconditions (`0x4bd950`, "Start Company" button) [S]
Refusals, in order: restriction `0x5706bc == 0` (resigning forbidden) and the player is already a chairman (LNG 2863); 36 or more companies in the set (LNG 144); less than **672 days** (`0xec400` minutes = 24 months of 28 days, "two years") since the player's last founding (`person.+0x551`, ignored with `0x5748f8 != 0`; LNG 2708); buying power `W < 100,000` (`W` = `cash + min(share_value, 0)`, 17.2; LNG 145, or LNG 2317 in the expert model). `person.+0x555` counts the foundings.

### 17.2 The "Player Investment" and "Outside Investment" controls (`0x4bc990`, `0x4bc7d0`, LNG labels 541/542) [V]
Each control is a slider of `n` positions; the value is `minimum + position * (maximum - minimum) / (n - 1)` (`ftol`). Initial position `(n - 1)/2`. Test `founding_sliders_match_original` (3000 cases per control: limits, `n` and positions sent to the widgets).
**Own investment `P`** (`0x4bc990`). `W = cash (+0x12a) + s` if `s <= 0`, otherwise `W = cash`, with `s = 0x4a6d80(person)` = `Σ position * quote (+0x427e)`, counting `0.5x` of each positive position and `1.5x` of each negative one (short sale) with sign (a negative `s` reduces buying power; long shares do **not** increase it); `W = ftol(min(W, 1e8))`.
```
W < 1 000 000:  step 10 000, minimum 100 000       ;  W < 10 000 000:  step 100 000, minimum 100 000
else: step = W > 99 999 999 ? 10 000 000 : 1 000 000 ; minimum = step
maximum = W - W % step ;  n = max(1, (maximum - minimum)/step + 1)
```
**Outside investment `O`** (`0x4bc7d0`), given `P`. `m` = investor confidence `0x4a8150(person)` = AI: 10.0; human: `clamp((reputation +0x52b + 100 + (min(10, max(0, year - company.+0x470)) - 10)*7) * 0.1, 0.5, 15)` (the penalty only with `+0x263 != 0`; test `credit_multiplier_matches_original`).
```
C = (m*P >= 1e9) ? 1e9 : ftol(m*P) ;  C = max(C, 200 000 - P)
C <= 50 000: C = 50 000, step 1000  |  C >= 4 000 000: C = 4 000 000, step 100 000  |  C < 100 000: 1000  |  C < 1 000 000: 10 000  |  else 100 000
minimum = round_up_to_step(max(0, min(C/2, 500 000 - P))) ;  maximum = C - C % step ; maximum = max(maximum, minimum + step)
n = max(3, (maximum - minimum)/step + 1)
```
When recomputing after changing `P`, the position of `O` is kept: `clamp((O_old - minimum)/((maximum - minimum)/(n-1)), 0, n-1)` (or the middle, if `O = -1` or reset). Whoever puts in more own money and has a good reputation gets more outside capital (`m*P`), as the guide says.

### 17.3 Command `0x26` (`0x4bdcd0`) [S]
Data: person, logo/color (`+0x2c`), name (31 characters), total capital `K = P + O` (`+0x2d`), own investment `P` (`+0x31`). If the person already chaired a company, `0x438900(old, 0)`; `+0x555++`; creates the company (`0x4383f0` -> `0x438a10`, 17.4) with `K`; the person buys `n_p = min(shares, max(0, (ftol(P / initial_price) + 500)/1000 * 1000))` shares, pays `ftol(n_p * initial_price)` (written back to `+0x31`) and `n_p` goes to their position; scenario event 5 ("company created"). Command `0x27` only renames/recolors the company.

### 17.4 New record (`company_init` `0x438a10(id, chairman, color, name, capital)`) [V]
```
K = (capital == -1) ? 500 000 : capital
price0 = f32(K / 10000)  (integer) ;  while price0 >= 100: price0 *= 0.5            ; 5 to 99.99 (or 50 for K = 1e6)
shares  = ftol(K / price0 * 0.001f) * 1000                                              ; multiple of 1000
cash  = ftol(price0) * shares = account0 += ; account7 -=        ; "shares sold at the whole price": rounds K down
+0x2c = shares ; +0x3c = price0 ; +0x427e = +0x4282 = price0 (then requoted with commit)
```
Examples: `K = 500,000` -> price 50, 10,000 shares, cash 500,000; `1,000,000` -> 50, 20,000, 1,000,000; `1,500,000` -> 75, 20,000, 1,500,000; `4,000,000` -> 50, 80,000, 4,000,000; `123,456` -> 12, 10,000, 120,000 (the remainder of K is lost). Other initial values: dividend `+0x30 = 0.5` per share/year; `+0x138 = 6000` (overhead); `+0x134 = 10,000` (chairman's salary); `+0x148 = year` (founding) and `+0x470 = year`; `+0x425c = game_time_minutes`; `+0x17e = game_time_minutes - 1`; investor attitude `+0x4276` = 1.0 (0 if human chairman); revenue multiplier `+0x4248 = 1.0`; `+0x14c`, `+0x158`, `+0x46a`, `+0x46e` = 0; `+0x15c = 15` (role not identified); `+0x160/+0x164` = date of the year 1800 (no wait to issue shares); `+0x13c` = manager (1st draw of 14.1 and `0x438780` without a fee), `+0x140/+0x144` = 2 candidates (2nd and 3rd draws); company set `0x46a810(id)` (adds the id to `0x57072d`); territories `0x43ddb0`: position `+0x47a` = 5000 if `territory.+0x4e == 0`, otherwise `2*(+0x4e) - 5000`, rights `+0x479 |= 0xf` (or bitwise from `territory.+0x26..+0x29`), `+0x4229 = 5000`. **Color** (`+0x2b`): with `color = -1`, `rng_range(0, free - 1)` and the `(r+1)`-th free color in increasing order of 0..40, where "used" is every active company with `+0x478 == 0` (the new company itself counts: active, color 0, so color 0 never comes out of this draw). **Name** (if `name == NULL`): `TEMP_COMPANY_NAMES` (LNG, u16 ids at `0x5539c0`), index `0x5707b9 % 40`, with `0x5707b9++`. Test `company_init_matches_original` (4000 cases: shares, price, cash, equity, initial fields, color, manager and candidates, set, name counter, RNG).

### 17.5 Founding by an AI person (`ai_person_turn` `0x4a8800`) [S]
The conditions and the capital formula are in `ai.md` 9.1 (checked in the disassembler: `v = ftol(cash)`, above 3,000,000 only half of the excess counts; `P = (v/1000)*1000`; `O = min(max( 1,500,000 - P , 0 ), 9*P)`; `K = P + (O/1000)*1000`; the person's shares = `min(shares, ftol((cash + 8000)/price0 * 0.001) * 1000)` paid at `price0`). The player does not go through this formula: their limit is the sliders (17.2). Both the AI's `K` and the player's `K` go into `company_init` (17.4).

## Open items
- Reason for `max(NI, Rv)` in `0x43edf0` (the calculation is proven, 6.1).
- (Resolved, section 18) Interface limits: issue, buyback, bonds, dividends, bankruptcy, merger, chairmanship and the player's lot.
- Role of `0x5706d9` (=2), `0x5706d5` (5.0 = minimum rating for bonds, confirmed) and of effect `0x21` (liquidity, LNG 1651); name of effect `0x22` (merger price).
- ~~Effect of `f != 0` in `0x438170`~~ (15.5, Deactivate scoreboard); role of `+0x15c` (=15) in the new company and execution of the merger `0x43c3c0` (15.2) and of `0x43ddb0` (17.4): read, not tested.
- The buying power formula `0x4a6d80` and the precondition `0x4bd950` (17.1) were read; the sliders (17.2) are tested.
- The persona draw without assignment in `0x4a6b00` (14.4) is a code reading, not tested.
- Resolved in this revision: merger vote and annual review constants, liquidation criterion, initial capital, year 9001 (lifetime), `0x43abc0`, the person's net worth archive, AI policies (`ai.md` 10).

## Verification (`crates/rt2-oracle/tests/finance.rs`)

Company id 0 in all cases (global effects only), `CW = 0x27F`, company assembled in emulated memory (fields of section 1).

| Test | Function | Cases | Result |
|---|---|---|---|
| `prime_rate_matches_original` | `0x46bac0` (4.1) | 600 (state, effect -4..6, arbitrary f32) | bit for bit |
| `trade_price_matches_original` | `0x43b410` (3.2), with the fundamental price served from the cache | 4000 (n = 0, +-thousands, up to +-all shares; commit yes/no; liquidity 40..250) | integer price, `+0x34` and `+0x427e` equal; tolerance of 1 dollar in at most 4 cases because of the CRT's `pow` (Rust uses `powf`) |
| `fundamental_price_matches_original` | `0x43aea0` (3.1) and, inside it, `0x43a440`, `0x43ad60` (metrics 1..4) | 3000 (age 0..14, Dec 28 in 1/7 of the cases, 10-year history) | bit for bit, including `+0x427a` and the cache `+0x4254/+0x4250` |
| `credit_rating_and_bond_rate_match_original` | `0x43b650` (4.2) and `0x4392e0` (4.3) | 4000 (0..6 x 500,000 of extra debt, 0..5 bonds) | bit for bit; the rating scale exercised has >= 7 distinct grades |
| `ledger_entries_match_original` | `0x439970`, `0x4398d0` (section 1) | 1500 (random category/account, integer and fractional values) | bit for bit: categories, `+0x46fe`, accounts and stamp |
| `annualized_totals_match_original` | `0x43a440` (section 2) | 3000 (i = 0..15, 12/28 in 1/7) | bit for bit |
| `max_dividend_matches_original` | `0x43edf0` (6.1) | 4000 (age 0..14, December in 1/4, positive cash in 70%) | bit for bit; more than 500 positive caps |
| `bankruptcy_matches_original` | `0x43bc30` (section 9) | 1500 (cash +/-, odd principals) | bit for bit: accounts, shares, bonds, year, price cache |

### Verification of the annual review and of the people (`crates/rt2-oracle/tests/company.rs`)
`CW = 0x27F`; the functions that call the UI or other subsystems run with the callees replaced by machine-code stubs that count calls and arguments. Rust references written in the test itself (only the `GameRng` comes from `rt2-sim`).

| Test | Function | Cases | Result |
|---|---|---|---|
| `manager_pick_matches_original` | `0x438450` (14.1) | 6000 (month 12 or not, forced, network mode, use/availability, salaries from the EXE table) | index, RNG and cursor equal |
| `credit_multiplier_matches_original` | `0x4a8150` (17.2) | 3000 | bit for bit |
| `founding_sliders_match_original` | `0x4bc990`, `0x4bc7d0` (17.2) | 3000 per control (cash in all bands, short positions) | limits, `n` and positions sent to the widgets equal |
| `annual_review_matches_original` | `0x43c760` (13) | 8000 (1/3 in a crisis state; 125 bonuses, 88 dismissals, 20 liquidations, 129 warnings) | all fields, the two people, stubs and RNG equal |
| `merger_vote_matches_original` | `0x48b5d0` (15.1) | 6000 (4200 approved, 337 rejected, 1237 waiting for a human) | votes, merger call, `+0x14c`, RNG |
| `chairmanship_vote_matches_original` | `0x42ee00` (15.3) | 6000 (1718 approved, 2784 rejected) | votes, change, stamp, RNG |
| `company_init_matches_original` | `0x438a10` (17.4) | 4000 | shares, price, cash, initial fields, color, manager, candidates, RNG |

The code under test is `rt2_sim::finance` (`crates/rt2-sim/src/finance.rs`); the tables `0x5504d0` and `0x550074` come from the EXE (`FinanceTables::load`). The following remain **[S]** (not callable in isolation: they depend on the lists of people/companies): the monthly step `0x4399d0` (interest on cash 5.4, maintenance, salaries, dividends 6), share issue and buyback, bond issue and repayment, stock split, margin and personal net worth; all are implemented in `rt2-sim` and marked `[S]` in the comments.

`cargo clippy -D warnings` on the test crate passes; the workspace's `-D warnings` currently fails at `crates/rt2-sim/src/fp.rs:209` (`int_plus_one`, outside the scope of this spec).

> **Resolved:** the trading price test uses `rt2_sim::fp::pow` (the faithful emulation of the EXE's `_CIpow`) and requires exact equality: 0 differences in 4000 cases.


## 18. The player's financial commands and what the windows decide [V: snapshots of the original]

`crates/rt2-sim/src/fincmd.rs` (types, packets, window numbers) and `tick/fincmd.rs` (executors) port the financial group of `cmd_execute` (`commands.md` 2.1). The executor only validates live ids; the windows (`check_fin`) apply the rules below, read from the disassembler. Test: `crates/rt2-sim/tests/fincmd_snapshots.rs` (25 snapshots of the original calling `cmd_execute` with a packet on the Example save; `docs/dynamic-analysis.md` 6), `fincmd_flow.rs` (end-to-end flow).

**Packet `0x0e`.** `+0xf` is not "forced": on a buy it is the **margin** flag (`0x4a6f60` `param_2`) and the `forced` of `0x4a7300` is always 0; on a sell it is the **short sale** flag (`0x4a73d0` `param_3`: no position limits). The lot comes from `0x4a6e00` (7.2).

**Buy** (`0x4a7300`): `0x43b410(n, commit)`; `cost = ftol(quote(0,0) * n)`; debit `ftol((0.03f + 1.0) * cost)`; `0x46bb10`. **Sell** (`0x4a73d0`): if `n > position` and not forced `n = position`; `price = ftol(0x43b410(-n, commit))`; credit `ftol((1.0 - 0.03f) * (price * n))`; `0x46bb10`.

**`person_can_buy`** (`0x4a6f60(person, c, margin, n)`; `n = 0` = lot): `margin` requires `0x573d72` and `0x5706c0`; requires `0x573d74` or being the chairman; `position <= -n` accepts; otherwise `0x5706aa`, `n <= free float` and `quote*n <= cash` (and `<= cash + weighted sum`), or, with margin, `quote*n <= cash + weighted sum`. **`person_can_sell`** (`0x4a7190(person, c, short, cover, n)`): `0x5706a9`; `n <= position`; or short sale (`0x573d73` and `0x5706bf`, not chairman, `n < 0x43e340(cover)`, quote `>= 5.0`, `quote*n <= cash + weighted sum`). Weighted sum: `Σ position * last quote (+0x427e) * (0.5 if > 0; 1.5 if < 0)`, in the order `f*0.5 + f + sum`. `0x43e340(f) = ((shares - Σ longs) >> (f ? 2 : 1)) + Σ shorts` (active people).

**Broker** (`0x46bb10` repeats `0x4a7a40(person)` for the set of players until a pass with no sale; requires `0x573d72`): power = cash + weighted sum; `>= 0`: deadline `+0x544 = 0`. Otherwise, if the person has a position: human without an expired deadline: warning LNG 2270 (name of the next month `month % 12`), speed limited to 4, deadline `date(year, month, 28, 23, 59) + 0x9d7f`; AI or expired deadline: two passes (the first without the company the person chairs), sells 1000 at a time while power < 0 (LNG 2271) and buys back short positions 1000 at a time with the same purchase as 7.2 (LNG 2272); deadline zeroed. Finally, short positions in companies with `0x43e340 < 0` are forcibly bought back (LNG 2273).

**Issue shares** (`0x447730`): `lot = max(1000, shares/20000*1000)`; refusals in order: `0x5706ad` (LNG 23), price `ftol(0x43b410(ftol(-0.7*lot)))` < 5 outside the editor (LNG 276), last issue (`+0x160` date, `+0x164` time) <= `0x761ff` min ago (LNG 278); confirms LNG 117..11b and sends `0x11` with `+lot`. Executor `0x439060`: price `ftol(0x43b410(ftol(-0.7 n), commit))`, fee `-(n*price)*0.05` in category 12, `+0x160/+0x164 = date and time`, shares `+= n`, cash `+= n*price`.

**Buy back** (`0x447bb0`): `0x5706ae`; `lot0 = shares/20000*1000`; `p = ftol(0x43b410(ftol(0.7*lot0), 0))`; `max = ftol(cash / (p * 1.2))`, if `max < lot0` `lot = max/1000*1000`; `lot >= 1000`; `lot <= free float` (0: LNG 284); `lot < shares` otherwise LNG 2705; `(0.03f + 1)*p*lot <= cash` (LNG 360). Executor `0x438f70`: `p = 0x43b410(ftol(0.7 n), commit)`, `prod = n*p`, `fee = -(0.03f * prod)` in category 12, `cash = (fee + cash) + (-prod)`, `equity = (equity - fee) - (-prod)`; everything in `f64`.

**Bonds** (`0x448250`): `0x5706af`; fewer than 20 bonds (LNG 289); `ftol(rating) >= 5` outside the editor (LNG 290 with the grades `0x5537bc`); the dialog shows the rate `0x4392e0`, 500,000 and 2%; sends `0x14` with 500,000 and 30 years. Repay (`0x4480f0`): `0x5706b0`; `cash >= principal * 1.02` (LNG 361); LNG 288 with the 2% penalty.

**Dividend** (`0xcb`, `0x449300`): `+` button (`0x693`): `cap = 0x43edf0` (or the current dividend if smaller); refuses LNG 2370 if `cap <= value + 0.0100...`; otherwise `value = ftol(value*100 + step + 0.5) * 0.01` limited to the cap; `-` button (`0x694`): `ftol(value*100 - step + 0.5)*0.01`, minimum 0; `step = max(5, ftol((value*100/6 + 2.5) * 0.2) * 5)` hundredths. OK sends `0x12` (`0x5706b1`). `rt2_sim::fincmd::dividend_click`.

**Bankruptcy** (`0xa94`): `0x5706ac`; `year - +0x158 < 5`: LNG 297; `founding <= year - 2` and profit(year-2) <= 0 and profit(year-1) <= 0 otherwise LNG 3412 (`0xd54`); confirms LNG 366; sends `0x13`.

**Manager** (`0x10`): executor `0x438780` (14.3) with fee `ftol(effect(0x10) * salary)/2000*1000`; refuses if `use[g] != 0`; the window refuses if the fee exceeds the cash (LNG 293).

**Merger** (`0x48b170`): `0x5706b4`; fewer than 2 companies: LNG 387; `+0x14c != 0` and `<= 0x761ff` min: LNG 388; dialog (target LNG 529, price LNG 530 starting at `ftol(quote) + 1`, total = target's shares x price; LNG 386 if greater than the buyer's cash); sends `0x22`. Proposal (`0x48b4f0`): the buyer's chairman (yes) and every shareholder of the target with a position > 0 vote (AI: provisional no; human who is not the buyer's chairman: pending). Tally (`0x4015a0`, 15.1): message LNG 24/25 and two columns LNG 63/64 (name and position of each shareholder, "Other Investors" LNG 19 = `ftol(F*clamp(C))/1000*1000` on one side and the rest of the float on the other, totals). Approved: `0x43c3c0` (`news_post` LNG 168; track, trains (+1 in `+0x27` each), stations (`+0x172`), bonds (up to 20), industries, the 8 accounts, track counters `+0x182..+0x18e`; each shareholder receives `position*offer` and loses the position; the buyer pays `shares*offer`; `0x438170(target, 0)`; quote). Rejected: `+0x14c = now`.

**Chairmanship.** Ledger buttons (`0x443ab0`; local person): `Resign` (LNG 327, `0x5706bc`, is the chairman); with `0x573d75` and `0x5706bb`: `Assume` (LNG 329, `0x469ed0 > 0.5` = shareholder of more than half, or editor; sends `0x2e` after LNG 363) and `Call election` (LNG 331, `>= 0.1`; refuses LNG 364 if the person's `+0x527` was less than `0x76200` min ago; confirms LNG 365; sends `0x24`). `0x43c050`: `news_post` LNG 27, the person leaves the other company and `0x438900`. `0x438900(company, new)`: if `new != current`: the old one gets `+0x52b += 0x4a8100` (minimum -99), `+0x263 = 0`, and, if it is the local person, `0x467fd0(0)`; mood `*0.8 + 0.2` (no chairman or AI) or 0; the new one gets `+0x263 = company` (and `0x467fd0(company)` if local); `+0x46a = +0x52b` of the new one; salary 10,000; `+0x470 = year`. `0x467fd0(id)` writes the local company (copy saved in the header `0x570574`, `header[0x8a3c]`; 0 also zeroes `0x570512`).

**`news_post`** (`0x4a42f0`): each merger/chairmanship notice adds an item to the news list (outside the save) with a draw `crt_rand_range(0, 10000)`, `0x5707be += 1` (`state[0x2d6]`) and `0x5707bd = 1` (`state[0x2d5]`): the only state is the counter, the flag and the CRT draw.

**Liquidation** (`0x438170(company, 0)`): releases the leftover track, releases the manager (`use`, `+0x13c = -1`), removes the column from each person shifting the following ones (`0x1cf + n*4 = 0`), removes the chairman, zeroes `+0x16e`, removes it from the set `0x570729`; if it was the local company, `0x467fd0(0)`.

**Not ported**: `0x4d14b0` (re-evaluation of the route of each of the buyer's trains after the merger, did not change any field in the snapshot); `net_min_peer_version` (local game: the votes require both companies active); range of the price control in the merger dialog (`0x48abc0`, widget `0x118` with arguments 4 and 6; the clone uses 1 to 3 times the quote).
