# Terrain, track and stations: construction, cost and catchment

> English translation of [`terrain-track.md`](terrain-track.md). The Portuguese original is the reference; if the two disagree, it wins.

Source: `RT2_PLAT.EXE`, read in the exported C (`re/db/decomp/`) and in the rizin disassembly. The manual (`docs/reference/manual-rules.md`, sections 2 and 3) served only as a hint; the divergences are in section 9. Proof status: **[V]** = confirmed by differential test (`crates/rt2-oracle/tests/track.rs`, x87 at 53 bits); **[S]** = read in the code, no test; **[D]** = table read from `.data`. Names: canonical ones from `re/notes/naming-conflicts.md` (`list_stations`, `list_industries`, `effect_multiplier`, `list_record`...).

## 1. Representation

### 1.1 Directions
Eight directions, index `d` 0..7, clockwise starting from north: `dx = {0,1,1,1,0,-1,-1,-1}` (`dir_dx` `0x537b48`), `dy = {-1,-1,0,1,1,1,0,-1}` (`dir_dy` `0x537b68`) [D]. Even = orthogonal, odd = diagonal; opposite = `(d+4)&7`. A stretch of track is an **edge** from the center of the tile to the neighbor `d`; a piece stores one byte with 1 bit per edge.

### 1.2 Tile (15 bytes in memory, `tile_array` `0x574c24`, width `0x55e7a4`)
Complements `docs/formats/map-gam.md`. Fields used by the track:

| Off | Use (address) |
|---|---|
| `+0` u16 | bits 6..15 = **terrain id** (`>>6`, 10 bits); `terrain_class_of_id` `0x581090[id]` gives the **class** 0..18 (18 = water, `== 0x12` throughout the track/station code); bit 0 of `+0` = **river** (a bridge exists only there, `0x460640`, `0x462a70`); bit 3 prevents a station (`0x4087a0`) |
| `+2` | low nibble = vegetation class (`0x416860`); `0x10` = has a type 3 object (building, `0x42e850`); `0x20` = tile already cleared (does not charge for trees, `0x463520`). Note: in `tile+3` (the trees byte) bit `0x20` is **road** (`0x428fe0`); `0x80` = the tile has a **bridge** (piece with `+0x11 != 0`) |
| `+3` | `&0x1f` = trees; `0x40` = tile is part of a **span over water** (spanning); `0x20` = marked (station) |
| `+4` u16 | `struct_id` (chain in `structure_pool` `0x574c54`, sorted by type; `0x42e8f0(tile, 3)` = building, `4` = station) |
| `+6` | `0x02` = station on this tile; `0x40` = redraw |
| `+7` u16 | `track_id` (0 = no track) → `track_piece_ptr` `0x466800` = `list_record(0x574c84, id)` |
| `+9` | territory/region (enters `effect_multiplier` and permissions) |

### 1.3 Track piece (`track_piece_pool` `0x574c84`, 0x24 bytes)
`+0` edge mask (bit `d`); `+1` second mask (preview/duplicate layer, OR in `0x416420`); `+2` owning company (0 = none); `+3` u16 head of the list of vehicles on the piece; `+5` bits (`0x08` flag3, `0x04` preview); `+0x11` **bridge type** (0 = no bridge); `+0x12` grade in % of the stretch (min(|`track_segment_grade`|,120), `0x4cc060`); `+0x13` u16 preview cost >> 3; `+0x15` u16 accumulated value (sum of cost >> 3) [S]; `+0x17`/`+0x1b` wear (`trains.md`); `+0x23` bits: **`0x01` = double track** (0 = single; company counters `+0x186` single / `+0x18a` double, `0x416210`, `0x4162b0`), `0x02` double preview, `0x04` preview, `0x10` **electrified** (`+0x18e`), `0x20` preview ghost, `0x40` piece is a river bridge (`param_2 ∈ {2,4,7}`, `0x4164f0`).

Creation `tile_track_add` (`0x4164f0`): if the tile has no piece, it zeroes 0x24 bytes, writes the mask, the owner (`+2`), `bit 4` according to `track_electric` and `tile+2 |= 0x20`; company counters `+0x182` (cells), `+0x186` (single), `+0x18e` (electrified), globals `0x573d1d/21/29`, and per territory (`+0x47c + terr*0x1ed`). If it already has one, it just ORs the mask. Double track is applied afterwards by `tile_track_set_double` (`0x416210`), which **refuses** a tile with `tile+3 & 0x40` (span) or a wooden bridge (`+0x11 == 1`) [S].

### 1.4 Valid edge shapes
A piece can only have edge sets from the table `edge_shape_table` `0x5365e8` (256 pairs `(shape, aux)`, `'c'`=99 invalid) [D]: **50 valid masks** for ground; on bridges (`0x5367e8`) the 8 T junctions are removed (42). Valid (decimal): 1,2,4,8,16,32,64,128 (single edge), 9,17,18,19,25,33,34,35,36,38,49,50,51,66,68,70,72,76,85,98,100,102,132,136,137,140,144,145,152,153,170,196,200,204 (common) and, on ground only, the T junctions 21,42,69,81,84,138,162,168. Rule of thumb: two branches form a straight line (180°) or a gentle curve (135°); never 90° or 45° between two isolated branches; 45° branches only on a straight line (e.g.: 19 = 0,1,4). Crossings: 85 (orthogonal) and 170 (diagonal). This answers "allowed directions/curves/diagonals"; the shape is also the sprite index [S]. Test of a new edge in `track_edge_valid` (`0x462b80`): inside the map; the resulting mask on both tiles ∈ table; diagonal only if the two orthogonal neighbor tiles of the corner have no track; **water (class 18) forbids** unless it is a bridge; a station on the tile requires the edge to use the station's direction; a tile with `+3 & 0x20` on both sides forbids; territory permission (`company+0x479+terr*0x1ed`: bit 1 = can build track, bit 0 = any company, otherwise only if human) [S].

## 2. Track construction cost (P0)

### 2.1 Global inputs
Written by the caller (`track_lay_route` `0x4cc060`, UI, or `track_tile_cost_with_state` `0x463a20`): `track_single` `0x5534b0` (1 single, 0 double), `track_bridge_type` `0x53ce18`, `track_electric` `0x566fcc`, `track_company` `0x566a50`, and the per-tile bases (`0x460850` and `0x463a20`):
```
track_edge_base  0x566a64 = ftol(effect_multiplier(9, company, 0, territory) * 2000)     ; "Track Building"
track_elec_base  0x566a60 = ftol(effect_multiplier(0xb, ...) * 6000)                     ; "Electric Track Building"
```
Event effect ids (lng `tMOD_FACTOR_2` 1624..: `id = lng_index - 1619` up to 0xc, `- 1618` after that): 8 Station Building, **9 Track Building**, 0xa Mountainous Track Building, **0xb Electric Track Building**, 0xc Track Maintenance, **0xe Bridge Building**. (Id 0xd exists with no name in the editor list.)

