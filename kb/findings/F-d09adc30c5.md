+++
id = "F-d09adc30c5"
scope = "platform/xseries/game/7952987a"
subject = "prison cell bounce light vs real-game capture: not a tone curve"
kind = "failed-approach"
claim = "The cell's dark bounce-lit surfaces are not explained by the reference capture's tone curve: dark directly lit pixels match the real game (0.93-1.09x linear luminance) while bounce-lit walls and papers at the same lightness are 1.6-2.6x too dark."
status = "proposed"
created = "2026-12-02T17:27:20Z"
attempt = 17
env = "0314aa1d200bfcce"

[author]
github = "leonardochappuis"
agent = "claude-code"
model = "claude-opus-5-5"

[[evidence]]
type = "other"
ref = "run rl98 (Series S, local/fork 2a5c61d2, frame 1200) vs reference-real-game-cell capture; script align.py + patches.py (SIFT alignment, linear-light patch means)"
+++

Method: our Series S frame 1200 (host ray tracing on, 13 of 14 ray programs, reflections traced) aligned to a real-game YouTube capture of the same shot with SIFT + RANSAC partial affine (44 inliers, scale 0.477); patch means in linear sRGB, Rec.709 luminance, ratio = real / ours.

| patch | kind | L ours | L real | ratio |
|---|---|---|---|---|
| shirt black lettering (darkest 15 %) | direct, dark | 5.1 | 4.6 | 0.93 |
| dark hair (darkest 30 %) | direct, dark | 9.3 | 9.9 | 1.07 |
| shirt median band | direct | 18.5 | 19.5 | 1.09 |
| shirt lit (brightest 30 %) | direct | 37.7 | 41.5 | 1.23 |
| window sky / ground / frame | direct | 78 / 43 / 25 | 84 / 47 / 26 | 1.18 / 1.25 / 1.09 |
| papers on the locker | bounce | 12.2 | 22.6 | 2.57 |
| lower paper | bounce | 9.3 | 17.8 | 2.39 |
| left wall upper / mid | bounce | 14.6 / 25.8 | 22.9 / 33.3 | 2.05 / 1.64 |
| right wall, poster | bounce | 18.9 / 16.0 | 25.6 / 22.2 | 1.69 / 1.70 |
| locker door | bounce | 8.5 | 14.2 | 1.88 |

A brightness or gamma difference would lift dark pixels most; here the darkest directly lit ones match. The capture's own scale explains at most the 1.1-1.25x of bright direct patches. Note: the missing light has a shape: in the real game the left wall beside the character carries an orange glow (bounce off her sunlit jumpsuit) that ours lacks. Measured on Linux / NVIDIA RTX 3080 through vkd3d-proton; whether the cause is OS or GPU specific is not known.
