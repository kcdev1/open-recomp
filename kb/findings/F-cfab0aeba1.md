+++
id = "F-cfab0aeba1"
scope = "platform/xseries/game/7952987a"
subject = "PS_IntegrateEnvBRDF's DFG table halved by the translator's pixel loop cap (all bounce light ~2x dark)"
kind = "bug-cause"
claim = "The shader translator capped pixel-shader loops at 128 trips (lower.rs count_iteration); PS_IntegrateEnvBRDF draws the 256x256 DFG table with three loops of 1024 Hammersley samples unrolled to 256, 256 and 512 trips, so they summed half the samples while dividing by 1024, and the table (and all indirect light it scales) was half."
status = "proposed"
created = "2026-12-02T21:54:06Z"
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
ref = "tools/gcn_emu.py differential run against the after-draw dump of PS_IntegrateEnvBRDF (a467d848ace5810d); tools/test_rftools.py"

[[evidence]]
type = "other"
ref = "runs lut112 and eb114 (Series S): DFG table dumps, max 0.477/0.500/0.494; draw state no blend, one target, viewport 256x256"

[[pins]]
path = "crates/victory-shader/src/emit/lower.rs"
commit = "56d0d4c3a00c8a569a4972cd7fdd4a762fc59259"

[[pins]]
path = "crates/victory-shader/src/emit/trips.rs"
commit = "56d0d4c3a00c8a569a4972cd7fdd4a762fc59259"
+++

How it was found (prison cell, Series S; the bounce-lit walls and papers were a uniform ~2x too dark on every channel against a real-game capture):

- The deferred lighting (TL_PS_PBR_MATERIAL_STANDARD) multiplies the indirect diffuse by the DFG table's .z and the indirect specular by .y/.x; there is no AO or bent-cone factor on the diffuse path.
- The table, dumped through a draw that binds it, peaked at 0.477 / 0.500 / 0.494 per channel; at N.V = 1, smooth, a split-sum table has y ~1.0 and the normalized diffuse z ~0.95. It is drawn once at load by one full-screen triangle, no blend, and the copy right after the draw already peaks at 0.5: the halving is in the translated shader.
- An independent single-lane RDNA2 emulator of the shader's native code (tools/gcn_emu.py, differential mode against the dump): with the loops cut at 128 trips it reproduces all 21 measured table values within 1-2 % (e.g. (255,0) = 0 / 0.500 / 0.4998); whole loops give (255,0) = 0 / 1.000 / 0.953. The 'div:2' output modifier on loop 1's v_rcp_f32 is correct (Vis_SmithJoint's 0.5; ignoring it gives 2.0), and every other opcode's lowering matched RDNA2.
- The 128 cap exists because data-driven loops hung cutscenes; a cut loop leaves at the cap through its conditional back edge with partial sums, silently.

Not OS- or GPU-specific: translator logic. Fix: see the fix finding of the same day.