### 2.2 Cost of a tile (`track_tile_cost` `0x463520`) [V]
Called for each node of the path with `(x, y, d_in, d_out, mode, span)`; `d = -1` = no edge; `mode` = high nibble of byte 0 of the node (0 ground; 2, 4, 7 = river tile: bridge; 1, 3, 5, 6 = approach); `span` = 2 high bits of byte 1 (1,2,3 = water ahead/on the tile). Returns `(cost, cost2)`; only `cost` is charged, `cost2` is an informational sum (tested only for ≠ 0 in `0x4cc060`).
```
m(id) = effect_multiplier(id, company, 0, tile.region)         ; f32 (floor 0.01)
if span != 0:   cost = (tile+3 & 0x40) ? 0 : ftol(m(0xe) * 120000);  return        ; cost2 untouched
single = track_single
if mode == 0:
    if tile+2 & 0x80:  single = (track_id == 0) ? 0 : piece.+0x23 & 1             ; inherits from the existing bridge
else:
    if track_single == 0 and bridge_type == 1: single = 1                           ; wood is single only
    if mode ∈ {2,4,7}:                                                           ; BRIDGE on this tile
        cost2 = 0
        if tile+2 & 0x80:
            if piece.owner != company:                       cost = cost2 = 0; return
            if !(piece.double==0 and single==0) and piece.+0x11 == bridge_type: cost = cost2 = 0; return   ; already there
            cost2 = ftol(m(0xe) * bridge_cost_table[piece.+0x11*2 + piece.double])
        cost = ftol(m(0xe) * bridge_cost_table[bridge_type*2 + single]); return
    B = 0                                                                        ; modes 1,3,5,6: no edge cost
else (mode 0): B = track_edge_base
edge(d, acc2_in):                       ; d != -1
    present = (piece ? piece.mask : 0) & (1<<d)
    if present: v = (piece && piece.double) || single ? 0 : B,  f = (v==B and !=0) ? 0.5 : 0
    else:       v = single ? B : ftol(B * 1.5)
    diagonal (odd d): a1 = ftol(v*1.4), a2 = ftol(v*f*1.4)   else a1 = v, a2 = ftol(v*f)
electrification (only after the 1st edge, if track_electric and !(piece && piece.+0x23 & 0x10)):
    e = (single && !(piece && piece.double)) ? E : ftol(E * 1.5)                   ; E = track_elec_base
    if edge A already existed in the piece: acc1 = ftol(e*1.3 + acc1); acc2 = ftol(e*0.3 + acc2)
    else: acc1 += e
2nd edge: same edge rule, accumulating in acc1/acc2 (diag: acc1 = ftol(v*1.4 + acc1))
if !(tile+2 & 0x20): acc1 += 1000 * tile_tree_count(tile)                        ; 0x416860
t = ftol(acc1 * terrain_class_table[class].f32_0)                                ; 0x540aa0 + class*0xc0
cost = ftol(t * econ_track_cost[economic_state 0x570717])                        ; 0x5504a8 = {0.8,0.9,1.0,1.1,1.2}
cost2 = acc2                                                                     ; no terrain multipliers
```
Consequences with neutral modifiers, flat ground, state 2: **orthogonal single track = 2 x 2000 = 4000 per tile**; double = 2 x 3000 = 6000; single electrified 4000 + 6000 = 10000; double electrified 6000 + 9000 = 15000 (matches table 5-4 of the guide). Diagonal: 1.4 x per edge (5600 single). Upgrading an existing edge to double charges `B` per edge (and `cost2 = B/2`).

**Terrain multiplier** (`0x540aa0` +0, f32) per class [D]: 0 and 1 = 1.25; 2 = 0.8; 3,4,5,6 = 1; 7 = 1.5; 8 = 2; 9,10,11 = 1; 12 = 1.5; 13 = 1.25; 14 = 1.2; 15 = 1.35; 16 = 1.3; 17 = 2; 18 (water) = 1. Editor names (lng 700..713) for the first 14 classes: beach, desert, wasteland, dirt, dry grass, grass, lush grass, swamp, snow, wheat field, cotton field, sugar cane, mountain, ocean. The id→class table (`0x581090`) is built in `0x471b10` and is **decoded**: 19 classes occupy consecutive ids (`start_id` 0, 32, 59, 86, 128, 167, 209, 251, 291, 317, 353, 389, 425, 454, 479, 504, 529, 554, 590; 613 ids), each one with its own ids `n0..n3` + 19 fillers + 3 ids per transition pair; `class(id)` = the class whose interval contains the id, and ids >= 613 are class 0 (`rt2_formats::terrain::tables().class_of_id`). The complete algorithm and the groups are in `docs/formats/sprite-catalog.md` 4.1 and `docs/formats/map-gam.md` 3.2. `0x233C` files store old ids: class = `0x552b00[id]` (`rt2_formats::terrain::old_class_of_id`). For the simulator: the class of a tile is `class_of_id(u16 >> 6)`; water = 18. **Trees**: `tile_tree_count`: vegetation class (`tile+2 & 0xf`) 0 → 0; 1,2,4,5,7,8,9 → `tile+3 & 0x1f`; others → 1; cost 1000 each, before the terrain multiplier.

**Bridges** (`bridge_cost_table` `0x53ce60`, i32[type*2 + single]) [D], per river tile, multiplied by `m(0xe)`: type 1 wood double 90000 / single 60000; 2 stone 300000 / 200000; 3 steel 225000 / 150000; 4 150000 / 100000 (extra type, only by option); 0 and 5 = 0. Availability (`max_bridge_type` `0x469ef0`): scenario option (`+0x1bf`) if ≠ 0; otherwise year < 1840 → 1, < 1880 → 2, ≥ 1880 → 3 (or 3 if the flag `0x573d7a`) [S]. Span over open water: 120000 x `m(0xe)` per tile in span mode, free if the tile is already a span (`tile+3 & 0x40`). Tunnels: **do not exist** in the code read.

### 2.3 Earthwork
When a path is fixed, `track_level_edge` (`0x427ff0`, `0x4274b0`, `0x4278f0`) levels the vertices of the edge: for an orthogonal edge, the two vertices receive `(h1 + h2 + h3 + 1) / 3` (three vertices of the edge and of the corner), limited to **[-255, 510]**; diagonals by `0x4278f0`. It does not level if a neighbor tile already has track that uses the vertex (tables `0x53a0b0`/`0x53a12c`). The game records the altered vertices (`0x5650f8` indices, `0x5650fc` old heights, count `0x565100`) and charges in `0x4cc060`:
```
earthwork = 600 * ftol(effect_multiplier(0xa, company) ) * Σ |h_new - h_old|      ; 0x5357ac = 600
```
(the factor 600 is f32; the `ftol` is of the product `600 * m(0xa)`.) The total for the path is `Σ cost of the tiles + earthwork`, posted to the ledger category 3 (`0x4398d0(company, 3, total)`) [S]. The resulting grade of each piece stays in `+0x12` via `track_segment_grade` (`trains.md` 4.1). **There is no hard grade limit** in construction: only the earthwork cost and the A* penalty (`0x463b30`: |dh| > 8 → step cost multiplied by `dh²/64`, with `0x5746ec`) [S].

### 2.4 Demolition and refunds [S, ledger V]
The **bulldozer** tool (command 10, `bulldoze_area` `0x428930(company, x, y, radius, cost_only, &cost, &reason, message, silent)`, the preview UI calls it with `cost_only = 1`) runs two passes over the tiles at (truncated) distance `<= radius` from the center: pass 0 validates and sums the cost; pass 1 executes. A failure on any tile aborts everything, with the reason (LNG text `0x553868[reason]`, ids 1121..1128): 1 track that is the main exit of a station, 2 track of **another company**, 3 train on the piece, 4 station, 5 illegal layout, 6 insufficient cash (`cash < cost`; ignored with `0x5748fc`/`0x574b78`), 7 building of another company, 8 building inside the radius of another company's station (with `0x574b78`/`0x5748f8` on, checks 7 and 8 do not apply).

Cost (pass 0), everything truncated with `ftol` and summed into `cost` (i32), shown rounded down to the thousand (`cost/1000*1000`):
- **tile with track** (`tile+2 & 0x20`): validate the removal (`track_bulldoze_tile` `0x4286a0(x, y, company, &reason, cost_only)` with the reason pointer = dry run; the piece may also occupy the linked bridge/span tile) and `+1000` per tile;
- **trees** (tile without bit `0x20`): `+1000 * trees` (`tile_tree_count` `0x416860`, only if `net_min_peer_version >= 0x2331`, always in local play);
- **building** (house or industry; one per tile covered by the brush): `x = effect_multiplier(0x130, company, 0, building's territory) * type_cost * k`, with `type_cost` = u32 at `0x5457ef + type*0x154` (the same table as 3.1) and `k = 0.1` (`0x535178`) if the building is **the company's** (`building+0x97 == company`), `k = 0.75` (`0x535228`) if it is neutral (`+0x97 == 0`, type != station); `cost += ftol(x)` **and** `capitalized += ftol(x)`.

Payment (`cost_only == 0`, after pass 0): if `0x5748f8 == 0`, `account 2 (land) += capitalized` (the value of the cleared building becomes land; cash drops); `category 5 (Track) += -(cost - capitalized)` (trees and track are an expense); and the company's **public reputation** falls: `company+0x4229 = ftol(+0x4229 - (sqrt(cost - capitalized) + 200))` (field 0..10000, 5000 at creation in `0x43ddb0`, rolled and limited to `[0, 10000]` in the yearly evaluation `0x43c760` and also reduced by breakdowns and train accidents, trains.md 5.3; the bulldozer does **not** clamp it to 0 on the spot). Pass 1: for each tile, `DAT_00567684 = 0; 0x4286a0` (executes the removal, `tile_track_remove` `0x4162b0` adds `piece+0x15 * 8` to `DAT_00567684`) and with the result `V`:
```
category 5 += -V ; cash += -V          ; 0x439970
cash       += +V                       ; 0x4398d0(account 0)
account 3  += -V ; cash -= -V          ; 0x4398d0(account 3)
cash       += -V
=> cash does not change; account 3 (track) falls V; category 5 receives -V (write-off expense); net worth falls V
```
`V` is the **book value of the piece** that the game carries in the field `piece+0x15` (i16): each construction adds `tile_cost >> 3` (`0x4cc060`, only the cost from `0x463520` of the tile, **without** the earthwork 2.3), so `V` = sum of the construction costs of the removed pieces, with a loss of up to 7 per piece. The earthwork and the difference stay forever in account 3 (and in the base of the monthly maintenance, 2.5). Then the pass removes the building from the tile (`0x408e70` -> `building_destroy` `0x40adb0(building, 1)`), which **pays the industry sale** below if the building was the company's.

