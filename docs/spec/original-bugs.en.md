# Original bugs and the optional fixes

> English translation of [`original-bugs.md`](original-bugs.md). The Portuguese original is the reference; if the two disagree, it wins.

Catalog of the behaviors of `RT2_PLAT.EXE` that the specs document as a bug, an oversight, or a read of uninitialized memory, and of the clone's optional fixes (`docs/PLAN.md` section 10, item 10). **Faithful mode is the default**: the clone reproduces every item below, and the fidelity scoreboard (`docs/fidelity-status.md`) runs in that mode. Each fix is a named, independent flag that changes only the behavior it names; the fix code does not run when the flag is off.

Implementation: `crates/rt2-sim/src/ruleset.rs` (`Ruleset`, `Fix`, `FIXES` with id, name, description, reference and whether it changes gameplay, for the interface). Tests: `crates/rt2-sim/tests/ruleset.rs` (each fix turned on alone changes the documented behavior; the explicit default equals the default; the fix does not leak into another function) and the module's unit tests.

## 1. Fixes with a flag

| Bit | id | Original behavior | Address | Spec | Impact on the game | Fix |
|---|---|---|---|---|---|---|
| 0 | `ai_dividend_policy_once` | With Dividend Payout 1, the AI multiplies the dividend `+0x30` by 0.66 in **every** monthly turn | `0x45fbf0` | `ai.md` 10, item 7 | AI dividends fall to nearly zero over the year and drag down the share price | the 0.66 cut only in the turn in which the December review sets the dividend |
| 1 | `merger_permission` | The merger window reads permission `0x5706b4` ("Retiring a train"); `0x5706bd` ("Merging companies") is read by nobody | `0x48b170` | `commands.md` 4; `finance.md` 18 | scenarios that forbid mergers do not forbid them, and forbidding retiring trains blocks mergers | reads `0x5706bd` |
| 2 | `station_fee_own_station` | The station fee for each delivered car is credited to the station owner even when the owner is the train's company, which pays nothing | `0x4d2c10` | `cargo.md` 6, item 3 and "Open items"; `terrain-track.md` 9 | money from nothing: $2000 per car at each end in category 2 (stations) | only credits another company |
| 3 | `station_fee_unowned` | An unowned station (0) charges the train the fee and nobody receives it | `0x4d2c10` | `terrain-track.md` 9; `cargo.md` 6 | the train loses $2000 per car at unowned stations | does not charge |
| 4 | `station_revenue_effect` | `Srev = ftol(effect(0x3c) + B)`: the multiplier is **added** (`fiadd`) to the passenger service bonus | `0x4bf760` | `cargo.md` 4.8 | the station revenue effect (managers, events) barely does anything; the owner earns $1 per delivery without a bonus | `ftol(effect(0x3c) * B)` |
| 5 | `scenario_div_by_zero` | In scenario conditions, a divisor of 0 becomes 1: `x / 0 = x` | `0x454270` | `scenarios.md` 3.2, 8 | the rule in `editor3.txt` ("always evaluates to 1") does not hold | `x / 0 = 1` |
| 6 | `scenario_player_id` | `PlayerId` (59) returns the **company** id (branch `0x454dbc` of `CompanyId`) | `0x454ae0` | `scenarios.md` 3.5 | per-player conditions compare the wrong ids | returns the person from the context |
| 7 | `scenario_industry_profits_this_year` | `CompanyIndustryProfitsThisYear` (97) uses the branch of 101 and returns the profit of the **previous** year | `0x454ae0` | `scenarios.md` 3.5 | wrong value in conditions | category 3 of the current year (`company+0x4286+24`) |
| 8 | `scenario_company_debt` | `CompanyDebt` (24) returns the debt as stored (negative) | `0x454ae0` | `scenarios.md` 3.5 | `CompanyDebt > X` works backwards | returns the positive value |
| 9 | `goodwill_age` | Goodwill: `N = max(1, ftol((founding - year) * 1.5))`, operands swapped, so `N = 1` | `0x43eca0` | `scenarios.md` 3.5 (id 37) | lifetime cargo is not normalized by age; old companies have inflated goodwill | `N = max(1, ftol((year - founding) * 1.5))` |
| 10 | `territory_rights_per_kind` | Placing a station and buying an industry check the **track** right (bit 1); bits 2 (buildings) and 3 (stations) only affect text and rules | `0x4087a0`, `0x408630`, `0x43ea30` | `commands.md` 4 | buying only the station right or the building right is useless | station: bit 3; industry: bit 2 (player and AI) |
| 11 | `trains_midnight_minute` | The minute 23:59 -> 00:00 is added to the clock outside the linear path: trains do not move in it (7 days: 10080 clock minutes, 10073 train minutes) | `0x4a5cb0` (`sim_advance`), end of day | `world-tick.md` 2; `time.md` 4 | trains ~0.07% slower | the next linear step gives trains the minutes of the crossed day ends |
| 12 | `broken_train_deceleration` | With the train stopped by a breakdown, a crash or `+0xbc`, `0x4d00c0` does not write `restricted` and `0x4d0400` reads the stack (the `esi` saved by `0x412900`: true) | `0x4d00c0`, `0x4d0400` | `trains.md` 10.4; `fidelity-status.md` "Long term" 11 | the broken train brakes with `tau >> 4` instead of `>> 1`, depending on stack garbage | `restricted = false` |
| 13 | `route_step_flags` | The trains' pathfinder ORs uninitialized `malloc` vectors into bits 4-7 and 14-15 of the route step flags | `0x4cf8c0` -> `0x460850` | `trains.md` 10.1, 10.7 | none visible (determinism; `rt2-savediff` masks these bits) | clears the bits |
| 14 | `overhead_average` | The yearly overhead computes `(0 + R_Y + R_{Y-1}) / 3`: the zeroed new year counts in the divisor and `Y-2` is left out | `0x43d800` | `finance.md` 16.1 | overhead about 1/3 lower | average of the three complete years (files `k = 0..2`) |

