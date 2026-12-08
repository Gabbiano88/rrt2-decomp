# Trains: locomotives, movement, breakdowns and costs

> English translation of [`trains.md`](trains.md). The Portuguese original is the reference; if the two disagree, it wins.

Source: `RT2_PLAT.EXE` (sha256 `510b9e44...`), read in the exported C (`re/db/decomp/`) and in the rizin disassembly. The manual and the guide (`docs/reference/manual-rules.md`, section 4) served only as hints; the differences are in section 9. Proof status: **[V]** = function confirmed against the original by differential test (`crates/rt2-oracle/tests/trains.rs`, x87 precision of 53 bits); **[S]** = read in the code, no test; **[D]** = checked against the data (appendix table reproduced from `.data`).

## 1. Overview

```
sim_advance 0x4a5cb0 (local play, linear path)             ; time.md, section 6
  for each train in the list 0x574c64: train_step(train, dt, 1)      0x4d0ce0
      train_update_speed(train, T)                                   0x4d0400   acceleration [V]
          train_target_speed(train)                                  0x4d00c0   target [V]
              engine_max_speed(engine, tons, grade, curve, age)      0x4cfea0  speed curve [V]
      dist = f32(speed * 0.000625 * dt); advances the front car and the others
      train_breakdown_check(train)  if speed > 0 and moving          0x4cf390   breakdown draw
          train_breakdown_chance(train, cells, 1)                    0x4cf030   probability [V]
sim_month_end 0x4a5320 -> train_monthly_costs(train) for each train  0x4d4390   fuel and maintenance
```
In network play (players > 1) the trains move once per day with `dt = 1440` (`trains_advance` `0x4a58f0`, `time.md`).

### 1.1 Structures

- **Train** (0x14d-byte record, collection `list_trains` `0x574c64`). Fields used here: `+0` id of the front car; `+0x3d` train id; `+0x41` company; `+0x69` current speed (i32, mph in 16.16 fixed point); `+0x6d` minute of the last speed update; `+0x71` minute of the scheduled departure (0 = none); `+0x99` stopped (1) or moving (0); `+0x9c` is already on the track; `+0xa0` cells traveled since the last breakdown check (i16); `+0xa2` tons x cells of the month (fuel); `+0xaf` total weight (t); `+0xb3` weight of the cargo cars only; `+0xbb` bits (`2` = has caboose, `8` = electric without catenary); `+0xbd` purchase year (u16); `+0xbf` distance per minute (16.16); `+0xcf` sand, `+0xd3` oil, `+0xd7` water (f32, 0..100); `+0xdb` throttle (f32, 85 = normal); `+0xe1` cells of the month; `+0xed` broken down, `+0xf2` crashed, `+0xbc` other stopped state (bytes); `+0xee` minute at which the state ends; `+0xf3` player/territory of the last stretch. Creation in `train_create` `0x4cdf80`: sand, oil and water = 100, throttle = 85, `+0xbd` = current year, `+0x99 = 1` [S].
- **Vehicle** (collection `list_cars` `0x574c70`; each train is a linked list through field `+2`). `+8` vehicle type, `+9`/`+0xb` tile x/y, `+0x13` length of the current stretch (16.16), `+0x17` position within the stretch (16.16), `+0x23`/`+0x24` entry/exit direction of the tile (0..7), `+0x2a` is on the track, `+0x2d` cargo quantity (0 = empty).
- Collections: `list_record` (`0x4f18b0`) returns `base(+0x28) + id * stride(+8)`; id 0 = null.

## 2. Locomotive and car data

### 2.1 Where they are
The two tables are in the executable's **`.data`**, not in PK2. No data file overrides them; the code only fills in derived fields when loading the map [S]:

- `engine_table` `0x53cec0`: **66 records of 0x3a bytes** (engine index 0..65). Name: string `engine_name_ids` (`0x5534f4`, u16 per engine) in the `.lng` (717 + index for most; 2636..2638 and 3046..3050 for those added in Platinum).
- `vehicle_type_table` `0x53ddb8`: **175 records of 0x39 bytes** (locomotive, tender, cars). The vehicle type is byte `+8` of each vehicle.
- Runtime writes: `0x471b10` (world load) fills the fields `+0x2b..+0x31` of each engine and copies the years to the vehicles; `game_load_file` (`0x477a60`, `0x477c..`) changes the first year of engine 3 (TGVx) to 1955 if `net_min_peer_version() >= 0x2333` (local play) or 1973 if lower [S].

### 2.2 Locomotive record (`engine_table + e*0x3a`)

| Off | Type | Field | Use (address) |
|---|---|---|---|
| `+0x00` | u8 | enabled (0 only for engine 6, "0-4-0 A3") | `engine_available` `0x4683a0` |
| `+0x01` | u16 | first year | same (copied to vehicle `+0x1c`) |
| `+0x03` | u16 | last year | same |
| `+0x05..07` | u8 x3 | region A (America), E (Europe), W (world) | map editor, commands `0x8330..0x8332` at `0x47ef50` copy to `engine_allowed` `0x570667` |
| `+0x08` | i32 | reliability class 0..10 | index into `reliability_rate` `0x55c52c` |
| `+0x0c` | i32 | price (US$) | purchase `0x4cdf80`, UI `0x4e3f90` |
| `+0x10` | i32 | base annual maintenance (US$) | `0x4d4390` |
| `+0x14` | i32 | maximum speed (mph) | `0x4cfea0` |
| `+0x18` | i32 | power (traction) | `0x4cfea0` |
| `+0x1c` | i32 | acceleration constant (lower = faster) | `0x4d0400`; UI: class `(x+1)/5` clamped to 0..11 |
| `+0x20` | i32 | "free" tons (discounted from the weight) | `0x4cfea0`, `0x4cf030` |
| `+0x24` | i32 | base fuel consumption | `0x4d4390` |
| `+0x28` | u8 | type: 0 steam, 1 diesel, 2 electric | modifiers, water, catenary |
| `+0x29`, `+0x2a` | u8 | sounds (`+0x2a` indexes `0x55e7b0`, names of 0x12 bytes) | `0x4d0400`, `0x4d2360` |
| `+0x2b` | u8 | has tender (runtime) | `0x471b10` |
| `+0x2c`, `+0x2d` | u8 | vehicle type of the locomotive and of the tender (runtime) | same |
| `+0x2e` | i32 | full weight locomotive + tender (runtime) | `0x4cfea0`, `0x4cf030` |
| `+0x32`, `+0x36` | u8, i32 | smoke sequence in `SMOKE.imb` and smoke interval (min) | `0x412a90`, `0x412900` (10.6) |

Reliability classes (`0x55c52c`, f32, breakdowns per cell): `1/400, 1/600, 1/875, 1/1100, 1/1400, 1/1800, 1/2500, 1/4000, 1/6000, 1/12000, 1/24000` (Atrocious .. Near Perfect, the same as table 4-1 of the guide).

### 2.3 Vehicle record (`vehicle_type_table + t*0x39`)
`+0x00` short name (e.g. `sroc_`, `troc_`, `fcoal`); `+0x06` u16 length (used as half the coupling distance in `0x415040`); `+0x18` u16 empty weight (t); `+0x1a` u16 full weight (t); `+0x1c`/`+0x1e` u16 availability years; `+0x2e` u8 kind (0 locomotive, 1 tender, 2 car); `+0x2f` i8 engine index; `+0x30` u8 cargo (`0x7f` = none, `0x2c` restaurant, `0x2d` caboose; 0..43 = cargo type, short name in the `.lng` 776 + index). Weight of a vehicle (`vehicle_weight` `0x414460`): full if `+0x2d != 0` or if the global byte `0x570236` is on, otherwise empty. The train weight `+0xaf` is the sum of all vehicles, locomotive and tender included (`train_recalc_weight` `0x4cfc40`).

Complete tables: appendices A and B at the end.

### 2.4 Availability (`engine_available` `0x4683a0`) [S]
```
v = modifier_raw(e < 0x3e ? 0x7f + e : 0xf3 + e)       ; 0x46b5d0: >0 forces, <0 forbids
if v > 0: available;  if v < 0: unavailable
else: +0 != 0 and engine_allowed[e] (0x570667, all 1 by default; the editor copies A, E or W)
       and (year > first or (year == first and month > 5)) and year <= last     ; vehicle years (+0x1c/+0x1e)
```
That is, a model appears in **June** of its first year and disappears after the last.

**Year of engine 3 rewritten on load** [V: New Game `#E07`]: near the end of every `game_load_file` (`0x477a60`), `_DAT_0053cf6f = 0x7a3` (1955), or `0x7b5` (1973, the `.data` value) if `net_min_peer_version() < 0x2333`; the same value goes to `+0x1c` of the vehicle `0x53cf9a` (the locomotive vehicle of engine 3, `+0x2c`). In local play (`0x2334`) engine 3 always starts in 1955, not in 1973 as the table says; that is why `0x573d2d[3]` comes out as 1 at the start of `#E07`, one year after 1955 and before 1973. Port: `DataImage::load_engine_year` (`crates/rt2-sim/src/data.rs`).

### 2.5 Modifiers (`effect_multiplier` `0x46b480`) [S; global path V]
Multiplicative factor per id: `f32(1 + pct * 0.01)` with `pct = max(i16, -99)` read from `0x5707c6 + 2*id` (scenario global), multiplied by the equivalents of the company (`+0x1ae`), of the player/manager (`+0x26b`) and of `0x574ca8` (`+0x58`); minimum result 0.01. Ids used by the trains (`t` = type 0/1/2):

| Id | Effect |
|---|---|
| `0x11`, `0x12+t` | fuel |
| `0x15`, `0x1b+t` | maintenance (`0x1b+t` also enters the price) |
| `0x1a` | purchase price |
| `0x19` | monthly cost per car |
| `0x21` | thefts (section 6.4) |
| `0x23`, `0x24+t` | speed |
| `0x27` | reliability (divides the breakdown chance) |
| `0x2a`, `0x2b+t` | power |
| `0x2e`, `0x2f+t` | acceleration (divides the time constant) |

## 3. Units and position

- **Speed**: mph in 16.16 fixed point (`0x10000` = 1 mph). The minimum returned by the curve is 1 mph.
- **Time**: game minutes (`time.md`).
- **Position**: each vehicle stores the tile, the entry/exit directions and the position `+0x17` within the stretch, in 16.16 units. Stretch length (`track_segment_length` `0x4ca4e0`): orthogonal straight **64**, diagonal straight **90**, curves 80, 69 or 91 (according to the table `0x55c3d8`) [S]. On certain tiles of the path (bit 1 of the train route) the length is divided by 2.
- **Distance per minute** = `speed(16.16) * 0.000625` (`0x537800`). At 60 mph the train covers 2457 units/min, about 0.84 straight tile per day.

