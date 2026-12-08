# World update order (world tick)

> English translation of [`world-tick.md`](world-tick.md). The Portuguese original is the reference; if the two disagree, it wins.

Source: `RT2_PLAT.EXE` (sha256 `510b9e44...`), read in the exported C (`re/db/decomp`) and in the disassembly; confirmed with the original running under Wine (`advance_save.py` + counting breakpoints, section 7). Addresses are VAs. Proof status: **[D]** = order observed in the original (dynamic trace); **[S]** = read in the code. The manual does not describe the update order. Calendar basis, speed and main loop: `time.md`. RNG: `rng.md`.

Goal: give `rt2-sim` the exact sequence of simulation calls so that a game (seed + save) follows the same path as the original (fidelity levels 2/3, `docs/PLAN.md` section 11). **The call order of the game's RNG is state**: any swap of order between entities misaligns the sequence forever.

## 1. Iteration over the entity lists

All simulation lists are pools with a linked list (`docs/formats/map-gam.md` 5.3). In-memory pool header: `+0x08` record size, `+0x14` count, `+0x24` u16 head, `+0x26` u16 tail, `+0x28` record base, `+0x2c` `u16 next[]`, `+0x30` `u16 prev[]`, `+0x34` free bitmap.

| Function | Address | Use |
|---|---|---|
| `list_record(list, id)` | `0x4f18b0` | `base + id * size`; id 0 -> null |
| `pool_nth_id_list_order(list, n)` | `0x4f18d0` | id of the n-th in list order (walks by `next` from the head, or by `prev` from the tail if `n > count/2`) |
| `pool_nth_list_order(list, n)` | `0x4f19e0` | the same, returning the record |
| `pool_next_id(list, id)` | `0x4f1960` | `next[id]` |
| `<pool>_nth(n)` | `0x466910..0x4669e0` | per-pool wrappers of `0x4f19e0` (`town_nth` `0x466910`, `territory_nth` `0x466920`, `train_nth` `0x466980`, `rule_nth` `0x466990`, `industry_nth` `0x4669a0`, `station_nth` `0x4669b0`, `person_nth` `0x4669c0`, `company_nth` `0x4669d0`) |

Three patterns appear in the simulation steps, **all in linked-list order** (not slot order), except where stated:

- **A (`next` before the call):** `id = nth_id(list, 0); while id: nxt = next(id); f(id); id = nxt`. Safe against removal of the current item. Used in the linear path of `sim_advance` (animations and trains).
- **B (`next` after the call):** `e = nth(list, 0)` and then `e = record(next(e.+0 u16 own slot))`, `n` times with `n = count` re-read on every iteration. Used in `sim_week_end`.
- **C (`nth(i)` on every iteration):** `for i in 0..count-1: f(nth(list, i))`. Quadratic, same order. Used in `sim_month_end` and `sim_year_end`.
- **Exception, descending slot order:** the expiration of lots (`list_lots` `0x574c7c`, monthly) and the rotation of the track piece wear (`track_piece_pool` `0x574c84`, yearly) walk the slots from `+0x10 - 1` down to 0 by the bitmap.

The linked-list order is the insertion order (allocation links at the end, `0x4f1690`) with the removals; it is stored in the `.GAM` (`next`/`prev` arrays), so the clone must **read and keep** the `next/prev` lists from the save, not iterate by slot.

## 2. `sim_advance(dt)` (`0x4a5cb0`) [S, D]

Full pseudocode (local game, 1 player; network branches are marked):

```
sim_advance(dt):                                         ; fastcall ECX = minutes
  if sim_busy (0x57922c): return
  (network) dt = min(dt, horizon - T)
  ; 1. scheduled commands (cmd_queue 0x574c8c); in a local game cmd_queue_next_time == T,
  ;    so all pending commands run here, before any advance
  repeat: p = cmd_queue_next_time() (0x4af2d0); p == 0 -> exit
          p > T: (network) if dt <= p-T exit; dt -= p-T; sim_advance(p-T)
          else: cmd_queue_run() (0x4af3d0)
  if dt == 0: return
  new_t = date(T + dt)
  if new_t.date > date:                                  ; crosses 23:59 -> 00:00
      r = 1439 - (hour*60 + min)                         ; minutes until 23:59
      sim_advance(r)                                     ; linear path up to 23:59 (recursive)
      end_of_day()                                       ; 23:59
      dt -= r + 1
      while date != new_t.date:                          ; whole days
          sim_advance(1439); end_of_day(); dt -= 1440
  ; 2. linear path with the remaining dt (may be 0, see 2.2)
  date/time = date(T + dt);  T += dt
  for each id in pool_78 (0x574c78), pattern A: anim_object_step(id)       ; 0x4283e0
  if players == 1:
      nop (0x4cdd30)
      for each train in list_trains (0x574c64), pattern A: train_step(train, dt, 1)   ; 0x4d0ce0
      nop (0x4cdd30)

end_of_day():                                            ; inline at 0x4a5e6a.. and 0x4a6010..
  net_time_sync() (0x49e0b0)                             ; local: no effect
  (network) rng_seed(ftol(f64(T + game_seed) + person0.+0x12a))
  if day % 7 == 0:
      sim_week_end()                                     ; 0x4a5270
      if day == 28: sim_month_end(); (it advances the date and T)   ; 0x4a5320
      else: date = date(T+1); T += 1
  else: date = date(T+1); T += 1
  (network) 0x46b150; trains_advance(1440) (0x4a58f0); 0x46b290
```