**Refund table (what comes back in cash)**:

| Asset | Refund | Posting | Origin |
|---|---|---|---|
| Demolished track/bridge | **none** (costs `1000`/tile plus the book value `V` written off as expense, category 5) | above | `0x428930`, `0x4162b0` |
| Station (removal by liquidation/world; the player cannot) | **none**; `building+0x99` (price + improvements) written off: account 1 `-= value`, category 5 `+= -value` | 3.4 | `0x4bf4e0` |
| Station improvement | there is no sale; it disappears with the station. Changing size writes off the raw cost of the old size in category 4 | 3.4 | `0x46aef0` |
| Train (sale/retirement/accident) | **none**: `0x439930(company, account 4, -train_price, category 6)` writes off account 4 and category 6 (Motor) **without touching cash or net worth** (the only routine that does not do double entry) | trains.md 6.1 | `train_delete` `0x4cdd50` |
| **Purchased industry** (command 0x2d with flag 0 = sale, 1 = purchase; or the company's building destroyed) | **half**: cash `+= V - (V >> 1)` (`V = building+0x99`, the purchase price), account 5 `-= V`, category 3 `+= -(V >> 1)` | below (6.1) | `company_industry_trade` `0x43eb60` |

Trees and cleared neutral buildings yield nothing. The **purchase** of a building (industry) pays `ftol(effect_multiplier(0xd, company, 0, territory) * type_cost)` (`building_price` `0x40bae0`, same table `0x5457ef`), if `territory.company+0x479+t*0x1ed & 2` (permission to buy) and `price <= cash`: account 5 `+= price`, cash `-= price`, `building+0x99 = price`, `building+0x97 = company` (`0x43ea30` does the check, `0x43eb60` the purchase). A building that already belongs to the company returns `building+0x99` without recomputing.

### 2.5 Limits and extra checks
- Water: `track_edge_valid` returns 0 on a tile of class 18 except span/bridge (`param_8`) [S].
- Cities: the path avoids stations; type 3 objects (buildings) on the tile block via `tile+2 & 0x10`/station [S].
- Another company's track: `0x4cc060` only reuses a tile if the piece belongs to the same company (otherwise it clears `+0x23 & 0xfd`); `track_company_may_build_at` (`0x4603a0`) requires own track within 2 tiles of distance when `0x5706c1/c2` are on [S].
- **Cell limit** (`CompanyTrackCellsRemaining`): `company+0x4260` is decremented by the number of new tiles; with `0x57022a` on and balance < 0, the construction fails (`0x574b7c = 1`) [S].
- Monthly track maintenance (`0x4399d0`): `m(0xc) * (-0.005 * ledger[3])`, that is 0.5% of the value posted in ledger 3, per month (if the product is negative it becomes 0) [S].

## 3. Stations

### 3.1 Types and cost [D]
`building_type_table` `0x5457f8` (0x154 bytes per record): `+0` type (0 = station), `+1/+2` size/style indices, 10x10 footprint at `+0xcd - 20*row - 2*col` (u16), sprite name `+0x144` (`sta11..sta37`), cost u32 `+0x14b`. Stations: records 0..7 small (50000), 8..15 medium (100000), 16..23 large (200000), 8 architecture styles each (visual only; changing size adds 8 or 16 to the index, 3.4). The cost of a type `t` is the u32 at **`0x5457ef + t*0x154`** (`building_shape_table`, the same address that `0x40bae0` and `0x428930` read; it is what the code uses, and applies to stations as well as to buildings and industries). Cost when building (`0x409a30`, `0x48eb30` at `0x40a45c`):
```
cost = ftol(effect_multiplier(8, company, 0, region of the tile) * type_cost)        ; posted to ledger 1
```
plus the track under the station (0x463a20 with single, no electrification, bridge type 1) in ledger 3 [S]. The UI refuses if the cash does not cover it (`0x43a060`) [S]. The costs 50k/100k/200k match the manual.

### 3.2 Placement (`station_placement_valid` `0x4087a0`) [S]
For each footprint cell with flags `& 0x3c3`: inside the map; terrain with no river (`tile[0]&1`), without `tile+3 & 0x20` if the cell requires it; a cell on **land** needs `flags & 0x2c1`, on **water** `flags & 0x102`; no other building (type 3 object) except the allowed one; new station (type 0): `tile+6 ... puVar1[1] & 0x20` prevents it. Then, for the anchor cell (flag `0x10`), the two neighboring edges (`dir±2`) must exist or be buildable (`track_edge_valid` x3), the territory must allow it (`company+0x479 & 2`), and the anchor tile cannot belong to another station (`0x4bf1d0`). The station sits **beside the track** (perpendicular edge), orientation `dir`.

### 3.3 Catchment [V]
`station_catchment_test` (`0x407030`): building `p` belongs to station `s` if
```
radius = station_radius[size]      ; {2, 4, 8}  0x54fd9c
dist(a, b) = ftol( sqrt((bx-ax)² + (by-ay)²) )   ; 0x4f0ca0, truncated
fast:  dist(station.xy, p.center(+0x1a,+0x1c)) <= radius + 11
min = minimum over the cells (row, col) of p's footprint with flag & 0x43 of dist(station.xy, (p.+0x1e - col, p.+0x20 - row))
link if min <= radius
```
A station never links another station; the station's own building is accepted. Since the distance is truncated, the tile is inside if the Euclidean distance is `< radius + 1`: small (radius 2) covers the whole 5x5 square (corner 2.83 → 2); medium (4) a disc of diameter 9 with cut corners ((4,3) = 5 outside); large (8) a disc of diameter 17. `station_rebuild_links` (`0x4071b0`) walks `list_industries` and creates links in `list_links` (`0x574c58`), incrementing `+0x33` of the building and `+0x41` of the station; supply/demand comes from `station_recompute_supply_demand` (`cargo.md`, section 8). The manual's "the first one to arrive takes the cargo" corresponds to loading the oldest lot (`cargo.md` 7.6).

### 3.4 Station improvements [D table, V purchase/sale, S effects]

**Where they live.** Table in the EXE's `.data`: `improvement_table` `0x5500c8`, 30 rows of `0x1b` bytes (the row index **is** the bit number in `station+0x49`). Layout of a row:

| Off | Type | Field |
|---|---|---|
| `+0x00` | char[7] | internal key ("STATNA", "WATER"...; blank in unused rows). The code never reads it; the displayed name comes from the LNG (id `1043 + i`, `0x5537e0`) |
| `+0x07` | i32 | **base cost** (the code reads `0x5500cf + i*0x1b`) |
| `+0x0b` | i32 | first year |
| `+0x0f` | i32 | last year (9999 = no end) |
| `+0x13` | i32 | 1 = purchasable, 0 = disabled |
| `+0x17` | u32 | **exclusion** mask: the row disappears from the list if the station already has bit `i` **or** any bit of this mask |

LNG descriptions: `0x55381c[i]` (ids 1076..1098). The `0x49` bits are `1 << row`; the station is born with `1 << size` (`0x4be840`: 1 small, 2 medium, 4 large).

| Bit | Row (LNG 1043+i) | Cost | From..to | Excludes | Effect and where it is applied |
|---|---|---|---|---|---|
| 0 | Small Station | 50 000 | 1800.. | 1,2 | catchment radius 2 (`0x54fd9c`, 3.3); building type 0..7 |
| 1 | Medium Station | 100 000 | 1800.. | 2 | radius 4; building 8..15 |
| 2 | Large Station | 200 000 | 1800.. | - | radius 8; building 16..23 |
| 3 | Telephone Poles | 80 000 | 1905.. | - | stop time x0.5 (`0x4d1a4b`, `0x4d30fe`; const `0x535128`) |
| 4 | Telegraph Poles | 40 000 | 1837..1910 | 3 | stop time x0.75 (const `0x535228`); only applies if there is no telephone (tested after it) |
| 5 | Small Restaurant | 50 000 | 1800.. | 6 | passengers +10% of revenue, to the **owner of the destination station** (`0x4bf760`, cargo.md 4.8) |
| 6 | Large Restaurant | 100 000 | 1850.. | - | passengers +15% (replaces 5) |
| 7 | Saloon | 16 000 | 1800.. | - | passengers +5% |
| 8 | Post Office | 35 000 | 1840.. | - | mail: collection time counted as half (`cargo+0x1c`, cargo.md 7.6) |
| 9 | Customs House | 25 000 | 1800.. | - | customs delay 8 days -> 4 days per car (`0x4d29e0`, below) |
| 10 | Sanding Tower | 30 000 | 1800.. | - | locomotive sand returns to 100 on passing (`0x412ff0`, `& 0x400`) |
| 11 | Water Tower | 25 000 | 1800.. | - | water returns to 100 (`& 0x800`) |
| 12 | Turntable | 0 | - | - | **disabled** (flag 0); bit 12 exists only derived in the editor (below) |
| 13 | Second Track Line | 0 | - | - | disabled |
| 14 | Main Track Line | 0 | - | - | disabled |
| 15 | Large Hotel | 175 000 | 1878.. | - | passengers +25% |
| 16 | Small Hotel | 65 000 | 1800.. | 15 | passengers +15% |
| 17 | Liquid Storage | 50 000 | 1885.. | - | oil, chemicals: collection halved |
| 18 | Refrigerated Storage | 50 000 | 1860.. | - | milk (and "produce"): collection halved |
| 19 | Grain Silo | 35 000 | 1873.. | - | grain, coffee: collection halved |
| 20 | Warehouse | 25 000 | 1800.. | - | goods, cotton, wool: collection halved |
| 21 | Roundhouse | 120 000 | 1800.. | - | oil returns to 100 (`& 0x200000`): the breakdown chance and the monthly maintenance depend on the oil (trains.md 5.2, 6.2) |
| 22 | Engine Shop | 25 000 | 9999 (never) | - | disabled ("trains can depart from this station"; unused) |
| 23..29 | - | 0 | - | - | empty rows |

(The "Excludes" column lists the bits of the `+0x17` mask; for example the mask `6` of Small Station means "disappears from the list if it has Medium or Large".) The 19 purchasable ones are 0..11 and 15..21. Buying the "larger" item when the smaller one already exists (telephone over telegraph, large restaurant over small, large hotel over small) **charges the full price and returns nothing**; both bits stay on and the revenue code picks the larger (`& 0x40` before `& 0x20`, `& 0x8000` before `& 0x10000`). The industry expansion set (`0x5704ac != 0`) only lets you buy rows 0..4, 10, 11 and 21.

Bits 12 and 25..27 of `+0x49` are **derived only by the map editor** (`0x4c0a50`, building appearance): 12 = has Roundhouse or Engine Shop (`& 0x600000`); 25 = that and the anchor tile has electrified track; 26 = has any of bits 5..9; 27 = has a hotel (`& 0x18000`); the same routine normalizes the editor by clearing the smaller bit when the larger exists (2 clears 1 and 0, 1 clears 0, 6 clears 5, 15 clears 16, 3 clears 4). `0x4c0e60`/`0x4c0df0` turn rows 0..25 on/off at no cost in the editor (`DAT_00566e14 == 2`). None of this runs in the game.

**Availability** (`improvement_available` `0x468310`, `fastcall(ECX = row)`) [V]:
```
if 0x5704ac != 0 and row is not in {0..4, 10, 11, 0x15}: no
started = year > first || (year == first && month >= 9)         ; year = u16 of game_date, month = byte +2
valid   = (started && year <= last) || scenario(0x574bc8)+0x60 != 0   ; the scenario option ignores the dates
available = valid && flag(+0x13) != 0
```
Note the `month >= 9`: an item from "1837" only appears from **September** 1837 (for 1800 it never matters). Telegraph is no longer offered after 1910.

**Purchase** (UI `0x407e80`, window `buildbuy.win`, command 0x18 -> `cmd_execute` -> `station_buy_improvements` `0x46aef0(ECX = station, EDX = mask)`) [V only for the bits that are not size; the size branch is S]:
```
total_price = 0
for i in 0..30, if bit i of the selection:  total_price = ftol( effect_multiplier(8, owner, 0, station_territory) * cost[i] + total_price )
```
The multiplier is effect 8 (Station Building) of the **station's owner** and of its territory (`station+0x4ad`); the `ftol` truncates at each bit (running sum, not a sum of truncated values). The UI (`0x407540`, the window's event routine) only lets you confirm if `total_price <= cash` (account 0; `0x5748fc` on ignores the check) and shows the price rounded to the nearest thousand (`(x + 500)/1000*1000`); the command, the AI (`0x434850`) and the network do **not** repeat the cash check (the AI can buy with negative cash). You only buy at your own station (the list from `0x4010fa` only walks the company's stations). Posting:
```
ledger: account 1 (buildings) += total_price - old_size_cost ; cash -= total_price
        category 4 (Miscellaneous) += -old_size_cost   ; old_cost = base cost (no multiplier) of the old size's row, 0 if it is not a size change
building.+0x99 (value paid for the station building) += total_price - old_cost
station.+0x49 |= selection
```
**Size change** (bits 1 or 2; Medium charges the full price of a Medium and so on, as the manual says): before posting, the building changes type (`+6 += 8` for medium, `+= 0x10` from small to large, `+= 8` from medium to large), the old footprint leaves the tiles (`0x42e320`) and the new one enters (`0x409320`, `0x4071b0` rebuilds the links, `0x4093e0`, `0x409770`); the UI first tests `station_placement_valid` (`0x4087a0`) for the larger footprint on the same anchor tile. The cost of the change is the full price of the new size; the **raw** value of the old size is written off in category 4 (no refund). `station+8` becomes 1 or 2 and `+0x49` gains the bit (the old size's bit is **not** cleared; the table's exclusion is what hides it).

**AI** (`ai_station_upgrades` `0x434850`, called by `0x434a40` and `0x435790` right after the AI creates a station): without checking cash or availability for some items: size >= 1: water tower (bit 11) if year < 1930 (`0x78a`) and it does not have one yet; post office (bit 8); sanding tower (bit 10); size 2: roundhouse (bit 21); saloon (bit 7) if `available(7)`; size 2: large restaurant (bit 6) if `available(6)`; size >= 1 with no restaurant (`& 0x60`): small restaurant (bit 5) if `available(5)`. It never buys hotels or warehouses.

**Effects outside revenue** (each with the address of the code that applies it):
- **Stop time (3, 4)**: `train_station_work` (`0x4d18b0`, loading) adds `2880 min` per loaded car; `train_arrival_settlement` (`0x4d2c10`) adds `2880 * (cars delivered + 1)`; in both the total becomes `ftol(t * 0.5)` with bit 3 or `ftol(t * 0.75)` with bit 4 (tested in that order) and then `ftol(t / max(effect(0x29, train's company, 0, territory), 0.1))`; `+0x71 = +0x6d + t` (trains.md 10.5).
- **Customs (9)** (`train_arrive` `0x4d29e0`): for each car with cargo that unloads (`0x414510` with `commit = 1` returns the destination industry), it delays **11,520 min (8 days)**, or **5,760 min (4 days)** if the unloading station has bit 9; only if the region (`territory+0x2a`) of the origin industry (`object+0x9d`) differs from that of the station's territory, or if the destination industry is of type `0x1c` (Port). The option `0x570239` turns off the region test (not the Port one). The delays add up: `+0x71 = +0x6d + sum`, `0x4d3c80(train, 1, 0, 9)` puts the train in state 9 and the settlement `0x4d2c10` runs when the time passes. With no cars subject to it, it settles immediately.
- **Locomotive service (10, 11, 21)**: in `route_step` (`0x412ff0`), when a vehicle of the train enters the station's anchor tile (`tile+6 & 2`) whose `+0x49` has the bit, the train receives sand (`+0xcf`), water (`+0xd7`) or oil (`+0xd3`) = 100.0. Without sand (<= 1): the grade doubles (`0x4d00c0`, trains.md 4.3); without water (steam, <= 1): speed x0.5; without oil (<= 1): breakdown chance x3 and monthly maintenance x3 (trains.md 5.2, 6.2). The LNG ("without sand, steep grades are twice as hard") matches the code; the manual says "50% slower".
- **Storage (8, 17..20)**: `cargo+0x1c` stores the improvement **bit** of each cargo (cargo.md 3); with the bit, `p1 = p1 >> 1` in the lot's wait time (cargo.md 7.6).
- Passenger bonus: `B = 0.15 R` (bit 6) or `0.10 R` (bit 5) plus `0.25 R` (bit 15) or `0.15 R` (bit 16) plus `0.05 R` (bit 7), all to the **owner of the destination station** (cargo.md 4.8). The text of the final `default2.lng` (ids 1081..1083, 1091, 1092: 10/15/5/25/15%) **matches the code**; only the manual and the guide say 20/30/10/40/20%.
- Maintenance: **no improvement has its own maintenance**; the value paid (`building+0x99`) goes into account 1 and is **not depreciated**.

**Price, effect 8, and other effect ids seen here**: `0x8` = station and improvement cost; `0x29` = stop time; `0x3c` = station revenue; `0xd` = **industry purchase price** (resolves the unnamed id in the editor; see 6.1); `0x130` = clearing cost (2.4).

**Station sale/removal** (`station_remove` `0x4bf4e0`, called by `building_destroy` `0x40adb0(building, 1)`; only by company liquidation and by world functions; the player **cannot** sell or demolish stations: message 1124) [V in the ledger]: if the building is not a "ghost" (`building+0x2e == 0`) and the station has an owner: `company+0x172 -= 1`; ledger: `account 1 -= building+0x99` **and** `category 5 (Track) += -building+0x99`; cash **does not change** (the value paid, improvements included, is written off as an expense; **no refund**). Then: removes the links (`0x406f60`), rebuilds the networks (`0x46a370`), erases the station mark from the tile, removes this station's stops from all train routes (`0x4d5710`), and if the station was the company's "main" one (`company+0x176`), picks another station of theirs. Details [V: scoreboards `ConfStations`, `Deactivate`, `Flood`; `crates/rt2-sim/src/build/demolish.rs`]: nothing happens with an already-removed station (`+0x45 != 0`); the station mark leaves all tiles through `tile_struct_remove_all(4, id)` (`0x42e410`: row by row, the first structure `(4, id)` of each chain; on the tile that lost one, `tile+2 & 0x10` = there is still a type 3 structure), the station's tile loses `tile+6 & 2` and the station stays in the pool with `+0x45 = 1`. The search for the new main station **reuses the index of the companies loop** (the loop continues after the index of the station found, or after the total number of stations). Stops: for each train (list order) and each stop from `n - 1` down to 0, the stop of this station that is not a pass-through point (`+3 & 8 == 0`) is removed (`0x4d5710`); from the first one on, **each remaining index** replans the train: `ai_replan_train` (`0x4d8f40`) if the company is not human, then `train_route_refresh` (`0x4d14b0`). Outside the AI's turn the replan uses the train's company (`0x565144 < 1`) and the ledger `0x57951c` left by the last `ai_pick_stop` (global; `0x4d87e0` adds 1 at each sweep with no choice and does not reset it). It ends with `0x46a370` and, for the local company, the station list (`0x498dd0`, interface).

## 4. Terrain editing by players
The tool mode `0x574cb0` (`0x48eb30`) has cases 1 (raise/lower), 9/0x12 (brush), 10/0xb (bucket), 0x10 and 0x13 with sounds `raise61m`, `brush61m`, `buckt61m`: they belong to the map editor (manual: editor only). None of them posts a cost to the ledger (the list of callers of `0x4398d0` does not include them) [S]. The only paid cut/fill is the track earthwork (2.3). Clearing trees is part of the tile cost (2.2).

## 5. Signals, blocking, priority and double track [V in the conflict test, S in the rest]

**There are no track signals, blocks or signaling "boxes"** in the code: no piece type, LNG text or global describes them (the manual's "semaphore" is the cargo wait indicator of the stop, `+3 & 0xc0` of the stops, trains.md 10.1). What plays the role of a block is the **per-tile reservation**: each track piece has two lane "owners" (`piece+7`, and `piece+9` only on double track) and a list of reservations (`pool_80`, trains.md 10.1). A train only enters a tile (`0x414dd0`, `route_step`) if the conflict from `tile_track_conflict` (`0x415ff0` -> `track_piece_conflict` `0x416050`) allows it; it reserves from the head's step (+1 if it passed the middle of the tile) to the end of the last car. Summary of the model:

- **One block = one tile** (stretch of one piece). On **single track** (`piece+0x23 & 1 == 0`) only one train at a time, in both directions and in the same direction (the follower waits for the leader to leave the tile). On **double track** there are two lanes: the side comes from `0x536c4c[entry_direction]` = `{2,1,1,1,1,2,2,2}` (stored in the `0x06` bits of the route step), so opposite directions use different lanes (and **never conflict** on a straight). On a double piece with more than two edges (junction/crossing), there is a conflict only if the lanes cross (arc comparison below).
- **There is no physical collision detection.** There is no "train hit the other": accidents are rolls (trains.md 5). What keeps two trains from occupying the same tile is the conflict above; the blocked train waits where it is (state 1 "waiting for track", `reserve(train, 1, 1, 1)`), releases its reservations, and the head tries again at each step.
- **Nothing in the code resolves deadlocks** (inferred; not observed in play): two trains of equal priority facing each other on single track block each other forever (neither wins the rule below); only the player (changing the class) or an event (breakdown, priority 20) undoes it.

**Conflict rule** (`track_piece_conflict`, `thiscall(tile, _, train, a, b)` with `a` the entry direction and `b` the exit direction of the train that wants to enter; returns 1 = blocked) [V, `tests/stations.rs`]:
```
p = priority(train) - 1                       ; priority = train+0xa8 (0..255), as a signed integer
for lane in {0, 1}:                           ; lane 1 only if the piece is double
    h = owner of the lane (piece+7 / +9);  if h == 0 or h == train: continue
    if the piece is double:
        d = (exit_of_h - b) & 7                       ; exit_of_h = piece+0xd/+0xe
        if 2 <= d <= 6:                                ; non-adjacent exits
            if ((1<<a | 1<<b) & mask) == mask: continue    ; piece only has edges a and b
            lo = entry_of_h*2 ;  hi = exit_of_h*2 + 1          ; entry_of_h = piece+0xb/+0xc
            inside(x) = lo < hi ? (lo < x && x < hi) : (hi < x && x < lo)
            if inside(a*2) == inside(b*2 + 1): continue           ; paths do not cross
    ; actual conflict:
    if p < 1  or  priority(h) > p:  return 1      ; blocked
    reserve(h, 1, 1, 1)                                ; the owner h STOPS and releases the piece (0x4d3c80)
return 0
```
That is, the train that wants to enter only wins if its priority is **strictly greater** than that of each owner in conflict and at least 2; upon winning it **stops the owner** (the piece becomes its own on the next step).

**Priority `+0xa8`** (recomputed on each new tile, `train_enter_tile` `0x4d5370`, and when the class changes, `0x4d59b0`): `+0xa8 = 0` if the throttle `+0xdb <= 65` (a "stopped/too slow" train never wins); otherwise `+0xa8 = class` (`+0xa7`), plus `4` if the tile under the locomotive is track **of the company itself**; `20` if the train broke down/crashed (`0x4ce4c0`, `0x4ce730`, `0x4ceaa0`: nobody pushes it, but it does not move either). The class (`train_set_class` `0x4d59b0`, command 0x21; clicking the icon in the list sends `(class + 1) & 3`) has 4 values, LNG text at `0x553858` (ids 1109..1112):

| `+0xa7` | Class | Effect |
|---|---|---|
| 0 | Halted | the train **does not depart** (`0x4d0a70` requires `+0xa7 != 0`) and a running train is stopped in place (`reserve(train, 1, 0, 5)`, trains.md 10.3) until the class changes |
| 1 | Slow | priority 1 (< 2): never wins a conflict; yields to everyone |
| 2 | Normal | priority 2 (6 on own track); default for a new train (`0x4cdf80`) |
| 3 | Express | priority 3 (7 on own track): passes any train of a lower class; **two Express** (or two Normal) of equal priority block each other |

The AI (`0x4d8f40`, `0x4d90f0`) sets class 3 on trains whose first two stops are more than 80 apart (`0x4f0cd0`) and 2 on the rest. The +4 bonus on own track makes a Normal at home (6) beat a visiting Express (3); trains of equal priority block each other. The manual describes the Express > Normal > Slow order correctly (3.6) but **not** the own-track bonus, the throttle limit (65) or the deadlock of equals.

**Code paths that check occupancy** (all already in trains.md 10.4/10.5): `route_step` (`0x412ff0`) tests the next step with `0x415ff0` and, if blocked, calls `reserve(train, 1, 1, 1)`; `vehicle_advance_head` (`0x415040`) fails with `reserve(train, 1, 1, 7)`; `train_depart_check` (`0x4d0a70`) uses `route_blocked` (`0x4d3e30`); the reserved interval is maintained by `0x4d0bc0` -> `0x4d3950` (reservations `0x4d36a0`/`0x4d3770`).

**Double track** (bit `+0x23 & 1`): cost 1.5x (2.2); in movement it is what gives two lanes (above). There is no automatic "passing" at a siding: the player needs double track or a bypass stretch through which the pathfinder (orthogonal cost 2, diagonal 3; 6/9 on another company's track, trains.md 10.7) routes the train. **Junctions** are the T/Y shapes of table 1.4 (more than two edges in the piece's mask).

## 6. Ownership and usage fees [S]
Owner of the piece = `piece+2` (company id; 0 = no owner: pre-existing track from the map). Change of owner on rebuild: `0x4cc060` keeps the piece if `owner == company`, otherwise it removes preview bits.

**There is no fee for using another company's track.** The only thing the track owner receives is a **share of the revenue** of the train that passes; there is no charge per tile or per car, and another company's station charges a **fixed fee per car**. Rules (accumulation in `train_enter_tile` `0x4d5370`, settlement in `train_arrival_settlement` `0x4d2c10`, cargo.md 6):

1. **Count per stretch of the journey.** At each new tile that the train's **head** steps on (`0x4d5370` only runs for the head, via `route_step`, and only if the tile changed), the train adds 1 to `+0x7d` (total tiles of the stretch) and counts the owner of the piece under it (`piece+2`): if it is the train's company (`+0x41`) it adds 1 to `+0x7f` (own); if it is another, it looks for the owner in the up to 4 entries `+0x82` (u16 companies) and adds 1 to its share `+0x8a` (i16), creating the entry (share 1) if there is room (`+0x81 < 4`); **from the fifth foreign owner on the tile counts as own** (`+0x7f`), and track with no owner (`piece+2 == 0`, id 0) takes an entry as "company 0". All tiles count the same (straight, diagonal, bridge, station).
2. **Reset.** The trio `+0x7d/+0x7f/+0x81` returns to 0 at each change of the current stop (`train_set_stop` `0x4d1630`, also at train creation and in `0x4d5560`), and the current tile is counted again right after: the "mileage" is per **stretch between two stops**, not accumulated. (The exact order between the stop change, done by the route planner, and the settlement in `train_arrive` was not traced in play; the settlement uses the counters as they are when it runs.)
3. **Split on arrival** (after unloading): `gross = Σ revenue of the cars`; `fees = $2000 per car delivered` at the station of the previous stop (`train+0x9e`) **and** `$2000` at the current one; each station **with an owner** receives its fee in category 2 (Station) (even if the owner is the train's company), and only the fee of the station whose owner is **not** the train's company is **deducted** from the train (this includes a station with no owner: the fee vanishes). `net = max(0, gross - deducted fees)`. For each listed and active foreign owner `j` (`company+0x16e != 0`; extinct company or id 0: **the share is lost**), `j`'s ledger receives, in category 4 (Miscellaneous), `net * (f32)(share_j / total)` (f32, **without** `ftol`: fractional cents). The train's company keeps `net * (f32)(own / total)` (distributed among passengers/mail/cargo as in cargo.md 6, item 6). The fees come out of the gross **before** the split, so the track owner pays part of the train's station fee in proportion to their slice.
4. **Who is the "train's owner" for the fees**: `train+0x41` (the company that bought the train); the fee and the split are computed for each train separately.

Consequences: only the **delivery revenue** (not maintenance) is split; a train that runs 100% on own track pays only the fees of other companies' stations; the player cannot charge a toll per tile, only build the station where the others unload. The monthly track maintenance of each company is 0.5% of its account 3 (2.5), independent of usage; the fields `piece+0x17/+0x1b` (total weight that crossed the piece, `+= train+0xaf` per locomotive entry; `+0x1b` moves to `+0x1f` at year end, `0x4a4d00`) are **not read by any economy rule** that we found: they serve the interface (usage map). The field `piece+0x15` is the book value used in demolition (2.4).

## 7. Differential verification
`crates/rt2-oracle/tests/track.rs` (CW 0x27f):

| Test | Function | Cases | Result |
|---|---|---|---|
| `track_tile_cost_matches_original` | `0x463520` | 30,000 (tile, piece, globals, modes 0..7, span, edges) | cost and cost2 identical |
| `station_catchment_matches_original` | `0x407030` | 20,000 (sizes 0..2, buildings 24..63) | return and distance identical |

`track_tables_match_emulated_memory` compares the tables that `rt2_sim::track::TrackTables` reads from the EXE (bridges, terrain multipliers, economic state, radii, footprints) with the emulated memory. The implementation tested is `rt2_sim::track::{track_tile_cost, station_catchment}`. Limit: in the tests the company is 0 and the tile's region is 0 (no company/territory lists); `effect_multiplier` with company/territory is covered by `tests/cargo.rs`. A tile with `+2 & 0x80` without a piece hangs the original (record 0): it never occurs in the game.

`crates/rt2-oracle/tests/stations.rs` (CW 0x27f; the Rust reference is in the file itself, written from this spec; calls that only repaint/relink — `0x406f60`, `0x42e410`, `0x46a370` — become `ret` in the emulated copy and `0x4d3c80` becomes a call recorder):

| Test | Function | Cases | Result |
|---|---|---|---|
| `improvement_table_matches_emulated_memory_and_spec` | table `0x5500c8` (30 rows) read from the EXE and from the emulated memory; costs, years, masks and the list of purchasable rows from 3.4 | 30 rows | identical |
| `improvement_availability_matches_original` | `0x468310` (year, month >= 9, expansion set, scenario option `+0x60`) | 6,000 | identical |
| `improvement_purchase_matches_original` | `0x46aef0` (branch without size change): running price with `ftol` per bit, effect 8 with company and territory, ledger (account 1, category 4, stamp), `building+0x99`, mask `+0x49` | 1,500 | identical |
| `station_removal_writes_off_value_matches_original` | `0x4bf4e0`: account 1 and category 5 `-= building+0x99`, cash untouched, station counter, "ghost" building, station with no owner | 800 | identical |
| `industry_purchase_and_sale_match_original` | `0x43eb60` (purchase and sale) and `0x40bae0` (price with effect `0xd`; building already the company's): sale returns `V - (V >> 1)` | 1,500 | identical |
| `tile_conflict_priority_matches_original` | `0x416050` (single/double track, arcs, priorities 0..20): blocking and which owners are stopped | 20,000 | identical |

Not covered by tests (S): size change in `0x46aef0` (touches tiles and links), `0x428930` (bulldozer), turnaround/customs (`0x4d18b0`, `0x4d29e0`) and the track split (`0x4d5370`, `0x4d2c10`).

## 8. Function coverage
Named in `re/pending/track.toml` and `re/pending/stations.toml` (improvements, sales, bulldozer, priorities: `0x468310` [V], `0x46aef0` [V/S], `0x4bf4e0` [V], `0x43eb60` [V], `0x40bae0` [V], `0x416050` [V], `0x428930` [S], `0x4286a0` [S], `0x434850` [S], `0x4d59b0` [S], `0x4d5560` [S], `0x407e80` [S, UI]). Read and described: `0x463520` [V], `0x407030` [V]; [S]: `0x463a20`, `0x4cc060`, `0x4164f0`, `0x416210`, `0x4162b0`, `0x4ca920`, `0x462b80`, `0x4087a0`, `0x409a30`, `0x4071b0`, `0x42e8f0`, `0x42e850`, `0x469ef0`, `0x416860`. Only named: `0x460850` (A* with open lists, node hash; also routes trains with `param_7 == 0`), `0x463b30`, `0x427ff0`, `0x460640`, `0x460520`.

## 9. Divergences from the manual
- **Base cost**: the manual gives 4000/6000 per "square"; in the code it is `2000` per half edge (2 edges per tile) x1.5 for double; electrification 6000/9000 per tile. Matches on flat ground; a diagonal edge costs 1.4x (not mentioned).
- **Terrain**: sand (beach and desert) +25%, swamp and mountain +50%, snow x2 match; the code also has `wasteland` x0.8 (cheap) and classes 13..17 (1.25; 1.2; 1.35; 1.3; 2.0) that the manual does not mention. Trees +1000 match.
- **Bridges**: prices per river tile match (stone 200k/300k, steel 150k/225k, wood 60k); double wood (90k) exists in the data but is forced to single; availability year in the code: wood from the start, stone 1840, steel 1880 (the manual says 1830/1840/1880).
- **Span over water**: 120000 per tile (the TSC manual says 120k per section; the guide 150k).
- **Grade**: no hard limit; the manual suggests a high cost on slopes, which here comes from the earthwork 600 x Σ|dh|.
- **Tunnels**: nonexistent, as in the manual.
- **Stations**: costs 50k/100k/200k match; small catchment 5x5 and discs of diameter 9 and 17 match (radii 2/4/8 with truncated distance).
- **Station improvements (table 5-1 of the guide)**: costs and years **match** on all items (telephone 80k/1905, telegraph 40k/1837, customs 25k, saloon 16k, restaurants 50k/100k/1850, hotels 65k/175k/1878, warehouse 25k, post office 35k/1840, refrigerated 50k/1860, silo 35k/1873, liquids 50k/1885, water 25k, sand 30k, roundhouse 120k). Divergences: (1) passenger bonus 10/15/5/15/25% in the code and in the final LNG, the manual and the guide say 20/30/10/20/40%; (2) the telegraph is **no longer sold after 1910** (not mentioned); (3) an item with a date appears only from **September** of the year (`month >= 9`); (4) without sand the code **doubles the grade** (g -> 2g), the guide says "50% slower"/"half speed"; (5) without water, steam x0.5 (the guide: "much slower"); (6) switching to the larger item gives no credit for the smaller one, and there is no sale of improvements; (7) there are disabled rows (Turntable, Second/Main Track Line, Engine Shop 25k) that the manual does not mention; (8) customs: 8 days per subject car, 4 with the improvement ("reduces by 50%" matches).
- **Station fee**: the manual says $1,000 per cargo; the code $2,000 per car at each end (cargo.md 6); a station with no owner charges and **nobody receives it**.
- **Use of another company's track**: `docs/reference/manual-rules.md` does not give the rule; in the code there is no usage charge, only the split of the revenue by tiles of the stretch (6), with a limit of 4 foreign owners.
- **Signals and priorities**: the manual (Express/Normal/Slow/Halted) matches; it does not mention the +4 on own track, the throttle > 65 (priority 0) or that equals block each other (5).
- **Refunds**: the manual does not say; code: no refund for track, station, improvement or train; a sold industry returns half (2.4).

## Open items
- Names of classes 13..17 (dark/brown/gray/beige rocks and rock with coast by appearance; no name in the `.lng`).
- Station size change (`0x46aef0`, bits 1 and 2): the book value and the building type are described, but the branch has no differential test; the space validation in the UI (`0x4087a0` for the larger footprint) was read only in general lines.
- Bulldozer (`0x428930`): described from reading and from the cost asm; no differential test. `DAT_00567684` is only zeroed and used there. What the reputation `company+0x4229` controls outside the yearly evaluation (`finance.md` 8.1) was not traced.
- Exact moment of the stop change (and of the reset of the track mileage) relative to `train_arrive`/`0x4d2c10`; only the effect (per-stretch counters, up to 4 foreign owners) is settled.
- Deadlock of trains of equal priority (5): inferred from the code, not observed in play.
- `0x439930` writes off the account and the category without touching cash or net worth (train sale/accident): the double-entry identity of `finance.md` seems to break; not investigated.
- Meaning of the `aux` shape bytes of `0x5365e8` and the A* costs (`0x463b30`) only in general lines.
- Resolved here: improvements (3.4), track and station fee/split (6), signals/priorities (5), refunds (2.4), effect id `0xd` (industry purchase price), `cost2` (only marks that "something was built" in `0x4cc060` alongside `cost`; it does not go to the ledger), `0x4cdd50` (deletes the train, no refund), scenario option `+0x1bf` (available bridges: 0 = by year, 1..5 = fixed limit; menu `0x4658f0`, ids `0xa582..`).

## 10. Construction primitives (`crates/rt2-sim/src/build/`) [V: function snapshots]

Ported function by function over the raw save records; the context is the `Ai` (view of the train step + track globals), so that the AI and the player's commands (`Command::Build`, `cmd_execute` packets `0x4b0210`) use the same code. Verification: `crates/rt2-sim/tests/build_snapshots.rs` (original stopped at a call, or called directly by `snapdirect.py` with a command packet; save before/after compared field by field). Identical cases: `lay1` (`0x4cc060`, 59 tiles, earthwork, double track), `bc1` (`0x409010` medium station, 4 rolls in `0x40bb40`), `upg1`/`buy1` (`0x434850`, `0x46aef0`), `net1` (`0x46a370`), commands `cmdtrack` (`0x16`), `cmdstation` (`0x17`), `rejsite` (`0x17` refused), `buytrain5` (`0x19`), `stopins3` (`0x1d`), `stopdel3` (`0x1e`), `deltrain3` (`0x1f`) in the Example; `aust_station`, `aust_badsite`, `aust_track` on the Austria map (`.MP2` converted). Partial: `eng3` (`0x20` with the train on the track, the locomotive is not put back, `0x413550` head branch). The AI snapshot `dl0_rich_c5` (first real expansion: track, station, improvements, networks, train purchase attempted) came out identical.

### 10.1 `track_lay_route(company, x1, y1, x2, y2, d1, d2, preview, single, electric, bridge)` (`0x4cc060`)
1. Writes `track_single`/`track_electric`/`track_bridge_type`; `x2 == -1` or origin = destination: one step toward `d1`.
2. `track_pathfind` in construction mode (`d_start = (d1-4)&7`, `d_end = d2`, company); the path comes back in a ring **origin first**: for each node `A` (direction to the previous one), `B` (to the next one), bridge mode (high nibble) and span (2 high bits) and the tile's cost (`*param_16`); `*param_19` counts steps that touch a tile with no track (deducted from `company+0x4260`; with `0x57022a` and a negative balance the search fails, `0x574b7c = 1`). At the origin, `B` is the direction of the first step (the final `bVar4` is the direction, not the pointer back; also fixed in the AI's A*).
3. Earthwork with log (`0x426250`): 3 passes of `track_level_edge(x, y, B, 0, pass == 0)` on nodes `0..n-2`; then `0x427ba0` on nodes `1..n-2` in mode 1/4/6 (next end with mode, 1 or 2 steps away) or span 1 (up to the span node 3).
4. Pieces (`tile_track_add`, mask `1<<A` at the destination, `1<<B` at the origin, both in the middle): a bridge tile with another company's piece only loses `+0x23&2`. With double track (`single = 0`), no span and outside a mode 0 bridge, `tile_track_set_double` (train on the tile: not ported, `todo_hook`).
5. Grade `+0x12 = min(|ftol(track_segment_grade(A,B) * 1000)|, 120)`; book value `+0x15 += tile_cost >> 3`.
6. Earthwork: `per = ftol(m(0xa) * 600f)`; for each recorded vertex `d = |h - h_old|`: total `+= d`; `d * per` divided among the tiles with track of the 4 around the vertex (`/n >> 3` in `+0x15`; interior only when the path touches the edge). Cost = path cost + `per * total`.
7. `0x4cb090(box ± 1)`, redraw rectangle; if cost or cost2: `0x4398d0(company, 3, cost)`, `+0x4260 -= new`, company cash (`+0x4233..`) and global (`0x573d7e..`) by the tiles within ±20 of the origin.
8. With fewer than 20 stations `station_networks_rebuild`, otherwise `0x5794f0 = 1` (redone in the monthly step); `0x4d3640` (route refresh of all trains) and `0x4d3600` (`+0x93 = 1`). No rolls.

`tile_track_add` (`0x4164f0`): new zeroed piece with mask, owner, `+5 bit3 = span`, `+0x23 bit4 = electric`; bridge mode: `+0x11 = type`, wood removes the double, `bit6` = river bridge, `tile+2 |= 0x80`; company counters (`+0x182/+0x186/+0x18e`, `+0x47c + terr*0x1ed`), territory counters (`+0x50`) and globals `0x573d1d/21/29`. Existing piece: OR of the mask, electrifies (counters), bridge, span. `tile_track_set_double` (`0x416210`): refuses span and wooden bridge; `+0x18a/+0x186`, `0x573d25/21`.

### 10.2 Tile rebuild (`0x4cb090`) and redraw
For layers 4 (single) and 5 (double), tile by tile of the box: clears `tile+3 & 0x40`, removes the layer's overlays, joins the corners cut by the neighbors' diagonals (table `0x5369e8`) and the piece's own overlay (`0x5365e8`/`0x536594`), recomputes `+5` of the span tiles (and `tile+3 |= 0x40`), the bridge sprite `+0x10 = ((type*16 + v)*2) - 0x20` (`-0x10` with `+0x23&3`; `v` of 0..7 by the river, `0x462a70`) and the straight axis `+0x23&8`, `+0xf` of electrified pieces; end: `0x424c10(box ± 1)`. The overlay lists are runtime-only (only `0x4cb090`, `0x4294d0` rivers and `0x428fe0` roads create them; `0x42a7d0` terrain transitions); the save stores `tile+6 & 0x80` (has overlay) and `tile+2 & 0x40` (`0x4258e0`). The clone models the presence: a tile with a new track overlay -> `0x80`; a tile that had only a track overlay and no longer has it -> cleared.

`0x417770` accumulates the rectangle; `0x417c40` (map painting, for example inside `building_construct`, `0x502f60`) recomputes `tile+6 & 1` (`0x417880`, flat) and the light: `0x416bf0` (tile light, `atan` of the slopes, constants `0x535278`, `0x535268`, `0x535238`, `0x535218` of `.rdata`) and `0x416d40` (`tile+6 & 0x20` = light of the 4 vertices equal to that of the tile). `track_lay_route` alone does **not** paint.

### 10.3 Stations and buildings (`building_create` `0x409010` -> `building_construct` `0x409a30`)
New record (not zeroed, `pool_alloc(NULL)`); fields of 0x409a30 (`+0x93 = 0.5`, `+0x47 = 1.0`, `+0x3c` year...), `+0x52` (station: class of the nearest city `0x42fa30(x, y)`, `+0x11`), clocks `0x40bb40` (**4 rolls**), geometry/structures/terrain (`crate::tilemark`). The footprint extensions (`shape +12..+15`) are computed at startup by `0x471b10` (zero in the executable). Station: anchor cell (flag `0x10`), `tile+6 |= 2`, station record (`station_init` `0x4be840`: name `0x42f910` "City"/"City Junction"/... LNG 1034..1039 with bits `+0x2d` of the place, with no city LNG `0x553998[0x5705ca++ & 3]`; `+0x12/+0x16` cell `0x20`; `+0x4d` site class `0x4be430`; `+0x49 = 1<<size`; `company+0x176/+0x172`; `place+0x42 = now + 0x24ea00`; networks), structure type 4, `tile|=8` under the `&0xc` cells; track: anchor with edges `dir±2` and the two neighbors (cost of `0x463a20` single/no electrification/wood in ledger 3; double during the AI's turn `0x5746ec`; electrified if there is electrified track within ±4 or half of the company's network is electric); `0x4cb090`, links `0x4071b0`, supply/demand `0x4bebf0`, `0x424c10(anchor ± 4)`, painting, price `ftol(m(8, company, region) * type_cost)` in ledger 1 and in `+0x99`, place list.

Placement (`0x4087a0`, `crate::build::place`): cell rules (see `tilemark::can_place`) plus, for a station: anchor and neighbors on the map, territory right (`+0x479 & 2`), anchor with no foreign edges and no other station, buildable edges (`0x4629f0` x3) and `0x4603a0`.

### 10.4 Improvements (`0x46aef0`, `0x434850`) and networks (`0x46a370`)
As in 3.4; the size change remains unported (`todo_hook`). `station_networks_rebuild`: numbering by connectivity (`track_route_exists`) in list order, `+0x4b1` = companies that can use it, connection bonus (`place+0x36`, category 4) when two cities are in the same network, `company+0x17a/+0x1aa`, scenario trigger 4 (queued as `AiCommand::FireTrigger`).

### 10.5 Commands (`cmd_execute` `0x4b0210`, `crate::build::cmd`)
| Id | Fields (after `+0xc` company) | Action |
|---|---|---|
| `0x0a` | `x,y,radius` (i16) | `bulldoze_area` (10.6) |
| `0x16` | `x1,y1,x2,y2,d1,d2` (i16), flags `+0x19` (bit1 single, bit2 electric, bits 3..5 bridge) | `track_lay_route` |
| `0x17` | `x,y` (i16), shape `+0x11`, hint `+0x12` | `0x4087a0` (company, any ground, station) and `building_create(x, y, shape, 0, company, 0, hint)` |
| `0x18` | station `+0xc` (i16), mask `+0xe` | `station_buy_improvements` |
| `0x19` | station `+0xd`, engine `+0xf`, copy from `+0x10` | `train_buy` + `0x4d3f40` |
| `0x1d`/`0x1e` | train `+0xc`, index `+0xe`, station `+0xf`, `x*2+waypoint` `+0x11`, `y` `+0x13` | insert/delete stop |
| `0x1f`/`0x20` | train `+0xc` (engine `+0xe`) | sell train / swap engine |
| `0x2a` | territory `+0xd`, mask `+0xe`, price `+0xf` (i32) | `0x43e8e0`: `territory_set_rights` `0x4c8540` per bit (also on the territories with `+0x2a == t`, from last to first), `0x43df20` (`+0x422d/+0x422e`), account 2 `+= price`, cash `-=` |
| `0x2d` | building `+0xd` (u32), buy `+0x11` | `0x43eb60` (sale: owner only; account 5 and cash return `+0x99`, category 3 loses half) |

`cmd_execute` validates nothing beyond live ids and the geometry of `0x17` (docs/spec/commands.md 1.2); the window checks (cash `0x43a060`, industry purchase: Expert model `0x573d78 == 2`, permission `0x5706b9`, purchasable type `0x535c39`, track right `+0x479 & 2`; building/industry shapes in `0x17` only in the editor) are in `Ai::check` (`CmdError::InsufficientCash`, `NotBuyable`, `EditorOnly`), applied by `World::apply_build` before executing. The price of the territory rights (`0x440fb0`, window `0x43e760`) comes in the packet and was not ported. Building a building/industry (editor) uses `building_create` with a `todo_hook` for the field textures (`0x409120`/`0x429fc0`/`0x42a7d0`), the links `0x4072c0` and the production `0x40a610`.

### 10.6 Bulldozer (`bulldoze_area` `0x428930`, command `0x0a`) [V: `doze_track`, `doze_trees`]
Tiles at distance (f32, truncated) `<= radius`. Pass 0 (validation and price): track -> `track_bulldoze_tile` in validation mode (`0x4286a0` -> `0x4caaa0`: actually removes without counters, with reason 1 station, 2 foreign track, 3 train; **restores** the pieces from a backup of the box ± 1, reallocating the freed ones, and rebuilds the tiles twice) and `+1000`; own building (or industry with no owner) `x = m(0x130) * price * {0.1 own, 0.75 neutral}`, `cost = ftol(cost + x)`, `capital = ftol(capital + x)` (foreign building: reason 7; link with a foreign station: 8); trees `1000 * tile_tree_count`. Cash < cost: reason 6. Payment: account 2 `+= capital`, category 5 `-= cost - capital`, reputation `+0x4229 = ftol(+0x4229 - (sqrt(cost') + 200))` (0 with no cost). Pass 1: real `track_bulldoze_tile` (`tile_track_remove` `0x4162b0`: counters, piece freed if layer 2 is empty, book value `+0x15*8` in `0x567684`; the neighbors' edges that enter the rectangle, `0x4cb090`, networks) with the book value written off (category 5, account 3, net cash zero), `0x429fc0(x, y, 0, -100, 1)` (no roll: removes vegetation and trees) and `0x408e70` (building demolition `0x40adb0`: the existing port is in `tick/town.rs` over the `SimState` and has not yet been brought to the train view: `todo_hook`). Reason 5 (illegal layout) is never written by the original (`*reason = 5` only if it is not already nonzero). A refusal with a message opens a modal box in the original (snapshot impossible via `snapdirect.py`); the reasons are [S].