## 4. Movement (P0)

### 4.1 Grade of a stretch (`track_segment_grade` `0x4284e0`) [V]
Heights per vertex (`vertex_heights` `0x574c28`, i16 every 3 bytes, width `0x5609ac`); the four corners of the tile are at the offsets `tile_corner_offsets` `0x580fd8` (i32[4]). Direction `d` (0..7): odd = corner `((d>>1)+1)&3`; even = middle of the edge, arithmetic mean (`>>1`) of the corners `d>>1` and `((d>>1)+1)&3`.
```
grade = (h(exit) - h(entry)) * 0.005
if entry and exit odd (diagonal): grade *= 0.7092
else if one of them odd:           grade *= 0.85
```
One height unit on a straight tile is worth 0.5% grade (0.005 = fraction). The train grade (`0x4d00c0`, `0x4cf030`, `train_grade` `0x4cfd40`) is the weight-weighted average of the **first two** vehicles on the track: `acc = f32(rampa_i * peso_i + acc)`, `g = f32(acc / soma_pesos)`; 0 if `+0x9c == 0`.

### 4.2 Speed curve (`engine_max_speed` `0x4cfea0`) [V]
Fastcall: ECX = engine, EDX = tons (total train weight), stack = grade (f32), curve (0/1), age (years), company, player. Returns mph 16.16.
```
age = min(age, 50);  af = f32(age * 0.005)
if g > 0: g = f32((4g + 1) * g)
w = curve ? ftol(tons * 1.4) : tons
mult = g > 0 ? (20g + 1)^2.3 : max(g, -0.03) * 10 + 1          ; downhill relieves up to 0.7
e = ftol(mult * w) - (engine.+0x2e + engine.+0x20);  e = max(e, 0)
e = ftol((af + 1) * e)                                          ; age weighs more
P = f32(mod(0x2a) * mod(0x2b+t) * power * 0.92);  P = max(P, 1.0)
s = ftol(0.98^(e / P) * (vmax << 16))
s = ftol(s * (1 - af))                                          ; -0.5% per year, up to 25%
if curve: s = ftol(s * 0.6)
s = ftol(mod(0x23) * mod(0x24+t) * s)
return max(s, 0x10000)
```
`ftol` = CRT truncation. Constants: `0x535320` 0.005, `0x5375b4` 4, `0x535388` 20, `0x5377c8` 2.3, `0x5377b8/0x5377b4` -0.03, `0x535714` 10, `0x5354a0` 1.4, `0x535560` 0.92, `0x5377f0` 0.98, `0x535158` 0.6. [D] With neutral modifiers, age 0 and `tons = (locomotive + tender) + cargo`, the function reproduces **all** the columns 0@0%, 150@0%, 300@0%, 150@4%, 300@4% of table A-1 of the guide (test `engine_speed_reproduces_guide_table` and appendix A): "150 t" is cargo beyond the locomotive and "4%" is `g = 0.04`.

### 4.3 Target speed (`train_target_speed` `0x4d00c0`) [V]
```
if crashed, broken down or +0xbc: target = 0
curve = some vehicle on the track with (entry - exit) & 3 != 0     ; the scan stops at the first
g = train grade (4.1);  if sand <= 1: g = f32(2g)                  ; without sand the grade doubles
s = engine_max_speed(engine, +0xaf, g, curve, year - +0xbd, company, +0xf3)
s = ftol(throttle * (1/85) * s)                                     ; 85 = nominal speed
structure class under the vehicles (list 0x574c84, field +0x11, priority in 0x55c558):
    class 3: s = ftol(s * 0.7);  class 1: s = ftol(s * 0.45);  both mark "restricted"
if steam and water <= 1: s = ftol(s * 0.5)
if 0x574c08 != 0: s *= 2
"restricted" (output by pointer) = curve or class 1/3
```

### 4.4 Acceleration step (`train_update_speed` `0x4d0400`) [V]
Called on every `train_step` with `now = game_time_minutes`. Path with the train moving (`+0x99 == 0`):
```
tau = engine.acceleration * 1440                            ; minutes
if speed > target: tau >>= (restricted ? 4 : 1)                ; braking is 2x (16x on a curve) faster
if broken down or crashed: tau >>= 1
tau -= tau >> 2                                          ; x0.75
m = mod(0x2e) * mod(0x2f+t);  if m < 0.1: m = 0.1
tau = ftol(tau / m)
dt = (+0x6d != 0) ? now - +0x6d : 0;  dt = clamp(dt, 0, tau)
div = target < 0 ? tau / 2 : tau
speed += ftol(dt / div * (target - speed))                     ; stepwise exponential approach
+0x6d = now
```
The speed closes the fraction `dt/tau` of the difference to the target at each step; the result depends on the step size (`time.md`, section 4). Examples: Rocket (50) has `tau = 54000` min (37.5 days), Shinkansen (5) 5400 min.
With the train stopped (`+0x99 != 0`): speed = 0, runs the station logic (loading, waiting); on departure (`0x4d0a70` returns 1) the step starts at `dt = agora - departure` and the whistle sounds.

### 4.5 Advance (`train_step` `0x4d0ce0`) [S; detailed and verified in section 10]
```
if crashed and now >= +0xee: deletes the train (train_delete 0x4cdd50)
if still off the track: assembles/positions (0x4d1bb0) and computes bit 8 (electric without catenary)
if flag: train_update_speed(now)
if moving and +0xa7 != 0, or stopped and ready to depart:
    tmp = f32(speed * 0.000625 * dt)
    +0xbf = ftol(tmp / dt)                                ; distance per minute
    real = vehicle_advance_head(front, ftol(tmp))        ; 0x415040: walks tiles, may stop early
    +0xc3 = now - dt
    for each vehicle: vehicle_advance(v, ftol(real))     ; 0x4147e0
    0x4d0bc0(train)
    if speed > 0 and moving: train_breakdown_check(train)
```
On entering a new tile (`train_enter_tile` `0x4d5370`): `+0xa0 += 1`, `+0xe1 += 1`, stretch wear (`+0x17/+0x1b` of the track piece `+= weight`), count of stretches of other companies. In the route step (`0x412ff0`), if the train consumes: `+0xa2 += weight`, oil `-= 0.5`, water `-= 1.2`, sand `-= |grade| * 140` [S].

## 5. Breakdowns and crashes

### 5.1 Check (`train_breakdown_check` `0x4cf390`) [V: data and RNG]
Runs after the advance when `+0xa0 >= 10` cells and the train is not stopped by breakdown/crash; `0x5748fc != 0` turns it off.
```
human = 0x43c030(company)                            ; player of the company with +0x122 != 0
p = f32(train_breakdown_chance(train, +0xa0, 1));  c = f32(+0xa0)
if !human: p *= 0.5; c *= 0.5;  (and p = 0 if the flag 0x570229 is on)
+0xa0 = 0
if p > rng_range(0, 1000000) * 1e-6:                  ; game RNG
    lim = 20 (14 from 1970, 17 from 1920 to 1969; only with version >= 0x2334)
    if rng_range(0, 100) < lim and 0x570229 == 0: train_crash   0x4ce730
    else:                                    train_breakdown 0x4ce4c0
else: theft test (6.4)
```
`rng_range(0, 100)` has 101 values: the crash chance is 20/101 (about 19.8%).

### 5.2 Probability (`train_breakdown_chance` `0x4cf030`) [V]
Thiscall: train, cells, `checks_age`. Returns f32 in ST0.
```
age = year - +0xbd
if checks_age and age < 1: return 0                  ; a new locomotive does not break down in the first year
x = f32(cells * reliability_rate[engine.+0x08])
if throttle > 85: x = ((throttle - 85) * 3 * (1/15) + 1) * x      ; 100% = x4 (version >= 0x232d)
else:              x = x * throttle / 85
x = f32(x);  x = f32(x / max(mod(0x27), 0.01))
mult = g > 0 ? (20g + 1)^2.3 : max(g, -0.03) * 10 + 1          ; train grade, without the (4g+1)
e = max(ftol(mult * +0xaf) - (engine.+0x2e + engine.+0x20), 0)
y = (e + 150) * x * 0.005                                       ; 150 extra t double the chance
if caboose (+0xbb & 2): y *= 0.75
y *= (age + 30) / 30                                          ; +33% at 10 years, +66% at 20
if age <= 0: y *= 0.3;  else if age <= 1: y *= 0.6
y *= oil < 1 ? 3 : (200 - oil) / 100                          ; half tank = x1.5
y = f32(y * 0.7)
(version >= 0x2334) year >= 1970: y = f32(y*0.7);  1920..1969: y = f32(y*0.85)
if players <= 1 and nowreck (0x574b74): return y * 0.0001
```
The `/nowreck` parameter (`game_init_paths` `0x465050`) or the `nowreck` cheat (`0x46c8a0`) **do not zero** the chance: they multiply it by 1e-4.

### 5.3 Consequences [V: scoreboard Crash, CrashHuman, Theft]
| | Breakdown `0x4ce4c0` | Crash `0x4ce730` |
|---|---|---|
| State | `+0xed = 1` | `+0xf2 = 1` |
| Duration | `rng_range(60, 120)` days (`* 1440` min) | `rng_range(30, 45)` days, then the train is **deleted** (`0x4d0ce0` -> `0x4cdd50`) |
| Penalty | `2000 / (n^0.66 + 4)` | `8000 / (n^0.66 + 4)` |

`n` = number of trains of the company (`company+0x27`). The penalty is taken from `company+0x4229` (minimum 0) and from the per-territory value `company+0x47a + terr*0x1ed` (i16, minimum -10000; territory of the locomotive's tile, or 1 off the track). Both also set `+0xa8 = 20` and set the minute of the locomotive `+0x3d` to `agora - 500`. A crash with game speed > 4 lowers the speed to 4 (command in the queue; only in the interface's company, which also loses the sound handle `+0xab`, receives the LNG message 0x8af and the sound `ENCRA61m`). At the end of the breakdown, `0x4d0400` clears `+0xed`/`+0xbc` and calls `0x4d59b0`. Theft (`0x4ceaa0`) uses the same penalty as the breakdown (`0x535690`), the crash that of `0x535510`.

### 5.4 The CRT rand in the trains
`0x4d0400`, `0x4d2360` and `0x4d29e0` call `crt_rand_range(0, 3)` only for sound: in the first two the result is discarded (`EAX` is overwritten right afterward, `0x4d07c4`/`0x4d07ec`, `0x4d253a`/`0x4d256f`); in `0x4d29e0` it chooses the sound variant (`+ 0x27`, index into `0x55e7b0`). It does not change the train, but it consumes the CRT state, which also draws the smoke written to the save (10.6). Breakdowns use the game RNG (`rng.md`, generator A).

