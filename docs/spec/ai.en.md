# AI: computer opponents (monthly turn, construction, trains, finance, shares)

> English translation of [`ai.md`](ai.md). The Portuguese original is the reference; if the two disagree, it wins.

Source: `RT2_PLAT.EXE` (sha256 `510b9e44...`), read in the exported C (`re/db/decomp`, regenerated with the current names) and in the disassembly (`objdump -d -M intel`; Ghidra loses the arguments of `_ftol` and the f32/f64 widths, so every constant below was read from `.rdata` according to the real x87 instruction). Confirmed in the original running under Wine (`trace_save.py`, section 11). Proof status: **[V]** = differential test (`crates/rt2-oracle/tests/ai.rs`); **[D]** = observed in the original (trace); **[S]** = read in the code. Addresses are VAs.

The manual and the guide (`docs/reference/manual-rules.md` 9.3 and Appendix H) were only used as hints. The guide's table of tycoon tendencies matches the `.data` (section 3); the divergences are in section 13.

Context: the AI turn runs in `sim_month_end` (day 28 at 23:59, step 7, `world-tick.md` 3.3 and 3.5), after the expiration of lots and before the companies' monthly step. During the turn, two globals hold the current company: `ai_cur_company_ptr` `0x565140` and `ai_cur_company_id` `0x565144` (zeroed at the end of `ai_company_turn`). Several routines used by the AI read these globals instead of receiving the company as an argument.

## 1. Structure of the turn (summary)

```
ai_monthly_turn()                                   ; 0x436d60, if 0x5748fc == 0 and 0x570229 == 0
  build_preview_suspend()
  for each person (C) with +0x122 == 0 (AI):  ai_person_turn(id)          ; 0x4a8800, section 9
  for each company (C) with chairman 0 or AI: ai_company_turn(id)         ; 0x436b30, section 2
  build_preview_resume()

ai_company_turn(id):                                ; 0x436b30
  if +0x16e == 0 (inactive): return (nothing, not even finance)
  +0x166 = 0                                        ; "expansion satisfied" (see 2.1)
  if odd year and +0x422f != year: ai_review_manager()                    ; 0x436880, section 6 (indirect RNG)
  +0x4264 = (engine type of ai_pick_engine(1) == electric)                 ; RNG [80,120] per candidate
  if 0x5706b5 and 0x5706b6 and 0x5706b7 and +0x17e < T:                    ; expansion deadline expired
      r = rng(180, 360)
      +0x17e = T + delay(r)                                                ; 2.2
      if main network empty (+0x1aa < 1):
          ai_plan_first_line(0)                                            ; 0x435c20, section 5.3
          if still empty: zero the globals and RETURN (skips trains, industry and finance)
          +0x154 = 0
      else if ai_extend_network() == 0: +0x17e += 86400 (60 days)          ; 0x435320, section 5.2
      else: +0x154 = 0
  if +0x154 == 0 or +0x154 + 121000 < T: +0x154 = T; ai_manage_trains()   ; 0x4d9210, section 7
  if month >= 8 and (+0x424c == 0 or +0x424c + 241920 < T):
      ai_industry_investment(); +0x424c = T                                       ; 0x436950, section 8
  company_ai_finance(id)                                                   ; 0x45fbf0, section 10
```
`T` = `game_time_minutes` (`0x5704f4`). 86400 min = 60 days; 121000 min = 84 days and 72 h (the code uses `0x1d880`); 241920 = 168 days. [S, D]

Company fields used by the AI (complements `finance.md` 1):

| Offset | Type | Content |
|---|---|---|
| `+0x27` | i32 | number of trains (`train_create` +1, `train_delete` -1) |
| `+0x154` | u32 | minute of the last train management (0 = force on the next turn) |
| `+0x166` | i32 | 1 = the expansion failed or is satisfied this turn (enables buyback and bond payoff in 10) |
| `+0x16a` | i32 | year of the AI's last dividend review |
| `+0x172` | i32 | number of stations of the company |
| `+0x176` | u16 | main station (the first); `+0x17a` = network (`station+0x57`) of that station; `+0x1aa` = number of stations in that network (recomputed in `station_networks_rebuild` `0x46a370`) |
| `+0x17e` | u32 | minute at which the deadline for the next expansion expires |
| `+0x182/+0x186/+0x18a` | i32 | track cells, single, double (`terrain-track.md` 1.3) |
| `+0x422f` | u32 | year of the last manager review |
| `+0x4233..+0x423f` | i32 x4 | box (x0, y0, x1, y1) of the company's network |
| `+0x4243`, `+0x4245` | u16 | year of the last replacement of old engines / of the last train replan |
| `+0x4247` | u8 | has already announced the founding (message LNG 166) |
| `+0x424c` | u32 | minute of the last industry purchase |
| `+0x4264` | u8 | build electrified track (the preferred engine is electric) |

