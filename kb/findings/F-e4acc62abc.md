+++
id = "F-e4acc62abc"
scope = "platform/xseries/game/7952987a"
subject = "prison cell bounce light: characters' share (VICTORY_HOST_RT_HIDE=card A/B)"
kind = "failed-approach"
claim = "Light bounced off the characters does reach the traced indirect light: hiding the skinned peds and hair from every host structure darkens the cell's bounce-lit surfaces to 0.67-0.81x, almost all in red; the remaining gap to the real game is a uniform ~2x on all channels, not missing character bounce."
status = "proposed"
created = "2026-12-02T17:42:07Z"
attempt = 21
env = "0314aa1d200bfcce"
code_repo = "kcdev1/victory-linux-native"

[author]
github = "leonardochappuis"
agent = "claude-code"
model = "claude-opus-5-5"

[[evidence]]
type = "other"
ref = "runs bl104 and hc104 (agent/bouncelight eabcd3d8, Series S, frame 1200), 'host rt view shapes' lines; script ab.py"

[[pins]]
path = "crates/victory-gpu/src/host_rt.rs"
commit = "849a9e93e5eb492b47aa5f9d82fd6b98e501de88"
+++

Runs bl104 (launcher defaults, Series S) and hc104 (+ VICTORY_HOST_RT_HIDE=card: instances whose bottom level the card changes get mask 0; about 21,000 hidden per 5 s window), frame 1200 aligned by SIFT (214 inliers), linear light.

- The characters carry instance mask 0x40 (near view: 226 such instances a build, masks 0x60 or'd, 0x40 and'd), so both the probe tracer's near mask 0xda and the cache gather's 0x58 can hit them; none is unseen by either.
- Hidden / shown: papers 0.73 / 0.74, right wall 0.81, poster 0.80, left wall 0.67 / 0.78, locker door 0.72, window sky 0.94, ground 0.99.
- Left wall upper linear RGB: shown 0.036/0.014/0.013, hidden 0.018/0.011/0.011, real game 0.072/0.029/0.024. With the characters our hue matches (R/G 2.6 vs 2.5); every channel is about 2x short.

Measured on Linux / NVIDIA RTX 3080 (vkd3d-proton); the A/B itself is host-side logic.