## 6. Costs

### 6.1 Purchase (`train_create` `0x4cdf80`) [V: price]
`price = ftol(mod(0x1a) * mod(0x1b+t) * engine.price)`, stored at `+8` and posted to ledger 4 of the company (`0x4398d0`). `company+0x27 += 1`.

### 6.2 Monthly (`train_monthly_costs` `0x4d4390`, called by `sim_month_end`) [V]
```
age = year - +0xbd
if the company is not human: sand = oil = water = 100, throttle = 85
units = +0xa2 + +0xe1 * 200                          ; tons x cells + 200 per cell
fa = f32((age + 100) * 0.01)
fuel = ftol(mod(0x12+t) * mod(0x11) * fa*fa * (-units) * fuel_level[0x567d6d[t]] * engine.+0x24 * 0.005 * 0.35)
maint = ftol(mod(0x1b+t) * mod(0x15) * maint_level[0x567d6d[t]] * engine.+0x10 * (oil <= 1 ? 3 : 1)
             * f32(((age*4 + 100) * 0.01)^2) * (-1/12))
cars = ftol(mod(0x19) * (-200 * number of vehicles with cargo != 0x7f))
train_ledger_add(3, fuel); train_ledger_add(1, maint); train_ledger_add(2, cars)     ; 0x4d4200
+0xa2 = +0xe1 = 0
```
`fuel_level` ("fuel level") = `0x552ae8` `{1.15, 1.0, 0.85}`, `maint_level` ("maintenance level") = `0x552af4` `{1.05, 1.0, 0.95}`, indexed by `0x567d6d[type]` (game state; 1 = neutral). `train_ledger_add` (`0x4d4200`) adds the value to the train's accumulators (`+0xfd + 4*cat`, `+0x13d + 4*cat`, total `+0xb7`) and to the company's ledger (categories 1/2/3 -> ledgers 6/7/8).

Maintenance grows with `(1 + 0.04*age)^2` (x1.96 at 10 years, x3.24 at 20) and triples without oil; fuel grows with `(1 + 0.01*age)^2` and is proportional to the weight carried per cell.

### 6.3 Purchase window estimates (`0x4e3f90`) [S, D]
- Price = `mod(0x1a) * mod(0x1b+t) * price`; annual maintenance = `mod(0x15) * mod(0x1b+t) * maint_level * maint`.
- Annual fuel = `engine.+0x24 * fuel_level * mod(0x11) * mod(0x12+t) * (v * 0.7 + 40) * 0.5`, with `v = engine_fuel_speed(engine, company, throttle)` (`0x4d6030`) `= ftol((engine_max_speed(engine, +0x2e + 120, 0.0002, 0, 0, company, 0) >> 16) * throttle/85 * 1.8)`.
- With neutral modifiers these numbers **are** the Cost, Maint. and Fuel columns of table A-1 of the guide (appendix A, last column).

### 6.4 Train theft (`0x4cf390`, second branch) [V: scoreboard Theft, Arrest, TheftYear]
`c = f32((cells * 0.0005) * (pct(0x573e02) * 0.01))` (cells already halved for the AI); exits if `c <= 1e-5`. If there is a nearby city/station (`0x4021e4`), `k = dist(0x4f0cd0) - 2*level - 3`; if `k < 1` there is no theft, otherwise `c *= 1 + 0.1k`. `c /= (mod(0x21) + 1) * 0.5`; caboose: `c *= 0.4`. If `c > rng_range(0, 1000000) * 1e-6` and the train carries passengers or mail (cargo 0 or 1), there is a theft (`0x4ceaa0`) or, with `rng_range(0,100) < (mod(0x21)+1) * 0.1 * 100` (x1.3 with caboose), the thieves are arrested (messages 0x8b2/0x8b3).

Port details (`trainstep/motion.rs`): the city is `0x42fa30(x, y)` of the locomotive's tile (only places of type 0, or of type 2 off the water with industrial set 1), and it is only searched for if `c > 1e-5`; `k = int_dist(locomotive, place) - 2*place.+0x2c - 3`. The thieves table `0x573da2` is in the state block (`state + 0x38ba`, 4 entries of 0x18 bytes: name, flags `+0x15`, year `+0x16`); `0x573e02` is `state + 0x391a` and `0x573d9e` (i32) `state + 0x38b6`. Theft (`0x4ceaa0(train, 0)`): only if some car of class `+0x30 <= 1` carries a lot (all those lots are freed, `0x466a60`); `+0x69 = 0`, `+0xbc = 1`, `rng_range(30, 60)` days, `+0xa8 = 20`, penalty, and the thief draw (`rng_range(0, n-1)`) happens for any company (the LNG message 0x8b0/0x8b1 only for the interface's one). Arrest: the drawn thief gets bit 0, the news item (LNG 0x8b4) goes through `news_post` (`0x4a42f0`: `crt_rand_range(0, 10000)`, `0x5707bd = 1`, `0x5707be += 1`) in any company and `0x573e02 /= 3` (truncated). On 1 January (`sim_year_end` `0x4a50f2`), if `0x573e02 < 0x573d9e`: `0x573e02 = ftol(0x573e02 + max((base - pct) * 0.05, 1.0))`.

## 7. Aging
There is no forced obsolescence: age (`year - +0xbd`) only enters the formulas: speed -0.5% per year and effective weight +0.5% per year up to 50 years (4.2); breakdown chance `(age + 30)/30`, with 0 in the first year and x0.6 in the second (5.2); maintenance `(1 + 0.04 age)^2` and fuel `(1 + 0.01 age)^2` (6.2).

## 8. Differential verification
`crates/rt2-oracle/tests/trains.rs` builds trains and vehicles in the emulated memory (fake collection at `0x574c70`, random tiles and heights, `.data` tables with the fields of `0x471b10` filled in, random global modifiers) and compares with Rust references:

| Test | Function | Cases | Result |
|---|---|---|---|
| `track_grade_matches_original` | `0x4284e0` | 20,000 | ST0 bit-for-bit identical |
| `engine_speed_curve_matches_original` | `0x4cfea0` | 30,000 | identical (deterministic `pow` of `rt2_sim::fp::pow`, see below) |
| `engine_speed_reproduces_guide_table` | `0x4cfea0` | 4 engines x 5 columns | equal to table A-1 |
| `train_accel_step_matches_original` | `0x4d0400` (+ `0x4d00c0`) | 10,000 | speed and `+0x6d` identical |
| `breakdown_chance_matches_original` | `0x4cf030` | 10,000 | ST0 bit-for-bit identical |
| `breakdown_check_dice_match_original` | `0x4cf390` | 30,000 | outcome (nothing/breakdown/crash/theft/arrested) and RNG state identical; the consequences (`0x4ce4c0`, `0x4ce730`, `0x4ceaa0`) are stopped by a hook; with and without a nearby city (`0x4021e4`), human and AI |
| `train_monthly_costs_match_original` | `0x4d4390` | 10,000 | the three postings (+0xfd + 4 cat) identical, human and AI |
| `train_purchase_price_matches_original` | `0x4cdf80` (fragment `0x4ce30c..0x4ce359`) | 10,000 | `+8` identical |

**`pow` (`_CIpow` `0x51bab0`, static CRT)**: for finite `x > 0` it does `L = fyl2x(x, y)`, `r = frndint(L)`, `f = L - r` (sub at 53 bits), `s = 1 + f2xm1(f)` (add at 53 bits), `fscale(s, r)` (`0x51f120`); the branches (NaN, inf, zero, negative base) are not used by the game. `rt2_sim::fp::pow` reproduces this sequence in 128/256-bit integers (log2 by successive squarings, exp2 by Taylor, explicit 64- and 53-bit roundings), without libm. `crates/rt2-oracle/tests/pow.rs`: against the host's real x87 (same instruction sequence, CW 0x27f), 400,000 inputs from the game's domain (`0.98^(eff/p)` and `(20g+1)^2.3`): 10 differ in the last bit (1 ulp, rounding tie of the hardware's `f2xm1`/`fyl2x`) and 0 differ after the `ftol` of the speed formula; against `_CIpow` in Unicorn (which computes `fyl2x`/`f2xm1` with the host's `double`, up to 398 ulp of error) 0 of 100,000 differ after the `ftol`.

Details of operation order found by the oracle: the monthly fuel is `(mod(0x11)*mod(0x12+t)) * ((fa*fa) * -unid) * level * (fuel*0.005) * 0.35`; the maintenance constant `-1/12` is an `f32` (`0x537810`). In theft, `0x573e02` becomes `/3` after an arrest; the choice of the thief's name draws `rng_range(0, n-1)` with `n` = entries of `0x573db7` (stride 0x18) with `flags&2 && !(flags&1) && field_year <= current year`.

The tests use control word 0x27f (53 bits); with 24 bits rounding differences can appear as in `time.md`, section 3.

## 9. Differences from the manual and the guide
- **Prices**: table A-1 of the guide matches the `.data` in years, regions, price, maintenance and speeds for the original models, but differs for GP9 (EXE 235,000, guide 165,000), SD45 (280,000 vs. 360,000), E60CP (310,000 vs. 260,000), Eurostar (1,600,000 and maintenance 65,000 vs. 1,500,000 and 180,000), TGV-PSE (EXE 750,000/72,000, first year 1973) and TGV-Prototype (850,000, 1955-9999 in the EXE against 750,000, 1955-1983). The fuel in the guide also does not match for Thalys, Mag-Lev, Brenner, DB 18 201, the TGVs and Eurostar. Table 4-1 of the manual (appendix B) gets many cells wrong (fuel "330" for the first models, speeds such as Rocket 26 mph against 15 in the EXE). **The EXE wins** (appendix A).
- **Weight**: the guide says "50 t free, +200 t doubles the chance"; in the code the chance is linear in `e + 150`, with `e` = tons beyond locomotive + tender + `+0x20`: 150 extra t double it.
- **Grade**: the guide says "every 2% the weight quadruples"; in the code the weight is multiplied by `(20g+1)^2.3`: in speed, with the `(4g+1)g` adjustment, x2.3 at 2% and x4.5 at 4%; in the breakdown chance, without the adjustment, x2.2 and x3.9.
- **Age**: matches the guide (33% at 10, 66% at 20); the manual's "60% more than one of 5 years" does not. The locomotive does not break down in the first year and has 60% of the chance in the second.
- **Throttle**: matches (x4 at most, proportional below 85).
- **Oil, caboose, patch 1.53**: match (x3 empty, x1.5 half; -25%; -15% in 1920 and again in 1970, here x0.85 and x0.7; crash 20 -> 17 -> 14 in 101).
- **Nowreck**: does not eliminate crashes, divides the chance by 10,000.
- **Sand**: matches ("2% becomes 4%", the grade doubles when sand reaches 1).
- **Water**: "greatly reduced" = half the target speed for steam.
- **Aging**: matches (-0.5% speed per year, 10% at 20).

