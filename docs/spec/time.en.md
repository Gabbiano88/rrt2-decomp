# Time, calendar and main loop

> English translation of [`time.md`](time.md). The Portuguese original is the reference; if the two disagree, it wins.

Source: `RT2_PLAT.EXE` (sha256 `510b9e44...`), read with Ghidra via REA. The manual (`docs/reference/manual-rules.md`, section 1) served only as a hint; where the code differs, the difference is listed in "Differences from the manual". Addresses are VAs (base `0x400000`). Proof status: **[V]** = function confirmed against the original by differential test (`crates/rt2-oracle/tests/sim_time_rng.rs`); **[S]** = read in the code, no test.

## 1. Overview

```
entry CRT 0x51c155 -> game_start 0x49eff0 [S]
    crt_srand(GetTickCount())                     ; 0x49eff0, see rng.md
    game_main_loop 0x464f60 [S]                   ; infinite loop
        message_pump 0x49ef70                     ; PeekMessage/Translate/Dispatch
        UI event dispatch (0x502f90, 0x501c10, 0x502f00)
        -> 0x4066b0 -> game_idle_tick 0x404e30    ; gatekeeper: runs the game at most every ~100 ms
              -> game_frame_update 0x405540       ; per frame
                    -> sim_advance 0x4a5cb0       ; advances N game minutes
                          -> sim_week_end 0x4a5270   ; days 7, 14, 21, 28
                          -> sim_month_end 0x4a5320  ; 23:59 on day 28
                          -> sim_year_end 0x4a4d00   ; 23:59 on 28 Dec (inside the month step)
```

`game_idle_tick` is also called from inside many UI routines (`0x404e30` has 18 callers), so the game keeps advancing while modal windows are waiting.

## 2. Calendar

Constants: **12 months per year, 28 days per month, 24 h, 60 min**. The year has 336 days. There is no days-per-month table and no leap years: the arithmetic uses only `28` (`0x1c`), `12`, `24`, `60` (`0x4a4950`, `0x4a4a30`).

Game time unit: **the minute**. Global state:

| Address | Type | Name | Contents |
|---|---|---|---|
| `0x5704f4` | i32 | `game_time_minutes` | absolute minutes since year 0: always equal to `date_to_minutes` of the current date (`0x46b650` stores `0x4a4990(date, time)` here) |
| `0x5704f8` | u32 | `game_date` | `+0` absolute year u16 (1860 = `0x744`), `+2` month u8 1..12, `+3` day u8 1..28 |
| `0x5704fc` | u16 | `game_time_of_day` | `+0` hour 0..23, `+1` minute 0..59 |

```
minutes(year, month, day, hour, min) = ((((year*12 + month)*28 + day - 29)*24 + hour)*60) + min     ; 0x4a4950, 0x4a4990 [V]
```
At 1 Jan 00:00 of a year `a`, the result is `a * 483840` (`483840 = 12*28*1440 = 0x76200`). It fits in i32 up to year 4437.

```
date(t):                                                                                        ; 0x4a4a30 [V], t >= 0
    year = t / 483840;   r = t % 483840
    month = r / 40320 + 1                 ; 40320 = 28*1440 = 0x9d80
    day  = (r % 40320) / 1440 + 1        ; 1440 = 0x5a0
    hour = (r % 1440) / 60;  min = r % 60
```
The differential tests cover 20,000 random dates from 1804 to 2203 (pack, unpack, round trip) plus 20,000 random minute counts up to 1.5e9.

All the date functions above sit in `0x4a4950..0x4a4a30`; there are no year limits in the calculation (the year is u16). The start and end years come from the map/scenario data, not found in the time code (see "Open items").

## 3. Game speed

