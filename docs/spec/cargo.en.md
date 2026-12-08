# Cargo: production, demand, price and delivery

> English translation of [`cargo.md`](cargo.md). The Portuguese original is the reference; if the two disagree, it wins.

Source: `RT2_PLAT.EXE` (sha256 `510b9e44...`), read with Ghidra via REA and with `objdump`. The manual (`docs/reference/manual-rules.md`, sections 5 to 7) served only as a lead; where the code diverges, the divergence is in section 11. Addresses are VAs (base `0x400000`). Proof status: **[V]** = confirmed against the original by differential test (`crates/rt2-oracle/tests/cargo.rs`, section 12); **[S]** = read in the code, no test. All numeric tables below come from the executable's `.data` (none from the manual).

## 1. Overview

Cargo is made of **lots** (`lot`, a "load" = what fits in one car; each car carries at most one lot, `car+0x2d`). There is no quantity in tons.

```
industry/house --(periodic production)--> the industry's own lot pile (lot.station = 0)
station          --(loading)-------------> car   (the oldest lot in the station's radius)
train arrives    --(unloading)-----------> revenue per lot (section 4) + station and track fees (section 6)
                                          lot delivered to an industry that demands it -> input stock -> conversion into output (section 7.4)
```

Key points:
- **Cargo waits in the industry's pile**, not at the station (`industry+0x4d` = list head, `lot+0xf` = next). The station only counts (`+0x61`) what is in the piles of the buildings linked to it (the catchment radius, link list `0x574c58`).
- **Revenue is computed at unloading** by `cargo_delivery_revenue` (`0x4bf760`) **[V]**: base price from the cargo table x demand factor at the destination x time penalty x distance factor (applied twice) x manager/event effects x economic state x player/computer adjustment, with progressive reduction above $80,000 per lot.
- The economic state (`0x570717`, 0 to 4) changes every six months (`0x46a010`, months 2 and 8) and scales production and revenue (section 9).

Function map:

| Address | Name | Role | Proof |
|---|---|---|---|
| `0x4bf760` | `cargo_delivery_revenue` | revenue of one lot | [V] (`commit=1` branch) |
| `0x46b480` | `effect_multiplier` | manager/event/territory multiplier | [V] |
| `0x4d2c10` | `train_arrival_settlement` | unloading, fees, track sharing, ledger postings | [S] |
| `0x4d2360` | `train_estimate_revenue` | revenue estimate for the next stop | [S] |
| `0x414510` | `car_deliver_lot` | links car -> revenue | [S] |
| `0x471880` | `industry_rebuild_inputs` | input list and demand weights of the type | [V] |
| `0x40a8c0` | `industry_production_rate` | lots per year of a slot | [V] |
| `0x40aa20` | `industry_production_tick` | weekly production | [S] |
| `0x40a770` | `industry_spawn_lot` | creates a lot | [S] |
| `0x40b250` | `industry_receive_cargo` | cargo input and conversion | [S] |
| `0x4bebf0` | `station_recompute_supply_demand` | station supply, demand and price levels | [S] |
| `0x4bf260` | `station_load_lot` | chooses the lot to load | [S] |
| `0x46a010` | `economy_state_step` | half-yearly step of the economic state | [S] |
| `0x4a5320` | `sim_month_end` | monthly decay of the counters, lot expiry | [S] |

## 2. Structures (fields used by cargo)

All lists are objects accessed through `list_record` (`0x4f18b0`): `record(id) = list[+0x28] + id * list[+8]`, and `id == 0` returns a null pointer **[V]**. List globals:

| Global | List | Record size |
|---|---|---|
| `0x574c7c` | lots | 0x15+ |
| `0x574c70` | cars | |
| `0x574c64` | trains | 0x14d |
| `0x574c60` | stations | 0x4c7 |
| `0x574c6c` | companies | 0x4e86 |
| `0x574c68` | people (managers/players) | 0x576 |
| `0x574c74` | industries and houses | 0x9f |
| `0x574c58` | station-building links (catchment radius) | |
| `0x574c5c` | cities | 180 |
| `0x574ca8` | territories | |

**Lot** (`0x574c7c`): `+0` cargo (i8), `+1` origin industry (u16), `+3` origin station (u16, set on first loading), `+5` car (u16), `+7` creation time (minutes), `+0xb` time of the last loading onto a car, `+0xf` next lot in the industry's pile, `+0x11` station where it was dropped (transfer), `+0x13` next in the station's list.

**Station**: `+0` id, `+0xa/+0xe` x and y (i32), `+0x39` owner company, `+0x3d` head of the link list and `+0x41` its count, `+0x49` improvement bitmask (bit `i` = building `STATION_BUILDINGS[i]` of the LNG, id `1043 + i`: 5 small restaurant, 6 large restaurant, 7 saloon, 8 post office, 15 large hotel, 16 small hotel, 17 liquid storage, 18 refrigerated, 19 silo, 20 warehouse), `+0x61` u16[44] lots waiting for pickup, `+0x169` byte[44] (1 produced by an industry, 2 by a linked house/station), `+0x195` byte[44] the station demands the cargo, `+0x1c1` f32[44] demand weight, `+0x271` f32[44] delivery counter (decays), `+0x321` byte[44] **price level 0..9**, `+0x4ad` territory, `+0x4be` list of dropped lots.

**Industry/house**: `+0` id (u16), `+7` type, `+0x33` linked stations (i8), `+0x4d` lot pile, `+0x53` u32[4] clocks of the output slots, `+0x6b` f32[8] stock of each input, `+0x8b` i16[4] lots in the pile per output, `+0x9d` territory, `+0x9e` flags.

**Company**: `+0` id, `+0x23` person, `+0x1ae` i16[effect], `+0x4248` f32 revenue multiplier (1.0 on creation), `+0x4276` f32 "computer factor" (1.0 for a company without a human, 0.0 with a human; `0x438a10`, `0x438900`, `0x4399d0` smooth it monthly with 0.92). **Person**: `+0x122` human flag (`0x473590`), `+0x26b` i16[effect]. **Territory**: `+0x58` i16[effect]. **Train**: `+0x41` company, `+0xbb` flags (bit 0 dining car, bit 2 passenger speed record).

## 3. Cargo table (`0x5404b1`, 46 records of 0x21 bytes) **[V]**

The table lives in the executable's `.data` (not in PK2). `cargo_table` **[V]** (read from the original's memory and used by the revenue test).

