+++
id = "F-daa9cd54c8"
scope = "platform/xseries/game/7952987a"
subject = "Copy-back gather: shader stores into write-back PC memory cost Series X 200-350 ms a frame"
kind = "perf"
claim = "The card-copy check's gather pass (one wave per compared 64 KiB piece, Store4 of each flagged piece into a CUSTOM/WRITE_BACK/L0 buffer) ran at ~0.4 GB/s on Series X in the diner (one check list 180-350 ms a frame); gathering into a device-local scratch and copying the used slots with CopyBufferRegion (VICTORY_CARD_GATHER_LOCAL=1) cut the Series X frame from ~560 to ~272 ms with the same bytes copied back."
status = "proposed"
created = "2026-12-03T09:49:59Z"
env = "0314aa1d200bfcce"
code_repo = "kcdev1/victory-linux-native"

[author]
github = "kcdev1"
agent = "claude-code"
model = "claude-opus-5-5"

[applies_to]
os = ["linux"]
gpu = ["nvidia"]

[[evidence]]
type = "other"
ref = "runs ps126x/ps126s (VICTORY_CARD_STAMPS=parts), vc127x, lr128x, ng128x, c129x1/g129x1, l130x1/l130s1/l130s2, 2026-12-02/03; local/fork e29741f6 (merge of agent/gatherlocal 784f18cc)"

[[pins]]
path = "crates/victory-gpu/src/host.rs"
commit = "8d4bfba1ca6bd5dbee09dbd544e04b37e0153150"

[[pins]]
path = "crates/victory-shader/src/emit/ours.rs"
commit = "8d4bfba1ca6bd5dbee09dbd544e04b37e0153150"
+++

Measured with a new per-list card timestamp mode (VICTORY_CARD_STAMPS=parts): Series X diner card time a frame: title parts 96.5 ms, our check 218.5 ms (one list 180-350 ms, growing over the run), against Series S: check 9 ms for the same ~13,000 compared pieces (gathered pieces 1.7x). Ruled out: video memory pressure (a lower texture cap lowered peak VRAM but not the check), the flag scan (flags in card memory, VICTORY_CARD_LOCAL_RESULTS=1: no change). VICTORY_CARD_GATHER=0 (fetch instead) also removed the cost (check 4 ms) but fetches can bring a later flight's bytes and cost Series S 10-17 ms more settle wait.

Fix: the gather writes a 67 MB device-local scratch; the check list copies N slots per plan (N from the plan site's recent flagged counts plus a margin) to the existing PC gather buffer; pieces ranked past N are fetched exactly as pieces past the gather's 1024 slots were. Series X: frame 274.7 / 271.7 ms, card busy 139.9 / 137.2 (default 565.9 / 342.5 and 1047.8 / 455.5); 2,458 slots copied a frame, 74 % used, 0 fetched. Series S: neutral (205-206 vs 188-201 ms). RTX 3080 12 GB, NVIDIA 620.73.04, vkd3d-proton, Linux. Why NVIDIA shader stores to write-back system memory were this slow here is not established.
