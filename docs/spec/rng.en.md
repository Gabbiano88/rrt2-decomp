# Random number generators

> English translation of [`rng.md`](rng.md). The Portuguese original is the reference; if the two disagree, it wins.

Source: `RT2_PLAT.EXE`, read with Ghidra via REA. Status of the evidence: **[V]** = confirmed against the original by a differential test in the oracle (`crates/rt2-oracle/tests/sim_time_rng.rs`); **[S]** = read in the code. The manual does not describe the RNG.

## 1. Summary

| # | Generator | Algorithm | State | Step function | Use |
|---|---|---|---|---|---|
| A | **Game RNG** | ANSI C LCG: `s = s*0x41c64e6d + 0x3039` (mod 2^32), output `(s >> 16) & 0x7fff` (arithmetic shift) | `0x55d2c0` (u32) | `rng_range` `0x4f0660` [V] | simulation: terrain, events, trains, companies, cities (40 callers) |
| B | **Seeded hash** (stateless) | `(0x3039 - seed*0x3e39b193) >> 16 & 0x7fff` | none (the seed comes from the caller) | `rng_hash_range` `0x4f06f0` [V] | terrain and decoration generation from `game_seed` and position |
| C | **CRT rand()** (MSVC) | LCG `s = s*214013 + 2531011`, output `(s >> 16) & 0x7fff` | `0x5609f0` (u32) | `crt_rand` `0x51c137` [V], range in `crt_rand_range` `0x4f0790` [V] | audio, UI, particles, session ids and seeds; **seeds** the game when a game is created |
| D | Local dissolve LCG | `s = s*0x41c64e6d + 0x3039`, uses `s >> 16` | argument of `0x4f6540` | inline at `0x4f663f` [S] | visual effect (pixel copy), outside the simulation |

Generators A and C have separate states and routines; A is deterministic given the seed (and is what matters for fidelity), C is seeded by `GetTickCount` and is not reproducible.

## 2. Generator A: the game RNG

### 2.1 Step
```
next15(s):                      ; 0x4f06a3..0x4f06c4
    s = s * 0x41c64e6d + 0x3039    ; u32 with wrap
    return (i32(s) >> 16) & 0x7fff
```
Same constants as glibc/ANSI rand() (1103515245, 12345). The low 16 bits of the state are never output; the output has 15 bits.

### 2.2 `rng_range(lo, hi)` (`0x4f0660`, fastcall: ECX = lo, EDX = hi) [V]
**Inclusive** range `[lo, hi]`:
```
span = hi - lo                                   ; i32
if span > 0x7fff:                                ; sign: jle 0x4f069f
    a = rng_range(0, 0x7fff);  b = rng_range(0, 0x7fff)      ; in this order
    return ((b | (a << 15)) % (span + 1)) + lo   ; u32 division
if hi == lo: return hi                          ; does NOT advance the state
v = next15(state)
return (v % (span + 1)) + lo                    ; signed idiv
```
Notes:
- Large ranges (> 32767 values) consume **two** outputs (30 bits).
- The modulo introduces bias (no rejection); the clone must reproduce it.
- `hi < lo` is not handled: `span + 1` is negative or zero. With `span + 1 == 0` (`hi == lo - 1`, for example `rng_range(0, n - 1)` with `n == 0`) the `idiv` raises a divide-by-zero exception (the game crashes); the tests do not generate this case.
- Helper functions: `rng_seed(s)` `0x4f06d0` writes the state; `rng_get_state()` `0x4f06e0` reads it [V].

Verification: 30,000 calls with varied ranges (including `lo == hi`, negative ones and > 0x7fff), with periodic re-seeding through the original setter; the returned value and the state at `0x55d2c0` compared on every call (test `rng_step_range_matches_original`).

### 2.3 Rust reference (the same one used by the test)
```rust
fn next15(state: &mut u32) -> i32 {
    *state = state.wrapping_mul(0x41c6_4e6d).wrapping_add(0x3039);
    ((*state as i32) >> 16) & 0x7fff
}
fn range(state: &mut u32, lo: i32, hi: i32) -> i32 {
    let span = hi.wrapping_sub(lo);
    if span > 0x7fff {
        let a = range(state, 0, 0x7fff) as u32;
        let b = range(state, 0, 0x7fff) as u32;
        return ((b | (a << 15)) % (span as u32 + 1)).wrapping_add(lo as u32) as i32;
    }
    if hi == lo { return hi; }
    next15(state) % (span + 1) + lo      // span + 1 == 0 divides by zero in the original
}
```

