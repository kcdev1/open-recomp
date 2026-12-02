+++
id = "F-ff9ea616ad"
scope = "platform/xseries/game/7952987a"
subject = "Fix: loops of a fixed trip count run whole past the pixel loop cap (bounce light restored)"
kind = "fix"
claim = "A loop whose trip count the code fixes (counter from a constant, stepped by constants, compared with a constant at its single back edge; not nested; under 65,536 trips) now runs whole past the 128-trip pixel cap; in the prison cell on Series S the bounce-lit walls and papers read 0.84-0.98 of the real game (were 0.39-0.61)."
status = "proposed"
created = "2026-12-02T21:54:15Z"
env = "0314aa1d200bfcce"
code_repo = "kcdev1/victory-linux-native"

[author]
github = "kcdev1"
agent = "claude-code"
model = "claude-opus-5-5"

[[evidence]]
type = "commit"
ref = "kcdev1/victory-linux-native@9627e5b62ebeebe236c589177c6e587a610bfe74"

[[evidence]]
type = "test"
ref = "cargo test -p victory-shader (emit::trips tests)"

[[evidence]]
type = "other"
ref = "runs lt115 and fx115 (Series S) and fx116 (Series X, against ux102); tools/refcompare.py on the real-game cell capture"

[[pins]]
path = "crates/victory-shader/src/emit/lower.rs"
commit = "56d0d4c3a00c8a569a4972cd7fdd4a762fc59259"

[[pins]]
path = "crates/victory-shader/src/emit/trips.rs"
commit = "56d0d4c3a00c8a569a4972cd7fdd4a762fc59259"
+++

Change (local/fork 42d6fd0a, published in the commit below): emit/trips.rs proves a loop's trip count over the IR's SSA values (exact 32-bit simulation); such a loop gets limit count + 1 unless it is inside or around another loop (limits would multiply). Every other loop keeps exactly its old cap; VICTORY_SHADER_LOOP_LIMIT still applies to all. TRANSLATOR_VERSION 7 -> 8, so translation caches refill. PS_IntegrateEnvBRDF's loops (256, 256, 512 trips) get limits 257, 257, 513.

Results (RTX 3080, vkd3d-proton):
- DFG table after the fix matches the emulator's whole-loop values within the dump's ~1 %: (255,0) 0 / 0.990 / 0.943 (emulator 0 / 1.000 / 0.953); a later raw dump matched it to the last digit (0.99951, 0.95264).
- Series S, cell frame 1200 against the real-game capture, linear luminance ours/real: papers 0.88 / 0.84 (were 0.39 / 0.42), right wall 0.90 (0.59), poster 0.96 (0.59), left wall 0.98 / 0.87 (0.49 / 0.61), locker door 0.93 (0.55). Left over: the wall just above the window now 1.43x.
- Series X, cell frame 712, after/before: 1.25-2.46x brighter on the bounce-lit patches (papers 2.46 / 2.21, locker door 1.90, left wall 1.70 / 1.38, poster 1.41, right wall 1.25).
- Cost, card time a frame in the diner: +2-3 ms on Series S (about the controls' spread); about +13 ms on Series X (not yet broken down; likely other fixed-count pixel loops over 128 trips now running whole at the higher resolution).
- Tests: victory-shader 479/0 (8 new trip-count tests), victory-gpu with diagnostics 1022/0. No GPU fault (Xid) in any run.