## 10. Full train step and map animations (`train_step` `0x4d0ce0`, `anim_object_step` `0x4283e0`) [V: save as oracle]

Function-by-function port in `crates/rt2-sim/src/trainstep/` (`mem.rs` raw record access, `motion.rs`, `geom.rs`, `anim.rs`, `path.rs`, `station.rs`). Verification: the Example save advanced 1 day in the clone is **identical** to the original's field by field (trains, cars, track pieces, `pool_80` reservations, structure chains, tiles, smoke `pool_78`, routes); at 7 days only the stations differ (weekly step `0x4bebf0`, outside this step) and the RNG state matches (`0x07a864a0`, one breakdown draw); at 30 days trains, cars and smoke are still identical (the differences come from the monthly/yearly hooks). Functions executed in one day of the Example, measured with `trace_save.py` (72 of 1139 of the call closure): see `re/pending/trainstep.toml`.

### 10.1 Structures

**Car** (`list_cars` `0x574c70`, 0x4f bytes): `+0`/`+2` i16 front/rear car (train list: `train+0` first, `train+4` last), `+4` i16 train, `+6` u16 vehicle id (key in the tile chain), `+8` vehicle type, `+9`/`+0xb` i16 tile, `+0xd`/`+0xf` i16 previous tile, `+0x11` i16 index in the route, `+0x13` stretch length and `+0x17` position in it (16.16), `+0x1b`/`+0x1f`/`+0x26` x, y (0..63 in the tile) and drawing direction (`0x4ca550`), `+0x23`/`+0x24` entry/exit direction, `+0x25` side of the track (0 single; 1/2 double track), `+0x2a` on the track, `+0x2d` cargo lot (0 = empty), `+0x31` stopped at the station's half-tile, `+0x32`/`+0x34` frame and distance of the wheel (`vehicle+0x31`), `+0x38`/`+0x39` frame and distance of the connecting rod (`vehicle+0x35`, steam only), `+0x3d` minute of the last smoke, `+0x41` distance to the next smoke, `+0x45` simulation nesting (does not touch the tile chain), `+0x47` waiting for reservation, `+0x48`/`+0x4a` reserved tile.

**Train route** (ring of 32 steps; pointers `+0x45` x u16, `+0x49` y u16, `+0x4d` entry direction u8, `+0x51` exit u8, `+0x55` bits u16; capacity `+0x59`, head `+0x5d`, count `+0x61`, allocated `+0x65`; stored as the train's "extras", `map-gam.md` 5.5). Step bits: `0x01` half-tile (the stretch is worth half; marks the station and the reversal), `0x06` double-track side (`0x536c4c[entry]` = {2,1,1,1,1,2,2,2} if the piece has `+0x23 & 1`), `0x08` stop (end of path). Bits 4-15 receive heap garbage from the pathfinder (10.7). Reserved interval `+0x97..+0x95` (−1 = nothing).

**Stops** (`+0x37`, `+0x3b` entries of 14 bytes, current `+0x3c` i8): `+0` u16 station, `+3` bits (`0x08` waypoint, `0x30` unload mode, `0xc0` wait: `0x40` half of the cargo cars full, `0x80` all), `+0xa`/`+0xc` i16 waypoint tile, `+2` and `+4..+9` requested cargoes.

**Track piece** (complements `terrain-track.md` 1.3): `+3` u16 head of the reservation list (`pool_80`), `+7`/`+9` u16 train owning track 1/2, `+0xb`/`+0xc` entry and `+0xd`/`+0xe` exit of the owner, `+0x17`/`+0x1b` wear (`+= +0xaf` at each entry of the locomotive), `+0x23 & 0x80` already traveled. **Reservation** (`pool_80` `0x574c80`, 5 bytes): `+0` exit, `+1` u16 train, `+3` u16 next.

**Tile chain** (`0x574c54`, 7 bytes; head at `tile+4`): `+0` type (1 animation, 2 car, 3 building, 4 station), `+1` u32 id, `+5` u16 next; sorted by descending type (`0x42e850` inserts after the last one of type `>=`); type 3 turns on `tile+2 & 0x10`.

### 10.2 Stretch geometry
`track_segment_length` (`0x4ca4e0`, entry `a`, exit `b`, side `k`): straight (`(a-b)&7 == 4`) 64 orthogonal / 90 diagonal; curve 80 (`k = 0`), otherwise 69 or 91 depending on `0x55c3d8[b + 8a]` (curve side) and `k`. `track_point` (`0x4ca550`, `a, b, pos, k` → x, y, direction): straight `x = ftol(pos*dx_f[a] + 0x536a08[3a+k])`, `y = ftol(pos*dy_f[a] + 0x536a68[3a+k])` (`dx_f`/`dy_f` f32 at `0x536ac8`/`0x536ae8`, ±0.7071 on the diagonal), direction `b`; curve: `(L, M, H) = (80, 64, 30)`, `(69, 56, 25)` or `(91, 73, 35)`, `u = M*pos/L` (pos limited to `0..L-1`, the excess continues in a straight line in the exit or entry direction), the coordinates come from the byte tables `0x536b8c`/`0x536b08`/`0x536b40` by `u` and by `M-1-u`, per octant (`switch(a)`), and the direction becomes `b` after `H`.

### 10.3 `train_step(train, dt, 1)`
```
if crashed and now >= +0xee: train_delete (0x4cdd50)                         ; not ported
if +0x9c == 0 (off the track): if it has stops, places (0x4d1bb0 + 0x413550)   ; section 12
if +0x9c:
    train_update_speed(train, now)                                              ; 10.4
    if moving (+0x99 == 0): if +0xa7 != 0: move   else: reserve(train, 1, 0, 5)
    else if +0x71 == 0 and depart_check(train): move                               ; 0x4d0a70
    move: tmp = f32(speed * 0.000625 * dt); +0xbf = ftol(tmp/dt)
          real = vehicle_advance_head(head, ftol(tmp)); d = f32(real); +0xc3 = now - dt
          for each car: r = vehicle_advance(v, ftol(d)); if r != d and v is the head: d = r
          trim_reservations(train) (0x4d0bc0); if speed > 0 and moving: train_breakdown_check
    for each car: car_smoke_step(v)                                           ; 10.6
+0xc3 = 0; if 0x574b84: 0x4d14b0 on all trains and clears                       ; not ported
```

### 10.4 Speed, stop and departure (`0x4d0400` in full)
The acceleration step (4.4) is computed before looking at `+0x99`; the target (4.3) now includes the structure classes: for each car on the track up to the first one in a curve, `tile+2 & 0x80` (bridge) gives the class `piece+0x11` and `tile+3 & 0x40` with `piece+5 & 8` gives class 3, the one of highest priority in `0x55c558` = {0,4,1,3,2} being kept; class 3 multiplies by 0.7 and class 1 by 0.45 and both turn on "restricted". When the train is stopped by breakdown/crash/`+0xbc` the target is 0 and "restricted" is not written: `0x4d0400` reads what was left in `[esp+0x18]`, which in `train_step` is the `esi` saved by the prologue of `0x412900` (the smoke of the last car of the previous train): a pointer, hence true (measured `0x02f3f10b` in the Example, train 9 broken down on 1878-01-17). The clone uses true.
```
if (+0xed or +0xbc) and now >= +0xee: clears both; 0x4d59b0 (end of the breakdown, 10.9)
if +0x71 != 0 and now < +0x71: +0x6d = now; end
target, tau2 (as in 4.4)
if moving: elapsed = +0x6d ? now - +0x6d : 0
else:   +0x69 = 0
         while +0x71 != 0 and +0x71 < +0x6d:          ; the departure is delayed by one step
             if +0x9a in {3,4,6}: station_work (0x4d18b0, 10.5)
             (exit if +0x71 == 0, +0x71 >= +0x6d or +0x3c < 0)
             +0x9a == 9: +0x71 = 0; 0x4d2c10 (end of customs)   +0x9a == 2: 0x4d1bb0 (10.9)
             else: if the stop is not a waypoint, the head is at its station and the wait mode is
                    0x40/0x80 and there are fewer loaded cars (+0x2d) than requested: +0x9a = 4; end
                    if depart_check: elapsed = now - +0x71; +0x71 = 0; if +0x3c == 1: +0xe5 = now
                        crt_rand_range(0, 3) (sound; 0x49b610 is the distance to the camera, stateless)
                        +0xc7 = now; +0xa6 = 1; leaves the loop for the acceleration step
                    else end
speed += ftol(clamp(elapsed, 0, tau2) / div * (target - speed)); +0x6d = now
```
`depart_check` (`0x4d0a70`): false if `+0x9a == 7` and `+0x92`, or `+0xa7 == 0`, or no stops; if `route_blocked` (`0x4d3e30`: some step of `+0x97..+0x95` in conflict, or nothing reserved) sets `+0x9a = 1`; with `+0x9b`, also tests the step after `+0x95`; then `reserve(train, 0, 0, 0)`, and if `+0x9a` stayed 0 moves the head one unit (`0x415040(head, 0x10000)`) and returns true.

**Track ownership** (`reserve` `0x4d3c80`, `train, stopped, b9b, state`): `state == 0` with `+0xfb ∉ {0,1}` becomes `state = +0xfb, stopped = 1, +0x71 = +0x6d + 1000`; stores `+0x9a = state`, `+0xfb = 0`, `+0x9b`; if `+0x99` changes, walks `+0x97..+0x95`: when moving it occupies `piece+7` (if free or already its own with the same exit) or, on double track, `piece+9`, storing entry/exit; when stopping it releases those that are its own. **Conflict** (`0x416050`, tile piece, train `id`, `a`, `b`): for each owner `h != id` of tracks 1 and 2 (2 only on double track): on double track, if `(exit_h - b) & 7 ∈ 2..6`, there is a conflict only if the two paths cross in the tile (comparison of the arcs `2a, 2b+1` with those of the owner) and never if the piece's mask is only `{a, b}`; otherwise there is a conflict; in a conflict, if the train's priority (`+0xa8 - 1`) is `< 1` or lower than the owner's, it returns blocked; otherwise it stops the owner (`reserve(owner, 1, 1, 1)`).

**Reserved interval** (`0x4d0bc0` → `0x4d3950`): the front is the head's step (+1 if it passed half the length); the back is the step of the last car on the track (skipping those waiting for a reservation) set back by half a length. `0x4d3950` extends or retracts `+0x95` and `+0x97` step by step; each new step stacks a reservation (`0x4d36a0`: stores `(exit, id)` in `pool_80` at the head of the piece's list and, if the train is moving, occupies the track as in `reserve`) and each step dropped removes it (`0x4d3770`, which releases the track if no reservation of its own remains on it).