Scenario permissions (bytes `0x5706aa..0x5706c4`, all 1 in the game saves [D]): `b5`, `b6`, `b7` = AI may expand (all three are required together; `b5` also enables buying trains), `b9` = AI may buy industries, `ac` = bankruptcy, `ae` = share buyback, `af` = issue bonds, `b0` = pay off bonds, `b1` = change dividend, `be` = AI people found companies, `c4` (with the person's `+0x555`), `aa` = invest in other companies. The permission names come from their use; the interface labels were not located (Open items).

Scenario AI options (`0x5704ac`, 4 bytes): byte 1 `0x5704ad` = **Track Expansion** (LNG 3401..3403), byte 2 `0x5704ae` = **Dividend Payout / Stock Buyback** (LNG 3404..3406); byte 0 is the industrial set (`cargo.md`).

## 2. `ai_company_turn` (`0x436b30`) in detail [S, D]

### 2.1 Order
Exactly that of the pseudocode in section 1. Observed in the Example save (AI company 5, chaired by person 2, George Hudson): in months without an expired expansion the turn does only `ai_pick_engine` (4 draws), the train management every 84 days and the finance [D].

### 2.2 Delay until the next expansion
```
r = rng_range(180, 360)
no chairman:    delay = r * 2880                                          ; minutes = 2r days (360..720 days)
with chairman:  delay = ftol((300 - expand_rail) * (r*1440) * 0.005)      ; 0x535320
```
`expand_rail` = "Expand Rail" tendency of the chairman's persona (section 3, `+0x17`). With 100 (average), `delay = r` days; with 200, `r/2` days; with 20, `1.4 r` days. Without a chairman, `2r` days.

## 3. Personas (tycoon tendencies) [S, D]

Table `ai_persona_table` `0x551e88`, **41 records of 0x23 bytes** (index 0..40), indexed by the byte `person+0x52f` (i8). Record 0 is the generic player (LNG name 1539 empty, all 100).

| Off | Type | Field (column of the guide's Table 3-1) | Used in |
|---|---|---|---|
| `+0x00..+0x02` | u8 x3 | 0, index, region (0 America, 1 Europe, 2 rest) | persona choice (`0x4a7990`, `0x47ef50`) |
| `+0x03` | i32 | **Starts Company** | `ai_person_turn` (9.1): `200 - x`; also `0x474280` |
| `+0x07` | i32 | **Margin Buying** | `ai_person_trade_stocks` (9.2) |
| `+0x0b` | i32 | **Short Selling** | 9.2 |
| `+0x0f` | i32 | **Investing in Others** | 9.2 and share buyback (10.4) |
| `+0x13` | i32 | **Issue Bonds** | effective cash for expansion (5.2) |
| `+0x17` | i32 | **Expand Rail** | expansion delay (2.2) and budget (5.2) |
| `+0x1b` | i32 | **Industry Investment** | industry purchase (8) |
| `+0x1f`, `+0x21` | u16 | name and biography (LNG) | |

Values (all from the `.data`, they match Appendix H of the manual, including "Jay Cooke", "Lord Strathconda"): 1 Bismarck (20,100,100,120,150,30,175), 2 Bleichroder (50,75,55,150,100,40,175), 3 Brunel (200,25,25,100,175,200,80), 4 Jay Cooke (80,115,100,150,200,100,100), 5 Crocker (200,100,10,200,100,200,135), 6 Donnersmarck (100,115,125,180,105,90,145), 7 Drew (140,180,180,150,85,100,35), 8 Forrest (125,85,75,100,140,175,40), 9 Fisk (170,185,145,165,100,100,160), 10 Fleming (100,100,100,120,200,100,20), 11 Fremont (180,70,70,60,170,135,100), 12 Gould (20,200,200,200,90,55,110), 13 Hansemann (45,200,100,155,100,65,150), 14 Harriman (170,185,190,160,120,180,185), 15 Hill (200,100,100,50,200,200,140), 16 Hincks (100,100,100,100,100,120,75), 17 Holliday (165,40,35,100,125,135,100), 18 Hopkins (100 x7), 19 Huntington (190,70,70,105,155,120,170), 20 Morgan (100,130,100,200,100,100,200), 21 Platner (140,100,100,100,115,165,100), 22 Rhodes (200,100,100,100,100,200,155), 23 Scott (130,100,100,100,145,170,100), 24 Stanford (100,100,40,185,120,100,140), 25 Stephen (100,100,100,100,100,100,50), 26 Strathconda (100,...,20), 27 Train (160,100,100,100,100,100,200), 28 Vanderbilt (100,...,190), 29 Meiji (140,100 x6), 30 Hudson (135,200,200,120,140,70,100), 31 Napoleon III (100,100,100,100,100,145,160), 32 Thomas (100 x7), 33 Durant (100,115,100,100,175,100,165), 34 Nehru (35,100,100,35,100,165,145), 35 Attlee (35,100,100,50,145,100,135), 36 Gentaro (25,30,30,100,100,180,100), 37 Mao (20,20,20,100,140,145,100), 38 Chiang (145,120,115,120,20,55,100), 39 Wheelwright (120,120,80,100,100,115,170), 40 Keith (130,100,100,155,100,120,175).

**There is no AI difficulty-level table in the AI code.** Difficulty enters only through: the Track Expansion and Dividend Payout options (section 1), the scenario permissions, the industrial model (industry purchase only in expert, 8) and the computer revenue modifier (outside the AI, `cargo.md`). The personas are the only variation of behavior per opponent.

## 4. Engine choice (`ai_pick_engine` `0x4d86f0`, fastcall ECX = mode) [V]

All callers use mode 1 (`0x436b95`, `0x436401`, `0x436509`, `0x4a4d52`, `0x4d9125`, `0x4d9643`); mode 0 is never used.
```
best = -1; max_score = -1
for pass in 0, 1, 2:
    if best != -1: continue                              ; later passes only if nothing found
    for e in 0..65 (engine_table 0x53cec0, index order):
        if type(e) == 2 (electric) and pass == 0: skip   ; no RNG
        ok = engine_available(e, ai_cur_company_id)      ; 0x4683a0 (trains.md 2.4)
             or (pass == 2 and first_year(loco) < year <= last_year(loco))   ; ignores June and engine_allowed
        if !ok: skip
        attribute = mode ? vel_max(+0x14) : vel_max * power(+0x18)
        score = ftol(rng_range(80, 120) * 0.01 * attribute)  ; 1 draw PER CANDIDATE
        if score > max_score: max_score = score; best = e   ; strict: a tie stays with the first
returns best < 1 ? 0 : best
```
Engine `-1` (none) becomes 0 (Stephenson Rocket). Test `ai_pick_engine_matches_original`: 1500 cases (dates 1800..2059, random `engine_allowed`, scenario effects that force/forbid), index and RNG state identical [V]. In the Example (Dec 1875..Mar 1876), 4 candidates: 4 draws per call [D].

## 5. Routes and construction

### 5.1 Value of a town (`ai_town_value` `0x4313f0`, thiscall(place, company)) [V with company 0; S]
```
if place.+0x10 != 0 (not a town): 0
v = ftol((f32 +0x12 - f32 +0x3a) * 60000.0f)
if +0x48 >= 8: v *= 2;  else if +0x48 >= 4: v = ftol(v * 1.7)
if company != 0:
    if (company.+0x479 + territory(center tile)*0x1ed) & 3 != 3: 0      ; no track+station permission
    n = stations (of any owner) inside the place's box and with Euclidean distance < 9 from the center
    if any of these n stations is usable by the company (station_usable_by 0x4c01b0): 0
    if n: v = v / (2n + 1)
    v = ftol((place.+0x36 + 500000) * v * 2e-6)                              ; +0x36 = bonus offered (world-tick.md 3.6)
```
`station_usable_by(st, c)` (`0x4c01b0`) = the station belongs to `c` or is in the main network of `c` (`st.+0x57 == c.+0x17a`). The place fields `+0x12`/`+0x3a` (f32) and `+0x48` (u8) do not have names yet (Open items: probably population/demand and size class). Test `ai_town_value_company0_matches_original` (5000 cases) [V].

### 5.2 Network expansion (`ai_extend_network` `0x435320`) [S, D]
```
cash' = ftol(cash)  (account 0)
with chairman: cash' = ftol((issue_bonds + 200) * cash * (1/300))           ; 0x535430
if cash' < 400000: return 0
station limit (+0x172) by Track Expansion (0x5704ad): 0 -> > 15 returns 0; 1 -> > 20; 2 -> > 24; other value: no limit
chosen = []; viable = 0
for pass in 0..9:
    result[p] = 0
    if viable >= 2: continue                                   ; no RNG
    best = 0; town = 0
    for each place i (list order, town_nth) with +0x10 == 0 and not in chosen:
        w = ai_town_value(place, company)
        s = ftol(rng_range(80, 120) * 0.01 * w)                ; 1 draw per eligible place
        if +0x1aa <= 0: skip
        d = min over the stations k = 1..+0x1aa of the main network (0x43bbc0) of int_dist(place.center, station.xy)   ; 0x4f0cd0
        if d > 60: if d > 120: skip;  s >>= 2;  if d > 90: s >>= 2
        score = ftol(30.0 / (max(d, 8) + 13) * s)
        if score > best: best = score; town = place.id; s_best = s
    budget = ftol(7.0 / (+0x172 + 7) * ftol((cash' + 2000000) * best * 4e-7))
    with chairman: budget = ftol((expand_rail + 900) * budget * 0.001)
    Track Expansion 1: budget = ftol(budget * 1.12);  2: ftol(budget * 1.25)
    if town != 0 and budget > 300000:
        result[p] = ai_connect_town(town, 1 (simulation), &cost[p])
        if cost[p]*1.15 + 150000 > cash' or cost[p] > budget: result[p] = 0
        if result[p]: viable++
        score_p[p] = s_best
    chosen[p] = town                                           ; including 0
k = argmax_p (result[p] != 0) of f32(score_p[p] / cost[p])     ; strict, starts at 0
if none: +0x166 = 1; return 0
ai_connect_town(chosen[k], 0 (real), NULL)                     ; the result is not tested
if cash' > 1000000: +0x166 = 1
return 1
```
RNG consumption: the sum, over the passes with fewer than 2 viable, of the number of towns not yet chosen. Confirmed in the Example with the deadline forced (`+0x17e = 0`): 68 eligible towns, 10 passes = 68+67+...+59 = **635 draws**, with the `ai_connect_town` simulation in the 3rd pass [D].

### 5.3 First line (`ai_plan_first_line` `0x435c20`, fastcall(simulation)) [S]
Used when the company's network is empty and, with company 0 and `simulation = 1`, by `ai_can_found_company` (9.1).
```
if version >= 0x2333 and company != 0 and cash < 350000 and attitude (+0x4276) < 0.7: return 0
n = min(places, 128)
for i in 0..n-1 (list order):
    if place.+0x10 == 0 and no station within < 9 of the center (0x431280):
        v[i] = ftol(rng_range(70, 130) * 0.01 * (ai_town_value(place, company) >> 10))   ; 1 draw
    else v[i] = 0
M[i][j] (i < j, v > 0 in both, |dx|+|dy| < 100): d = int_dist; if d > 12: (d < 25: d = d/4 + 15); if d < 75: M = v_i*v_j / (d*d)   ; integers
used[128] = 0; active[20] = ok[20] = 0
repeat:
    count = 0
    for slot in 0..19:
        if !active[slot]:
            if count < 3:
                active[slot] = 1
                (a, b) = argmax M[a][b] with !used[a], !used[b], b > a (strict, first in order)
                if M <= 0: end everything (without building)
                ok[slot] = ai_build_line(a, b, 1, &cost[slot])          ; 5.5, simulation
                if ok: count++; pair[slot] = (a, b)
                if rng_range(1, 10) < 5: used[a] = 1 else used[b] = 1   ; 1 draw per pair tried
            else active[slot] = 0
        else if ok[slot]: count++
    k = argmax (active and ok) of f32(M[pair] / cost)
    if k == -1: exit
    r = ai_build_line(a_k, b_k, simulation, NULL)
    if r: exit
    ok[k] = 0
until count == 0
if simulation == 0 (real company):
    if +0x4247 == 0: +0x4247 = 1; if there is a chairman: (if r) company_name_from_towns(a, b) (0x43e040, RNG); news LNG 166 "%1 has just started the %2."
    else if r: news LNG 240 "%1 has connected %2 to %3."
return r
```
`company_name_from_towns` (`0x43e040`): the larger town (class `+0x2c`*500 + `+0x46`) comes first; `rng_range(0, 100) > 34` -> "%1 & %2" if it fits in 31 characters; otherwise a directional name (LNG 2281..2284 Eastern/Western/Southern/Northern by the position relative to the map center) and, if that still does not fit, `rng_range(0, 100) < 40` -> "%1 Line" (2285) else "%1 Central" (2286). 1 or 2 draws.

### 5.4 Connecting a town to the network (`ai_connect_town` `0x435060`, fastcall(place, simulation, &cost)) [S]
```
(size, size') = ai_station_size(place)                       ; 0x434ef0, below
st = first station within < 9 of the center (of any owner), if any
up to 3 attempts:
    target = tile with the company's own track, inside the network box (+0x4233..+0x423f), that minimizes
             dx² + dy² to the place's center (tiles with a station: d -= d >> 4), outside the ±5 boxes of failed attempts
    no target: return 0
    no st: r = ai_build_town_station(place, target, size, size, simulation, &cost)     ; 0x434a40
    with st: r = ai_connect_station(st.xy, target, simulation, &cost)                  ; 0x434940
    if r: return 1
    exclude box (target ± 5)
return 0
```
`ai_station_size` (`0x434ef0`): size by the place's class `+0x2c`: 0 -> small (0), 1..3 -> medium (1), >= 4 -> large (2); counts industries within 15 (Manhattan) of the center with weight 3 (2 if type `0x12`) per catchment radius `{2,4,8}` (`station_radius` `0x54fd9c`); small becomes medium if `count_medium >= count_small + 4`; medium becomes large if `count_large >= count_medium + 7`.

`ai_connect_station` (`0x434940`): simulation = `track_pathfind` (planning mode, `terrain-track.md` 2) returning the cost; real = `track_lay_route(company, ..., electric = +0x4264, bridge = (max_bridge_type() >= 3) ? 3 : 1)`.

`ai_build_town_station` (`0x434a40`): two orientations (major axis of `|dx|`,`|dy|` to the target, then the other); `ai_find_station_site` (`0x430fd0`, uses `rng_hash_range`, not the game RNG) finds the site; the station footprint is temporarily marked (`tile+2 |= 0x10`) so the path does not cross it; simulation: cost of the path + price of the station building; real: `track_lay_route`, `building_create` of the station, improvements `ai_station_upgrades` (`0x434850`: mail/services according to size and year < 1930) and news LNG 239 "%1 has connected to %2.".

### 5.5 Line between two towns (`ai_build_line` `0x435790`) [S]
Station sites in the two towns facing each other (`ai_station_size`, `ai_find_station_site`); fails if the two sites are less than 8 tiles apart; marks the footprints; simulation: `track_pathfind` + price of the two stations; real: `track_lay_route` (electric `+0x4264`, bridge `max_bridge_type()`), two stations with `building_create` and `ai_station_upgrades`.

**Pathfinding and cost:** the AI has no cost of its own: it uses `track_pathfind` (`0x460850`, A*, cost per tile `track_tile_cost` `0x463520`, `terrain-track.md` 2.2) and pays through `track_lay_route`. The guide's preferences ("avoids mountains") come only from this cost.

## 6. Manager (`ai_review_manager` `0x436880`, `ai_manager_value` `0x436210`) [S]
Once per odd year (in the first turn of the year). Managers: table `0x54fdad`, 40 records of 0x11 bytes (`+0` salary i32, `+4` 4 pairs `(effect u8, pct i8)`); available if `0x573e09[i] in {0, company}` and `0x570638[i] != 0`.
```
best = argmax_i (ai_manager_value(i) - salary_i)    ; strict, starts at -9999999
if there is a current manager g and (best_score - ai_manager_value(g)) * 0.8 < salary_best * 0.4: keep
else if 0x573e09[best] != company: company_set_manager(company, best, 0)
```
`ai_manager_value(i)`: 0 if the company is less than 1 year old; otherwise, for each of the 4 pairs, `p = f32(pct * 0.01)` and a base from the previous year (`cat` = yearly category, `finance.md` 1; `trains` = `max(+0x27, 1)`; `n_t` = trains of type `t`, `0x437980`):

| Effect | Value |
|---|---|
| `0x3d` | `(cat1 + cat0) * p` |
| `0x3e`, `0x3c`, `0x0c`, `0x19`, `0x15`, `0x11` | `cat0`, `cat2`, `cat5`, `cat7`, `cat6`, `cat8` times `p` |
| `0x3f`; `0x50`, `0x59` | `cat1*0.4*p`; `cat1*0.03*p` |
| `0x0f`; `0x29`; `0x2e`; `0x23`; `0x27` | `cat14 * {0.01, 0.08, 0.05, 0.3, 0.03} * p` |
| `0x12`, `0x14` | `cat8 * n_steam / trains * p`, `cat8 * n_elec / trains * p` |
| `0x24`, `0x2b`; `0x31` | `cat14 * n_steam * {0.3, 0.18} / trains * p`; `cat14 * n_elec * 0.05 / trains * p` |
| `0x1f` | `ftol(account6 * (-pct) * 0.004)` |
| `0x08`, `0x09`, `0x0a`, `0x0e` | `X = age < 3 ? 300000 : ftol((account3(year-1) - account3(year-3)) * 1.4)`; `ftol(X*p*{0.3, 0.7, 0.2, 0.1})` |
| `0x1a..0x1d` | `f = age < 5 ? 2.0 : max(trains/15, 1.0)`; `e = ai_pick_engine(1)`; `(frac, match) = (1, 1)` for 0x1a, `(n_t/trains, type(e) == t)` for 0x1b..0x1d (t = steam, diesel, electric); `e2 = ai_pick_engine(1)`; `ftol(price(e2) * (match*0.7 + frac*0.3) * f * p)` |
| others | 0 |

Each term is `ftol`; positive becomes `(v >> 2) + (v >> 1)` (0.75), negative `ftol(v * 1.25)`; sum of the 4. **RNG:** each pair 0x1a..0x1d of each evaluated manager calls `ai_pick_engine` twice. `company_set_manager` (`0x438780`) regenerates (`manager_pick_candidate`, RNG) the candidates `+0x140/+0x144` of any company that pointed to the hired manager.

## 7. Trains (`ai_manage_trains` `0x4d9210`) [S, D]
```
loop:
  for each station (C) usable by the company:
      for c in 0..43: st.+0x3fd[c] = 0; pot = f32((i16 st.+0x61[c] * 1.5 + f32 st.+0xb9[c]) * 0.5); st.+0x34d[c] = pot
      if st belongs to the company: own += pot;  else if st.+0x4b1 > 0: foreign += pot * (0.7 / st.+0x4b1)
  for each train (C) of the company with >= 2 stops (+0x3b):
      sand = oil = water = 100, throttle = 85; if +0xe9 == 0: +0xe9 = 2.0
      w = 1.0 / +0xe9
      for each stop without flag 8: for each cargo car c < 44 of the stop: st.+0x3fd[c] += w; served += w
  if own <= 0: return
  ratio (0x57951c) = max(served / own, 0.5)
  X = min(own * 1.15, own + foreign)
  A = min((X + 2) * 0.2, (+0x186 + 2*+0x18a) / 5)                 ; single cells + 2x double
  target = max(ftol(A * 220 / (min(year, 2100) - 1650) + 0.5), 2, +0x172)
  if 0x5706b5 and +0x27 < target and ai_buy_train(): back to the loop
  if +0x4245 != year:
      first train of the company (C) with year - +0xdf > 6: +0xdf = year; ai_replan_train(train); back to the loop
      if none: +0x4245 = year
  if +0x4243 != year: +0x4243 = year; for each train of the company with year - purchase_year(+0xa9) > 25 and cash >= -100000:
      train_replace_engine(train, ai_pick_engine(1), 0)              ; 0x4d4e90
  ratio = 0
```
`ai_buy_train` (`0x4d90f0`): `a = ai_pick_stop(NULL)`, `b = ai_pick_stop(a)`; if both exist: `train_buy(ai_pick_engine(1), station 0, company)` (`0x4cdf00` -> `train_create`), erases the initial route, `+0x9d = 1`, `+0xa7 = 3` if the two stops are stations more than 80 tiles apart, otherwise 2; stop `b` receives the flag `0x40000000`; inserts the two (`0x4d11f0`). `ai_replan_train` (`0x4d8f40`): the same for an existing train, requiring a path (`track_route_exists` `0x460370`) from the front of the train to the first stop.

### 7.1 Stop choice and composition (`ai_pick_stop` `0x4d87e0`, fastcall(&output, previous, mode)) [S]
```
repeat:
  for each station (C), except the previous, usable by the company (without a previous: only own stations; skips +0x45 != 0):
      d = previous ? int_dist(previous, st) : 0
      if previous and the 1st cargo of the previous is not passengers/mail and d > 40: skip
      score = Σ_c [pot = st.+0x34d[c] > 0 and u = (ratio - st.+0x3fd[c]/pot) * pot > 0]:
              d == 0: u;  c in {0,1}: u * (d + 60) * 0.0125;  else: u / ((d + 20) * 0.025)
      if st does not belong to the company: score *= (mode & 3) == 1 ? 0.4 : 0
      s = rng_range(75, 125) * score * 0.01                    ; 1 draw per eligible station
      if s > best: with previous requires track_route_exists(st, previous) and the path limits (0x566a44/0x566a40); best = s
  if found: exit
  if ratio >= 5.0: return 0
  ratio += 1.0                                                  ; repeats the whole loop (and the draws)
cars = year < 1835 ? 2 : year < 1850 ? 3 : 4
value per cargo (with previous: c in {0,1}: u*(d+20)*0.025, else u/((d+20)*0.025)); the 4 best in descending order
n_0 = cars; for i in 1..: 2 rounds: for j < i with n_i < n_j: if max(v_j/n_j, v_i/(n_i+2)) < max(v_i/(n_i+1), v_j/(n_j+1)): n_i++, n_j--
if n_1 == cars: n_1 = 2;  else if n_0 + n_1 == cars == 4: n_0--
output: station, +2 = number of cars, +4.. = cargos repeated n_k times
```

## 8. Industry purchase (`ai_industry_investment` `0x436950`) [S]
Only with >= 2 stations, expert industrial model (`0x573d78 == 2`), permission `0x5706b9` and cash >= 200000.
```
threshold = no chairman ? 0.16 : (300 - industry_investment) * 0.0008
for each record of list_industries (pattern B):
    requires a purchasable type (0x535c39 + type*0x27 != 0), +0x4b > 107, cash > price (building, +0x14b), +0x97 == 0 (no owner)
    r = f32(i16 +0x36 * 1000 / price)
    if linked to a station (+0x33): r *= (station owner == company) ? 1.1 : 0.7
    if r > threshold: threshold = r; chosen = id
if chosen: building_buy_request(company, id)                  ; 0x43ea30: queues command 0x2d
```
No RNG.

## 9. AI people (`ai_person_turn` `0x4a8800`) [S, D]

### 9.1 Founding a company
Only if the person is active, `0x5706be`, (`0x5706c4` or `+0x555 <= 0`), is not a chairman (`+0x263 == 0`), `T - start_minute > +0x267` and cash > 80000:
```
f = f32(land * (1/30000) + 2.0)            ; land = non-water tiles (0x573e04, territories_recount_land 0x4c8970)
y = min(year - start_year(0x570508), 30)
q = f32(n_companies / ((60 - y) * f * (1/60)) * (200 - starts_company) * 0.01)
s = rng_hash_range(+0x548, 80, 120) * q * 0.01      ; hash, does NOT consume the game RNG
if s > 1.0 and 0x5706aa and 0x573d74: +0x54c = 1 (only invests); +0x267 += 483840 (1 year)
else if ai_can_found_company() == 0: +0x54c = 1; +0x267 += 2419200 (5 years)
else:
    c = ftol(cash); if c > 3e6: c = (c - 3e6)/2 + 3e6;  C = (c/1000)*1000
    extra = min(max(1500000 - C, 0), 9C)
    new = company_create(person, -1, NULL, C + (extra/1000)*1000)     ; 0x4383f0 -> 0x438a10 (RNG)
    +0x54c = 0; event_fire_trigger(5); ai_company_turn(new)           ; immediate full turn
    shares = min(ftol((cash + 8000) / initial_price * 0.001) * 1000, shares of the company); cash -= shares * initial_price
if chairman or +0x54c: ai_person_trade_stocks(person)
```
`ai_can_found_company` (`0x4361c0`) = `ai_plan_first_line(1)` with company 0 (consumes RNG: section 5.3). `company_init` (`0x438a10`) draws the color/logo among the free ones (`rng_range(0, free-1)`) and calls `manager_pick_candidate` 3 times (manager and two candidates).

### 9.2 Stock market (`ai_person_trade_stocks` `0x4a8af0`) [S]
Greedy loop, one lot of 1000 shares per iteration, until the best opportunity is worth < 1.15:
```
m = cash > 100000 ? cash * 1e-5 : 1.0;   L = value of positions / net worth
for each active company:
    fair = +0x427a (x1.1 if it is the person's company); B = is chairman of another company and this is not theirs
    buy (person_can_buy): a = fair / price(+1000); B: a = (a-1)*investing*0.01 + 1
        if cash < price*1000: a = (a-1)*margin*0.005 + 1; if L > 1.25: a = (a-1)/L + 1
        if a > 0.95: a *= m
    sell (person_can_sell): v = price(-1000) / fair; B: v = (v-1)*investing*0.005 + 1
        no position: v = (v-1)*short*0.005 + 1;  else if v > 0.92: v = max(L' , 0.5)*(v - 0.9) + 0.9 with L' = L (<= 1.1) or (L-1.1)*3+1.1
        if !B: v = position < 1001 ? 0 : (v-1)*0.6 + 1
    best of all buys/sells
if best >= 1.15: buys/sells 1000 (forced) and repeats; news LNG 2324 if it involved the player's company
```
No game RNG.

Precision (asm of `0x4a8af0`): `m`, `L`, the fair price and the best score are `f32`; the chains of each score stay in the x87. The constants are `double` (1e5, 1e-5, 1.1, 0.01, 0.005, 1.25, 0.95, 0.92, 3, 0.5, 0.9, 0.6, 1.15) and the price times `1000.0f` for the margin test. Buy: `0x4a6f60(person, idx, 1, 0)` and `0x4a7300(person, idx, 1000, margin = 1, forced = 0)`; sell: `0x4a7190(person, idx, 1, 1, 0)` and `0x4a73d0(person, idx, 1000, 1)`. In the clone (`tick/fincmd.rs`, `ai_trade_stocks`) trading runs after the people phase of the monthly turn and before the companies' one (it does not draw and does not change what the following founding tests read); verified in the `Stocks` scoreboard (10 trades in 60 days) and `Liquidate`.

## 10. AI company finance (`company_ai_finance` `0x45fbf0`) [S]
Completes `finance.md` 9.1 (there, the summary; here the values):
1. **Simulated refinancing:** for `k = 1..bonds`, on a copy of the company: pays off the `k` with the highest rate and issues `k` of 500,000 at 30 years; gain = `Σ interest paid off - Σ new interest - 8000k`; keeps the best `k` with gain > 0. Restores. If `0x5706b0` and `0x5706af`: pays off the `k` with the highest rate (the reissue comes from step 2).
2. **Issue:** if `0x5706af`: while cash < -250000 and the issue (500,000, 30 years) is accepted: issues.
3. **Payoff:** if `0x5706b0` and `+0x166`: while cash > 600000 and there is a bond with rate >= 0.06 (the one with the highest rate): pays off.
4. **Buyback** (only with `+0x166`): `w = 1.0`, or `(investing + 300) * 0.0025` with a chairman; Dividend Payout 1: `w *= 1.6`; 2: no buyback. While `0x5706ae`, cash > `w*800000`, cash > `price * w * 1000 * 1.2` and free float >= 1000: buys back 1000.
5. **Bankruptcy:** if nothing was done in 1..4, `0x5706ac`, cash < -300000, age > 2 years, none of the last 3 years with profit > -20000 and last bankruptcy more than 4 years ago: `company_declare_bankruptcy` and news LNG 182.
6. **Dividend (December):** if `0x5706b1`, month 12, `year > +0x16a` and age >= 2: `+0x16a = year`; `P = (3*profit(year) + 2*profit(year-1) + profit(year-2)) / 6`; free float <= 1000: `D = (max(cash,0)/3 + P/3) / shares`, otherwise `D = P*0.1/shares`; `D < 0.1`: dividend 0; otherwise `ftol((old + D + 0.1) * 0.5 * 10) * 0.1`; ceiling `company_max_dividend` (`finance.md` 6.1).
7. **Dividend policy, every turn:** Dividend Payout 1 -> `+0x30 *= 0.66`; 2 -> `+0x30 = 0`.

## 11. Order of the RNG calls in the AI turn

Site = return address of the call to `rng_range` (`0x4f0660`). All inside `sim_month_end`, step 7, in the order below; repetitions according to the state.

| # | Site (return) | Function | Range | How many |
|---|---|---|---|---|
| P1 | `0x435cf0` | `ai_plan_first_line(1)` via `ai_can_found_company`, per AI person trying to found | `[70,130]` | 1 per eligible place (<= 128) |
| P2 | `0x435f9f` | same | `[1,10]` | 1 per pair tried |
| P3 | `0x438c7d`, `manager_pick_candidate` (`0x438553`...) | `company_init` of the new company | `[0, free-1]`, ... | if it founded |
| P4 | rules (`0x454db0`) | `event_fire_trigger(5)` | variable | if it founded |
| P5 | the whole turn of the new company (C1..C9) | `ai_company_turn(new)` | | if it founded |
| C1 | `0x4d878a` (x2 per pair) | `ai_manager_value` -> `ai_pick_engine` | `[80,120]` | odd year, 1st turn of the year: 2 x candidates per effect pair 0x1a..0x1d of each manager |
| C1' | `manager_pick_candidate` | `company_set_manager` | | if it hired |
| C2 | `0x4d878a` | `ai_pick_engine(1)` at `0x436b95` | `[80,120]` | **always** (active company): 1 per candidate engine |
| C3 | `0x436c0b` | expansion deadline | `[180,360]` | 1 if the deadline expired |
| C4a | `0x435cf0`, `0x435f9f` | `ai_plan_first_line(0)` | as P1/P2 | empty network |
| C4b | `0x435464` | `ai_extend_network` | `[80,120]` | 1 per eligible town not chosen, per pass with < 2 viable |
| C4c | `0x43e0d9`, `0x43e244` | `company_name_from_towns` | `[0,100]` | 1 or 2, first line with a chairman |
| C4d | `0x4259e0`..., `0x40bb40` (`0x40bc34`), `building_construct` | real construction (track, stations) | | according to the tiles (`terrain-track.md`, `world-tick.md` 4) |
| C5 | `0x4d8993` | `ai_pick_stop` (purchase/replan) | `[75,125]` | 1 per eligible station, per iteration of the ratio (up to 5) |
| C6 | `0x4d878a` | `ai_pick_engine(1)` at `0x4d9125` / `0x4d9643` | `[80,120]` | per train bought / per train > 25 years (1x per year) |
| C7 | (none) | `ai_industry_investment`, `company_ai_finance` | | |

`ai_person_turn` consumes the game RNG only through items P1..P5 (the founding test uses `rng_hash_range`); `ai_person_trade_stocks` does not use RNG. **Global order:** first all AI people (P), in list order; then all companies (C), in list order.

## 12. Dynamic confirmation [D]
`trace_save.py` with the AI function list and `rng_range` logged (instrumented copy in the scratchpad that also dumps the permissions and the companies' fields):
- **Example, 120 days** (Dec 10, 1875 -> Apr 8, 1876, seed 1234): 4 monthly turns (Dec, Jan, Feb, Mar). In each: `ai_person_turn(2)` -> `ai_person_trade_stocks(2)` (person 2 is chairman of company 5; no order), `ai_company_turn(2)` (inactive, returns with nothing), `ai_company_turn(5)` -> `ai_pick_engine` (**4 draws** at `0x4d878a`) -> `company_ai_finance(5)`; `ai_manage_trains` only in December (84 days since `+0x154`), without a purchase (trains >= target), without RNG. Company 4 (human chairman) has no turn. The deadline `+0x17e` of company 5 only expires in 1877, so there was no expansion. AI RNG: 16 in the monthly turns + 4 of the yearly `ai_pick_engine(1)`. Permissions `0x5706a8..0x5706c7` all 1; `0x5704ac..af` = 0 (Track Expansion 0: limit of 15 stations; the company has 5).
- **Example, 30 days with `+0x17e = 0` forced:** `ai_pick_engine` (4) -> `rng(180,360)` -> `ai_extend_network` with **635** draws at `0x435464` (68 towns, 10 passes, exclusion confirmed) and one `ai_connect_town` simulation -> `ai_build_town_station` -> `ai_find_station_site` in the 3rd pass; no viable option -> `+0x166 = 1`, `+0x17e = T + delay + 60 days` (delay compatible with Hudson, Expand Rail 70), and the finance starts paying off bonds (cash 1,199,028 -> 706,523).

## 13. Divergences and fidelity notes
- Manual/guide: "100 is the average, 200 the maximum, below 100 rarely used" is an approximation: the tendencies enter linearly (`(300 - x)`, `(x + 200)`, `(200 - x)`, `(x + 900)`, `(x + 300)`, `(x-1)*x*0.005`), with no threshold at 100.
- Guide: "AI expands in flat areas and avoids mountains" — there is no rule of its own: it is the cost of the track A* (`terrain-track.md`).
- Manual: difficulty changes the "computer modifier"; the AI code does not read a difficulty level (only the Track Expansion and Dividend Payout options).
- `0x5704ae == 1` multiplies the dividend by 0.66 **at every monthly turn** (not only in the December review): the dividend decays over the year. It is the code; the clone must reproduce it.
- `ai_extend_network` does not check the result of the real construction and still returns 1.
- `ai_pick_engine` returns 0 (Stephenson Rocket) when there is no engine.

## 14. Port details and verification by snapshots (`crates/rt2-sim/src/ai/`) [V]

Implementation: `rt2_sim::ai` (`monthly_turn`, `company_turn`, `apply_command`), on the raw-records view of the train step (`trainstep::Ts`). Hooked in `tick/year.rs` (`SimState::ai_monthly_turn`). Read in the disassembly, with these details that section 5 did not have:

- **Track globals during the turn.** `build_preview_suspend` (`0x46b150`) sets `track_single` `0x5534b0 = 0` (via **double**), `track_bridge_type` `0x53ce18 = 1` (wood), `track_electric` `0x566fcc = 0`, `0x566a50 = 0`, `0x566a60 = [0x5534c0]` (6000), `0x566a64 = 2000`; `track_lay_route` (`0x4cc060`) overwrites them with its arguments. That is, the AI's cost **simulations** (`track_pathfind` mode 1) charge via double track, without electrification, wooden bridges, as long as no real construction has run in the turn.
- **Construction A\* (`0x460850`, `param_7 = 1`).** Search box = rectangle of the two points widened by `min(int_dist/2 + 3, 8)`, limited to 3 tiles from the border when the two points are more than 6 from the border; cost limit `ftol((sqrt(dx² + dy²) + 5) * 240)` (with `dy²` added as an integer); `0x566a60/64` recomputed with the effect 0xb/9 of the territory of the origin tile. Heading penalty `0x566a08[d]`: `v = ftol(90 - atan(dy/(dx+0.01))*57.3)` (`270 - ...` if `x2 < x1`), `t = (360 + 45d - v) % 360`, doubled to `360 - t` if > 180, `t*2` if > 150, `ftol(t*1.5)` if > 100, `t = t/2 + 20`, `ftol(t*1.41)` on the diagonals. Step cost (`0x463b30`): `heading + 10` (no track or missing edge on own track) or `+30` (someone else's track), plus the same for the next tile, `+15` if it changes direction and, with `0x5746ec != 0` (the AI turn increments this counter), `cost = dh²·cost >> 6` when the corner height difference `|dh| > 8`. Stale queue entries are **discarded** in mode 1 (in mode 0 they are expanded again). Curves only leave nodes with bridge mode and go 0 and pass to the neighbor the **span of the last straight step** (uninitialized stack variable: quirk reproduced). The returned cost is the sum of `track_tile_cost` of the path (`d_in` = entry edge, no exit at the first node and no entry at the last).
- **Stations.** The station building type is `orientation + size*8` (the "8 styles" of `terrain-track.md` 3.1 are the 8 orientations); `ai_find_station_site` tests each tile within 4 (Manhattan) of the center and returns the orientation `(dir±2)&7` accepted by `0x408630`; the scoring uses `rng_hash_range(game_time_minutes, 0, 7)` (constant in the turn). In the simulation the station costs the **raw** price of the type (`0x5457ef + type*0x154`, without effect 8) and also marks the tile in front of the station.
- `ai_pick_stop` is called by `ai_replan_train` with mode = low byte of the train id (`+0x3d`): trains with `id & 3 == 1` accept other companies' stations with weight 0.4. The sum of potential per station stays in the x87 register (double precision) and is only rounded to f32 at the end; the threshold `0.2` of 7 is f32 (`0.2000000029...`) and the quantity `(single + 2·double)/5` is integer division.
- `ai_industry_investment`: threshold with a chairman `(300 - x) * 0.0007999999821186066` (f32 constant stored as double).
- `ai_town_value` with a company: the stations near the town are counted with floating-point distance `< 9.0` and tested from last to first.

**Snapshots** (`crates/rt2-sim/tests/ai_snapshots.rs`, files in `$RT2_FIDELITY_DIR/snaps_ai/`, generated with `snap_gdb.py` stopping at `ai_company_turn(5)` of the Example, seed 1234; save + RNG before/after, field-by-field comparison):

| Case | What it exercises | Result |
|---|---|---|
| `dec_c5` (Dec 1875) | `ai_pick_engine` (4 draws), `ai_manage_trains` without a purchase (potentials, ratio), `company_ai_finance` with the December dividend review (1.0 -> 1.2) | **identical** (save and RNG) |
| `jan_c5` (Jan 1876) | turn without train management or dividend | **identical** |
| `dl0_c5` (Dec 1875, `+0x17e = 0`) | expired deadline: `rng(180,360)`, `ai_extend_network` with 635 draws, `ai_town_value` with a company, simulated `ai_connect_town` -> `ai_build_town_station` -> `ai_find_station_site` -> construction A\* with cost; no viable option -> `+0x166 = 1` and deadline + 60 days | **identical** |
| `dl0_rich_c5` (same with cash + 5,000,000) | two viable options (28 A\* searches), real construction in `ai_connect_town(13)`: `track_lay_route`, `station_build` (`0x409a30`, 4 draws at `0x40bc34`), `ai_station_upgrades`, 19 `track_route_exists` of `station_networks_rebuild`, then `ai_buy_train` with 2 `ai_pick_stop` (11 draws) without a purchase | **identical** (construction through the primitives of `crates/rt2-sim/src/build/`, terrain-track.md 10) |

The real construction uses the primitives shared with the player commands (`crate::build`: `track_lay_route`, `building_create` of the station at the position of `0x4085e0`/`0x408450`/`0x408470`, `ai_station_upgrades`, `station_networks_rebuild`; trigger 4 becomes `AiCommand::FireTrigger`). Not ported (each is a counted `todo_hook`): the news (LNG 239/240/166, interface only), the wiring of `train_buy`/stops in `ai_buy_train`/`ai_replan_train` (the primitives exist in `build::train`), `ai_review_manager`/`ai_manager_value` (odd years), `company_create` and `company_name_from_towns`, `ai_person_trade_stocks`. The industry purchase (command 0x2d) is executed right after the turn (the original executes it in the command step of the next frame).

## Open items
- Interface names of the permissions `0x5706aa..0x5706c4` (section 1); role of the person's `+0x555` and of `0x5706c4`.
- Place fields `+0x12`, `+0x3a` (f32) and `+0x48` (u8) used in 5.1; station fields `+0x61`, `+0xb9`, `+0x34d`, `+0x3fd`, `+0x4b1` (supply/demand and service) and train fields `+0xe9`, `+0xdf`, `+0xa7`, `+0x9d`.
- (Resolved) `0x566a44` = tiles of the path found by `track_route_exists` with `0x566a5c = company`, `0x566a40` = those that are not that company's track (section 7.1).
- `ai_find_station_site` (`0x430fd0`) resolved (section 14); `ai_station_upgrades` (`0x434850`), `train_replace_engine` (`0x4d4e90`), `building_buy_request` (`0x43ea30`) and `company_create` (`0x4383f0`/`0x438a10`) only described in broad strokes.
- RNG numbers of the real construction (C4d): 4 draws observed at `0x40bc34` (inside `station_build` `0x409a30`) in the `dl0_rich_c5` case (section 14); the track itself did not draw. The construction still needs to be ported.
- `0x48cc00` (3 draws) appears in the call tree only through interface routines; it is not called by the AI directly.
- The `ai_town_value` test covers only company 0 (without station and territory lists).