The bits are part of the format (save and replay): a fix keeps its bit forever and new fixes use new bits (`RULESET_VERSION` goes up).

## 2. Documented bugs without a flag (yet)

They stay faithful; the "Why" column says what is missing for each to become a flag.

| id | Behavior | Address | Spec | Impact | Why |
|---|---|---|---|---|---|
| `rating_extra_debt_sign` | Credit rating: `est = (account6 + X) * rate` with `account6` negative: the extra debt `X` of a new bond improves coverage | `0x43b650` | `finance.md` 4.2 | the new bond makes the rating better instead of worse | `Company::credit_rating` does not receive the rules context (`finance::Ctx` struct, also used by the interface); left for when the signature changes |
| `fundamental_dividend_self_compare` | Fundamental price: the test "the dividend did not fall" compares the year with itself (always true) | `0x43aea0` | `finance.md` 3.1 | dividend cuts do not penalize the dividend criterion | the intended rule is not known |
| `bankruptcy_cash_noop` | Bankruptcy: `cash = (cash - H) + H`, price recomputed with the old bankruptcy year, new shares without an owner | `0x43bc30` | `finance.md` 9 | half of the debt vanishes with no effect on cash; dilution | may be intentional |
| `dividend_public_float_vanishes` | The part of the dividend for unowned shares leaves the cash and goes to nobody | `0x4399d0` | `finance.md` 6 | money sink | may be intentional (the market's treasury shares) |
| `scen_loads_hauled_from_always_0` | `CompanyTerritoryLoadsHauledFromThisYear/Lifetime` (103/104) are always 0 | `0x454ae0` | `scenarios.md` 3.5 | conditions using them are never true | there is no data in the save that says what they should sum |
| `scen_years_elapsed_dec28` | `GameYearsElapsedSinceStart` counts the year from Dec 28 | `0x454ae0` | `scenarios.md` 3.5 | off-by-one at year end | probably intentional (last day of the year) |
| `scen_neq_unusable` | `!=` is split into `!` and `=` by the tokenizer and can never be written | `0x453e70` | `scenarios.md` 3.1, 8 | rules with `!=` fail to compile | a fix would change the editor's rule compiler; no game file uses it |
| `scen_once_keeps_evaluating` | A "once" rule keeps being evaluated (and drawing `Random1To10000`) in the remaining combinations | `0x455f30` | `scenarios.md` 3.4, 8 | RNG order | candidate for a flag; changes the order of draws in every scenario with random rules |
| `scen_confiscate_ignores_value` | Effects 55..59 / 299..303 confiscate with any nonzero byte | `0x437d40..0x4380a0` | `scenarios.md` 4.2.1, 8 | "Confiscate None" also confiscates | the editor only writes 0/1; no real case |
| `passenger_bonus_to_station_owner` | The restaurant/hotel/saloon bonus goes to the owner of the destination station; rates 10/15/5/15/25% (manual: 20/30/10/20/40%) | `0x4bf760` | `cargo.md` 4.8, 11 | using someone else's station gives the bonus to the competitor | the rates match the final LNG; probably a design decision |
| `station_fee_prev_stop_any_car` | The fee is charged at the previous stop (`train+0x9e`) for every delivered car, even those that did not load there | `0x4d2c10` | `cargo.md` 6 | fee paid to the wrong station | the real origin of each cargo is not kept on the car |
| `ai_astar_stale_span` | In the AI's construction A*, curves inherit the span of the last straight step (reused stack variable) | `0x460850` | `ai.md` 14 | AI route costs and shapes | changes all AI construction; candidate for a flag |
| `ai_pick_stop_mode_is_train_id` | `ai_replan_train` passes the low byte of the train id as `mode` | `0x4d8f40` -> `0x4d87e0` | `ai.md` 7.1, 14 | AI routes depend on the train id | inference (the spec does not call it a bug) |
| `ai_sim_stale_track_globals` | The AI's cost simulations use the globals left by `build_preview_suspend` until the first real construction of the turn | `0x46b150`, `0x4cc060` | `ai.md` 14 | AI gets route prices wrong | candidate for a flag |
| `ai_extend_network_ignores_result` | `ai_extend_network` returns 1 without checking the construction | `0x435320` | `ai.md` 13 | AI thinks it built | candidate for a flag |
| `ai_pick_stop_ratio_global` | The ratio `0x57951c` is global and survives the AI's turn | `0x4d87e0` | `fidelity-status.md` "Rare events" | strange replans after a station is destroyed | candidate for a flag |
| `freefloat_index_minus1` | `company_free_float` with a company outside the active set reads index -1 (`person+0x1cf`) | `0x43e580` | comment in `ai/finance.rs` | wrong free float (rare case) | edge case |
| `station_remove_loop_index_reuse` | When a station is removed, the search for the main station reuses the companies loop index | see `build/demolish.rs` | comment | extra replans and draws | candidate for a flag |
| `level_cross_wrong_vertex` | `0x427050`: with only the first corner free, the stored vertex is `(x1, y2)` | `0x427050` | comment in `build/level.rs` | wrong vertex leveled | cosmetic |
| `tile_rebuild_stale_local50` | The rebuild of the track tiles keeps `local_50` from one tile to the next | see `build/tiles.rs` | comment | layer artifacts | cosmetic |
| `founder_shares_round_up` | The founder's shares round to the nearest thousand; the cost may exceed the chosen investment | `0x4bdcd0` | `finance.md` 17 | pays more than chosen | probably a design decision |
| `ledger_without_cash_0x439930` | `0x439930` moves account and category without cash on sale and on a train crash | `0x439930` | `terrain-track.md` | the books lose the accounting identity | intended rule uncertain |

Determinism and interface state (no rule effect; no flag because the clone needs them to match the original): `vehicle_init` leaves `+0x13`/`+0x38` uninitialized (`0x414220`, "Long term" 12); `train_default_stops` leaves stack bytes (`0x4d3f40`); `building_construct` does not write `+0x38..+0x3b` (`0x409a30`); `0x430da0` only zeroes `+2/+4`; the cash register sound depends on the wall clock (`0x46abf0`, "Long term" 13); the time step depends on the frame's ms (`0x46c650`; the clone already uses a fixed frame, an intentional divergence); each news item draws `crt_rand_range(0, 10000)` (`0x4a42f0`); the sound handle and the interface view stored in the train (`0x4d0870`, `0x466230`); the local command `0x17` clears the size bit in `station+0x49`.

## 3. Where the ruleset is stored

- **Clone save:** a 24-byte trailer after the last byte of the `.GAM`: `version u16, reserved u16, bits u64, size u32 (= 12), "RT2CRULE"` (`ruleset::append_save_trailer`, `split_save_trailer`; `World::to_file_bytes`, `World::parse_file`). Faithful mode writes no trailer, and the file is byte for byte the original's. The original's loader (`0x477a60`) reads the file in sequence up to the last rule and does not check the checksum, so it ignores the trailer: loaded in the original (Wine), `base_ex.GAM` with and without the trailer gives the same save after 7 days (`~/.cache/rrt2/v1sim/trailer_check.sh`). A save rewritten by the original loses the trailer and goes back to faithful mode, which is what the original played. Unknown bits (save from a newer clone) are an error (`RulesetError::UnknownFixes`), never silently dropped.
- **Replay:** `ruleset::ReplayHeader` (`"RT2CRPLY"`, format, rules version, bits, `game_seed`, RNG and CRT seeds) stores the rules at the start; a change during the game is the command `Command::SetRuleset`, recorded in the log like any command.
- **Interface:** `ruleset::FIXES` (stable id, name and description in English, reference, `gameplay`). The ids serve as the key of the string table.
