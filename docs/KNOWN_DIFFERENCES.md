# Known differences from KKL (set aside, may revisit)

Things UKi draws differently from KKL, or does not check, that were dropped on purpose or left for later. Each entry
says why it was set aside. The details and the tools to reproduce each one are in `PLAN.md` and `docs/PLAN_HISTORY.md`
(search the name). Started 2026-11-20.

## Skipped by decision (user)

| What | Where seen | Why dropped |
|---|---|---|
| One-frame skirt ties: a skirt half one frame off KKL's | pool 304 LeftArm=42/87, 308 LeftArm=58, 309 LeftArm=64 (flipped 2026-11-20 by the angle fix), preset pose063, pair sets Chara_SetSize / Huku_Skirt / VibratorSet (Ashi2=9) | Skirts accepted at ~98% (user 2026-11-20). Cause: Flash's hit-test edges differ from getBounds by up to a twip with a hidden shift we cannot compute (92% of edges right). Pencil skirts (Skirt 22-24) also lean on a fitted ground phase (0.84) |
| Outline-level differences (1 px edges) | pool leftovers, many pictures | user 2026-11-20 |
| Belt 18 glitch: KKL draws a hand mask as a solid column | 9 pool pictures (`kkl_glitches.txt`) | KKL bug (ObjData["Belt"] has 18 entries); left out of scores, user 2026-11-15 |
| Load-order results: anything that depends on what was loaded before | preset02 (hat over bangs hides `hairUnder/mae_sen` after a code load), HairBack hidden after SetSize, nose left unmirrored when NoseScaleX changes in a load, Pupils staying put when only EyeballX/Y/Scale/WidthRight change (48 pair misses) | KKL bugs (user 2026-11-20): we keep the menu-click / fresh result |

## Left open (not solved yet)

| What | Where seen | Known so far |
|---|---|---|
| Glass-diamond piece by the lower leg that only KKL draws | rand_304 LeftArm=51_LeftArm2=141 (images in `_work/open_compare`) | Unnamed piece (`-` in blob ranking). The same picture has the belt mask below |
| Belt mask drawn | rand_304 LeftArm=51 (1.6k px) | KKL draws Belt1's `beltDou/belt0/maskMc` although Huku_BeltSet makes it beltNakaSen0's mask; 108 pool pictures with that layout do not show it |
| Faint red smear 85 px left of the body | rand_300 LeftArm=3 | Only KKL draws it (alpha ~40, not a Mark copy) |
| Head-box sliver | rand_306 LeftArm=57 | A skirt sliver inside a wide head box |
| Small head difference | preset group face047 (head solid 10, limit 8) | Not looked at yet |
| Arm slivers at sleeve edges | arm color / Glove_mask / Elbowpad rows in pool ranking | Not strokes; trees, masks and order equal KKL's. The sleeve fill edge differs ~1 px (KKL's tip sharper). Idea: compare one sleeve outline point by point |
| Wing spikes (thin strokes) | rand_305 LeftArm=87, rand_306 LeftArm=31 | Not checked since the device-space stroke fix |
| Nipple scale under clothes | Lisbeth real character | Differs in the tree, no visible pixels |
| Ground step one off for some leg poses | Ashi2=9 with vibrator / default skirt | Fitted `ground_phase` 0.84; KKL's ground loop is not a pure function of getBounds |

## Not checked against KKL

- Hidden code fields without rules: `_separate` in the 8 classes that read it with other tabs, hairpiece copy lines
  (HairEx part of Hair_Sen), Ear `_sen` / `_senColor`.
- Hairpiece `turn=0` ribbons.
- Slider extrapolation (older codes with values past today's ends) for accessory copy sliders.
- Source coverage candidates (`tools/kkl_coverage.py`): piece writes in KKL's code that no rule names. Candidates,
  not proven faults.
- Code versions 104 and older (out of scope, user 2026-11-19).
- Open-step sliders in the editor: each top offers 0-4 steps (jacket 0-1) whatever its real number of click
  steps; past an item's last step it keeps the last look. The real count per option is in HukuClickGimmick.

## Layered output (by design, may want an option)

- Body layers keep the dressed shape: a worn Bura / Nawa holds the breasts at frame 1 (nude they settle at 6) and keeps the
  navel line. A game wanting the free shape under torn clothes would need an option.
- The regression test does not check layered output.