### 2.4 Seed and re-seeding (all callers of `rng_seed` / `rng_get_state`)

| Where | Address | Rule |
|---|---|---|
| New game | `0x410de0` (`0x410f79..0x410f89`) | `rng_seed( crt_rand_range(1, 32000) + clock_ms() )`. Before that (`0x410f08..0x410f64`): `game_seed (0x57486e) = crt_rand_range(1, 32000) + clock_ms()`. The two seeds are independent. [S] |
| Synchronized start over the network | `0x4b69b0` (`0x4b6cbf`) | `rng_seed(game_seed)` [S] |
| Network command | `cmd_execute` `0x4b0210` (`0x4b02a4`) | `rng_seed(arg)` with the seed sent by the host [S] |
| Every day, network only (players > 1) | `sim_advance` `0x4a5cb0` (`0x4a5e8f..0x4a5ea8`, `0x4a601a..0x4a6037`) and the dead copy `0x4a5940` | `rng_seed( ftol( (f64)(game_time_minutes + game_seed) + f64 field at +0x12a of record 0 of the list from `0x46a8a0` ) )` [S] |
| Deterministic map decoration | `0x471190` | saves the state (`0x4711c3`), `rng_seed(123)` (`0x7b`), draws, restores (`0x47135e`) [S] |
| Preserve the sequence when starting the world | `0x477a60` (`0x477c75..0x477c8f`) | `s = rng_get_state(); 0x472980(...); rng_seed(s)`; same in a second block; the world is generated without consuming the game sequence [S] |
| Sync checksum | `net_sync_checksum_build` `0x46c680` | writes `rng_get_state() & 0xffff` into the checksum record (desync detection over the network) [S] |

In a local game the sequence comes only from the initial seed (random, from the clock) and the calls in order; **the order of the calls is part of the state**. To reproduce a game you need the same seed and the same entity update order (see `time.md`).

### 2.5 Callers of `rng_range` (40 functions) [S]
Immediate ranges seen next to the call (heuristic: the decompiler does not resolve all arguments; `N` = the count of a list). Details will go in each subsystem spec.

| Caller | Ranges seen | Note |
|---|---|---|
| `0x40ba00` | [1,24] | |
| `0x40bb40` | [0,100] | |
| `0x414580` | [0,5] | |
| `0x424a40` | [0,100] x2, [0,9999] | |
| `0x4259e0`, `0x42a7d0` | [0, N-1] | N = field at `+0x540b04` |
| `0x429fc0` | [0,100], [0,31], [0,5], [0,3], [0,8] | |
| `0x42a3e0`, `0x42fcb0`, `0x42ffc0`, `0x438a10`, `0x48cc00` | variable | |
| `0x42ee00`, `0x48b5d0` | [-20,20] and variable | |
| `0x42f6f0` | variable | |
| `0x4302c0` | [88,112] | |
| `0x430540` | [80,105]/[95,105], [0,1000000] x3 | compared with `game_time_minutes` |
| `0x431660` | [0, N-1] | N = count of the list `0x574c5c`; monthly draw |
| `0x435320` | [80,120] | |
| `0x435c20` | [70,130], [1,10] | |
| `0x436b30` | [180,360] | |
| `0x438450` | [25,180], [1000,12000], [0,39] x2 | |
| `0x43c760` | [20,110], [-200,200] x2 | |
| `0x43dca0` | [30,90] | |
| `0x43e040` | [0,100] x2 | |
| `0x454ae0` | variable | also uses `crt_rand_range` (section 4) |
| `0x46a010` | [-5,5], [0,10] | 6-month step (months 2 and 8) |
| `0x471190` | [0,100], [-d,d] | decoration (seed 123) |
| `0x472980` | [0,1000] | world creation |
| `0x474280` | [-32767,32767], [-80,80] | |
| `0x4a5320` | [0,10000] | monthly draw with the window around 1860 (`time.md`, 7.4) |
| `0x4a6a60` | [0,40] | |
| `0x4a6b00` | variable | |
| `0x4a7960`, `0x4a7990` | [60,450], [0,40] | |
| `0x4ce4c0`, `0x4ce730` | lower bound 60 and 30 (upper bound not resolved) | |
| `0x4ceaa0` | [30,60] | |
| `0x4cf390` | [0,1000000] x2, [0,100] x2 | train movement |
| `0x4d86f0` | [80,120] | annual step |
| `0x4d87e0` | [75,125] | |