### 10.5 Car movement and station
`vehicle_advance_head` (`0x415040`): copies the head's record, increments `+0x45` and simulates the advance of `dist + half length`: on a normal stretch it asks for the next step (`0x414dd0`: extends the route if needed, tests conflict (`0x415ff0` with the track side) and, if free, enters; otherwise `reserve(train,1,1,1)`); on a marked half-tile, it stops in the middle if it is the station of the current stop; otherwise it continues (`0x412ff0`). If the step fails: `reserve(train, 1, 1, 7)`. Returns the possible distance and **restores the record**; reservations, route and counters touched along the way remain.
`vehicle_advance` (`0x4147e0`): car off the track → `0x413550` (puts the car one coupling behind the one in front, when the route there is free). Steam locomotive with `+0xbf != 0`: advances in pieces of `+0x41` and releases a puff of smoke every `0x60000` (6 units) with the minute `+0xc3 += piece / +0xbf`. Loop over stretches as above; on reaching the middle of the station tile of the current stop the head calls `train_arrive` (10.9). At the end: wheel and connecting rod, and `track_point`.
`route_step` (`0x412ff0`): extends the route if the car is on the last step (`0x4cf8c0`). The head tests the next step (blocked → `reserve(1,1,1)`, failure), occupies the track (`reserve(0,0,0)`), stores the territory of the new tile in `+0xf3`; if `+0x94 == 0` it consumes: `+0xa2 += +0xaf`, oil `-= 0.5`, water `-= 1.2`, sand `-= |grade| * 140` (grade = 4.1, full x87); a station with services `+0x49` & `0x400`/`0x800`/`0x200000` fills sand/water/oil (100); redoes the track side of the step. Every car (outside simulation) leaves the old tile's chain and enters the new one's (type 2, id `+6`); the last car shortens `+0x61` to `steps ahead + 8`; the head calls `train_enter_tile` (`0x4d5370`: `+0x7d`, `+0xa0`, `+0xe1`, wear, `+0x23 |= 0x80`, priority `+0xa8 = +0xa7` (+4 on own track) if the throttle > 65, count per owner `+0x81..+0x8a` or own `+0x7f`; `+0xa8 = 20` if broken down).
`station_work` (`0x4d18b0`): at the stop's station, each empty cargo car tries to load (`0x414580`: if the station has lots of the cargo waiting, `+0x61[c] != 0`, takes one with `station_load_lot` `0x4bf260`; the generic car, which draws the cargo with `rng_range(0,5)`, is not ported); each load adds 2880 min (x0.5 with service `+0x49 & 8`, x0.75 with `& 0x10`, divided by `effect(0x29)`) to `+0x71` and `+0x9a = 3`; redoes `+0xaf` (total weight) and `+0xb3` (cars).
`station_load_lot` (`0x4bf260`, station, cargo, car): the oldest lot (`+7` lowest below `max(agora+1, 1999999999)`, strict) of the cargo, not yet loaded (`+3 == 0`), in the piles (`+0x4d`, by `lot+0xf`) of the industries of the catchment (links `+0x3d`/`+0x41`, only the outputs with `+0x8b[slot] != 0`), or dropped at the station (`+0x4be`, by `+0x13`); stores origin station (if 0), car (`+5`) and load minute (`+0xb`); if it was not dropped, `industry+0x8b[slot] -= 1`; `0x468b40` discounts `+0x61[c]` of the stations linked to the industry (or of the station where it was dropped).

### 10.6 Smoke and animations (`pool_78`, 0x23 bytes)
Record: `+0` state (1 drift, 2 stopped), `+1` frame, `+2` sequence (record of `SMOKE.imb`; engine `+0x32`), `+3`/`+5` u16 tile, `+7`/`+8` x/y, `+9` u16 height, `+0xb`/`+0xc` i8 and `+0xd` u16 initial position, `+0xf` birth minute, `+0x13`/`+0x17`/`+0x1b` f32 drift per age unit, `+0x1f` f32 frames per unit (1 unit = 2160 min). `anim_object_step`: `t = f32((agora - birth) * f32(1/2160))` (unsigned subtraction), `frame = ftol(t * +0x1f)`; if `frame >=` k of the group `header[3]` of the record (11 in all records of `SMOKE.imb`, bank `0x567a1c`) it deletes (leaves the chain, type 1); otherwise position = start + `t` * drift.
`car_smoke_step` (`0x412900`): steam (`vehicle+0x2b`) of a train that is not broken down/crashed releases a puff every `engine+0x36` minutes (382..997); the head of a broken-down/crashed train every `max(30, ftol(50/length*100))` (x0.7 crashed); maximum delay 3000 min. `car_smoke_puff` (`0x412a90`): `+0x41 = 0x60000`, `+0x3d = minute`; zeroed record, state 1, frame 0xff, height `vehicle+0x2d` (0 broken down), position `track_point(pos>>16 + vehicle+0x2c + vehicle+0x26)` (with CRT draw `[0, length] - length/2` x0.7 if broken down/crashed) adjusted to the neighboring tile; drifts `crt[-2000,2000]*0.001` (x, y), `crt[25,35]*2` (height), `crt[3500,5000]*0.001` (frames); broken down: sequence 6 and x0.8; crashed: `crt[0,100] < 30` → state 2 without drift, sequence 8, height x0.2 and `+0xd = crt[0,8]`, otherwise sequence 6, x0.8 and `crt[8,16]`; enters the tile chain and runs `anim_object_step` once. Since the smoke is stored, the **CRT rand is part of the save's state** (corrects 5.4): the clone seeds it together with the game RNG.