### 2.1 What runs in each linear step
1. **Map animations** (`pool_78`, 0x23-byte records, `anim_object_step` `0x4283e0`) [S]: only records with state `+0 in {1,2}`. `t = max(0, (T - +0x0f) * (1/2160))` (`0x5352f8` = 4.6296e-4); `frame = ftol(t * +0x1f)`; if `frame >= number of frames` of the sequence `+2` (table `0x567a1c`), the object is deleted (`0x466d20`: clears the mark on tile `(+3,+5)` and frees the slot); otherwise `+1 = frame`, `+7 = ftol(+0x0b + t*+0x13)`, `+8 = ftol(+0x0c + t*+0x17)`, `+9 (u16) = ftol(+0x0d + t*+0x1b)` (linear position interpolation). Deterministic, no RNG. Example: 3291 calls in 39 steps in the Example save (about 84 objects).
2. **Trains** (local game): `train_step(train, dt, 1)` for each train, in list order (`trains.md` 4.5). Loading and unloading are **not** a separate step: they happen inside `train_step`, when the train arrives at the station (`0x4d2c10`, `cargo.md` 6; revenue `0x4bf760`). Breakdowns and accidents too (`train_breakdown_check` `0x4cf390`, `trains.md` 5.1).
3. **There is no** cargo production, station demand or AI decision in the linear step: production and demand are weekly (section 3.2), AI is monthly (3.3).

### 2.2 Consequences for the clone
- **One minute per day without movement:** the `+1` minute from 23:59 to 00:00 is applied outside the linear path; trains do not move in that minute. In 7 days, the clock advances 10,080 min and the sum of the `dt` passed to `train_step` is 10,073.
- **Number of linear steps:** each `sim_advance(dt)` call with `dt < 1440` makes 1 linear step, or 2 if it crosses midnight (one up to 23:59 and the rest). With the oracle's fixed step (320 min) and starting at 19:03: 7 days = 32 external calls + 7 recursive = **39 steps** [D] (`train_step` = 39 x 9 trains = 351 in the Example save [D]).
- **Linear step with `dt = 0`:** if `dt` ends exactly at 00:00 (`dt == r + 1`), the linear path runs with `dt = 0` (there is no new test for zero): animations and `train_step(train, 0, 1)` are called. The effect in `train_step` (division by `dt`) was not verified (Open items).
- **Player commands** run at the start of each `sim_advance` (and of each recursion), before the advance; in a local game all at once.

## 3. Periodic hooks

### 3.1 Per day (23:59)
Local game: nothing besides the date change (the RNG is **not** re-seeded). In network play: `net_time_sync`, RNG re-seeding and `trains_advance(1440)` (`time.md` 7.2).

### 3.2 Week: `sim_week_end` (`0x4a5270`), days 7, 14, 21, 28 at 23:59 [S, D]
1. For each record of `list_industries` (`0x574c74`, pattern B) with type `+7 != 0`: `industry_recount_piles(e, 0)` (`0x40a610`) and `industry_production_tick(e, 0)` (`0x40aa20`) — periodic production, `cargo.md` 7.3.
2. For each station (`list_stations` `0x574c60`, pattern B): `station_recompute_supply_demand(e)` (`0x4bebf0`, `cargo.md` 8).
No RNG.

### 3.3 Month: `sim_month_end` (`0x4a5320`), day 28 at 23:59, after the weekly step [S, D]
In order (month and year still those of the month that is ending):

| # | Call | What | Spec |
|---|---|---|---|
| 1 | if `0x5794f0`: clear it and `station_networks_rebuild` `0x46a370` | regroups stations into connected networks (`0x460370`), recomputes counts per network and fires trigger 4 | **not specified** |
| 2 | `event_fire_trigger(4)` if `net_min_peer_version() > 0x232c` (local: always) | scenario rules with periodic checking | `time.md` 7.4; rules: **not specified** |
| 3 | `event_fire_trigger(3)` | "end of month" rules | same |
| 4 | if month in {2, 8}: `economy_state_step` `0x46a010` | half-yearly step of the economic state; RNG `[-5,5]` and `[0,10]` (2 calls) [D] | `cargo.md` 9 |
| 5 | if month <= 10: `rng_range(0, 10000)` (`0x4a53bf`), and if `< ((50 - |year-1860|) * (54300/L)) / 70`: `town_bonus_offer` `0x431660` | town bonus offer (section 3.6) | here |
| 6 | if `0x570227 == 0`: expiration of lots (descending slots) | `cargo.md` 7.6 | `cargo.md` |
| 7 | `ai_monthly_turn` `0x436d60` | AI turn (section 3.5) | **not specified** |
| 8 | for each company (C): `company_month_step` `0x4399d0` | interest, quarterly dividends, salaries, share price | `finance.md` 5 |
| 9 | for each person (C): `person_month_step` `0x4a7590` | `cash += ftol((prime(0) - 0.04) * cash / 12)` (`0x535530` = 0.04, `0x535540` = 1/12; `prime` = `0x46bac0`) | here; prime in `finance.md` 4.1 |
| 10 | for each train (C): `train_monthly_costs` `0x4d4390` | maintenance, fuel | `trains.md` 6.2 |
| 11 | for each station (C): 44 counters `+0x271` `*= 0.94`; `station_recompute_supply_demand` | decay of deliveries | `cargo.md` 8 |
| 12 | `margin_check_all` `0x46bb10` | players' margin calls (repeats until it stabilizes) | `finance.md` 7.3 |
| 13 | report: `report_due_flag = 1` according to the option (`time.md` 7.4 item 7) | | `time.md` |
| 14 | month 12: `sim_year_end()` and then **`event_fire_trigger(2)`**; otherwise date + 1 min, `T += 1`, `event_fire_trigger(2)` | | |

