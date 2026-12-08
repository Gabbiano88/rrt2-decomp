# Reverse-engineering workflow: dump, classification and coverage

> English translation of [`re-workflow.md`](re-workflow.md). The Portuguese original is the reference; if the two disagree, it wins.

## Regenerating

```sh
re/scripts/dump_program.sh          # Ghidra headless: imports, analyses, dumps (~100 s)
python3 -I re/scripts/classify.py   # reads the dump and re/symbols.toml, writes re/coverage.toml
```

- `dump_program.sh` runs `/opt/ghidra/support/analyzeHeadless` on `re/bin/RT2_PLAT.EXE` (read-only), applies the names from `re/symbols.toml` and writes `re/db/program.json` (ignored by git: it is derived from the binary). The Ghidra project is temporary and lives outside the repository (`RRT2_GHIDRA_DIR`, default: the scratchpad; `ANALYZE_HEADLESS` swaps the executable). The Java script is in `re/scripts/ghidra/dump_program.java`.
- For each function the JSON holds: address, size, callees, callers, imported APIs (`DLL!name`), referenced strings, data addresses and whether Ghidra's Function ID identified it.
- Ghidra sees 2945 functions (1108 are thunks of the incremental linker's jump table); the plan's "3082" came from another count. `classify.py` collapses the thunks: callers and callees are seen through them, and each thunk inherits its target's category.

## What `classify.py` does

Rules in order: `lib` (Function ID, the CRT region from the first FID function on, Smacker, small Miles wrappers, only CRT/kernel32 APIs), `platform` (user32, winmm, kernel32 file/registry/time, file strings), `render` (DDRAW/GDI32), `audio` (Miles, `.raw`/`.wav` strings), `ui` (`.win`/`.imb` strings, text markup), `sim` (simulation strings, only as a candidate). Propagation goes only upwards and by exclusivity (a function called only by `lib`/`render`/`audio` inherits; for `render` and `audio` only from API evidence). A function that only calls `lib` does not become `lib`. The classification is a triage hint, not proof: `why` records the evidence.

## How humans and agents edit `re/coverage.toml`

1. Name the function in `re/symbols.toml` (it becomes `status = "named"` on the next run).
2. To correct the category or raise the state (`unknown` → `named` → `spec` → `verified`), edit the entry in `re/coverage.toml` and add `manual = true`. Manual entries are kept in full on every new run of `classify.py`.
3. `spec` requires the function to be described in `docs/spec/` or `docs/formats/`; `verified` requires a differential test (`docs/oracle.md`).
4. Run `classify.py` again to update the summary at the top of the file (counts per category and state, "sim spec coverage") and copy the numbers into the README and `CHANGELOG.md`.

## Exporting the decompiled C (`re/db/decomp/`)

To study the binary in parallel without competing for REA's single session, export the C of every function:

```sh
re/scripts/export_decomp.sh         # Ghidra headless: imports, analyses, applies names, decompiles (~140 s)
```

- `export_decomp.sh` runs `re/scripts/ghidra/export_decomp.java`: it applies the function names and the global/table/string labels (with their comments) from `re/symbols.toml`, decompiles each non-thunk function with `DecompInterface` (a 60 s timeout per function) and writes `re/db/decomp/<addr>_<name>.c`. Each file starts with a header: address, size, category/state from `re/coverage.toml`, callers and callees (by name).
- It also writes `INDEX.tsv` (addr, name, category, status, size, file) and `FAILURES.tsv` (functions whose decompilation failed; their files carry `DECOMPILE FAILED` in the header). Last run: 1835 functions exported, 2 failures, 1108 thunks skipped (2945 in all).
- The directory is wiped and regenerated in full on every run (it is not incremental; it takes ~2.5 min). `re/db` is ignored by git (derived from the binary).
- Run `classify.py` first if you want an up-to-date category/state in the header.

### How agents use it

1. Explore with `rg`/`grep` over `re/db/decomp` (by name, string, constant, API, `INDEX.tsv` to filter by category/state). Example: `rg -l 'rng_state' re/db/decomp`.
2. Confirm details with REA only when needed (xrefs, disassembly, types, annotations).
3. After adding names to `re/symbols.toml`, run `re/scripts/export_decomp.sh` again to spread the names (in the functions themselves and in their neighbours' calls).

## Parallel work: `re/pending/`

When several agents work at the same time, none of them edits `re/symbols.toml`, `re/coverage.toml`, `CHANGELOG.md` or the READMEs. Each writes its results to `re/pending/` (ignored by git):

- `<name>.toml`: `[[symbol]]` entries (the format of `re/symbols.toml`) and `[[coverage]]` entries with `addr`, `category`, `status` and `why`
- `<name>.tsv`: bulk classification, with the header `addr, category, confidence, why`
- `<name>.changelog`: lines for `CHANGELOG.md`

Then whoever coordinates runs `python3 -I re/scripts/merge_pending.py`. The script applies everything and marks the entries `manual = true`, calls `classify.py` to recompute the summary and moves the files to `re/pending/merged/`. Symbol-name conflicts are reported and never overwritten; the status only goes up (`unknown` < `named` < `spec` < `verified`).