### 10.7 Pathfinder (`0x4cf8c0` → `track_pathfind` `0x460850`, train mode)
`train_route_extend` (`0x4cf8c0`): with no stops or with a previous failure (`+0x92` without `+0x93`) it does not try; space = `32 - +0x61`; origin = last step of the route (or the head's tile); destination = tile of the stop (waypoint `+0xa/+0xc` or station `+0xa/+0xe`); if origin == destination it moves on to the next stop (`train_set_stop` `0x4d1630`: zeroes `+0x71` if not loading, `+0x7b..+0x81`, `+0xcb = -1`, `0x4d5370`, `+0x92/+0x93`, `+0xd` of the cars, `+0x2f`) and tries again. Success: `+0x7b = +0x7d + length`, `+0x92 = +0x93 = 0`; failure: `+0x92 = 1`.
Uniform-cost search from origin to destination over the edges of the pieces: node = (tile, direction pointing to the parent); bucket queue (`0x4fa140`, width 4, each bucket sorted by cost, new before those of equal cost, removal starting from the bucket of the last cost); best cost per (tile, direction) (`0x462690`: only pushes if strictly better); old entries in the queue are expanded again. Seeds: with an initial direction (entry of the last step) the tile itself with cost 1, otherwise the neighbors of each edge of the piece with cost `c+1`. Expansion of (tile, d): edges `(d+3)&7`, `(d-4)&7` (ahead), `(d-3)&7` and `d` (U-turn), each if the piece has it; cost (`0x463b30`, train mode) 2 orthogonal / 3 diagonal on company track (6/9 on others'), x3 on the U-turn. Limits: the map minus a 3-tile margin if the playable rectangle (`state+0x3896..+0x38a2`) is interior. An electric train only passes through pieces with `+0x23 & 0x10`; a company with `+0x422e == 0` only through territories with `company+0x479+terr*0x1ed & 1` (or water).
Reconstruction from destination to origin (the origin is accepted if the initial direction does not make 90° with the last step); copy to the ring from the end to the start, without the origin when the route already exists: clears bits 0 and 3, marks the last step with `1|8`, and when the ring's previous step is the next tile of the path (U-turn) it marks `1`, inverts the exit and inserts a copy of the tile with the entry inverted. Bits 4-7 and 14-15 of each step receive the C/D arrays of the build mode, which in train mode are uninitialized `malloc` memory (garbage; `rt2-savediff` masks them).

### 10.8 Fidelity
- Deterministic with two generators: the game RNG (breakdowns, generic cargo) and the CRT rand (smoke and sound: `crt_rand_range(0,3)` on departure and on arrival, always consumed; if the camera were near, the sound would play and could consume more — the oracle does not render, and the clone assumes the sound is off).
- Verification by snapshots of the original (`docs/dynamic-analysis.md` 6, `crates/rt2-sim/tests/trainstep_snapshots.rs`): `train_step` at two instants (days 37 and 74 of the Example), the two arrivals with delivery in the first 120 days, loading at the station, leaving the station, monthly costs and yearly step: identical, including the final states of the two generators.
- Breakdown, crash, theft and arrest events (`0x4ce4c0`, `0x4ce730`, `0x4ceaa0`, `0x4cf390`) and arrival message / speed record (`0x46abf0`) ported via emission of `GameMessage` (`TrainBreakdown`, `TrainCrashed`, `TrainRobbed`, `ThievesArrested`, `TrainArrived`). Remaining not ported: generic car of `0x414580`, consist change in `0x4d1bb0`, lot dropped for transfer (`0x4beba0`, `0x4beb20`), lot that returns to the pile (`0x4bf760`), `industry_receive_cargo` (`0x40b250`), sound of the viewed company (`0x4d0870`), `0x4d14b0`, `train_delete`, placement of a new train (`0x4d1bb0` off the track and the head branch of `0x413550`), the branches of the flag `0x570229`.
- Pathfinder build mode (`param_7 != 0`, used by the AI and the player) is left for the construction spec.

### 10.9 Arrival, unloading and revenue (`0x4d29e0`, `0x4d2c10`) [V: snapshots]
```
train_arrive(train):                                            ; 0x4d29e0
    crt_rand_range(0, 3)  (sound variant); station = current stop; station+0x4bb = 1
    for each cargo car i: +0x47 = 1
        if car_should_unload(i) and has a lot: (R, _, ind) = car_deliver_lot(estimate)
            origin industry of the lot in a different region (territory +0x2a) from the station (without option 0x570239),
            or delivery to a port (type 0x1c): wait += 0x2d00 (0x1680 with customs, station +0x49 & 0x200)
    wait ? (+0x69 = 0; reserve(1, 0, 9); +0x71 = +0x6d + wait) : train_arrival_settlement(train)
car_should_unload(i) (0x4d2720): never at a waypoint or with 0x570236; mode = stop+3 & 0x30 >> 4;
    mode 1 and the station does not demand the cargo (0x4d2590): stays (transfer); empty car or station that
    demands the cargo (+0x195[c]): unloads; otherwise looks for a next stop that demands the cargo and is not the
    lot's origin (sandbox 0x570227: always finds one); mode 2, or mode != 3 without such a stop: unloads;
    mode 3: only if the requested cargoes (+2, +4..) equal to c <= previous cars loaded with c
train_arrival_settlement(train) (0x4d2c10):
    reserve(1, 0, 2); waypoint: +0x71 = +0x6d and end
    +0xe9 = f32((now - +0xe5) * f32(1/483840)) [/ stops if stop != 0 and +0xe9 == 2.0], minimum 0.5
    origin region = station +0x9e (if valid) +0x4ad
    for each cargo car: transfer (0x4d2590) → +0xf5/+0xf7 and dropped lot (0x4beba0, not ported)
        unloads → R = car_deliver_lot(delivery): passengers (cargo 0), mail (1) or cargo; fee of $2000
        at the previous station and the current one
    +0x71 = +0x6d + ftol(((n+1)*2880 [x0.5 service 8 | x0.75 service 0x10]) / max(effect(0x29), 0.1))
    fees credited to the station owners (ledger 2); deducted if the owner is another
    net = max(0, gross - discounts); each track owner in the list +0x81 (active, +0x16e) receives
    net * f32(share/total) (ledger 4); the company posts ftol(portion / f32(gross) * f32(net * f32(own/total)))
    to 0x65 (passengers, ledger 0), 0x66 (mail) and 0x67 (cargo, ledger 1) via train_ledger_add; +0xb7 = 0
    speed = now > +0xc7 ? ftol(140000 * +0x7d / (now - +0xc7) + 0.5) : 30
    company_delivery_stats(company, n, +0x7d*n*10, speed, origin region, destination region, cargoes) (0x43bde0:
        counters +0x192..+0x1a6, per region pair +0x47e.. and per cargo +0x4c2.., territory +0x52/+0x54,
        globals 0x573d05..0x573d19)
    message 0x46abf0 ported via GameMessage::TrainArrived (speed record if +0x15c + 5 <= speed && train+0x29 == 0 && n > 0); otherwise company+0x15c = max(+0x15c, speed)
    +0x9e = station; redoes +0xaf/+0xb3; +0xbb &= ~0x20
```
`car_deliver_lot` (`0x414510`) calls `cargo_delivery_revenue` (`0x4bf760`, cargo.md 4) and, on delivery, zeroes `+0x2d`. The effects of the delivery follow cargo.md 4.8, plus: the origin industry's delivery counter (`+0x63 + output slot`, `0x468470`) goes up when the base revenue is not 0 and the cargo was accepted by demand; the lot is freed (`lot_free` `0x466a60`: leaves the industry's pile, the station's list and the car). At the station (state 2) `0x4d1bb0`: the AI chooses the cars' cargoes (`0x4d8db0`: cargo with no lot waiting gives way to the waiting cargo of highest price level at the next station); if the cars match the requested consist, state 6 and `station_work`; the car exchange (`0x4d0fa0`, `0x414220`) follows step 1 of 12.
Breakdown (`0x4ce4c0`): `+0xed = 1` for `rng_range(60,120)` days, `+0xa8 = 20`, the locomotive's smoke restarts (`+0x3d = agora - 500`) and the company loses `2000 / (n^0.66 + 4)` (`n = +0x27`) of reputation in `+0x4229` (minimum 0) and in the tile's territory (`+0x47a + terr*0x1ed`, minimum -10000). For the viewed company, the original also puts the sound in a loop (`0x4d0870`: sound handle in `+0xab`, bit `0x10` of `+0xbb`) and changes the view (`state+0x2e`/`+0x32`): interface artifacts written to the save that the clone does not reproduce. End of the breakdown: `0x4d59b0` redoes the priority `+0xa8`.
Month and year: `train_monthly_costs` (`0x4d4390`, 6.2) with the price levels from the header (`0x567d6d[type]`) and `train_year_step` (`0x4d4620`: `+0x11d..` ← `+0x10d..`, `+0x10d..` ← `+0xfd..`, clears `+0xfd..+0x10d`).

## Open items
- Maximum number of cars per train (the consist UI was not read; the test uses up to 8 vehicles).
- Structure classes 1 and 3 in `0x4d00c0` (list `0x574c84`, field `+0x11`, probably bridges/stations) and the meaning of `+0xbc`.
- Global flags `0x574c08` (doubles the target speed), `0x570229` (no breakdowns for the AI, no crashes; cargo 0x11) and `0x5748fc` (turns off breakdowns): origin not identified.
- `0x567d6d[type]` (fuel price level per type) and what changes it.
- Refilling of sand, oil and water at the stations; rule of `+0xa7`/`+0xa8` (sound/throttle state).
- Names of cargo types 44/45 (restaurant/caboose by vehicle name).
- `0x43c030`: confirm that `player+0x122` means "human".
- Real x87 precision in the game (tested only at 53 bits).

## Appendix A. `engine_table` (`0x53cec0`), values from `.data`
"Conf." = reliability class; "Engine+tender t" = `+0x2e` computed as in `0x471b10`; "Fuel/yr" = purchase window estimate (6.3) with neutral modifiers. Years of engine 3 (TGVx) before the adjustment of `0x477a60`.

| # | Name (lng) | +0 | Years | A/E/W | Conf. | Price | Maint./yr | mph | Power | Accel. | Free t | Fuel | Type | Engine+tender t | Fuel/yr (calc.) |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 0 | Stephenson Rocket | 1 | 1829-1851 | AEW | 4 | 16000 | 6000 | 15 | 4 | 50 | 10 | 321 | steam | 60 | 7992 |
| 1 | 2-4-0 John Bull | 1 | 1831-1853 | AEW | 4 | 23000 | 7000 | 25 | 4 | 43 | 10 | 330 | steam | 60 | 9256 |
| 2 | 0-4-0 Dewitt Clinton | 1 | 1833-1855 | AEW | 3 | 18000 | 5000 | 20 | 7 | 50 | 15 | 250 | steam | 60 | 7187 |
| 3 | TGVx | 1 | 1973-9999 | -EW | 4 | 850000 | 80000 | 155 | 7 | 27 | 80 | 680 | electric | 30 | 71672 |
| 4 | 4-2-0 Prussian | 1 | 1837-1857 | AEW | 4 | 35000 | 8000 | 30 | 5 | 49 | 20 | 333 | steam | 60 | 10622 |
| 5 | 3-Truck Shay | 1 | 1882-1930 | AEW | 7 | 43000 | 17000 | 15 | 50 | 41 | 50 | 634 | steam | 60 | 18227 |
| 6 | 0-4-0 A3 | 0 | 1865-1910 | A-W | 7 | 67000 | 8000 | 30 | 13 | 46 | 45 | 448 | steam | 60 | 16172 |
| 7 | 4-4-0 American-C | 1 | 1848-1885 | AEW | 6 | 46000 | 5000 | 42 | 6 | 40 | 20 | 330 | steam | 60 | 12606 |
| 8 | USRA 0-6-0 | 1 | 1918-1942 | AE- | 7 | 90000 | 13000 | 40 | 15 | 42 | 110 | 674 | steam | 60 | 29993 |
| 9 | USRA 0-8-0 | 1 | 1930-1948 | AEW | 6 | 98000 | 18000 | 45 | 23 | 37 | 50 | 697 | steam | 60 | 32236 |
| 10 | 2-6-2 Prairie | 1 | 1912-1953 | AEW | 7 | 85000 | 11000 | 60 | 10 | 37 | 60 | 650 | steam | 60 | 34157 |
| 11 | 4-6-0 Ten-Wheeler | 1 | 1892-1911 | AEW | 4 | 66000 | 11000 | 50 | 9 | 37 | 45 | 477 | steam | 60 | 21727 |
| 12 | 2-8-0 Consolidation | 1 | 1877-1905 | AEW | 7 | 51000 | 8000 | 40 | 10 | 36 | 45 | 480 | steam | 60 | 19512 |
| 13 | 4-4-2 Atlantic | 1 | 1902-1929 | AEW | 6 | 93000 | 18000 | 80 | 6 | 20 | 20 | 797 | steam | 60 | 43556 |
| 14 | 4-8-0 Mastodon | 1 | 1890-1911 | AEW | 3 | 60000 | 13000 | 45 | 12 | 45 | 30 | 525 | steam | 60 | 22995 |
| 15 | 4-6-2 Pacific | 1 | 1908-1945 | AEW | 5 | 119000 | 21000 | 95 | 8 | 28 | 20 | 970 | steam | 60 | 62516 |
| 16 | 4-6-4 Hudson | 1 | 1937-1953 | AEW | 5 | 210000 | 25000 | 90 | 16 | 36 | 30 | 775 | steam | 60 | 54017 |
| 17 | 2-6-0 Camelback | 1 | 1905-1932 | AEW | 8 | 75000 | 9000 | 30 | 30 | 42 | 30 | 400 | steam | 60 | 15000 |
| 18 | 2-6-0 Mogul | 1 | 1895-1915 | AEW | 5 | 83000 | 12000 | 50 | 10 | 29 | 30 | 556 | steam | 60 | 25131 |
| 19 | 2-8-2 Mikado | 1 | 1919-1950 | AEW | 7 | 133000 | 32000 | 55 | 33 | 28 | 30 | 985 | steam | 60 | 51072 |
| 20 | 4-4-0 D16sb | 1 | 1914-1934 | AEW | 8 | 65000 | 9000 | 45 | 12 | 43 | 30 | 480 | steam | 60 | 21024 |
| 21 | 4-4-4-4 T-1 | 1 | 1945-9999 | A-W | 7 | 284000 | 28000 | 85 | 16 | 20 | 40 | 1157 | steam | 60 | 78213 |
| 22 | 4-6-4 J3A Streamliner | 1 | 1938-1955 | AEW | 3 | 255000 | 28000 | 103 | 12 | 25 | 72 | 1418 | steam | 60 | 112234 |
| 23 | 4-8-4 Daylight | 1 | 1937-1952 | AEW | 4 | 230000 | 30000 | 80 | 22 | 33 | 30 | 966 | steam | 60 | 63611 |
| 24 | 4-8-8-4 Big Boy | 1 | 1941-1955 | A-- | 4 | 375000 | 75000 | 68 | 49 | 24 | 120 | 1420 | steam | 60 | 88040 |
| 25 | 4-6-0 Class B12 | 1 | 1923-1939 | AEW | 6 | 146000 | 14000 | 71 | 8 | 19 | 30 | 593 | steam | 60 | 32407 |
| 26 | 2-10-0 Class 13 H | 1 | 1917-1940 | -EW | 7 | 102000 | 36000 | 40 | 30 | 28 | 30 | 1074 | steam | 60 | 46289 |
| 27 | 0-10-0 Class G10 | 1 | 1910-1939 | -EW | 5 | 98000 | 38000 | 50 | 10 | 27 | 130 | 981 | steam | 60 | 50521 |
| 28 | Class A4 Mallard | 1 | 1935-1955 | -EW | 4 | 200000 | 19000 | 126 | 6 | 26 | 65 | 656 | steam | 60 | 55136 |
| 29 | Trevithick-1 | 1 | 1800-1835 | -E- | 1 | 10000 | 6000 | 10 | 4 | 50 | 30 | 321 | steam | 60 | 7543 |
| 30 | Dash-9 | 1 | 1993-9999 | AEW | 7 | 478000 | 18000 | 70 | 40 | 28 | 30 | 1116 | diesel | 30 | 68410 |
| 31 | F3A+B | 1 | 1945-1968 | AEW | 6 | 265000 | 16000 | 85 | 17 | 22 | 100 | 728 | diesel | 60 | 52015 |
| 32 | F9 | 1 | 1949-1970 | AEW | 6 | 337000 | 18000 | 110 | 18 | 28 | 25 | 788 | diesel | 30 | 63749 |
| 33 | GP18 | 1 | 1958-1975 | AEW | 8 | 245000 | 15000 | 83 | 33 | 26 | 35 | 799 | diesel | 30 | 55131 |
| 34 | GP9 | 1 | 1954-1980 | AEW | 7 | 235000 | 11000 | 71 | 25 | 29 | 35 | 788 | diesel | 30 | 48028 |
| 35 | SDP40 | 1 | 1973-1989 | AEW | 4 | 292000 | 18000 | 103 | 19 | 25 | 30 | 797 | diesel | 30 | 61966 |
| 36 | SD45 | 1 | 1972-1994 | AEW | 5 | 280000 | 21000 | 65 | 30 | 29 | 30 | 623 | diesel | 30 | 36009 |
| 37 | Alco PA-1 | 1 | 1946-1990 | AEW | 5 | 210000 | 16000 | 90 | 18 | 29 | 30 | 750 | diesel | 30 | 52800 |
| 38 | Class 232 | 1 | 1997-9999 | AEW | 8 | 492000 | 35000 | 75 | 34 | 18 | 30 | 1133 | diesel | 30 | 72625 |
| 39 | AMD-103 | 1 | 1993-9999 | A-- | 6 | 425000 | 25000 | 105 | 14 | 15 | 30 | 1143 | diesel | 30 | 88068 |
| 40 | FP45 | 1 | 1968-9999 | AEW | 6 | 366000 | 14000 | 106 | 8 | 26 | 60 | 865 | diesel | 30 | 65740 |
| 41 | V200 | 1 | 1959-1985 | -EW | 4 | 160000 | 19000 | 87 | 22 | 24 | 30 | 773 | diesel | 30 | 53878 |
| 42 | Class 1020 | 1 | 1941-1981 | -EW | 8 | 119000 | 18000 | 56 | 29 | 22 | 30 | 410 | electric | 30 | 21545 |
| 43 | Class 1045 | 1 | 1927-1950 | AEW | 6 | 95000 | 6000 | 40 | 32 | 22 | 30 | 270 | electric | 30 | 11636 |
| 44 | E656 FS | 1 | 1975-1995 | -EW | 6 | 226000 | 17000 | 93 | 14 | 30 | 30 | 536 | electric | 60 | 37734 |
| 45 | E 69 | 1 | 1955-1970 | -EW | 4 | 86000 | 8000 | 31 | 65 | 19 | 30 | 330 | electric | 30 | 12837 |
| 46 | Ee 3/3 | 1 | 1923-1948 | AEW | 7 | 47000 | 7000 | 31 | 40 | 46 | 30 | 311 | electric | 30 | 11880 |
| 47 | Ae 8/14 | 1 | 1939-1955 | -EW | 6 | 210000 | 24000 | 68 | 50 | 22 | 30 | 786 | electric | 60 | 47906 |
| 48 | Be 4/6 II | 1 | 1920-1950 | -EW | 8 | 61000 | 11000 | 35 | 18 | 21 | 60 | 368 | electric | 30 | 14701 |
| 49 | Class E111 | 1 | 1974-9999 | AEW | 7 | 390000 | 17000 | 85 | 38 | 30 | 30 | 540 | electric | 30 | 38016 |
| 50 | Class E18 | 1 | 1936-1966 | -EW | 7 | 97000 | 16000 | 93 | 8 | 21 | 30 | 422 | electric | 30 | 27493 |
| 51 | Penn. E44 | 1 | 1960-1985 | AEW | 5 | 370000 | 22000 | 70 | 28 | 23 | 30 | 623 | electric | 30 | 37971 |
| 52 | E60CP | 1 | 1973-1998 | A-- | 5 | 310000 | 19000 | 85 | 21 | 18 | 30 | 557 | electric | 30 | 38043 |
| 53 | GG1 | 1 | 1935-1970 | A-W | 9 | 285000 | 19000 | 100 | 20 | 27 | 30 | 557 | electric | 30 | 42721 |
| 54 | Shinkansen Bullet | 1 | 1966-2002 | -EW | 6 | 650000 | 66000 | 130 | 8 | 5 | 30 | 800 | electric | 30 | 66680 |
| 55 | Thalys Bullet | 1 | 1994-9999 | AEW | 5 | 1000000 | 78000 | 186 | 8 | 7 | 70 | 1010 | electric | 30 | 122361 |
| 56 | 2-4-0 Vulcan | 1 | 1872-1900 | AEW | 4 | 32000 | 4000 | 30 | 7 | 44 | 30 | 190 | steam | 30 | 6393 |
| 57 | 4-4-0 8-Wheeler | 1 | 1868-1903 | AEW | 6 | 59000 | 5000 | 48 | 7 | 38 | 35 | 420 | steam | 60 | 17808 |
| 58 | 1-3 BoBo | 1 | 1895-1935 | AEW | 3 | 85000 | 6000 | 55 | 12 | 40 | 30 | 680 | electric | 30 | 33116 |
| 59 | Class 55 Deltic | 1 | 1961-1981 | -EW | 8 | 480000 | 15000 | 100 | 19 | 35 | 30 | 680 | diesel | 30 | 52155 |
| 60 | Mag-Lev TBX-1 | 1 | 2008-9999 | AEW | 6 | 2500000 | 200000 | 280 | 7 | 3 | 70 | 1800 | electric | 30 | 305639 |
| 61 | 4-2-2 Iron Duke | 1 | 1855-1895 | AEW | 4 | 78000 | 9000 | 54 | 7 | 41 | 30 | 680 | steam | 60 | 30736 |
| 62 | Eurostar | 1 | 1994-9999 | -EW | 8 | 1600000 | 65000 | 175 | 12 | 9 | 30 | 850 | electric | 30 | 96135 |
| 63 | DB 18 201 | 1 | 1998-9999 | AEW | 6 | 400000 | 75000 | 120 | 18 | 15 | 70 | 1600 | steam | 60 | 144560 |
| 64 | Brenner | 1 | 1999-9999 | AEW | 7 | 1250000 | 170000 | 140 | 30 | 28 | 30 | 680 | electric | 30 | 69292 |
| 65 | TGV | 1 | 1973-9999 | -EW | 5 | 750000 | 72000 | 155 | 7 | 19 | 30 | 880 | electric | 30 | 81664 |

## Appendix B. Cars (`vehicle_type_table`, kind 2)
Locomotives (kind 0) and tenders (kind 1) occupy the remaining records; their weight enters `+0x2e` of the engine. Short cargo names only exist for indices 0..32 (`.lng` 776..808); 33..43 (`fmet*` cars) are left as `(?)`.

| Type | Name | Cargo (idx, lng 776+idx) | Empty t | Full t | Years |
|---|---|---|---|---|---|
| 88 | fdin1 | 44 (restaurant) | 10 | 15 | 1846-1892 |
| 89 | fdin2 | 44 (restaurant) | 20 | 30 | 1893-1920 |
| 90 | fdin3 | 44 (restaurant) | 25 | 40 | 1921-9999 |
| 91 | fdin3 | 44 (restaurant) | 25 | 40 | 9999-9999 |
| 92 | falum | 20 alm | 15 | 45 | 1800-9999 |
| 93 | FAUTO | 8 aut | 30 | 45 | 1800-9999 |
| 94 | FBAUX | 29 bax | 25 | 65 | 1800-9999 |
| 95 | FCATT | 5 ctl | 15 | 30 | 1800-9999 |
| 96 | FCEMT | 9 cmt | 15 | 30 | 1800-9999 |
| 97 | fchem | 15 chm | 25 | 40 | 1800-9999 |
| 98 | fcoal | 18 coa | 25 | 65 | 1909-9999 |
| 99 | fcoff | 21 cof | 20 | 50 | 1911-9999 |
| 100 | fcott | 11 cot | 20 | 55 | 1902-9999 |
| 101 | fdies | 30 dsl | 20 | 45 | 1912-9999 |
| 102 | ffert | 16 frt | 20 | 35 | 1800-9999 |
| 103 | FFOD1 | 10 fod | 10 | 25 | 1800-1900 |
| 104 | ffod3 | 10 fod | 20 | 45 | 1901-9999 |
| 105 | fgud1 | 7 gds | 10 | 25 | 1800-1940 |
| 106 | fgud3 | 7 gds | 15 | 50 | 1941-9999 |
| 107 | fgrai | 19 grn | 20 | 40 | 1890-9999 |
| 108 | FGRAV | 26 gvl | 25 | 65 | 1907-9999 |
| 109 | fhazd | 17 wst | 20 | 45 | 1800-9999 |
| 110 | FORE_ | 27 irn | 15 | 45 | 1896-9999 |
| 111 | flogs | 3 log | 10 | 45 | 1893-9999 |
| 112 | flumb | 2 lmb | 15 | 40 | 1895-9999 |
| 113 | FMAL1 | 1 mal | 10 | 15 | 1800-1897 |
| 114 | FMAL2 | 1 mal | 20 | 30 | 1898-1925 |
| 115 | fmal3 | 1 mal | 25 | 40 | 1926-9999 |
| 116 | FMLK1 | 4 mlk | 15 | 30 | 1800-1909 |
| 117 | fmlk3 | 4 mlk | 20 | 45 | 1910-9999 |
| 118 | FOIL1 | 14 oil | 15 | 30 | 1800-1900 |
| 119 | foil3 | 14 oil | 20 | 45 | 1901-9999 |
| 120 | fpapr | 13 ppr | 20 | 50 | 1917-9999 |
| 121 | FPAS0 | 0 pas | 5 | 10 | 1800-1845 |
| 122 | FPAS1 | 0 pas | 10 | 15 | 1846-1897 |
| 123 | FPAS2 | 0 pas | 20 | 30 | 1898-1930 |
| 124 | fpas3 | 0 pas | 25 | 40 | 1931-1960 |
| 125 | fpas4 | 0 pas | 25 | 40 | 1961-9999 |
| 126 | FPROD | 28 prd | 15 | 40 | 1902-9999 |
| 127 | FPULP | 25 plp | 20 | 55 | 1908-9999 |
| 128 | FRUBB | 31 rbr | 15 | 35 | 1800-9999 |
| 129 | FSTEL | 6 stl | 10 | 45 | 1898-9999 |
| 130 | FSUGR | 23 sgr | 25 | 55 | 1916-9999 |
| 131 | ftire | 22 tir | 25 | 50 | 1800-9999 |
| 132 | FURAN | 24 urn | 15 | 30 | 1800-9999 |
| 133 | fwool | 12 wol | 35 | 55 | 1909-9999 |
| 138 | fcab1 | 45 (caboose) | 20 | 20 | 1800-9999 |
| 139 | fCOA2 | 18 coa | 15 | 35 | 1800-1908 |
| 140 | fCOF2 | 21 cof | 15 | 35 | 1800-1912 |
| 141 | fCOT2 | 11 cot | 15 | 35 | 1800-1903 |
| 142 | fDIE2 | 30 dsl | 15 | 30 | 1800-1911 |
| 143 | fGRN2 | 19 grn | 10 | 25 | 1800-1889 |
| 144 | fGRV2 | 26 gvl | 15 | 35 | 1800-1906 |
| 145 | fLOG2 | 3 log | 5 | 25 | 1800-1892 |
| 146 | fLUM2 | 2 lmb | 10 | 25 | 1800-1894 |
| 147 | fORE2 | 27 irn | 10 | 25 | 1800-1895 |
| 148 | fPAP2 | 13 ppr | 10 | 25 | 1800-1916 |
| 149 | fPRO2 | 28 prd | 10 | 25 | 1800-1901 |
| 150 | fPUL2 | 25 plp | 10 | 25 | 1800-1907 |
| 151 | fSTE2 | 6 stl | 10 | 25 | 1800-1897 |
| 152 | fSUG2 | 23 sgr | 15 | 30 | 1800-1915 |
| 153 | fWOO2 | 12 wol | 15 | 35 | 1800-1908 |
| 158 | ftroo | 32 dng | 25 | 40 | 1800-9999 |
| 159 | fmun_ | 33 (?) | 15 | 50 | 1800-9999 |
| 160 | fweap | 34 (?) | 15 | 35 | 1800-9999 |
| 161 | falco | 35 (?) | 15 | 50 | 1800-9999 |
| 162 | fmety | 38 (?) | 20 | 35 | 1800-9999 |
| 163 | fmetg | 36 (?) | 20 | 35 | 1800-9999 |
| 164 | fmetr | 37 (?) | 20 | 35 | 1800-9999 |
| 165 | fmetb | 40 (?) | 20 | 35 | 1800-9999 |
| 166 | fmetg | 41 (?) | 20 | 35 | 1800-9999 |
| 167 | fwool | 43 (?) | 35 | 55 | 1800-9999 |
| 172 | fmetb | 39 (?) | 20 | 35 | 1800-9999 |
| 173 | fmety | 42 (?) | 20 | 35 | 1800-9999 |

> **Resolved (2026-10-22):** the x87 precision of the main thread, measured with the game running under Wine, is **53 bits** (control word `0x27F`) in all samples: frame gate, `sim_advance` and recipe. See `docs/dynamic-analysis.md`. The oracle tests must fix `0x27F`.

## 11. Purchase, stops and sale (`crates/rt2-sim/src/build/train.rs`) [V: command snapshots]
- `train_buy(engine, station, company)` (`0x4cdf00`): fails (LNG 352) with fewer than 2 stations in the world; allocates the train and calls `train_create` (`0x4cdf80`): initial fields (class 2, sand/oil/water 100, throttle 85, `+0xe9 = 2.0`, `+0x6d = agora`, `+0xf3 = 1`...), `company+0x27++`, locomotive and tender (`vehicle_init` `0x414220`, **off the track**: the train step places it at departure), weights `+0xaf/+0xb3`, price `+8 = ftol(m(0x1a) * m(0x1b+type) * price)` with the territory `+0xf3 = 1` and posted whole (double) to account 4.
- `0x4d3f40(train, from)`: copies the stops of `from` or uses the first two stations of the company (`0x439720`; without stations, the first two of the world) with 2 cargoes (passengers, or `0x26` with the industrial set). The stop bytes beyond the cargo list are uninitialized stack in the original (masked in the test).
- `0x4d11f0` (insert; without a record it copies the cargoes of the previous stop; zeroes `+0xe5/+0xdf`, `+0xe9 = 2.0`; first stop: `train_set_stop(0, 1)`), `0x4d1130` (`+0x33` = sum of `int_dist` between stops + 8), `0x4d5710`/`0x4d55d0` (delete; without stops the train stops).
- `train_delete` (`0x4cdd50`): no refund, account 4 and category 6 `-= +8` without cash (`0x439930`), `company+0x27--`, cars (`0x4d0fa0`; cargo lot still `todo_hook`), reservations, route and stops.
- `train_replace_engine` (`0x4d4e90`): writes off the old price, charges the new one to account 4 (and to 0 with `pay`); saves the locomotive's tile and route step (`+9`, `+0xb`, `+0x11`) if it is on the track, reserves (`0x4d3c80(1,1,1)`), takes each car off the track (`0x413500`: `+0x2a = 0` and the tile structure), releases the reservation, swaps the front cars and creates the new locomotive (`0x414220` with the saved position: head branch of `0x413550` with explicit tile and step, route kept) and the tender (behind, car branch); then `0x4d14b0` and the bit `+0xbb & 8`. [V: Engine scoreboard]
- `0x4d0fa0` (car removed) with a lot: if the train is working at the lot's origin station (stopped in states 2, 3, 4, 6, 9 or `+0x94`), `0x4bf450` (still-fresh lot goes back to the industry: `+0x8b + 2k` of the industry `+= 1`, lot's station/car zeroed, `0x468af0`); otherwise `0x466a60`.
- `+0x2b/+0x2f` (estimated value of the cargo and stamp, `0x4d2360`) are only computed by the local player's window.

## 12. Placement of the new train (`vehicle_place` `0x413550`, head branch; `0x4d1bb0`) [V: snapshots of the original]

`crates/rt2-sim/src/trainstep/{motion,arrive,path}.rs`. A purchased train (`train_create`, section 11) is off the track (`+0x9c = 0`, cars without `+0x2a`). The step (10.3) places it as follows:

1. `train_consist_at_stop(train)` (`0x4d1bb0`): the AI chooses the cargo (`0x4d8db0`); walks the **cargo cars** (type with `+0x30 != 0x7f`) comparing the type of each with `vehicle_type_for_cargo(stop.+4+j)`, `j < stop.+2`. At the first that does not match: deletes the cargo cars from back to front starting at `j` (`0x4d0fa0`; the cargo they carried, `+0x2d`, is kept), adds a new car per cargo of the stop (`0x414220`: when the train already has cars, the new one immediately goes through `vehicle_place` `0x413550`, the car branch that is not the head, and on a train stopped on the track it enters the route behind the previous one, which extends the reserved interval `+0x97`; the first car of an empty train stays off the track, `param_4 == -1`; returns the kept cargoes to the new car of the same cargo, the rest is freed by `0x466a60`) and deletes those left over beyond the list. State `+0x9a = 6`. Without change: `0x4d18b0` (station work, as in 10.5) and `0x4d0bc0`; with change: `+0xbb` bits 0/1 (cargo `0x2c`/`0x2d`), `+0x71 = +0x6d` if 0, weights `+0xaf`/`+0xb3`, `+0xbb &= ~0x20` (without the option `0x570229`), `+0x2f = 0` and `0x4d0bc0`. The serial number of each new car (`+0x2b`) comes from the global counter `0x56506c` (starts at 0 on every run, not in the save).
2. `vehicle_place(head, -1, 0xffff, 0)` (`0x413550`): **only if `train.+0x9d != 0`** (command `0x2c` turns it on, together with `+0x6d = agora`; it is what the purchase window sends after editing the stops; without it the train does not move). Position: the tile of the current stop's station (`+0x9e = station id`; waypoint: `+10` of the stop on both axes, as in the original). `+0x9c = 1`, step `+0x11 = 0`. The pathfinder (`0x4cf8c0`, 10.7) extends the route from there; if on the first call it **advances the stop** (the train is already at the current stop's station), the stop goes back to the previous value and the route is discarded (`0x4627f0`) and recreated (`0x462830(route, 0x20)`: `+0x59 = 0x20`, `+0x5d = -1`, `+0x61 = 0`, `+0x65 = 1`) with only step 0 (`+0x5d = 0`, `+0x61 = 1`). The route vectors are uninitialized `malloc` (under Wine, `0xBAADF00D`). Without a route (pathfinder failed): entry/exit = first direction of the piece's mask (`(d-4)&7`, `d`). The double-track side (`+0x25`) comes from `0x536c4c[entry]`. The stretch length (`+0x13`), the position in the stretch (`+0x17` = half), `+0x1b/+0x1f/+0x26` (`0x4ca550`), the tile structure (`0x42e850`, type 2), the step's reservation (`0x4d3950(train, 0, 0)`) and the previous tile (`+0xd/+0xf/+0x48/+0x4a` = the current one) complete the placement.
3. The bit `+0xbb & 8` (electric without catenary) is recomputed as at purchase.

The other cars enter on their own when the head moves (`vehicle_advance`, non-head branch, 10.5). Observation from the original: an **electric** locomotive on a stretch without catenary at both stations does not find a route (`0x460850` with `param_17`) and the train stays stopped in state 7.

Verification (`crates/rt2-sim/tests/build_snapshots.rs`, `tp*` cases): `train_step(new train, 320, 1.0)` repeated 1, 10, 40, 120 and 300 times in the original (clock advanced 320 minutes per call), save written after each count, identical field by field (including the RNG and the `0xBAADF00D` fill of the new route vectors and of `pool_78`). Scripts: `re/scripts/wine/snap_train.py`.