- `game_speed` (`0x57050e`) is an index **0..10**. 0 = pause. A new game starts at **3** (`0x4732ba`, in `0x472980`, which also stores `game_speed_resume` = 3 at `0x5707c2`).
- Table `time_speed_table` (`0x536508`, f32[11]): `0, 0.3, 0.6, 1.0, 1.7, 2.1, 3.0, 5.0, 8.0, 12.0, 18.0` [V: read from the original's memory].
- Scale `time_speed_scale` (`0x537578`, f64) = `3.2` [V].
- Game minutes per frame (`0x46c650`, thiscall ECX = ms) [V]:

```
dt_minutes = ftol( table[game_speed] * ms * 3.2 )          ; truncation (CRT _ftol, 0x51b524)
```
Relation to real time at multiplier 1.0 (speed 3): 3.2 game minutes per ms, that is, **one day = 450 ms**, one month (28 days) = 12.6 s, one year = 151.2 s. At speed 10 (x18) a year takes 8.4 s.
- Speed change command (`cmd_execute` `0x4b0210`, case at `0x4b0d91`): if byte `+0xc` is `0x7f` the new speed is absolute (`+0xd`), otherwise it is `current + delta` (signed byte). The result is clamped to `[0, 10]` (`0x4b0da9..0x4b0dba`). If the old speed was non-zero, it is saved in `game_speed_resume` (`0x4b0de2`). The "pause" key and the +/- keys arrive through this command (the UI only enqueues); the panel text uses the string ids at `0x553788 + 2*speed` (see "Open items").
- **x87 precision:** `dt_minutos` depends on the FPU precision. With 53-bit precision (`CW = 0x27f`, the typical MSVC CRT state) the oracle reproduces exactly `trunc(f32 * ms * 3.2)` in `f64`; with 24 bits (`CW = 0x7f`) 24 of 16,511 combinations (speed 0..10 x ms 0..1500) differ by 1 minute (for example speed 5, 75 ms: 503 versus 504). The real FPU state in the original was not determined (see "Open items"). Test: `speed_ticks_depend_on_x87_precision`.

## 4. Frame gatekeeper (`game_idle_tick`, `0x404e30`) [S]

```
game_idle_tick():
    cmd_queue_run()                       ; 0x4af3d0 (see 5.1)
    if 0x564ed8 != 0: return             ; (reentrancy/lock flag)
    threshold = (0x579418 != 0) ? 0 : 100    ; ms
    proceed if  (game_running(0x5704e8) && now - 0x574bec > threshold)
            || mode(0x566e14) in {0xb, 0xc} || force(0x574be0)
       and 0x574c04 == 0
    pace = game_running && (now - 0x574be8 > threshold) || force      ; 0x574be8 = last frame with simulation advance
    elapsed = now - 0x574bec            ; ms since the last frame
    elapsed = min(elapsed, 1000);  if !game_running: elapsed = min(elapsed, 100)
    0x574bec = now;  0x5704f0 += elapsed
    game_frame_update(elapsed, param_2 = !pace)      ; param_2 = 1 -> UI-only frame, no advance
```
`agora` ("now") = `clock_ms` (`0x4efea0`: `GetTickCount() - base`, base stored on the first call at `0x57b570`). So the simulation advances at most once per more than 100 real ms (about 10 Hz) and each advance uses the real elapsed time (up to 1000 ms). In local play this makes the result **dependent on the frame rate** (see "Differences / fidelity").

## 5. Frame (`game_frame_update`, `0x405540`) [S]

Order of what runs per frame (parameters: `ms`, `param_2`):

1. Reentrancy guard `0x564ef0`; increments the depth `0x57fee0`.
2. **Minutes to advance `dt`**: `dt = 0` if mode `0xb`/`0xc`, or `sim_busy (0x57922c) != 0`, or (`options+0x50 == 0` and players < 2 and `0x57fee4 != 0`, modal UI); otherwise `dt = time_game_minutes_for_ms(ms)`. In network play (players > 1) `dt` is also limited by the time horizon (`time_horizon`, `0x4afee0`) and readjusted when the ratio `(horizon - T) / dt` exceeds 3 or 10 (`0x405540`, sections with `3.0` and `10.0`).
3. 100 ms UI pulse counter (`0x564eec`, `0x564ee0`, `0x57b3e4`) and counter of **600-minute** periods (`0x5744bc`; number of boundaries `(T+dt)/600 - T/600`): when either changes, the window timers (`0x5025e0`) run twice, first with the forward values and then with the already confirmed values. These are UI clocks, not simulation rules.
4. If `dt != 0` and `param_2 == 0`: **`sim_advance(dt)`** (`0x4a5cb0`).
5. UI and environment tasks (`0x405240`, `0x405390`, `0x406080`, and about every 1 s in mode 1 a block that opens the window according to `0x5743f4`).
6. Accumulates the time spent in `0x564edc`.

### 5.1 Command queue

`cmd_queue_run` (`0x4af3d0`) executes the pending commands of the list `0x574c8c` with `cmd_execute` (`0x4b0210`), and is called at the start of each gatekeeper pass and inside `sim_advance`. In local play all commands are executed immediately (`cmd_queue_next_time` returns `game_time_minutes`, `0x4af2d0`); in network play only those with time `<= T` (field `+8`). Changing speed, seeding the RNG and the other player actions go through here. If `0x578b00 == 0` (network game not yet started) it calls `net_game_start` (`0x4b69b0`) instead.

## 6. `sim_advance` (`0x4a5cb0`) [S]

```
sim_advance(dt):
    if sim_busy (0x57922c) != 0: return
    if players > 1 and horizon <= T + dt: dt = horizon - T
    repeat:                                  ; queue of scheduled commands
        next = cmd_queue_next_time()
        if next == 0: exit
        if T < next:   (network) if dt <= next - T: exit
                       dt -= next - T;  sim_advance(next - T)
        else: cmd_queue_run()
    if dt != 0:
        new = date(minutes(current_date, current_time) + dt)
        if new > current_date (some year/month/day field greater):       ; crosses midnight
            sim_advance(1439 - hour*60 - minute)                    ; up to 23:59, linear path
            end_of_day():                                           ; (0x4a5e..0x4a6200)
                net_time_sync()                                     ; 0x49e0b0, network only
                if players > 1: rng_seed( ftol( (f64)(T + game_seed) + f64 of player 0 +0x12a ) )
                if day % 7 == 0:
                    sim_week_end()
                    if day == 28: sim_month_end()                   ; advances the date by itself
                    else: date = date(minutes + 1);  T += 1
                else: date = date(minutes + 1);  T += 1
                if players > 1: trains_advance(1440)
            dt -= minutes_to_2359 + 1
            while current_date != new.date:                       ; whole days
                sim_advance(1439); end_of_day(); dt -= 1440
        ; rest of the day: linear path
        date/time = date(minutes(current) + dt);  T += dt
        for each e in list 0x574c78: 0x4283e0(e)                  ; per-advance update
        if players == 1: for each train in list 0x574c64: 0x4d0ce0(train, dt, 1)    ; movement
```

Points:
- **Day, week, month, year:** each transition happens at **23:59** of the day that ends and advances the date by 1 minute (`+1` minute leads to 00:00 of the next day). The week ends on days 7, 14, 21 and 28; the month ends on day 28 (after the weekly step); the year ends on 28 December inside `sim_month_end`.
- In local play there is no per-day reseeding; in network play (players > 1) the RNG is reseeded every day (see `rng.md`) and the trains move in fixed one-day steps.
- In local play the trains move on the linear path with variable `dt` (up to 1439 min per call), so the movement step depends on `ms` and on the chosen speed.
- `0x4a5940` (+`0x401db6`) is a loose copy of the end-of-day step with no callers; Ghidra does not create it as a function. Ignore.
- The "new > current" comparison compares field by field (`year <`, `month <`, `day <`, in OR); any larger field is enough to enter the branch (`0x4a5ea.. 0x4a5ffc`). For advances shorter than one day across consecutive dates the result is as expected; it has not been tested beyond that.

## 7. What runs per period

### 7.1 Per frame / per minute advance (`sim_advance`, linear path)
- List `0x574c78` (0x23-byte record): `0x4283e0` per entity.
- Local play: list `0x574c64` (0x14d-byte record, probably trains): `0x4d0ce0(e, dt, 1)`; among the callees are `0x4cf390` and `0x4d0400` (probabilities using the game RNG and the CRT rand, see `rng.md`).
- Pending commands (5.1).

### 7.2 Per day (23:59)
Network only: `net_time_sync` (`0x49e0b0`, only on day 1 or if `0x57b400+0x2c != 0`), RNG reseeding, `trains_advance` (`0x4a58f0`, 1440 min). In local play there is no per-day work of its own.

### 7.3 Per week (days 7, 14, 21, 28) `sim_week_end` (`0x4a5270`)
For each record of the list `0x574c74` (0x9f bytes, industries and houses) with byte `+7 != 0`: `0x40a610(e,0)` (pile recount) and `0x40aa20(e,0)` (periodic production, `cargo.md` 7.3); for each record of the list `0x574c60` (0x4c7 bytes, stations): `0x4bebf0`. The same step runs again inside `sim_year_end`.

### 7.4 Per month `sim_month_end` (`0x4a5320`), day 28 at 23:59, with `month` and `year` still those of the month that is ending
In order:
1. If `0x5794f0 != 0`: clears it and calls `0x46a370`.
2. If `net_min_peer_version() > 9004` (in local play always, returns 9012): fires event triggers of type **4**; then always type **3** (`event_fire_trigger`, `0x457fe0`: walks the event list `0x574c9c` and fires those with an equal trigger; the values 0..3 match "start of year / end of year / start of month / end of month" by where they are called: 3 here at the start of the monthly step, 2 at the end, 1 and 0 inside the yearly step).
3. Months 2 and 8: `0x46a010` = `economy_state_step`, the half-yearly step of the **economic state** (`0x570717`, 0 to 4; random walk with momentum, `cargo.md` section 9).
4. If `month <= 10` and `rng_range(0, 10000) < ((50 - |year - 1860|) * (54300 / L)) / 70` with `L = 0x55e7a4` (map width in tiles): calls `0x431660` (picks a random item from the list `0x574c5c`, 180-byte record, and emits a message). The probability is zero for years more than 50 away from 1860 (`0x744`).
5. If `0x570227 == 0`: removes old entries from the list `0x574c7c` (occupancy bitmap; records with `u16 +3 == 0` and age `T - u32(+7) > 0x34bbf` = 216,000 min = 150 days, with a threshold lower by half or a quarter depending on type fields; see "Open items").
6. `0x436d60`; then for each item of the lists `0x574c6c` (companies, record `0x4e86`, `0x4399d0`), `0x574c68` (people, `0x576` bytes, `0x4a7590`), `0x574c64` (trains, `0x4d4390`) and `0x574c60` (**stations**, `0x4c7` bytes): the 44 f32 delivery counters starting at `+0x271` are multiplied by **0.94** and then `0x4bebf0(e)` recalculates supply, demand and price levels (`cargo.md` section 8). `0x46bb10`.
7. Periodic report (`report_due_flag` `0x5665d4 = 1`), according to the frequency option `F = options[+0x23c]` (`0x4b187c` stores it):
   - `F == 1`: months 3, 6, 9 and 12 of every year;
   - `F == 2`: December of odd years; `F == 3`: December of even years; `F == 4`: December of years that are multiples of 5;
   - any other value: never. The consumer is at `0x453333` (clears the flag at `0x453389`).
8. If `month == 12`: **`sim_year_end`** and returns (it advances the date itself). Otherwise advances the date by 1 minute (1st of the next month, 00:00), `T += 1` and fires the triggers of type **2** (start of month).

### 7.5 Per year `sim_year_end` (`0x4a4d00`)
Runs at 23:59 on 28 Dec after the whole monthly step: loops over the set of players (`0x46a7e0`/`0x46a7f0`/`0x43ad60`), over lists `0x574c74`, `0x574c6c`, `0x574c68`, `0x574c64`, `0x574ca8`, `sim_week_end` again, and `0x430a40(0)` (if `0x570237 == 0`); fires the triggers of type **1** (end of year) in the middle; advances the date to 1 Jan 00:00 (`T += 1`); clears `0x573d05/09/0d`; clamps `0x573e08` (value in 4..200 from `0x4d86f0`, which uses the game RNG); runs `0x471880(i)` for i in 0..52; historical messages in 1877 (`0xa46`), 1879 (`0xb23`), 1900 (`0x1a3`), 1910 (`0x1a1`) and 1960 (`0x1a4`), each conditioned on scenario flags; finally triggers of type **0** (start of year).

## 8. Differences from the manual (the code wins)
- Manual: recommended game speed "3" to "4", +/- keys and PAUSE. Code: 11 levels (0..10) with multipliers 0, 0.3, 0.6, 1, 1.7, 2.1, 3, 5, 8, 12, 18; default 3.
- Manual: period 1804 to 2020. The calendar code has no year limit (absolute u16); the limits do not appear in `0x4a49xx..0x4a5xxx`.
- Manual: quarterly dividends (March, June, September, December). Where the code pays dividends was not located; we only found that the report pulses with `F == 1` coincide with those months (7.4, item 7).
- Manual (SG): economic state changes every 6 to 18 months. Code: 6-month step (months 2 and 8, `0x46a010`) with a change of at most one level, probability `|momentum|/11`; the duration results from that draw (`cargo.md` section 9).
- Manual: "1 game year goes by in 1 real day" is a metaphor: at multiplier 1.0 a game year lasts 151.2 real seconds.

## 9. Fidelity and implications for the clone
- The local simulation depends on the real frame `ms` (section 4): the faithful clone must fix the rule `dt = ftol(table * ms * 3.2)` with a fixed-step `ms` (for example 100 ms, which the gatekeeper uses as its threshold) and declare the result "deterministic, but not identical to a run of the original with a different frame rate".
- Pause is speed 0 (table 0); with `dt = 0` nothing in `sim_advance` runs, but the command queues and the UI continue.

> **Clone (`rt2-sim`):** the clone advances the simulation with a fixed nominal frame (`calendar::NOMINAL_FRAME_MS = 100` ms, the gatekeeper threshold), applying `dt = ftol(table[speed] * 100 * 3.2)` per frame (320 game minutes at speed 3). This is an **intentional divergence**: the original uses the real `ms` of each frame (up to 1000 ms), so the clone is deterministic but does not reproduce a specific run of the original bit for bit. Only the clock advances; the end-of-day, week, month and year steps of `sim_advance` await the entity lists (see "Open items").

## Open items
- x87 FPU state in the original (precision): the oracle runs at 24 bits by Unicorn's default (CW 0), the test fixes 53 bits (`0x27f`); still to confirm with `fldcw`/DirectDraw in the real process (Wine + gdb).
- Origin of the year limits (start and end of the game) and the value of `game_time_minutes` when loading a `.GAM` (resolved: the file stores minutes, date and time in the state block at 0x8865/0x8869/0x886D, see docs/formats/map-gam.md 5.1) (`0x46b650` is called from `0x453970`, `0x472980`, `0x473590`, `0x474280`, `0x479a30`).
- Identity of the entity lists (`0x574c5c`, `0x574c60`, `0x574c64`, `0x574c68`, `0x574c6c`, `0x574c74`, `0x574c78`, `0x574c7c`, `0x574c84`, `0x574ca8`): record sizes come from the constructors at `0x472bb0..0x472f37`; the roles (company, train, station, city, industry) will be fixed in the terrain, trains and cargo specs.
- `0x431660` (monthly draw): exact role; `0x436d60`, `0x4399d0`, `0x4a7590`, `0x4d4390`, `0x46bb10`, `0x4283e0`: content of the per-entity steps (`0x46a010` and `0x4bebf0` are in `cargo.md`).
- Condition of the `0x574c7c` cleanup in the monthly step (7.4, item 5).
- Values of `0x566e14` (game mode: 1 = game in progress; 3, 0xb and 0xc have their own handling) and of `0x574bc8+0x50`/`0x57fee4` (UI pause).
- String ids of the speed panel (`0x553788`) and the key -> command mapping.
- The `3.0`/`10.0` ratio that corrects `dt` in network play (`0x405540`) and `net_time_sync` (`0x49e0b0`): out of scope for the first pass (multiplayer).

> **Resolved (2026-10-22):** the x87 precision of the main thread, measured with the game running under Wine, is **53 bits** (control word `0x27F`) in all samples: frame gate, `sim_advance` and recipe. See `docs/dynamic-analysis.md`. The oracle tests must fix `0x27F`.