Correction to `time.md` 7.4 item 8: in December trigger 2 (start of month) **also** fires, after `sim_year_end` (`0x4a560c..0x4a5611`), already at Jan 1 00:00 [D].

### 3.4 Year: `sim_year_end` (`0x4a4d00`), Dec 28 23:59, inside the monthly step [S, D]

| # | Call | What | Spec |
|---|---|---|---|
| 1 | for i < `company_set_count` (`0x46a7e0` = `[0x570729]`): `company_metric(company_set_at(i), 11)` (`0x43ad60`; `company_set_at` `0x46a7f0(i)` = `list_record(companies, u16 0x57072d[i])`) | average `m` of metric 11 (`+0x19a/+0x196`), sum with `ftol` accumulated | `finance.md` 3 |
| 2 | `e = ai_pick_engine(1)` (`0x4d86f0`, **RNG** `[80,120]` per candidate engine) | `0x573e08 = clamp(ftol((engine[e].vel_max * 0.5 + m) * 0.5), 4, 200)` (`engine_table+0x14`; `0x535128` = 0.5) | here |
| 3 | for each industry (C): `industry_year_step` `0x40b450` | deliveries/production ratio (`+0x63`/`+0x67`), profitability per type; no RNG | **not specified** |
| 4 | for each company (C): `company_annual_review` `0x43c760` | board evaluation, bonus, dismissal, liquidation; **RNG** (section 4) | `finance.md` 8.1 (summary) |
| 5 | for each person (C): `person_year_nop` `0x4a7870` | empty (`ret`) | here |
| 6 | `event_fire_trigger(1)` | "end of year" rules | |
| 7 | `history_snapshot(&0x570a82)` `0x4e9770` | rebuilds from scratch the player's yearly record and the company and person rankings (3.4.1) | 3.4.1 [V] |
| 8 | `0x5705d1 = f32(pow(1 + f32[0x57022b], year - [0x570508] + 1) * i32[0x570223] * 0.01)` | yearly compound target (role uncertain; `0x570508` = start year) | Open items |
| 9 | for each company (C): `company_year_end` `0x43d800` | yearly archive, overhead, bonds, stock split | `finance.md` 8 |
| 10 | for each person (C): `person_year_step` `0x4a7880` | shifts the net worth archive (`+0x133` -> `+0x143`, 0x90 B) and records cash and share value (`0x43b410`) | here |
| 11 | for each train (C): `train_year_step` `0x4d4620` | shifts yearly statistics (`+0xfd..+0x11d`) and zeroes the year | here |
| 12 | for each territory (C): `territory_year_step` `0x4c8520` | `+0x52 (u16) = 0` | here |
| 13 | if `0x570237 == 0`: `town_year_step(0)` `0x430a40` | growth of towns and buildings; **heavy RNG** (section 4) | **not specified** |
| 14 | `sim_week_end()` | second weekly step in the same minute | 3.2 |
| 15 | for each industry (C): `industry_year_reset` `0x40b7c0` | if active: zeroes `+0x34`, `+0x63`, `+0x67`, recount of piles, `0x4beae0` on the linked station (`+8`) | `0x4beae0(station)` zeroes 8 bytes `+0x59..+0x60` (the year's revenues as origin `+0x59` and destination `+0x5d`, `cargo.md` 7) and the three `u16` `+0x4b5`, `+0x4b7`, `+0x4b9` (`finance.md` 13.4) [V in the Example: `stations` identical over 30 days]; the rest **not specified** |
| 16 | track pieces (descending slots): `+0x1f = +0x1b; +0x1b = 0` | wear from the previous year | `terrain-track.md` |
| 17 | date -> Jan 1 00:00, `T += 1`; zeroes `0x573d05/09/0d`; if `0x573e02 < 0x573d9e` (i32): `0x573e02 = ftol(0x573e02 + max((0x573d9e - 0x573e02) * 0.05, 1.0))` (`0x4a50f2`, trains.md 6.4) | | `time.md` 7.5 |
| 18 | `industry_rebuild_inputs(i)` `0x471880`, i = 0..52 | industry types | `cargo.md` |
| 19 | historical messages (1877, 1879, 1900, 1910, 1960) | LNG 2630, 2851, 419, 417, 420 | `time.md` 7.5 |
| 20 | `event_fire_trigger(0)` | "start of year" rules | |
| — | (back in `sim_month_end`) `event_fire_trigger(2)` | | |

### 3.4.1 `history_snapshot` (`0x4e9770`) [V in the Example, 30 days]

Runs at item 7 of `sim_year_end`, **after** the annual reviews and **before** `company_year_end`, `person_year_step` and the shifting of the archives: it reads the categories of the current year (`+0x4286`), the companies' archives (`+0x42ee`, `+0x49b6`) and the people's (`+0x133`) not yet shifted. It has no RNG. It writes into the global state, at `0x570a82` (state offset `0x59a`, 0x3283 bytes up to `0x57381c`, right before the yearly counters `0x573d05`), a **whole new** record (zeroes `0xca0` dwords + 3 bytes, then fills). Consumed by: the history/briefing window (`0x444e10`, not analyzed).

Fields (offsets in the record; `co` = local company, `p` = local person; f64 unaligned):

| Off | Type | Content |
|---|---|---|
| `+0x00` | u32 | 1 (valid record) |
| `+0x04` | u32 | year (`game_date & 0xffff`) |
| `+0x08` | u32 | `min(9, year - [0x570508] + 1)`: years of history |
| `+0x0c` | u32 | `[0x574414]`, id of the local company (0 = none) |
| `+0x10` / `+0x18` | f64 | `co` year total of categories 0..4 (`0x43a660(14)`, revenue) / of the 13 categories (`0x43a660(13)`, result) |
| `+0x20` | u32 | `0x43c730(co)`: step 0..12 = `clamp((+0x46a + 0x3a) / 9, 0, 12)` (signed integer division) |
| `+0x24` | f64 | `(double) co+0x134` (chairman's salary, metric 13) |
| `+0x2c` | f64 | `(double) co+0x474` (last bonus paid) |
| `+0x34` | u32 | 4 (constant) |
| `+0x38` | u8 | `[0x570717]` (economic state) |
| `+0x39` | f64 | metric 9 = `(double) co+0x196` |
| `+0x41` | f64 | `ftol(0x43a660(1) + 0x43a660(0)) / max(metric 9, 1.0)` (categories 0 and 1 of the year; `0x5350c8` = 1.0) |
| `+0x49` | i16 | metric 11 = `co+0x19a / max(co+0x196, 1)` (integer) |
| `+0x4b` | f64 | if `co+0x148 == year`: `co+0x134 - 10000`; otherwise `co+0x134 - archive[1][13]` (`0x43a160(co, year-1, 13)` = `co+0x49b6 + (13 + 14)*8`, metric 13 of one year ago) |
| `+0x53`, `+0x54` | u8 | `0xff`; in an **odd** year, `co+0x140` and `co+0x144` (low bytes of the two manager candidates) |
| `+0x55` | u8 | `0x4a80c0(p, co)`: 1 if the local person has **all** the shares (`co+0x2c == p+0x1d3[index of the company in the set]`) |
| `+0x56` | char[~4 KB] | text of the trigger 7 rules (`rule_collect_status` `0x458210`; empty without 7 rules) |
| `+0x105b` | u32 | number of companies in the set (`0x46a7e0`) |
| `+0x105f` | u32[2][0x24] | ids of the sorted companies: row 0 by `ftol(0x43a660(14))` descending, row 1 by `ftol(0x43a660(13))` |
| `+0x117f` | f64[2][0x24][10] | for each position and each of the last 10 years (`year - j`): if `year - j < co+0x148` the marker `12343.0` (`0x40c81b8000000000`); otherwise the total of category 14 (row 0) or 13 (row 1) of that year (`0x43a7d0`: current year = live, previous = `co+0x42ee + (year - y - 1)*0x68`) |
| `+0x27ff` | u32 | number of people in the player set (`0x46a890` = `[0x570775]`) |
| `+0x2803` | u32[32] | ids of the people by net worth descending (`ftol(0x4a7620)` = cash + shares * share price) |
| `+0x2883` | f64[n][10] | net worth (cash + share value, `0x4a7760(p, year - j, 2)`) per person and year: the current year is live; the previous ones come from the archive `p+0x123 + (year - y)*16` (cash, shares); `j = 9` reads `+0x1b3`, still inside the 9-entry archive |

Sorting (both): repeated selection of the largest among those not yet used, in set order; the first candidate is always accepted, the following ones only if **strictly** larger (a tie stays with the first in the set). The company rows use the spacing `0x24` even with few companies; the rest stays zero.

Pseudocode:
```
rec = zeros(0x3283)
rec.u32[0]=1; rec.year=year; rec.n=min(9, year-start+1); rec.company=[0x574414]
rec.b53=rec.b54=0xff
if [0x574414] != 0:                       ; fields of co, table above
rec.b38 = econ_state; rec.u32[0x34]=4
for k in 0..2: for rank in 0..n: sort (14 or 13); write id; for j in 0..10: history
people: same, key ftol(net worth); history by 0x4a7760
rule_collect_status(rec+0x56)              ; text only, no effects
```
The clone: `rt2_sim::tick::history` (`crates/rt2-sim/src/tick/history.rs`), hooked to item 7. Verified: the Example over 30 days (the turn from 1875 to 1876) no longer has differences in `state` (from 1099 fields to 0).

Assumptions outside the save: `[0x574414]` and `[0x566ca4]` (the interface's company and person) are not in the file; the clone uses the first human person (`+0x122`) and the company in which that person is chairman (`+0x263`), which gives `4` in the Example (same as the original). Without a human person the record has no company part. Text of rules 7: the original copies the empty string `0x5667f0` and runs the trigger 7 rules in collection mode (`0x455f30` with the buffer `[0x5665e0]`: each text is appended, preceded by LNG 2 `"\n\n"` when the buffer already has more than 2 characters, before the end-of-game test; the scan stops if the end-of-game state changes); the clone does the same with `event_fire_trigger(7)` and the buffer `SimState::status_buf` (Lenin.MP2 and #E01, `docs/fidelity-status.md`, "Long term").

### 3.5 AI monthly turn (`ai_monthly_turn` `0x436d60`) [S, D]
If `0x5748fc == 0` and `0x570229 == 0`:
```
build_preview_suspend()  (0x46b150)
for each person (C) with +0x122 == 0 (AI):        ai_person_turn(person.+0)   ; 0x4a8800
for each company (C) whose chairman +0x23 is 0 or is AI:  ai_company_turn(company.+0)  ; 0x436b30
build_preview_resume()    (0x46b290)
```
The `clock_ms` only measure time (profiling). `build_preview_suspend`/`resume` only remove and restore the preview of the interface's construction tool (section 9, item 9). `ai_company_turn` calls `company_ai_finance` (`0x45fbf0`, `finance.md` 9.1), builds/buys trains (`ai_pick_engine`), railroads and industries, with RNG.

### 3.6 Town bonus offer (`town_bonus_offer` `0x431660`) [S]
Up to 500 attempts: `i = rng_range(0, n_places - 1)`; place `town_nth(i)` is eligible if `+0x10 == 0` and `+0x36 < 1` and no station is closer than `[0x53539c]` (Euclidean distance `0x4f0ca0`) inside the place's box `(+8,+0xa)-(+0xc,+0xe)`. At the first eligible one: `+0x36 = bonus_table[+0x2c]` (`0x53a4b0`, i32 per size class) and message LNG 226 ("%1 has offered a bonus of %2 to the first railroad to connect it to another city!"). Each attempt consumes 1 RNG.

### 3.7 Event triggers (`event_fire_trigger` `0x457fe0`)
Walks the scenario rules (`rule_pool` `0x574c9c`) and evaluates those with the same trigger (`0x455f30` -> `0x454270` -> `0x454ae0`; `0x454ae0` has an `rng_range` at `0x454db0` for random conditions). Codes and callers (the names 0..3 come from the position; 4..6 are guesses from the context):

| Code | Where it fires |
|---|---|
| 0 | end of `sim_year_end` (Jan 1 00:00) |
| 1 | middle of `sim_year_end` |
| 2 | end of `sim_month_end` (1st of the month, 00:00) |
| 3 | start of `sim_month_end` |
| 4 | start of `sim_month_end` and end of `station_networks_rebuild` (`0x46a7d0`): periodic check |
| 5 | AI turn (`0x4a8a55`) and player command `0x4bdcd0` (after changing the person's cash): financial action |
| 6 | game load/start (`0x479d33`, `0x47abcf`, `0x48c689`) |

## 4. Game RNG calls (`rng_range` `0x4f0660`) in a normal tick

Order within a tick (local game), with the call site (return address) and the range. `[0,1000000]` consumes **two** outputs (range > 0x7fff, `rng.md` 2.2). **M** = world/events, **IA** = company/person decision, **T** = trains.

| Order | Site (return) | Function | Range | Type | When |
|---|---|---|---|---|---|
| linear step, per train | `0x4cf45d` (and the other draws of `0x4cf390`) | `train_breakdown_check` | `[0,1000000]`, then `[0,100]` if it breaks down; theft | T | after the advance, if the train passed 10 cells |
| linear step, per train | `0x425a9a` | `tile_reroll_variant` `0x4259e0` (via `0x4cb090`/`train_enter_tile`) | `[0, n-1]` | M | only when the train clears overlays from a tile |
| linear step, per train | `0x4ce4c0`, `0x4ce730` | breakdown/accident | `[60,120]`, `[30,45]` | T | consequence |
| month, 2 | `0x454db0` | `0x454ae0` | variable | M | rule with a random condition |
| month, 4 (months 2 and 8) | `0x46a0a7`, `0x46a0fc` | `economy_state_step` | `[-5,5]`, `[0,10]` | M | always 2 calls [D] |
| month, 5 (months 1..10) | `0x4a53c4` | `sim_month_end` | `[0,10000]` | M | always 1 call [D] |
| month, 5 | `0x43168d` | `town_bonus_offer` | `[0, n_places-1]` | M | 1 to 500 |
| month, 7 | several (`0x436c06`, `0x435c20`, `0x435320`, `0x4d878a`, `0x48cc00`...) | `ai_company_turn` and children | variable | IA | depends on the state; 4 `ai_pick_engine` [80,120] calls observed |
| year, 2 | `0x4d878a` | `ai_pick_engine(1)` | `[80,120]` per candidate engine | M (uses the AI routine) | always |
| year, 4 | `0x43cc56`, `0x43cef7`, `0x43cf59` (x32) | `company_annual_review` | `[20,110]`, `[-200,200]` x33 | IA | per company, conditional |
| year, 4 | `0x438553`, `0x438593`, `0x4385cf`, `0x4386dc` (loop) | `manager_pick_candidate` `0x438450` (from `0x43d235`/`0x43d244`) | `[25,180]`, `[1000,12000]`, `[0,39]`... | IA | generates candidates (people) |
| year, 13 | `0x430878`, `0x430916`, `0x43097e` | `town_update` `0x430540` | `[0,1000000]` | M | per place |
| year, 13 | `0x430330` | `0x4302c0` | `[88,112]` | M | |
| year, 13 | `0x42fd71..0x42fddc` (6 sites) | `0x42fcb0` | `[0,1..3]` | M | placement of buildings |
| year, 13 | `0x40ba37`, `0x40bc34` | `0x40ba00`, `0x40bb40` (via `building_construct`) | `[1,24]`, `[0,100]` | M | new construction |

Observed in the original (Example save, seed 1234, 30 days from Dec 10, 1875 to Jan 1, 1876 + 7 days): **467 calls** of first-level `rng_range` (715 counting the 248 internal ones of the 124 `[0,1000000]` ranges): 4 in the trains, 4 in the December AI turn, 4 in the yearly `ai_pick_engine`, 68 in the board evaluation (2 of 5 companies), 62 in `0x438450`, 120 in `town_update`, 3 in `0x4302c0`, 192 in `0x42fcb0` and 10 in constructions. In the Tutorial (no trains or stations), 30 days from Feb 4, 1870: **3 calls** (2 from `economy_state_step` and 1 from the bonus draw), equal to the finding in `dynamic-analysis.md` 5.3.

The CRT's `rand()` (C generator) is called ~90 times per day in the Example (train sounds, `trains.md` 5.4); it does not affect the simulation, but it shows that the clone must not share state between the two generators.

## 5. A pass from Dec 28 to Jan 1 observed [D]
Example save, `sim_advance` in steps of 320 min (seq. = order in the trace):
```
28/12 23:59  sim_week_end (industries 391, stations 11)
             sim_month_end
               event_fire_trigger(4), event_fire_trigger(3)   (3 evaluations 0x454ae0)
               ai_monthly_turn: build_preview_suspend, ai_person_turn(2), ai_company_turn(2), ai_company_turn(5)
                                -> ai_pick_engine (4 RNG), company_ai_finance(5), build_preview_resume
               company_month_step x5, person_month_step x4, train_monthly_costs x9, (stations x11), margin_check_all
               sim_year_end
                 ai_pick_engine(1) (4 RNG); industry_year_step x401; company_annual_review x5 (RNG in the last 2)
                 event_fire_trigger(1) (15 evaluations 0x454ae0); history_snapshot
                 company_year_end x5; person_year_step x4; train_year_step x9; territory_year_step x3
                 town_year_step: build_preview_suspend, 103 x town_update (RNG), build_preview_resume
                 sim_week_end; industry_year_reset x403; industry_rebuild_inputs x53
  1/1  00:00     event_fire_trigger(0)
               event_fire_trigger(2)
```
Matches the static reading of sections 3.3 and 3.4 item by item.

## 6. Counts per function (7 days)
`games/Tutorial.GAM` (1870-02-04 19:03), seed 1234, step 320: `sim_advance` 39, `sim_week_end` 1, `industry_recount_piles` 387, `industry_production_tick` 387, RNG 0.
`Example save game.GAM` (1875-12-10 21:05), seed 1234, step 320: `sim_advance` 39, `anim_object_step` 3291, `train_step` 351, `train_update_speed` 351, `train_breakdown_check` 193, `sim_week_end` 1, industries 391+391, `station_recompute_supply_demand` 11, `rng_range` 1 (+2 internal, from `0x4cf45d`), `crt_rand` 530.

## 7. How to reproduce (dynamic analysis)
`re/scripts/wine/trace_save.py` (with `trace_gdb.py` and `trace_funcs.json`) is the variant of `advance_save.py` with Python breakpoints that count or log calls without stopping (`gdb.Breakpoint.stop` returning `False`). Each log line: `seq function ret ECX EDX [esp+4] date time rng_state`; at the end, `COUNT function n`. Same load sequence and seed as `docs/dynamic-analysis.md` section 5.
```
TR_LOG=/path/trace.log re/scripts/wine/trace_save.py $SB "$SB/games/Example save game.GAM" 30 1234 /tmp/x.GAM --no-warmup
```
30 days of the Example with ~3800 breakpoints hit take ~90 s. `TR_FUNCS` replaces the function list. Unlike `advance_save.py`, it does not run a global `pkill -x winedbg.exe`; even so, an instance of `advance_save.py` in another sandbox kills this one's `winedbg` (run one at a time).

## 8. Divergences and fidelity
- Manual: does not describe the order. Nothing to note.
- `time.md` 7.4 item 8 said that, in December, `sim_month_end` returns after `sim_year_end`; the code and the trace show `event_fire_trigger(2)` after it (corrected here).
- `time.md` 7.5 cites "loops over the player set (`0x46a7e0`/`0x46a7f0`/`0x43ad60`)": they are companies (index of active companies `0x57072d`), not players.
- The clone needs: (1) to iterate the lists in the save's linked order; (2) to respect patterns A/B/C (removal during iteration); (3) the turn-over minute without movement; (4) the same `dt` per step (`time.md` 9); (5) the RNG calls in the order of section 4, including the AI ones, which depend on the whole state of the companies.

## 9. Next RE targets (not specified, by priority)
1. `town_year_step` `0x430a40` + `town_update` `0x430540`, `0x4302c0`, `0x42fcb0`, `0x40ba00`, `0x40bb40`, `building_create`/`building_construct` (`0x409010`/`0x409a30`): largest RNG consumer per year; town growth and industry construction.
2. AI turn: `ai_monthly_turn` `0x436d60`, `ai_person_turn` `0x4a8800`, `ai_company_turn` `0x436b30` and children (`0x436880`, `0x436210`, `0x435c20`, `0x435320`, `0x436950`, `0x4d9210`, `0x48cc00`), `ai_pick_engine` `0x4d86f0`.
3. `company_annual_review` `0x43c760` (detail beyond the summary in `finance.md` 8.1) and `0x438450` (generation of people/candidates).
4. Scenario rules: `event_fire_trigger` `0x457fe0`, `0x455f30`, `0x454270`, `0x454ae0` (conditions and effects, codes 4..6).
5. `train_step` internals: `0x4d1bb0`, `0x413550`, `0x4d0a70`, `0x4d0bc0`, `0x4d3c80`, `0x4cb090`, `tile_reroll_variant` `0x4259e0` (RNG in a tile), theft in `0x4cf390`.
6. ~~`industry_year_step`, `industry_year_reset` and `0x4beae0`~~ (done: `world-growth.md` 5, 3.4 item 15).
7. `station_networks_rebuild` `0x46a370` (and what sets `0x5794f0`).
8. ~~`history_snapshot` `0x4e9770`~~ specified (3.4.1); still missing: the role of the pair `0x5705d1`/`0x573e08` and the record's consumer (`0x444e10`).
9. `build_preview_suspend`/`build_preview_resume` `0x46b150`/`0x46b290`: erase and redo the preview industry of the construction tool (`0x574cf0`, a record of `list_industries`) around each AI/town turn. Without a player interacting there is no preview; with a preview, the slot and the position in the list change (confirm whether the recreated preview returns to the end of the list).

## 10. Loading old files and starting a New Game

**Load** (`game_load_file` `0x477a60`): the conversion `0x233C -> 0x2348` and the load passes are in `docs/formats/map-gam.md` section 9 (port `rt2_sim::convert`, `World::from_save_seeded`; 0 differences in the 33 files of the installation against the original).

**New Game of a scenario** (`0x479b20(name)`) [S, D partial]. Entry through the campaign: `0x410de0` (zeroes the option block `0x574840`, fills it with `0x4b3ac0` (name, checksum, header player counts, start year `0x5700c1`) and `0x4b45b0(1)` (player slots, characters by `rng_hash(game_seed)` at `0x4b4360`), options `& 0xd2 | 0x12`, `game_seed = crt_rand_range(1,32000) + clock_ms()`, `[0x566d2a] = 0x564fe8[index/6]`, `rng_seed(crt_rand_range(1,32000) + clock_ms())`, calls `0x479b20`, then `[0x566d16] = index`, `0x570234 = 1`, `[0x566d1a] = 1`). Through the New Scenario screen (one player also goes through network command 6 of `net_game_start` `0x4b69b0`): `rng_seed(game_seed)`, `0x479b20`, `0x570234 = 0`. In `0x479b20`, in order:
1. `0x495700(0)` (UI); saves the block `0x566d00` (0x86) and the option block `0x574840` (0xB6); loads `maps\<name>.MP2` or `.MAP` with `0x477a60` (conversion and passes, with RNG); **restores the option block** (the `game_seed` and the options come from the setup screen, not from the map).
2. `0x495d10`: realism options -> `0x573d72..78` and territory borders (`0x42bf90`).
3. `0x473590` (one player): for each player in the list (back to front), slot `i` of the option block (`+0x36+4i`: character, human index or -1, AI index, flags bit 0 = in use) sets `+0x122` (human), `+0x126` (0 / -1), `+0x132` and `+0x52f` (character, table `0x551e89`, 0x23 bytes), names from the LNG (`+8`, `+0x27`), `+0x555 = 0`; free slot -> `0x4a6a00` (removes the player); all: `+0x534..+0x544 = 0`. Companies: `0x43ddb0` and `+0x4219..+0x4229 = 0`; territories: `+0x2b..+0x3b`, `+0x52..+0x58` and `+0x58..+0x314` zeroed; stations `+0x4bb = 0`.
4. Restores the block `0x566d00`.
5. `0x474280` (world start): speed >= 3; realism options again and `0x573e02 = 0x573d9e`; if the year of the option block (`+0x22`) != 0, `game_set_date` (`0x46b650`) with that year and month/day/hour from `0x570508`; `0x430e70` (extent and land tiles of each place, `place_at(x,y,1)`); `0x4c8970` (land tiles per territory, total in `0x573e04`); `0x430a40(1)` (initial town growth, world-growth.md 3.3); `sim_week_end`; companies `+0x4248 = 1.0`; each person (slot order): `+0x548 = rng(-0x7fff, 0x7fff)`, `+0x267 = ftol(((rng(-80,80) + 60) + (200 - 0x551e8b[pers]) * f64[0x535390]) * f64[0x5375d8])` limited to `[0x11940, 0x8ca00]` plus `(4 - (op>>3 & 7) - (op & 7)) * 80`, `+0x551 = 0`; `0x5706e1..+0x2c` zeroed; four 0x18-byte entries at `0x573db7`: bit 0 cleared, bit 1 = name (at `-0x15`) longer than 1 character.
6. `0x4b34c0` (network only); file name at `0x567b5b`; `0x573f1c = (network players > 1)`; scenario triggers 6, 0 and 2 (`event_fire_trigger`; the campaign's trigger 2 rules use `CampaignChoice1To3 = [0x566d2a] + 1` and `CampaignDifficulty1To3 = [0x566d00] + 1`); `0x573d2d[e] = engine_available(e, 0)`.

`game_set_date` (`0x46b650`): date/time/minutes, `0x5705d1 = 0x570223 * f64[0x5350b8]`, start and economy dates (`0x570508`, `0x5704fe`, `0x57071f` and the hours), `0x5706d1 = 0.08`, economic state 2, `0x5706dd = now`; per company `0x43dca0` (dates, share price `0x43b410(0,1)`, `+0x17e = now + rng(30,90)*1440`, counters zeroed), per person `+0x267 = rng(60,450)*1440`, per train `0x4d4660` (shifts the history, dates), per building `0x40b820` (live building, in list order: zeroes `+0x63`/`+0x67`, clocks `0x40bb40` with 4 `rng(0, 100)` except decorative `+0x2e`, `0x40a610(b, 0)`, `+0x3c = year`, and `0x4beb00` on the station `+8`; ported in `SimState::buildings_set_date`: these were the 4 x 13 draws that took the #01 B&O out of phase before the first `town_update`), per place `0x4317f0`, track pieces `+0x1b/+0x1f = 0`, `0x573d2d`, and `0x570603[t] = (year >= start year of type t)`.

Port: `World::new_game(map, &NewGameOptions, data, rng)` (`crates/rt2-sim/src/tick/newgame.rs`); `NewGameOptions` carries the option block and the campaign block as the setup screen leaves them (the assembly of `0x4b3ac0`/`0x4b45b0`/`0x4b4360` is not ported), the name and the CRT state. **Verification** (`advance_save.py --new-game 0:0:4321:777 --preseed 1234`, which calls `0x410de0` in the original's process swapping the draws of `game_seed` and of the RNG; `docs/dynamic-analysis.md` 5.8): in #01 B&O the RNG state after the start equals the original's, and header, state (except the industry counter), companies, people, rules and tracks match; the buildings created by `0x430a40(1)` also match provided that `0x40b820` (above), the fields of `building_construct` and the lighting pass of the first redraw (`0x417c40`, at the end of the start) are ported (`world-growth.md` 4.5.1): `B&O`, `Hannibal` (#02), `Silver` (#04) and `Birmingham` (#07) `New Game` give 0 differing fields at 0 and 7 days. Also ported (scoreboard: the 18 of the original campaign and the 18 of the `#ENNcamp.MP2` expansion, set 1, give 0 differing fields at 0 and 7 days):
- **LNG names** (`0x473590`): for each slot in use, `_strncpy(+8, LNG[u16 0x551ea7 + 0x23*persona], 0x1e)`, `+0x26 = 0`, `_strncpy(+0x27, LNG[u16 0x551ea9 + 0x23*persona], 0xfa)`, `+0x121 = 0` (`strncpy` pads with zeros). The campaign maps carry "Unassigned N" people (#03) that only get a name and biography here; `NewGameOptions::lng` receives the `default2.lng`.
- **Free slot** -> `player_remove` (`0x4a6a00`): active person only; `0x438900(company, 0)` if chairman, zeroes the 36 positions (`+0x1d3`), `+4 = 0` and `0x46a940` removes the id from the player list (`0x570775` count, `0x570779` u16, shifting the following ones; the last entry stays). The same port serves scenario effect 190.
- **`0x43ddb0` per company** (before zeroing `+0x4219..+0x4229`): block of each territory (list order, `+0x479 + id*0x1ed`): position `+0x47a` = 5000 or `2*territory.+0x4e - 5000`; rights `+0x479` = `0xf` in the editor, otherwise `0xf` if the territory has no per-type rights (`+0x43 == 0`) and `+0x26 != 0`, or bit `i` by `+0x26 + i`; `+0x47e..` (0x1e8 bytes) zeroed; `+0x4229 = 5000`; `+0x422d`/`+0x422e` = 1 if all territories have right 1/0 (in #09 the map carries 0 in companies 2 to 4).
- **Effects of the trigger 6/0/2 rules at the start**: the manager effect (`0xc1..0xe8`, `0x438780(company, g, 0)`: removes the effects of the current manager and frees `0x573e09[current]`, `+0x13c = g`, applies the effects of `g` (`0x438710`, limit +-127), `0x573e09[g] = company`, regenerates the candidates `+0x140/+0x144` that pointed to `g`) swaps the manager of the pre-placed company in #06 and #08; effect 235 (`0x4cdd50`) retires the pre-placed trains of #05 (2 of 3: account 4 and category 6 without cash, `+0x27 -= 1`, cars, reserves).
- **Passes of every load on a 0x2348 map** (`rt2_sim::convert::every_load`, `map-gam.md` 9): the start applies to the `.MP2` the same fixes as the loader (`+0x42 = 0` and region `+0x9D` of the objects, region `+0x4AD` of the stations, `+0xAB = 0` of the trains, entries 49..52 and `0x570250` of the header); `#E01CAMP` carries old `+0x42`.
- **Production in the sandbox** (`0x40aa20` with `0x570227`, `cargo.md` 7.3): no clocks; the 7 low bits of `+0x9e` are a stock of lots: per slot with rate > 0.01, one lot per whole unit below the f32 rate while stock remains (each takes 1); the round over the 4 slots repeats while the stock neither reaches zero nor returns to the entry value (`#E03`, `#E06`).
- **`CompanyGoodwill`/`CompanyTerritoryGoodwill`** (`0x43eca0`, `scenarios.md` 3.5) ported (rules of `#17`).
- **`0x43dca0` on a nonexistent company** (`+0x16e == 0`, company 1 of #03): `0x43b410` returns 0.0, so `+0x3c = 0` and the cache and `+0x427e` stay as in the map (`finance.md` 8).
- **Effects 50..54** go through `territory_set_rights` (`0x4c8540`, `build::rights`, with `0x43df20` recomputing `+0x422d/+0x422e`) instead of the old inferred rule.

Also ported for the expansion (the 18 `#ENNcamp.MP2` give 0 differing fields at 0 and 7 days; scoreboard 98 of 98):
- **Year of engine 3** (`#E07`): every `game_load_file` rewrites the first year of engine 3 and of its vehicle to 1955 (`trains.md` 2.4), so `0x573d2d[3] = 1` at a 1960 start.
- **Newspaper** (`#E13`): a rule's newspaper message goes through `news_post` (`0x4a42f0`: CRT draw, `0x5707bd`, `0x5707be`; `scenarios.md` 2.4).
- **Territory confiscation** (`#E09`, `#E15`: confiscation of the company's trains, which are deleted) and `TerritoryCompletelyFlooded` (`scenarios.md` 3.5 and 4.2.1).
- **Undo rule** (`#E08`): the rule of a temporary effect enters the saved pool, with durations 1 and in stack order (`scenarios.md` 4.4).
- **Industrial set 1** (`#E08`, `#E11`, `0x5704ac = 1`): the type table is that of set 1, without the cargo fixes of set 0 (`cargo.md` 7.1.1); it was the cause of the extra lots. And the building pool step whose block reaches Wine's large block size (`malloc` of about `0x7f000` bytes) comes zeroed, not `0xBAADF00D` (`+0x38..+0x3b` of the buildings created in that step; threshold between 519,930 and 523,110 bytes, measured in `#E08`).

## Open items
- Linear step with `dt = 0` (2.2): effect in `train_step`.
- Role of `0x5705d1` (compound target) and of `0x573e08` (reference speed 4..200).
- Trigger codes 4, 5, 6 (section 3.7): names inferred from the callers.
- Order of the RNG calls inside `ai_company_turn` and `town_update`: depends on functions not yet specified (section 9).

> **Note (coordinator):** the divergent byte at offset 34552 (`0x86F8`) falls inside the file checksum at `+0x86F7`, which `rt2-savediff` already masks. The two runs are equivalent.