## 3. Generator B: seeded hash (`rng_hash_range`, `0x4f06f0`) [V]
Fastcall: ECX = seed, EDX = lo, stack = hi (`ret 4`).
```
span = hi - lo
if hi < lo: (version branch: 0x49d920 > 0x232c return lo)    ; 0x4f0700
if span > 0x7fff:
    a = hash(seed, 0, 0x7fff);  b = hash(seed + 7, 0, 0x7fff)
    return ((b | (a << 15)) % (span + 1)) + lo               ; u32
if hi == lo: return hi
t = 0x3039 - seed * 0x3e39b193                                 ; i.e. 0x3039 + seed * 0xc1c64e6d
return (((t as i32) >> 16) & 0x7fff) % (span + 1) + lo       ; signed idiv
```
Callers: `0x428fe0`, `0x4294d0`, `0x430fd0`, `0x4a3540`, `0x4a3800`, `0x4a8800`, `0x4b3ec0`, `0x4b4360`, `0x4bf760`. In `0x4b3ec0` and `0x4b4360` the seed is derived from `game_seed` (`0x57486e`); in the others it is computed from the position (terrain, decoration). The test `rng_hash_matches_original` uses 20,000 cases with `hi >= lo`.

There are two other **inline** per-position hash sequences that multiply by `0x41c64e6d` (`0x41f594`, `0x42a492`): probably a per-tile variation; see "Open items".

## 4. Generator C: CRT rand()

- `crt_srand` (`0x51c12d`) writes `0x5609f0`; `crt_rand` (`0x51c137`): `s = s*214013 + 2531011; devolve (s >> 16) & 0x7fff` [V]. It is MSVC's `rand()`.
- Seeded with `GetTickCount()` in `game_start` (`0x49eff0`) and again in `net_session_init` (`0x4efd50`), which also draws a session id: `((rand % 32000 + 1) << 16) | (rand % 32000 + 1)` added to `GetTickCount()`. `0x4ef570` (called from `0x44dc90`, initialization) also uses `crt_rand` and `GetTickCount`.
- `crt_rand_range(lo, hi)` (`0x4f0790`, fastcall) [V]:
```
if hi == lo: return hi;  if hi < lo: return lo
span = hi - lo
if span > 0x7fff:  a = crt_rand(); b = crt_rand(); return (((a & 0x7fff) << 15 | (b & 0x7fff)) % (span + 1)) + lo
return crt_rand() % (span + 1) + lo
```
Callers (18): `0x406470`, `0x411150` (audio), `0x410de0` (game seeds), `0x412a90`, `0x44dc90`, `0x44f730`, `0x44fac0`, `0x454ae0`, `0x47d100` (audio), `0x49de20`, `0x49fe80`, `0x4a0410`, `0x4a42f0`, `0x4b9ff0`, `0x4d0400`, `0x4d29e0`, `0x4f56f0`, `0x4f5ca0`. `0x4d0400`, `0x4d2360` and `0x4d29e0` draw `[0,3]` and are on the train movement path (`0x4d0ce0`): they need to be investigated, because a CRT draw in simulation logic makes it non-reproducible.

Verification: 20,000 calls (direct rand and range) with re-seeding; state compared on every call (`crt_rand_matches_original`).

## 5. Divergences and fidelity
- Manual: no RNG information. Nothing to note.
- Fidelity: the clone must use A with the same algorithm, the same starting seed and the same call order. The state `0x55d2c0` is **not** saved in the `.GAM` (`docs/formats/map-gam.md`), so when loading a save, both sides must be given the same seed explicitly. B is pure. C cannot be reproduced, but for trains it only chooses sounds (`docs/spec/trains.md`); the remaining callers are under "Open items".

## Open items
- Resolved (docs/formats/map-gam.md 5.2): `game_seed` is in the `.GAM` at 0xB24F; the state `0x55d2c0` is **not saved** (the load keeps the process's own), so the level 2 test must re-seed the RNG explicitly after loading.
- Role of each `rng_range` caller, and whether the `crt_rand_range` calls at `0x412a90`, `0x4a0410` and `0x4a42f0` change simulation state. **Resolved for trains** (`docs/spec/trains.md`): in `0x4d0400`, `0x4d2360` and `0x4d29e0`, `crt_rand` only chooses sounds. Breakdowns use RNG A.
- The inline sequences with multiplier `0x41c64e6d` at `0x41f594` and `0x42a492` (two places; position hash for tile variation).
- Record pointed to by `0x46a8a0(0)` and the f64 field `+0x12a` used in the daily re-seeding over the network.
- Condition of the `hi < lo` branch of `rng_hash_range`: `0x49d920` (minimum player version over the network; 9012 in a local game) is only consulted in that branch; not tested.