| Offset | Type | Field |
|---|---|---|
| `+0x00` | i32 | base price. **At startup (`0x471bf5..0x471c0d`) it becomes `ftol(price * 1.4)`** |
| `+0x04` | i32 | "delivery days" (base time allowance, days) |
| `+0x08` | i32 | 0 in the file; at startup becomes `days * 1440` (`0x471eb0..0x471ed8`, in minutes, used in the lot lifetime) |
| `+0x0c` | f32 | "ship": distance sensitivity `s` (the manual's "Rot Factor") |
| `+0x10` | u16 | first available year (car filter in the UI, `0x4e3eb0`) |
| `+0x14` | i16 | last year in which **towns** accept the cargo (0 = never, 9999 = always) |
| `+0x16` | i16 | same for **cities** |
| `+0x18` | f32 | demand per house (adds to the station's demand weight) |
| `+0x1c` | i32 | bit of the station improvement that **halves** the waiting time (0 = none) |
| `+0x20` | u8 | 1 on cargoes 35 to 41 (probably the marker of expansion-pack cargo) |

The names come from the `CARGO_TYPES` table of the LNG (id `812 + i`, `i` = 0..32). Rows 33 to 45 have no name in `default2.lng`; rows 44 and 45 (price 0, years 1846 and 1839) match the "Dining" and "Caboose" rows of the guide, and row 32 (LNG "dining") has the same price and allowance as passenger.

Values in the file and at runtime (row order = cargo id; "wait scale" column = `+0x08`):

| id | LNG id | name | raw price | runtime price (x1.4) | days | wait scale | ship s | first | towns<= | cities<= | per house | storage bit |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 0 | 812 | passenger | 56000 | 78400 | 500 | 720000 | 0.45 | 1800 | 9999 | 9999 | 0.35 | - |
| 1 | 813 | mail | 65000 | 91000 | 300 | 432000 | 0.54 | 1800 | 9999 | 9999 | 0.18 | 8 |
| 2 | 814 | lumber | 35000 | 49000 | 1300 | 1872000 | 0.25 | 1800 | 9999 | 9999 | 0.12 | - |
| 3 | 815 | log | 28000 | 39200 | 1600 | 2304000 | 0.21 | 1800 | 0 | 0 | 0.00 | - |
| 4 | 816 | milk | 51000 | 71400 | 300 | 432000 | 0.32 | 1800 | 1899 | 1899 | 0.00 | 18 |
| 5 | 817 | cattle | 37000 | 51800 | 800 | 1152000 | 0.32 | 1800 | 0 | 0 | 0.00 | - |
| 6 | 818 | steel | 35000 | 49000 | 1300 | 1872000 | 0.25 | 1856 | 0 | 0 | 0.00 | - |
| 7 | 819 | goods | 42000 | 58799 | 800 | 1152000 | 0.33 | 1800 | 9999 | 9999 | 0.20 | 20 |
| 8 | 820 | auto | 49000 | 68600 | 800 | 1152000 | 0.32 | 1900 | 0 | 9999 | 0.20 | - |
| 9 | 821 | cement | 38000 | 53200 | 800 | 1152000 | 0.25 | 1884 | 0 | 9999 | 0.12 | - |
| 10 | 822 | food | 49000 | 68600 | 600 | 864000 | 0.36 | 1800 | 9999 | 9999 | 0.20 | - |
| 11 | 823 | cotton | 36000 | 50400 | 1100 | 1584000 | 0.29 | 1800 | 0 | 0 | 0.00 | 20 |
| 12 | 824 | wool | 36000 | 50400 | 1100 | 1584000 | 0.29 | 1800 | 0 | 0 | 0.00 | 20 |
| 13 | 825 | paper | 46000 | 64399 | 800 | 1152000 | 0.32 | 1800 | 0 | 9999 | 0.10 | - |
| 14 | 826 | oil | 37000 | 51800 | 1100 | 1584000 | 0.25 | 1860 | 0 | 1909 | 0.12 | 17 |
| 15 | 827 | chemical | 37000 | 51800 | 800 | 1152000 | 0.32 | 1882 | 0 | 0 | 0.00 | 17 |
| 16 | 828 | fertilizer | 35000 | 49000 | 1300 | 1872000 | 0.25 | 1905 | 0 | 0 | 0.00 | - |
| 17 | 829 | waste | 48000 | 67200 | 800 | 1152000 | 0.34 | 1950 | 0 | 0 | 0.00 | - |
| 18 | 830 | coal | 28000 | 39200 | 1600 | 2304000 | 0.21 | 1800 | 0 | 1909 | 0.15 | - |
| 19 | 831 | grain | 28000 | 39200 | 1600 | 2304000 | 0.21 | 1800 | 0 | 0 | 0.00 | 19 |
| 20 | 832 | aluminum | 35000 | 49000 | 1300 | 1872000 | 0.25 | 1910 | 0 | 0 | 0.00 | - |
| 21 | 833 | coffee | 37000 | 51800 | 800 | 1152000 | 0.32 | 1800 | 1878 | 1878 | 0.12 | 19 |
| 22 | 834 | tire | 35000 | 49000 | 1300 | 1872000 | 0.25 | 1900 | 0 | 0 | 0.00 | - |
| 23 | 835 | sugar | 37000 | 51800 | 800 | 1152000 | 0.32 | 1800 | 0 | 0 | 0.00 | 19 |
| 24 | 836 | uranium | 43000 | 60199 | 800 | 1152000 | 0.36 | 1950 | 0 | 0 | 0.00 | - |
| 25 | 837 | pulpwood | 28000 | 39200 | 1600 | 2304000 | 0.21 | 1800 | 0 | 0 | 0.00 | - |
| 26 | 838 | gravel | 28000 | 39200 | 1600 | 2304000 | 0.21 | 1884 | 0 | 0 | 0.00 | - |
| 27 | 839 | iron | 28000 | 39200 | 1600 | 2304000 | 0.21 | 1800 | 0 | 0 | 0.00 | - |
| 28 | 840 | produce | 42000 | 58799 | 600 | 864000 | 0.36 | 1800 | 1878 | 1878 | 0.12 | 18 |
| 29 | 841 | bauxite | 28000 | 39200 | 1600 | 2304000 | 0.21 | 1910 | 0 | 0 | 0.00 | - |
| 30 | 842 | diesel | 39000 | 54600 | 1100 | 1584000 | 0.29 | 1890 | 0 | 0 | 0.00 | - |
| 31 | 843 | rubber | 28000 | 39200 | 1600 | 2304000 | 0.21 | 1900 | 0 | 0 | 0.00 | - |
| 32 | 844 | dining | 56000 | 78400 | 500 | 720000 | 0.45 | 1900 | 0 | 0 | 0.00 | - |
| 33 | - | (unnamed) | 38000 | 53200 | 1200 | 1728000 | 0.27 | 1900 | 0 | 0 | 0.00 | - |
| 34 | - | (unnamed) | 38000 | 53200 | 1200 | 1728000 | 0.27 | 1900 | 0 | 0 | 0.00 | - |
| 35 | - | (unnamed) | 40000 | 56000 | 1100 | 1584000 | 0.31 | 1800 | 9999 | 9999 | 0.11 | - |
| 36 | - | (unnamed) | 50000 | 70000 | 300 | 432000 | 0.38 | 1900 | 0 | 0 | 0.00 | - |
| 37 | - | (unnamed) | 50000 | 70000 | 300 | 432000 | 0.38 | 1900 | 0 | 0 | 0.00 | - |
| 38 | - | (unnamed) | 50000 | 70000 | 400 | 576000 | 0.38 | 1900 | 0 | 0 | 0.00 | - |
| 39 | - | (unnamed) | 50000 | 70000 | 400 | 576000 | 0.45 | 1900 | 0 | 0 | 0.00 | - |
| 40 | - | (unnamed) | 50000 | 70000 | 400 | 576000 | 0.45 | 1900 | 0 | 0 | 0.00 | - |
| 41 | - | (unnamed) | 50000 | 70000 | 300 | 432000 | 0.38 | 1900 | 0 | 0 | 0.00 | - |
| 42 | - | (unnamed) | 50000 | 70000 | 300 | 432000 | 0.38 | 1900 | 0 | 0 | 0.00 | - |
| 43 | - | (unnamed) | 1000 | 1400 | 1600 | 2304000 | 0.21 | 1900 | 0 | 0 | 0.00 | - |
| 44 | - | (unnamed) | 0 | 0 | 0 | 0 | 0.00 | 1846 | 0 | 0 | 0.00 | - |
| 45 | - | (unnamed) | 0 | 0 | 0 | 0 | 0.00 | 1839 | 0 | 0 | 0.00 | - |

Notes:
- The startup price uses `ftol(raw * 1.4)` in 53-bit x87: goods, produce, paper and uranium land on `58799`, `58799`, `64399`, `60199` (and not 58800 etc.), because `raw * 1.4` falls one ulp below the integer. With 24-bit precision the result may differ; the real FPU state in the original remains open (section 13).
- The `raw` of passenger (56000) and mail (65000) differs from the manual (60,000 and 70,000), as do milk, food and hazardous; see section 11.

## 4. Revenue of a delivered lot (`0x4bf760`) **[V]**

`cargo_delivery_revenue`: `thiscall`, `ECX` = destination station `D`; arguments `(lot, &revenue, &flag, &industry, commit)`, `ret 0x14`. `commit == 0` applies the side effects (section 4.8); `commit == 1` only computes (this is what the estimate uses). All the arithmetic is x87; the `ftol` calls truncate toward zero (CRT `0x51b524`). The differential test reproduces the result bit for bit with 53-bit precision (`CW = 0x27f`).

Notation: `S` = the lot's origin station (`lot+3`), `D` = destination, `C` = the train's company, `c` = cargo, `year` = game year (u16), `human = company_is_human(C)` (the company's person with flag `+0x122`; `0x43c030` **[V]**), `model` = industrial model (`0x573d78`, 0 basic, 1 advanced, 2 expert), `state` = economic state.

### 4.1 Distance and distance factor `X`

```
d   = ftol( sqrt((Dx-Sx)^2 + (Dy-Sy)^2) )                     ; 0x4f0ca0 [V], station coordinates (+0xa/+0xe)
yrs = min(year, 2000) - 1800
r   = (d * 1.4) / (yrs * 0.5 + 15.0)                           ; trains get faster: the "reference" distance grows
s   = cargo[c].ship
X   = (f32)( r * s + (1.0 - s) )                               ; 0x4bf860..0x4bf8a3
```

### 4.2 Base price according to demand (R0)

```
if lot.origin == D.id and human:  R = 0                       ; delivering to the point of origin itself pays nothing (0x4bf8a7)
else if D.demand[c] != 0 and D.n_links > 0:                    ; flag +0x195+c
    off = rng_hash_range(lot_id, 0, n-1)                       ; 0x4f06f0, starting point of the rotation
    for k in 0..n-1:  I = industry of link ((off+k) mod n)
        if I.type == 0x12: houses += 1;  if I.type == 0x27: houses += 2
        if I.id != lot.origin_industry or lot.origin_industry == 0:
            for each input j (0..7) of industry_type_table[set][I.type].inputs: if inputs[j] == c and I.stock[j] < best:
                best = I.stock[j] (initially 9999.0);  target = I.id           ; consumer with the LEAST stock
    if there is a target:     R = ftol( P * price[c] );  industry_out = target;  (commit=0: industry_receive_cargo(target, c))
    else if (houses >= 8 and year <= cargo.cities) or (houses >= 4 and year <= cargo.towns):
                              R = ftol( P * price[c] )                        ; city/town demand; industry_out = 0
    where P = (model >= 2) ? level_table[D.level[c]] : 1.0                    ; 0x550524: 0.5 0.6 ... 1.4 (level 0..9)
else (cargo not demanded):
    R = ftol( price[c] * no_demand_table[human*3 + model] )                   ; 0x55050c
    if model >= 2 and d < 16: R = (R * d) >> 4
if R != 0 and d < 20: R = ((d + 1) * R) / 21                                   ; signed division
```

`no_demand_table` (f32): **computer** 0.8 / 0.55 / 0.4 and **human** 0.8 / 0.5 / 0.2 for the basic / advanced / expert models. Snippets with `x1.07`/`x0.93` per network version (`0x4bfae5..0x4bfb2e`) are dead code: the value is overwritten right afterwards.

### 4.3 Time penalty `t`

```
p1 = (lot.loaded - lot.created) / 1440 (u32);  if cargo[c].storage != 0 and S.improvements has that bit: p1 = p1 >> 1 (arithmetic)
p2 = (now - lot.loaded) / 1440 (u32)                            ; days in the car
E  = max(0, (i32)(p1 + p2))                                      ; total days: wait + travel
A  = ftol( cargo[c].days * X )                                   ; base allowance scaled by distance
yv = year>2000 ? 1960 : year<1850 ? 3*year-3700 : year<=1920 ? year : (year-1920)/2+1920   ; 0x4bfc76..0x4bfcb1
A2 = max(1, ftol( ((1960 - yv) * 0.005 + 1.0) * A ))             ; longer allowance in the early years
E2 = human ? E : ftol( E - C.computer_factor * E * 0.25 )       ; 0x4bfcff..0x4bfd1c
q  = max(0, (A2 - E2) / A2) in f64
t  = q * 0.7 + 0.3                                               ; never below 0.3: delay does not zero the revenue
R  = ftol( ftol(R * t * X) * X )                                 ; X enters twice in the money
```

### 4.4 Multipliers

```
R = ftol( effect_multiplier(0x3d, C.id, 0, D.territory) * R )               ; all cargoes
R = ftol( effect_multiplier(c < 32 ? 0x3e + c : 0xf1 + c, C.id, 0, D.territory) * R )   ; this cargo
if c == 0:  if train.flags & 1 (dining car): R = ftol(R * 1.2)
            if train.flags & 4 (speed record): R = ftol(R * 1.15)
if human:   R = ftol(R * human_table[human_slider])                          ; 0x550448: 0.75 0.80 .. 1.25 (default 5 = 1.0)
else:       m = C.computer_factor
            R = ftol( (human_table[lo] * (1-m) + computer_table[hi] * m) * R )   ; 0x55041c: 1.55 1.60 1.65 1.70 1.75 1.80 2.0 2.2 2.4 2.6 2.8
R = ftol( R * revenue_state_table[state] )                                   ; 0x5504bc: 0.8 0.9 1.0 1.1 1.2
R = ftol( R * C.revenue_multiplier )                                         ; company +0x4248
```

The sliders (`0x574874`, bytes `lo` human and `hi` computer, 0..10, default 5 and 5) are the game's "Revenue Modifier" options (LNG `2603`, `2604`).

### 4.5 Progressive reduction

```
if R > 80000:  R -= (R - 80000) >> 2
  if R > 120000: R -= (R - 120000) >> 2
    if R > 180000: R -= (R - 180000) >> 2
      if R > 250000: R -= (R - 250000) >> 2
```
Each step is evaluated only if the previous one fired. Outputs: `*revenue = R`, `*flag = 1` (the `t <= 0` branch, which would give 0, never occurs because `t >= 0.3`), `*industry = target` (0 if there was none).

### 4.6 Order of the steps

Demand price (4.2) -> short-distance scale `(d+1)/21` -> time and `X` twice (4.3) -> effects `0x3d`, `0x3e+c` -> train bonus -> human/computer adjustment -> economic state -> company multiplier -> progressive reduction (4.5). Each arrow is an `ftol`; the order and the intermediate truncations matter: the test reproduces the original bit for bit only with all of them.

### 4.7 Sensitivity to x87 precision

With 53-bit precision (`CW = 0x27f`, the MSVC CRT default), 8000 random scenarios match bit for bit. With 24 bits (`CW = 0x7f`) about **10%** of the scenarios differ by a few dollars (test `revenue_depends_on_x87_precision`). The clone must fix the precision (see section 13).

### 4.8 Side effects of the `commit == 0` branch **[S]**

Only when the revenue is actually paid (`param_5 == 0`):
- `S.+0x4b7 += 1` (lots that left), `D.+0x4b9 += 1` (delivered); counters of the station's city (`+0x53` -> city `+0x40`/`+0x3e`); `0x57070f += 1`.
- "Target industry" branch: `industry_receive_cargo(target, c)` (+1 on the input stock, conversion, section 7.4).
- If the lot came back to its own origin station (`lot.origin == D.id`): if `now - lot.created < cargo.+8 / 2` and the origin industry exists, the lot **returns to the pile** (`industry.+0x8b[slot] += 1`, lot fields zeroed, `0x468af0`), otherwise it is freed (`0x466a60`) (`lot_return_or_free`, `0x4bf450`).
- Passengers (`c == 0`) and the station improvement of the **destination** `D`. With minimum network version >= 9009 (always the case in local play: `net_min_peer_version` returns 9012, `0x49d920`): `B = 0; if D.impr & 0x40: B = ftol(R*0.15) else if & 0x20: B = ftol(R*0.10); if & 0x8000: B = ftol(R*0.25 + B) else if & 0x10000: B = ftol(R*0.15 + B); if & 0x80: B = ftol(R*0.05 + B)` (large/small restaurant, large/small hotel, saloon). With version < 9009 the values are 0.30 / 0.20 / 0.40 / 0.20 / 0.10 (those of the manual and the guide; the final LNG already says 10/15/5/25/15%). The bit of each improvement and the price are in `terrain-track.md` 3.4.
- `Srev = ftol( effect_multiplier(0x3c, D.owner, 0, D.territory) + B )` (note: the multiplier is **added** to `B`, not multiplied: an `fiadd` effect, almost certainly a bug in the original; replicate it). If `Srev != 0` and `D.owner != 0`: `company_ledger_credit(D.owner, 2, Srev)` (category "Station"). `D.+0x5d += R + Srev`; `D.+0x271[c] += 1.0` (delivery counter, section 8); `S.+0x59 += R`.

## 5. Manager, event and territory effects (`0x46b480`) **[V]**

`effect_multiplier(e, company, person, territory)`: `fastcall`, `ECX` = effect id, `EDX` = company, stack `[person, territory]`, `ret 8`, result in ST0 (f32 in extended precision).

```
f(n)  = max(n, -99) * 0.01 + 1.0                                         ; n is i16 in percent
v     = (f32) f(global_effect[e])                                         ; 0x5707c6 + 2e
if company != 0:  v = (f32)( f(company.i16[0x1ae + 2e]) * v );  person = (person == 0) ? company.+0x23 : person
if person  != 0:  v = (f32)( f(person.i16[0x26b + 2e]) * v )
if territory != 0: v = (f32)( f(territory.i16[0x58 + 2e]) * v )
returns  (v < 0.01) ? 0.01f : v
```
Effect ids used by cargo: `0x3c` station revenue, `0x3d` revenue of all cargoes, `0x3e + c` revenue of cargo `c` (`c < 32`; `0xf1 + c` for `c >= 32`), `0x5e` production of all, `0x5f + c` production of cargo `c`. The manual's manager bonuses ("Steel Revenue +10%") correspond to `person.i16[...]` and the events to `global_effect`/territory; what writes into these vectors was not analyzed (the instantaneous "Economic Status" effect calls `0x469fb0`, which writes `economy_state`).

## 6. Train unloading and revenue sharing (`0x4d2c10`) **[S]**

`train_arrival_settlement(train)`: after unloading, for each car with a lot whose destination is the current stop (`0x4d2720`):
1. `car_deliver_lot` -> `cargo_delivery_revenue(commit=0)` returns `R` and the car type (byte `0x53dde8 + type*0x39` = cargo the car carries: 0 passengers, 1 mail, other = freight).
2. Accumulates `R` into three totals: passengers (cargo 0), mail (cargo 1) and others. Each car with a lot adds **$2000 of station fee at the previous stop (`train+0x9e`) and $2000 at the current stop**.
3. Fee credits: for each of the two stations with an owner (`+0x39 != 0`): `company_ledger_credit(owner, 2 "Station", fee)` (even if the owner is the train's company). The fee is only **deducted** from the train company's revenue if the owner is another company.
4. `net = max(0, gross - deducted fees)`.
5. Track sharing (per-tile accumulation, limit of 4 owners, reset per stop and inactive owners: `terrain-track.md` 6): the train accumulates mileage per track owner (`train+0x7d` total, `+0x7f` own share, `+0x81` count, `+0x82` u16 companies[4], `+0x8a` i16 shares[4]). Each listed and active company (`+0x16e != 0`) receives `ledger(company, 4, net * (f32)(share / total))`.
6. The company's own share is `own_net = (f32)(net * (f32)(own / total))`; the postings are `ftol(portion / gross * own_net)` for passengers (`train_ledger_add(0x65)` -> category 0 "Passengers"), mail (`0x66`) and freight (`0x67`) (both category 1 "Freight"); the link from each total to `0x65/0x66/0x67` was inferred from the call order.
7. Statistics (`0x43bde0`) and update of `train+0xaf`, `+0xb3`.

`train_estimate_revenue` (`0x4d2360`) repeats the computation with `commit = 1` for each car and stores the total in `train+0x2b`; it only recomputes if more than `0x7080` minutes (20 days) have passed since the previous computation.

## 7. Supply

### 7.1 Industry types (`industry_type_table`, `0x541ae0`) **[V]**

`[2 sets][53 types][0x90 bytes]`; the set comes from byte 0 of `0x5704ac` (0 = standard RT2, 1 = expansion set with cargoes 33..45). Each type has **4 output slots of 0x20 bytes**:

| Offset in the slot | Field |
|---|---|
| `+0x00`, `+0x02` | start and end year (i16) in which the slot is valid |
| `+0x04` | mode: **1 = primary** (produces at a rate, e.g. mine), **0 = converter** (produces from inputs) |
| `+0x05` | output cargo (`0x7f` = empty slot) |
| `+0x06` | f32 rate: lots per year (primary) or lots per input lot (converter) |
| `+0x0a`, `+0x0b`, `+0x0c`, `+0x10`, `+0x11` | input 1: cargo, required units (converter), bonus threshold f32 (primary), index into the stock (computed), demand weight f32 |
| `+0x15`, `+0x16`, `+0x17`, `+0x1b`, `+0x1c` | input 2 (same order) |

After the 4 slots: `+0x80` `inputs[8]` and `+0x88` `weights[8]` (cargo and demand weight of each input), filled in by `industry_rebuild_inputs` (`0x471880`, called for the 53 types at startup and at each year end): for each slot valid in the year, it assigns input indices without repeating cargoes (`idx`) and `weights[idx] = (u8) ftol(weights[idx] + weight)`. The industry's stock (`+0x6b`) is indexed by this `idx`.

Slot table of set 0 (extracted from `.data`; type = index of the `BUILDING_CLASS_NAMES` class, LNG `920 + type`; "x n" = units of input consumed per conversion; "w" = demand weight; bonus inputs show the minimum stock that activates the bonus):

| type | class (LNG 920+n) | slot | years | mode | output | rate/yr | inputs (need, units) | bonus inputs (threshold) |
|---|---|---|---|---|---|---|---|---|
| 1 | Aluminum Mill | 0 | 1800-9999 | 0 | aluminum | 1 | bauxite x1 (w=5) | - |
| 2 | Auto Plant | 0 | 1800-9999 | 0 | auto | 3 | steel x2 (w=5), tire x1 (w=0) | - |
| 3 | Bakery | 0 | 1800-9999 | 0 | food | 1 | grain x1 (w=2) | - |
| 3 | Bakery | 1 | 1800-9999 | 0 | food | 1 | sugar x1 (w=2) | - |
| 4 | Bauxite Mine | 0 | 1800-9999 | 1 | bauxite | 2 | - | - |
| 5 | Cannery | 0 | 1800-1930 | 0 | food | 2 | coffee x1 (w=3), steel x1 (w=0) | - |
| 5 | Cannery | 1 | 1800-1930 | 0 | food | 2 | produce x1 (w=3), steel x1 (w=0) | - |
| 5 | Cannery | 2 | 1910-9999 | 0 | food | 2 | coffee x1 (w=3), aluminum x1 (w=0) | - |
| 5 | Cannery | 3 | 1910-9999 | 0 | food | 2 | produce x1 (w=3), aluminum x1 (w=0) | - |
| 6 | Cattle Yard | 0 | 1800-9999 | 1 | cattle | 3 | - | grain >= 0.5 (w=1) |
| 7 | Cement Plant | 0 | 1800-9999 | 0 | cement | 1 | gravel x1 (w=5) | - |
| 8 | Chemical Plant | 0 | 1800-9999 | 1 | chemical | 2 | - | - |
| 9 | Coal Mine | 0 | 1800-9999 | 1 | coal | 2 | - | - |
| 10 | Coffee Farm | 0 | 1800-1904 | 1 | coffee | 2 | - | - |
| 10 | Coffee Farm | 1 | 1905-9999 | 1 | coffee | 2 | - | fertilizer >= 0.5 (w=1) |
| 11 | Cotton Farm | 0 | 1800-1904 | 1 | cotton | 2 | - | - |
| 11 | Cotton Farm | 1 | 1905-9999 | 1 | cotton | 2 | - | fertilizer >= 0.5 (w=1) |
| 12 | Dairy Farm | 0 | 1800-9999 | 1 | milk | 2 | - | grain >= 0.5 (w=2) |
| 13 | Dairy Processor | 0 | 1800-9999 | 0 | food | 1 | milk x1 (w=4) | - |
| 14 | Electric Plant | 0 | 1960-9999 | 0 | waste | 1 | coal x3 (w=4) | - |
| 14 | Electric Plant | 1 | 1960-9999 | 0 | waste | 1 | diesel x3 (w=4) | - |
| 15 | Fertilizer Plant | 0 | 1800-9999 | 0 | fertilizer | 1 | chemical x1 (w=6) | - |
| 16 | Grain Silo | 0 | 1800-1904 | 1 | grain | 2 | - | - |
| 16 | Grain Silo | 1 | 1905-9999 | 1 | grain | 2 | - | fertilizer >= 0.5 (w=1) |
| 17 | Gravel Pit | 0 | 1800-9999 | 1 | gravel | 2 | - | - |
| 18 | Housing | 0 | 1800-1919 | 1 | passenger | 0.5 | - | - |
| 18 | Housing | 1 | 1800-9999 | 1 | mail | 0.2 | - | - |
| 18 | Housing | 2 | 1920-1957 | 1 | passenger | 0.4 | - | - |
| 18 | Housing | 3 | 1958-9999 | 1 | passenger | 0.2 | - | - |
| 19 | Iron Ore Mine | 0 | 1800-9999 | 1 | iron | 2 | - | - |
| 21 | Logging Camp | 0 | 1800-9999 | 1 | log | 2 | - | - |
| 21 | Logging Camp | 1 | 1800-9999 | 1 | pulpwood | 1 | - | - |
| 22 | Lumber Mill | 0 | 1800-9999 | 0 | lumber | 1 | log x1 (w=3) | - |
| 23 | Meat Packing Plant | 0 | 1800-9999 | 0 | food | 1 | cattle x1 (w=5) | - |
| 24 | Nuclear Plant | 0 | 1800-9999 | 0 | waste | 2 | uranium x1 (w=2) | - |
| 25 | Oil Refinery | 0 | 1800-9999 | 0 | diesel | 1 | oil x1 (w=5) | - |
| 26 | Oil Well | 0 | 1800-9999 | 1 | oil | 3 | - | - |
| 27 | Paper Mill | 0 | 1800-9999 | 0 | paper | 1 | pulpwood x1 (w=4) | - |
| 28 | Port | 0 | 1800-9999 | 0 | goods | 1 | cotton x1 (w=3) | - |
| 28 | Port | 1 | 1800-9999 | 0 | goods | 1 | wool x1 (w=3) | - |
| 29 | Produce Orchard | 0 | 1800-1904 | 1 | produce | 2 | - | - |
| 29 | Produce Orchard | 1 | 1905-9999 | 1 | produce | 2 | - | fertilizer >= 0.25 (w=0.5) |
| 30 | Rubber Farm | 0 | 1800-1904 | 1 | rubber | 2 | - | - |
| 30 | Rubber Farm | 1 | 1905-9999 | 1 | rubber | 2 | - | fertilizer >= 0.25 (w=0.5) |
| 31 | Sheep Farm | 0 | 1800-9999 | 1 | wool | 2 | - | grain >= 0.5 (w=1) |
| 32 | Steel Mill | 0 | 1800-9999 | 0 | steel | 2 | coal x1 (w=4), iron x1 (w=4) | - |
| 33 | Sugar Farm | 0 | 1800-1904 | 1 | sugar | 3 | - | - |
| 33 | Sugar Farm | 1 | 1905-9999 | 1 | sugar | 3 | - | fertilizer >= 0.25 (w=0.5) |
| 34 | Textile Mill | 0 | 1800-9999 | 0 | goods | 1 | cotton x1 (w=3) | - |
| 34 | Textile Mill | 1 | 1800-9999 | 0 | goods | 1 | wool x1 (w=3) | - |
| 35 | Tire Factory | 0 | 1800-9999 | 0 | tire | 1 | rubber x1 (w=4) | - |
| 36 | Tool and Die Factory | 0 | 1800-1876 | 0 | goods | 1 | iron x1 (w=3) | - |
| 36 | Tool and Die Factory | 1 | 1800-9999 | 0 | goods | 1 | steel x1 (w=3) | - |
| 36 | Tool and Die Factory | 2 | 1800-9999 | 0 | goods | 1 | aluminum x1 (w=3) | - |
| 37 | Uranium Mine | 0 | 1800-9999 | 1 | uranium | 2 | - | - |
| 38 | (unnamed) | 0 | 1800-9999 | 0 | waste | 1 | chemical x1 (w=6) | - |
| 39 | (unnamed) | 0 | 1800-1919 | 1 | passenger | 1 | - | - |
| 39 | (unnamed) | 1 | 1800-9999 | 1 | mail | 0.4 | - | - |
| 39 | (unnamed) | 2 | 1920-1957 | 1 | passenger | 0.8 | - | - |
| 39 | (unnamed) | 3 | 1958-9999 | 1 | passenger | 0.4 | - | - |
| 40 | (unnamed) | 0 | 1800-9999 | 0 | #38 | 1 | #36 x1 (w=0) | - |
| 40 | (unnamed) | 1 | 1800-9999 | 1 | #40 | 1 | - | - |
| 41 | (unnamed) | 0 | 1800-9999 | 0 | #38 | 1 | #36 x1 (w=0) | - |
| 42 | (unnamed) | 0 | 1800-9999 | 0 | #35 | 1 | grain x1 (w=2.5) | - |
| 42 | (unnamed) | 1 | 1800-9999 | 0 | #35 | 1 | sugar x1 (w=2.5) | - |
| 42 | (unnamed) | 2 | 1800-9999 | 0 | #35 | 1 | produce x1 (w=2.5) | - |
| 43 | (unnamed) | 0 | 1800-9999 | 1 | dining | 1 | - | - |
| 45 | (unnamed) | 0 | 1905-9999 | 0 | #33 | 2 | steel x1 (w=3), chemical x1 (w=0) | - |
| 45 | (unnamed) | 1 | 1910-9999 | 0 | #33 | 2 | aluminum x1 (w=3), chemical x1 (w=0) | - |
| 46 | (unnamed) | 0 | 1905-9999 | 0 | #34 | 4 | steel x3 (w=4), rubber x1 (w=0) | - |
| 46 | (unnamed) | 1 | 1910-9999 | 0 | #34 | 3 | aluminum x2 (w=2), rubber x1 (w=0) | - |
| 47 | (unnamed) | 0 | 1800-9999 | 0 | #38 | 1 | #39 x1 (w=9999) | - |
| 47 | (unnamed) | 1 | 1800-9999 | 0 | #41 | 1 | #40 x1 (w=9999) | - |
| 49 | (unnamed) | 0 | 1800-9999 | 1 | uranium | 2 | - | - |
| 50 | (unnamed) | 0 | 1800-9999 | 1 | uranium | 2 | - | - |
| 51 | (unnamed) | 0 | 1800-9999 | 1 | uranium | 2 | - | - |
| 52 | (unnamed) | 0 | 1800-9999 | 1 | uranium | 2 | - | - |

Who produces and who demands each cargo (set 0):

| cargo | produced by (types 0..37, set 0) | demanded by |
|---|---|---|
| passenger | (unnamed), Housing | - |
| mail | (unnamed), Housing | - |
| lumber | Lumber Mill | - |
| log | Logging Camp | Lumber Mill |
| milk | Dairy Farm | Dairy Processor |
| cattle | Cattle Yard | Meat Packing Plant |
| steel | Steel Mill | (unnamed), Auto Plant, Cannery, Tool and Die Factory |
| goods | Port, Textile Mill, Tool and Die Factory | - |
| auto | Auto Plant | - |
| cement | Cement Plant | - |
| food | Bakery, Cannery, Dairy Processor, Meat Packing Plant | - |
| cotton | Cotton Farm | Port, Textile Mill |
| wool | Sheep Farm | Port, Textile Mill |
| paper | Paper Mill | - |
| oil | Oil Well | Oil Refinery |
| chemical | Chemical Plant | (unnamed), Fertilizer Plant |
| fertilizer | Fertilizer Plant | Coffee Farm, Cotton Farm, Grain Silo, Produce Orchard, Rubber Farm, Sugar Farm |
| waste | (unnamed), Electric Plant, Nuclear Plant | - |
| coal | Coal Mine | Electric Plant, Steel Mill |
| grain | Grain Silo | (unnamed), Bakery, Cattle Yard, Dairy Farm, Sheep Farm |
| aluminum | Aluminum Mill | (unnamed), Cannery, Tool and Die Factory |
| coffee | Coffee Farm | Cannery |
| tire | Tire Factory | Auto Plant |
| sugar | Sugar Farm | (unnamed), Bakery |
| uranium | (unnamed), Uranium Mine | Nuclear Plant |
| pulpwood | Logging Camp | Paper Mill |
| gravel | Gravel Pit | Cement Plant |
| iron | Iron Ore Mine | Steel Mill, Tool and Die Factory |
| produce | Produce Orchard | (unnamed), Cannery |
| bauxite | Bauxite Mine | Aluminum Mill |
| diesel | Oil Refinery | Electric Plant |
| rubber | Rubber Farm | (unnamed), Tire Factory |
| dining | (unnamed) | - |

Notes:
- The weights of the **second** input of several converters are 0 in the file (tires at the Auto Plant, steel/aluminum at the Cannery, etc.): the station is marked as demanding the cargo, but contributes weight 0 to the price level (section 8); probably a data flaw in the original.
- Types 38 to 52 have no name in the LNG. Type 39 is a large house (counts as 2 houses, double the production of type 18); types 40 to 47 use cargoes 33 to 41 of the expansion set; 49 to 52 are copies of uranium production.
- The manual's values for "Qty. annually" (2, 3, 0.5/0.2, etc.) match the "rate" column.

#### 7.1.1 Rewriting the table on load: `industry_load_fixups` (`0x4719e0`) **[V]**

After loading a save, the in-memory table is **not** the one from `.data` (measured in Wine: hardware watchpoint on row 28; the only writer is `0x4719e0`, called by the loader `0x477a60`, via `0x477d19`, and by `0x473131`). It only applies to set 0 (`0x5704ac == 0`); in set 1 it only calls `industry_rebuild_inputs(0x1c)` and production uses the set 1 table (`0x541ae0 + 53*0x90`) without any rewriting [V: New Game `#E08`/`#E11`, where the clone used set 0 and created ~40% fewer lots]. Steps:

1. House rates (type 18) by the difficulty byte `0x567d70` (save header, file offset `0x238`): if 0, slot 0 = 0.6 (`0x3f19999a`), slot 2 = 0.5, slot 3 = 0.4 (`0x3ecccccd`); otherwise slot 0 = 0.5, slot 2 = 0.4, slot 3 = 0.3 (`0x3e99999a`) if the byte is 1, or 0.2 (`0x3e4ccccd`) if greater. (`.data` has 0.5/0.4/0.2.) `0x567d6f` (byte `0x237`) only adjusts the global `0x5534c0` (8000/6000/5000), outside the table.
2. The **Port** row (type 28, set 0, `0x542aa0`, 0x90 bytes) is **copied from the save header** (`0x57023b`, file offset `0x8703`, in formats 0x233C and 0x2348). The save stores the Port's own outputs and inputs (in the Tutorial: outputs 22, 2, passenger mode 1 and 20; the `.data` Port, goods from cotton/wool, is just the new-game value).
3. For each of the Port's 4 slots, the years are recomputed: `start = 1800 (0x708)`; if the output is not `0x7f` and `first_year(output) > 0x707`, `start = first_year(output)`; if the slot is a converter (mode 0), input 1 is not `0x7f` and `first_year(input 1) >= start`, `start = first_year(input 1)`; `end = 9999`; input 2 becomes `0x7f` (empty cargo). `first_year` is the int at `+0x10` of the cargo record (`0x5404c1 + cargo*0x21`).
4. `industry_rebuild_inputs(0x1c)` for the Port (the other types are rebuilt by `0x471880` at startup).

Clone: `rt2_sim::industry::apply_load_fixups`, called in `rebuild_types` (`tick.rs`). Measured effect: the Tutorial at 7 and 30 days goes from 3 differing fields to 0 (`docs/fidelity-status.md`).

### 7.2 Production rate per slot (`0x40a8c0`) **[V]**

```
slot valid if output != 0x7f, start_year <= year <= end_year and rate != 0
alt  = 1 if (year outside the interval of slot 0) and (year inside the interval of slot 1), else 0
mode 0 (converter): if !(basic model or sandbox) or slot != alt: returns 0       ; only produces "for free" in the basic model
                    base = (type == 0x20 ? 3.0 : type == 0x0e ? 1.0 : 2.0)           ; steel mill 3, electric plant 1, others 2
mode 1 (primary):   base = rate
bonus = 1.0;  if input1 exists and threshold1 <= stock[idx1]: bonus = threshold1 + 1.0   ; e.g. fertilizer 0.5 -> x1.5
              if input2 exists and threshold2 <= stock[idx2]: bonus += threshold2
returns bonus * base
```

### 7.3 Periodic production (`0x40aa20`) **[S; period V]**

Called at the week turn (days 7, 14, 21 and 28) for every industry/house in the list (see `time.md`, 7.3) and again at year end. For each slot `k` (0..3) while `industry_production_rate(k) > 0.01`:

```
prod   = industry_production_rate(k)                                   ; f32
m      = (f32)effect(0x5f + output, 0, 0, I.territory) * effect(0x5e, 0, 0, I.territory) * production_state_table[state]
         ; 0x550494: 0.84 0.92 1.0 1.08 1.16; floor 0.01
period = ftol( 483840.0 / prod / m )                                   ; 483840 = minutes in a year
         ; year >= 1970: ftol(period * 0.73);  >= 1950: * 0.82;  >= 1930: * 0.91     (production speeds up over time)
         ; cheat "Overtime" (0x574c10): period >>= 1
clock[k] = min(clock[k], now);  q = min(1, (now - clock[k]) / period)
if q == 0: next slot
clock[k] += q * period
if input1 exists and threshold1 <= stock[idx1]: stock[idx1] -= threshold1     ; the fertilizer is consumed (0.5 or 0.25 per lot)
if input2 exists and threshold2 <= stock[idx2]: stock[idx2] -= threshold2     ; (in converters the threshold is 0: nothing changes)
create a lot (industry_spawn_lot) and repeat
```
The computation of `m` and `period` (up to the Overtime `>>= 1`) is verified by `tests/cargo.rs::production_period_matches_original` (fragment `0x40abca..0x40acb2`, 3,989 cases): `m = (e(0x5e) * e(0x5f+output)) * table[state]` with floor `0.01f32`, `prod` stored as `f32`.

**Sandbox** (`0x570227 != 0`, [V: New Game of `#E03`/`#E06`]): no clocks; the 7 low bits of `building+0x9e` are a stock of lots. For each slot with rate > `0x5350b8` (0.01) and stock > 0: `i = 0; while f32(i) < f32(rate): if stock > 0: stock -= 1 (bit 7 stays), create a lot; i += 1`. The pass over the 4 slots repeats while the stock is not 0 and differs from the value at function entry. What fills `+0x9e` was not read here.

That is, annual production is `prod * m` lots and all lots due are created on each call (every week, 48 times per 336-day year). In the advanced or expert model a converter only produces when it receives input (7.4). `industry_spawn_lot` (`0x40a770`) creates the lot (`created = now`) in the pile, unless the slot already has 50 lots waiting (outside sandbox), and recomputes the linked stations (`0x4bebf0`, `+0x4b5 += 1`).

### 7.4 Cargo input and conversion (`0x40b250`) **[V]**

When `c` is delivered to an industry: `stock[idx of c] += 1`, `+0x34 += 1`; for each mode-0 slot valid in the year, while the stock covers the required units of input 1 and input 2: subtract them and create `ceil(rate)` output lots (`industry_spawn_lot`), repeating; at the end recompute the linked stations. E.g. steel mill (coal x1 + iron x1 -> 2 steel), auto plant (steel x2 + tire x1 -> 3 autos). The stock adds the f64 `1.0` (`0x5350c8`) to the f32; a slot's loop only stops when an input is missing (a mode-0 slot without inputs would hang the original; none exists in the data). `industry_spawn_lot` (`0x40a770`) notifies the linked stations on each lot (`0x468af0`, `0x4bebf0`, `+0x4b5`). **Order in the revenue:** `cargo_delivery_revenue` (`0x4bf760`) calls `0x40b250` in the consumer-industry branch **before** reading the price level `station+0x321+c` (`0x4bfa78` -> `0x4bfa97`), so the lot's revenue uses the level already recomputed by the conversion. [V] Example, days 3314 and 3648 (`docs/fidelity-status.md`, "Long term" 16); port in `crates/rt2-sim/src/trainstep/arrive.rs`.

### 7.5 Houses

Houses (type `0x12`) and large houses (type `0x27`) are mode-1 "industries" with passenger and mail outputs and per-year rates: passengers 0.5 (up to 1919), 0.4 (1920 to 1957), 0.2 (from 1958) and mail 0.2 per house; the large type doubles everything. They go through the same `m` (economic state, events).

### 7.6 Loading and lot lifetime

- **Loading** (`station_load_lot`, `0x4bf260`): among the piles of the buildings in the station's radius (lots with station 0) and the list of lots dropped at the station (`+0x4be`), it chooses the lot of the requested cargo with the **lowest `lot.created`** (the oldest; a tie goes to the first found). It writes `lot.origin = station` (if 0), `lot.car`, `lot.loaded = now`.
- **Transfer** (`station_store_lot`, `0x4beba0`): the dropped lot stays in the station's list with `lot.car = 0`.
- **Expiry** (`sim_month_end`, `0x4a5320`, unless sandbox): a lot without a station (`lot.origin == 0`) with age `> 216000` min (150 days) is freed if it has no origin industry; with an origin industry it is only freed if the age is also `>= cargo.+8 / 2` (`/ 4` if the industry has no linked station, `+0x33 == 0`), and the pile count is decremented.

## 8. Station demand (`0x4bebf0`) **[V: Example save 7 days; `rt2_sim::trainstep::supply`]**

`station_recompute_supply_demand(station)` (called on every change in the radius and every month), ignored if `station.+0x45 != 0`. It zeroes `+0x61`, `+0x169`, `+0x195`, `+0x1c1`, then walks the links:
- Link to another station (type 0): adds the lots dropped there to `+0x61` and sets `+0x169 = 2`.
- Link to an industry/house: adds the piles to `+0x61`, sets `+0x169 = 1` on the cargoes of the valid slots (`0x4e2330`) and adds the rate of the valid primary slots to `+0xb9` (annual supply); for each input `j` of the type (cargoes enabled in `0x5705d5`): `+0x195[c] = 1`, `+0x1c1[c] += weights[j] / industry.+0x33` (integer division).
- Houses: `H += 1` (type `0x12`) or `+= 2` (`0x27`) and `w += 1.0 or 2.0 / industry.+0x33`. With `H >= 8` (**city**, `+0x51 = 1`) or `4 <= H < 8` (**town**, `+0x52 = 1`), for each enabled cargo whose limit year (`+0x16` city, `+0x14` town) has not yet passed: `+0x195[c] = 1`, `+0x1c1[c] += w * demand_per_house[c]`.

**Price level** (byte `+0x321 + c`, 0 to 9), for each of the 44 cargoes, with `d = +0x1c1[c]` and `s = +0x271[c]` (delivery counter):

```
age = max(0, year - building.+0x3c)                           ; building = record pointed to by station.+4
n = (s <= 0) ? 9 : ftol(d * 4.0 / s)                          ; stored in a byte (modulo 256)
if age < 5: n = ftol( ((5-age)*d + (age+2)*n + 3.5) / 7 )
n = ftol(min(n, d + 4.0));  n = min(n, 9)
```
Each confirmed delivery adds 1.0 to `s` (4.8) and **every month `s` is multiplied by 0.94** (`0x4a5320`, constant `0x5376d8`). The level therefore drops when the station receives a lot of cargo and recovers through the decay; with no deliveries (`s <= 0`) the level is 9. The price only uses the level in the expert model (`P`, 4.2). A small weight `d` caps the level: `min(n, d + 4)`.

## 9. Economic state (`0x46a010`, `0x570717`) **[S]**

State `0..4` (depression, recession, normal, prosperity, boom; LNG `1215..1219`), initially 2 (`0x46b650`). `economy_state_step` runs in the monthly step of **months 2 and 8** (every six months) and only if the month has changed since the last run (`0x57071f`). It does not run with `0x570237 != 0`.

```
months = (year*12 + month) - (prev_year*12 + prev_month)
drift  = ftol(drift * 0.8) + months * (state - 2)                  ; 0x570725
mom    = clamp( ftol( (rng_range(-5,5) + 2) - drift * 0.1 + mom ), -5, 5 )   ; 0x57071b
if rng_range(0, 10) < |mom|:  state += (mom <= 0) ? -1 : +1           ; clamp 0..4
if changed: headline (ids in 0x5538dc), prime_rate = 0.09 - state * 0.01, and each company recomputes (0x43b410)
```
The draw uses the game's RNG (`rng.md`, generator A) in this order: first `rng_range(-5, 5)`, then `rng_range(0, 10)`.

Tables indexed by state (f32[5], `.data`):

| Address | Values | Use |
|---|---|---|
| `0x550494` | 0.84 0.92 1.00 1.08 1.16 | **production** multiplier (7.3) [S] |
| `0x5504bc` | 0.8 0.9 1.0 1.1 1.2 | cargo **revenue** multiplier (4.4) [V] |
| `0x5504a8` | 0.8 0.9 1.0 1.1 1.2 | track construction cost (`0x463520`, see the track spec) |
| `0x5504d0` | 0.8 0.9 1.0 1.1 1.2 | company valuation (`0x43aea0`, `0x43b650`, see the finance spec) |
| `0x5504e4`, `0x5504f8` | 0.9 .. 1.1 and 0.96 .. 1.04 | city growth (`0x430540`) |

The primary interest rate is `0.09 - state * 0.01` (`0x5706d1`).

## 10. Industrial models and options

| Option | Effect in the code |
|---|---|
| Industrial model (`0x573d78` = option `& 7`) | 0 basic: every station accepts any cargo (x0.8 without demand) and converters produce without input (`0x573d77 = 1`, 7.2); 1 advanced: undemanded x0.5 (human) and converter requires input; 2 expert: undemanded x0.2 (human), price level 0.5..1.4 (`0x573d76 = 1`) and, below a distance of 16, the undemanded revenue drops with `d/16` |
| Revenue sliders (`0x574874`) | tables 0.75..1.25 (human) and 1.55..2.8 (computer) (4.4) |
| Sandbox (`0x570227`) | no price levels; production through its own branch of `0x40aa20` |
| Cheats `Overtime`, `Viagra` (`0x574c10`, `0x574c14`) | production period halved; city growth doubled |

## 11. Divergences from the manual (the code wins)

- **Base prices**: the code has passenger 56,000, mail 65,000, milk 51,000, food 49,000, "waste" (hazardous) 48,000 (values of `+0x00` before the x1.4); the manual (SG Table 2-1: 60,000, 70,000...) and Table A-2 of the Appendix (60,000, 70,000, 55,000, 58,000, 46,000) differ on these five; the other cargoes match Table A-2 (for example lumber 35,000, coal 28,000, log 28,000), and do **not** match the guide's Table 2-1 (30,000 etc.). The effective starting price is 1.4x the file value.
- **Rot Factor**: there is no "rot factor" in the code; the equivalent field is the f32 `ship` (0.21 to 0.54), with the same order of magnitude (passenger 8 -> 0.45; mail 10 -> 0.54; coal 2 -> 0.21).
- **Allowances**: the guide's "delivery days" (500, 300, 1600...) vs. the code (500, 300, 1600/1300/800/1100/600...): Table A-2 matches the code (lumber 1300), the guide's Table 2-1 does not (1600). The allowance **does not make the cargo vanish**: it scales the time penalty (4.3, minimum 30% of the price) and defines the lifetime of the uncollected lot (7.6).
- **Distance and time**: the manual says the formula "is not documented". It is in 4.1 to 4.3.
- **Cargo without demand**: the SG says 80/50/30% and the AG 80/50/20% (Basic/Advanced/Expert). Code: human 80/50/20 (matches the AG), computer 80/55/40 (undocumented).
- **Economic state**: matches the manual (+/-10% per level on revenue, +/-8% on production, boom +16%; interest 9% to 5%). The "6 to 18 months" duration comes from the half-yearly step with chance `|mom|/11`.
- **Third-party station fee**: the manual says $1,000 per cargo at each end; the code charges **$2,000 per loaded car at each end** (6), charged for the previous stop and the current one, and also credited to oneself when the station is one's own. A station **without an owner** (id 0) is also deducted from the train, but nobody receives it (`terrain-track.md` 6).
- **Passenger bonus**: manual and guide (restaurant +20/+30, saloon +10, hotel +20/+40%); the code in version >= 9009 (the only one in local play) pays 10/15, 5 and 15/25% and **hands it to the station owner**, not to the train (4.8). The text of the final `default2.lng` (ids 1081..1083, 1091, 1092) says 10/15/5/25/15% and **agrees with the code** (the earlier note attributing 20/30 to the LNG was wrong). Full table of improvements (cost, year, bit): `terrain-track.md` 3.4. Dining car +20% and speed record +15% match the manual.
- **Loss from pickup delay**: the manual speaks of improvements that "halve the delay penalty"; the code **halves the counted waiting time** (`p1 >> 1`) when the station has the cargo's improvement (3, bit in `cargo+0x1c`).
- **Milk**: guide 1889, appendix 1900; code 1899 (towns and cities). Oil and coal: 1909 (appendix 1910, guide 1899). Coffee and produce: 1878 (matches).

## 12. Verification (`crates/rt2-oracle/tests/cargo.rs`)

| Test | What it covers | Cases |
|---|---|---|
| `effect_multiplier_matches_original` | `0x46b480` with the four levels (global, company, person, territory), optional arguments and the 0.01 floor | 6000 |
| `industry_input_rebuild_matches_original` | `0x471880`: `inputs` and `weights` of the 53 types in both sets over 15 years | 1590 records |
| `production_rate_matches_original` | `0x40a8c0`: slot, year, basic/sandbox model, input bonus | 16000 (4 slots x 4000) |
| `revenue_matches_original` | `0x4bf760` with `commit=1`: lists, companies, people, territories, stations and industries assembled in emulated memory; branches for demand by industry, by town/city and no demand | 8000 scenarios, bit for bit |
| `revenue_depends_on_x87_precision` | shows that 53 vs 24 bits changes about 10% of the results | 3000 |

The setup is the game's: `price = ftol(price * 1.4)` and `+8 = days * 1440` in the cargo table (routine `0x471b10` does not run in the oracle), `industry_rebuild_inputs` for the case's year, and lists assembled with the header `(+8 stride, +0x28 base)` that `list_record` expects.

## 13. Fidelity and implications for the clone

- Pin the x87 to 53 bits when reproducing the revenue (4.7); record the precision as part of the replay rules.
- Reproduce the intermediate `ftol` calls, the factor `X` applied twice, the sum (not product) of effect `0x3c`, the progressive reduction and the $2000 fee per end.
- The `ftol(raw * 1.4)` rounding of the cargo table must be done at load time, not typed in (goods 58799, paper 64399, uranium 60199 at 53 bits).
- Consumer selection uses `rng_hash_range(lot, 0, n-1)` (stateless): deterministic.

## Open items

- x87 precision in the real process (see `time.md`); decides whether `58799` or `58800`, etc.
- The `commit == 0` branch of `cargo_delivery_revenue`, `train_arrival_settlement`, `industry_receive_cargo`, `industry_production_tick` and `station_recompute_supply_demand` are **[S]**: a differential test is missing (they require allocating and freeing lots, see `0x4f17e0`/`0x4f1690`).
- ~~How the train accumulates the track share~~ **Resolved** (`terrain-track.md` 6: count per tile stepped on by the head at `0x4d5370`, up to 4 foreign owners, reset at every stop change). `0x4d2590` is the veto of unloading mode 1 ("sells only what is demanded", LNG 3308): car with a lot, mode `(stop+3 & 0x30) == 0x10` and the station does **not** demand the cargo; `car_should_unload` (`0x4d2720`) returns false in that case, for a waypoint and with `0x570236`; it returns true if the train has no route or the lot is demanded here; otherwise it looks at the following stops (the cargo stays on the train if some other station demands it) [S].
- Catchment radius (creation of the `0x574c58` links when building the station), city growth and industry creation (spec `economy-world`).
- Formula of `0x4399d0` (monthly update of `company.+0x4276`) and `0x43b410` (effect of the economic state change on companies).
- Meaning of `0x570229` (garbage/hazardous rule: only types `0x14` and `0x18` count in `0x4bebf0`), of `0x570237` and of byte `+0x20` of the cargo table.
- Names and function of cargoes 33 to 45 and of industry set 1 (expansion).
- The $2000 credit to the company itself when it owns the station (6, item 3) looks like double counting; kept for fidelity.
- Effects `0x29` (used by `0x4d2c10`) and other effect ids not used by cargo; industry purchase (expert model), outside this spec.
- Exact link of the passenger, mail and freight totals to the postings `0x65/0x66/0x67` (6, item 6).

> **Resolved (2026-10-22):** the x87 precision of the main thread, measured with the game running in Wine, is **53 bits** (control word `0x27F`) in all samples: frame gate, `sim_advance` and revenue. See `docs/dynamic-analysis.md`. The oracle tests must pin `0x27F`.
