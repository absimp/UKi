# Pack data: what the converter reads and where each file comes from

`uki-convert.exe dist108.1 data/recipe.json data/kkl.ukpack` reads `recipe.json` and every
file below from the same folder. The folder is otherwise ignored by git, but these `.json` files are **tracked in
place** (see `.gitignore`), so `git diff` shows what a generator changed and `git checkout <file>` undoes a bad run.
Commit them together with the code change that needs them.

Not tracked (too big, re-creatable only by re-recording in KKL, so do not delete): `data/parts/`
(128 MB of per-tab recordings) and `_work/kklrec/meta_v9.json`.

## Rules for changing these files
- Regenerate with the script; do not hand-edit a generated file. All generators take the folder: `python -I tools/<script> data`.
- `colors.json` and `recipe.json` are **recorded and then patched in place** by the scripts listed under them.
  A patch script must be safe to run twice. If the file is ever re-recorded, re-run the patches in the order given.
- No `*.pre_*.json` backups: git is the backup.
- A new kind of rule: use the general form in `option_sets.json` (condition -> set a property of a piece). Its value
  is a table lookup or, since 2026-11-15, a **formula** (below). Add a new file/rule type only when that cannot
  express it.

## Formulas in `option_sets.json`
A rule may carry `"expr"` (the value) and `"when_expr"` (a condition on top of `when`), so a branch of a KKL class
can be written as it stands in the source instead of as a new rule kind:

```json
{"path": "chara/head/eye0/eyeball", "field": "x", "expr": "int(6 - slider(EyeballWidth) / 200) * table[opt(Eye)]",
 "when_expr": "worn(Megane) && set(Hat, hair0) == 0", "table": [0, 1.5, 2]}
```
- Operators: `+ - * / %`, `== != < <= > >=`, `&& || !`, `c ? a : b`, brackets.
- x / y from a formula are cut to whole twips from the double exactly, as Flash does (table values keep a thousandth of a twip of slack); `x(path)` / `y(path)` read a stored position as its exact twip. So write a formula in KKL's own order of operations (MeterPersent(a, b, X) = `a + (b - a) * meter(X)`).
- Maths: `int(x)` (cut toward zero, as ActionScript), `floor`, `ceil`, `round` (halves up, as ActionScript), `abs`,
  `sign`, `min(a, b)`, `max(a, b)`.
- Reads: `opt(Tab)`, `worn(Tab)`, `set(Tab, field)`, `slider(Name)` (raw value), `meter(Name)` (the slider as a share of its range, 0..1), `frame(path)`, `exists(path)`, `index(path)` (place among its siblings, 0 = drawn first),
  `shown(path)`, `x(path)`, `y(path)`, `sx(path)`, `sy(path)`, `rot(path)` (degrees), `meter0(Name)` / `opt0(Tab)` (the base character's slider share / option), `base(path, field)` (a piece on the base character), `has(Tab, field)` (1 when the character sets that setting itself), `timeline(path, field, frame)`
  (the piece as its holder's timeline places it on that frame, whatever the recording did to it: field x / y in whole
  twips, sx, sy, rot; the frame is a value, e.g. `opt(Bangs) + 2`), the rule's own `table[i]` and
  `table2[i][j]` (read as the decimals they were written with), and a bare name = a value an earlier rule set (`"field": "var:NAME"`). Quote a path: `frame('a/b')`.
- Hit tests: `hitbox(path, name, edge)` (one edge of the piece's named hit box in the character's space: 0 left, 1
  top, 2 right, 3 bottom), `bounds(path, edge)` (the same for what the piece draws), and `touch(a, a_prefix, b,
  b_prefix, b_max, s, tx, ty, lo, hi)`: Flash's hitTestObject on the screen. Each box is placed by scale `s` and
  offset (`tx`, `ty`), grown out to the pixel grid (low edges to n + `lo`, high edges to n + `hi`), then needs a
  strict overlap; the answer is the highest i + 1 of a box `<a_prefix><i>` of piece a that overlaps any box
  `<b_prefix><j>` (j <= `b_max`) of piece b, 0 when none does. `UKI_HITDUMP=1` prints each tested box.
  The edges and the screen placement are values (any formula, a bare name reads a variable).
- `base` (default 0) and `scale` (default 1) still apply to the result; `tab`, `table` may be left out.
- `"stage"` says when the rule runs while the tree is built. In build order:
  0. `"sliders"`: first, before anything is built: rules with field `slider:NAME` set that slider's value (the arm
     frame); everything after reads it as the character's own.
  1. `"hands"`: right after the sliders (held item grips, their masks, the bare hand's option, the forearm frame);
     `"turns"`: right after the hands (head turn of back hair, hat back, earrings), then `"leg_place"` (the legs
     placed by AshiHeight / douHeight).
  2. `"chest"`: after the recorded options are applied (chest frames, shoulder masks); runs again at step 7.
  3. `"head"`: the head group (turn, scale, height; wings; emotion marks); then `"body"` (body widths and heights by
     sliders), `"leg_order"` (the legs among their spare slots), `"thighs"` (thigh mask frames).
  4. `"trousers"` (the trousers' hip halves by the legs' classes), `"vibrator"`, then `"checks"` (checkbox tabs).
  5. `"meter"`: before the option sets (slider frames: KKL moves a holder to its slider frame right after placing
     pieces in it).
  6. left out: the plain stage, with the option sets.
  7. `"chest"` again (frame changes in step 6 bring fresh pieces), then `"frames"` (frames from tables and sliders).
  8. `"order"`: draw order, shown state and masks by the first case that holds.
  9. `"skirts"`: the skirt halves' frames from hit tests with the thighs (`skirt_frames.json`).
  10. `"places"`: after the skirts (pieces a slider moves between their timeline place and a table target).
  11. `"scales"`: values from several sliders (body scale, shoulder masks, pupils, gag).
  12. `"legs"`: raised-leg body positions.
  13. `"settle"`: resting frames by what is worn, then masks picked from whichever pieces exist.
  14. `"late"`: after the layer swaps, then `"arms"` (the arm sprites' draw order).
  15. `"copies"`: at the end, when the accessory copies (ribbons, marks, belts, hairpieces) are in the tree. A rule
      on a copy needs that stage; `*` in its path stands for digits, so `chara/head/mark*_*/faceMask` names that
      piece of every mark copy on both sides.

  Folding a special kind that runs at another moment means adding its stage to `Engine::build`
  (`general_rules(tree, ch, "<stage>")`).
- Fields a rule can set: x, y, sx, sy, rot, frame, reframe, `goto` (Flash gotoAndStop: the timeline places the children even
  when the piece is already on that frame; no colours painted), `place` (only the children are placed as that frame places
  them; the piece keeps its frame and content), `scale` (both sizes at once, each axis keeps its direction), `settle` (the piece rests on that frame unless the character
  sets its frame; the new frame's pieces keep colours and shown state), `mask_pick` (each existing piece of `names` becomes
  the mask in turn: the last masks, earlier ones are released and drawn), `above` (1: the piece goes above its sibling
  `names[0]`, 0: below; they swap when not so), `mask` (the clip `names[0]`, when it exists, is shown as a mask and cuts
  the piece), `show`, `sx_sign` (x column's first entry positive for 1, negative for 0), `flip_x` (x column negated), `matrix_at` (the whole matrix the holder's timeline gives the piece on that frame), `dress` (the clip goes to that frame, its
  children keep what was set on them), `jump` (plain timeline goto), `as_mask` (drawn as a mask), `cut_by` (the piece's
  mask is `names[0]`, whether or not it exists), shown, hide, alpha, nomask, mirror, `var:NAME`; and draw order:
  `after` (the piece moves right after its sibling `names[value]`) and `swap` (it trades places with that sibling,
  Flash swapChildren); `arrange` (the siblings named in `names`, all present, take the places they hold among
  themselves in the listed order; the path names their parent); `move_to` (the piece is taken out and put back at
  that place among its siblings, counted without it); `option` (the piece goes back to the base character's, keeping its
  place, then takes what option `value` (0 = first) of the rule's `tab` records: a piece whose frames were recorded as
  a tab's options); `enter` (the frame change of `frame` without colouring the pieces the new frame brings); `slider:NAME` (stage `sliders` only); `relayer` (the children take the depth and clip depth that frame of the piece's timeline gives them and
  are drawn in that order; children named in `names` take that frame's own symbol when it differs); `paint` (pieces in the piece with no colour yet, which a frame change brought, take the rule's
  `tab` colours by name: `color<slot>_<n>` its custom colour, else the colour that slot shows on the first of `names`
  that has one; `kage<slot>_<n>` through the tab's shadow shade, else shade number `value`). Variables: `var:NAME`
  keeps a whole number (cut toward zero), `num:NAME` the exact value, `var+:NAME` adds a whole number.
- `"replaces": true`: the rule replaces what the recording holds for its `setting` (a tab setting loses its recorded
  edits, `slider:NAME` its recorded keys; defaults stay). For layer swaps (recorded with KKL's history) and sliders
  recorded on one style of an item.
- A formula that cannot get a value (missing piece, index past the table) leaves the piece alone; a `when_expr`
  without a value counts as false.
- The converter refuses a formula that does not parse or calls something unknown, naming the rule.
- Formulas stay arithmetic on purpose: no loops, no assignments, nothing a modder cannot read. Language and tests:
  `uki/crates/uki-format/src/expr.rs`; what the engine answers: `uki/crates/uki-engine/src/formula.rs`.
- Checked 2026-11-15: all 391 table rules rewritten as formulas give the same 1,534 regression pictures, at the
  same speed.

## Files

| File | Made by | What it holds |
|---|---|---|
| install.json | `uki-convert --stamp dist108.1 data/install.json`, after any re-recording | name, size and hash of the 36 art files the recipe was recorded on; the converter refuses another install (`--force` skips the check) |
| recipe.json | recorder (`uki-convert` example `kklrecord`, `tools/kkl_record_parallel.py`, meta v9); then patched by `kkl_zubonleg0.py`, `kkl_menuext.py` (the four `*DouOption` tabs: recorded options 126-131 past KKL's menu length) | base display tree + what each tab option changes |
| colors.json | recorder; then patched in this order: `kkl_zubonleg0.py`, `kkl_glovearm2.py`, `kkl_skirtkage.py`, `kkl_itemslots.py`, `kkl_sodecolors.py`, `kkl_skirtslots.py`, `kkl_muneoption.py`, `kkl_eriura.py`, `kkl_skincolors.py`, `kkl_tanzones.py`, `kkl_fillslots.py`, `kkl_kutuunder.py`, `kkl_kutulong.py` | colour slot -> pieces |
| shades.json | `kkl_shades.py` | exact shade lookup tables |
| sliders.json | `kkl_sliders.py` / `kkl_sliders_record.py` | recorded slider keys |
| code_tables.json | `kkl_codetables.py` (live KKL dump; copy of `_work/kkcode/code_tables.json`) | code import/export tables |
| option_sets.json | `kkl_optionsets.py` | **general rules**: value/frame/shown from a table by a tab's option, with conditions and vars |
| order_rules.json | `kkl_orderrules.py` | **general rules** (stage `order`): draw order (swapChildren), show/hide and masks by the first case that holds; per rule, var `orderN` = the case picked before any change. Folded 2026-11-18 |
| table_frames.json | `kkl_framerules.py` | **general rules** (stage `frames`, fields `goto` / `place`): chest clips of tops (muneMoveData), sailor collar (SailorKataAr), eyebrows, hand width, turned side burns. Folded 2026-11-18 |
| skirt_rules.json | `kkl_skirtrules.py` | the legs' tables: depth class per pose (also read by `kkl_headrules.py`, `kkl_legsets.py`, `kkl_bodyrules.py`) |
| body_sizes.json | `kkl_bodyrules.py` (after `kkl_skirtrules.py`, `kkl_ashiframes.py`) | **general rules** (stage `body`): Chara_SetSize's width and height code (HipWidthFc: thigh, leg, foot by the leg frame row; haraboteWidthFc, BreastWidthFc, BodyHeightFc, Contour*Fc, MouthYFc) and Move_BodyYClass 29-129 (dou, mune, Collar by douHeight and raised legs). Folded 2026-11-18 (was engine code `body_sizes`); positions now equal KKL's trees |
| leg_place.json | `kkl_skirtrules.py` (reads `recipe.json` for the fresh slot order) | **general rules** (stages `leg_place`, `leg_order`, `thighs`): the legs' x / y by AshiHeight and douHeight (Move_BodyYClass 210-213, leg frame rows); the legs' draw order (Move_AshiClass 57-103: `arrange` to a fresh character's order, then `swap` with the spare slots by depth class); thigh mask frames by the leg's class. Folded 2026-11-18 (was engine code) |
| skirt_frames.json | `kkl_skirtrules.py` | **general rules** (stage `skirts`): Huku_Skirt as formulas: the screen placement from Move_HitLine's ground loop (solved for the step, no loop), each half's frame from `touch()` with the thighs, raised-leg and vibrator frames, hidden halves and leg pieces, `paint` for the pieces a frame brings. Folded 2026-11-18 (was engine code `skirts.rs`) |
| slotoffsets.json | `kkl_slotoffsets.py` | one-piece skirt colour slot offsets |
| leg_sets.json | `kkl_legsets.py` (after `kkl_skirtrules.py`: reads its leg classes) | **general rules** (stage `legs`): body positions by raised legs (Move_AshiClass 109-231, Huku_Pantu). Folded 2026-11-16 |
| ashi_frames.json | `kkl_ashiframes.py` | leg frame table (read by `kkl_bodyrules.py`, not by the converter) |
| trouser_frames.json | `kkl_trouserrule.py` (after `kkl_skirtrules.py`) | **general rules** (stage `trousers`): Huku_ZubonAshi 50-164: each hip half's frame by the legs' classes and a one-piece skirt above (`jump`), its own `right` / `left` piece hidden, the both-raised burumaColor piece, colours for the pieces a frame brings (`paint`), the seam cut by the thigh's douSenMask. Folded 2026-11-18 (was LegFrameRule, engine code in legs.rs) |
| pose_pieces.json | `kkl_posepieces.py` | limb clothing pieces that swap art with the pose |
| arm_table.json | `kkl_armtable.py` | arm frame and arm layer tables (read by `kkl_armrules.py`, not by the converter) |
| arm_rules.json | `kkl_armrules.py` | **general rules** (stages `sliders`, `arms`): Move_UdeClass: <Side>ArmFrame from upper arm and forearm (setupAngleAr, the large-breast rows), the arm sprites' layers with their spare slots, crossing arms, depth pins. Folded 2026-11-18 (was DerivedSlider, ArmLayer and arms.rs) |
| inputs.json | `kkl_armrules.py` | `inputs` (numbers only rules read: LeftArm2 / RightArm2) and `computed` (sliders rules set: the arm frames; editors hide them) |
| hand_rules.json | `kkl_handrules.py` | **general rules** (stage `hands`): Move_UdeSenClass: the held item's grip frame by the hand option (`jump`), its forearm copy, the grip line cut by the item's MaskMc, the first mask piece of the grip picks the bare hand's frame and masks the item (`mask` / `nomask`), the bare hand takes that recorded hand option (`option`), the forearm frame 1 / 2 by MaskMc0 (`enter`). Folded 2026-11-18 (was engine code `hands` in body.rs) |
| breast_rules.json | `kkl_breastrules.py` | **general rules** (stage `chest`): Huku_Breast pieces to the breast frame (`dress`), Huku_CorsetDou shoulder masks by the upper arm (`jump`, `as_mask`, `cut_by`). Folded 2026-11-18 (was engine code) |
| hide_rules.json | `kkl_hiderules.py` | hides between tops and skirts. **General rules** (formulas, stage `late`), appended to the option sets: the first special kind folded in (2026-11-15) |
| swap_rules.json | `kkl_swaprules.py` | **general rules** (stage `late`, fields `after` / `var:`): where the glasses and horns sit in the head's draw order (Huku_Megane 155-246, SetClass Horn). Folded in 2026-11-16 |
| turn_rules.json | `kkl_turnrules.py` | **general rules** (stage `turns`, right after the hand poses): head turn of the back hair (`matrix_at`: the matrix its holder's timeline gives on a frame), HatBack, wings, earrings. Folded 2026-11-18 |
| head_rules.json | `kkl_headrules.py` | **general rules** (stage `head`): head, side burns, back hair, emotion marks and wings placed as KKL computes them (Move_Head, Move_HeadYClass, HeadScaleFc, Huku_HanePosi; bodyDefault_y constants read off KKL's trees), wing and tail side switches. Was engine code (head_group). 2026-11-18 |
| ribbon_arm_rules.json | `kkl_ribbonarm.py` | **general rules** (stage `copies`): a lower-arm ribbon takes arm0's rotation instead of the arm frame when a held item resets the hand shape (Huku_RibonSet 1506-1533, Huku_Item 105-120) |
| mount_turns.json | `kkl_mountturns.py` | accessories attached to arms/hands follow them |
| copy_matrix.json | `kkl_copymatrix.py` | ribbon and mark matrices from their sliders; `counter`: pieces rotated against them (ribbon balls) |
| copy_place.json | `kkl_copyplace.py` | an accessory piece's x and y from its sliders, per attach point (hairpieces) |
| copy_holders.json | `kkl_copyholders.py` | attach-point holders KKL makes on demand (eyelid, inner eye, eyebrow) for mark copies: parent, depth, matrix |
| slider_places.json | `kkl_sideburn.py` | **general rules** (stage `places`): side burns and bangs placed by their height sliders between the timeline place (`timeline()`) and the option's table row (SetClass *_Height). Folded 2026-11-17 |
| slider_scales.json | `kkl_rootscale.py` | **general rules** (stage `scales`): values from several sliders as sums of `meter()` products: whole-body scale, shoulder masks, gag face, pupils, garter line, headband, open chest. Folded 2026-11-18 |
| piece_rotation.json | `kkl_piecerot.py` | piece rotations |
| mask_picks.json | `kkl_maskpicks.py` | **general rules** (stage `settle`, field `mask_pick`): the hand MaskMc0/1 on the arm line. Folded 2026-11-18 |
| copy_hide.json | `kkl_copyhide.py` | accessory copies hidden: by a hat's `_hair3`/`_hair4`, and hairpieces on attach points KKL never scales (NaN scale: not drawn) |
| setting_defaults.json | `kkl_settingdefaults.py` | KKL's defaults for code fields only rules read (hidden inputs such as `_g0`, `_separate`, `_hair0`) |
| default_copies.json | `kkl_default_copies.py` | accessory copies present by default |
| menu.json | `kkl_menu.py` | KKL's menu layout for editors: pages, rows, readable names, link switches (pairs from `SetLinkData` + each item's own copy function) |
| layers.json | `kkl_menu.py` | `layer_items`: tabs and accessory families a layered render gives their own layers (switchable items on KKL's clothing header row, Item0/1) |
| check_rules.json | `kkl_checkrules.py` | **general rules** (stage `checks`): FaceOption / EmotionOption / EyeOption boxes as bit tests (`int(opt(Tab) / 2^i) % 2`), played pieces stepped by `<tab><i>Frame`, Emotion reversal (`flip_x`). Folded 2026-11-18 |
| acc_fill.json | written with the KKL-added accessory options; `kkl_acc_colors.py` adds `colors` | accessory options built from art |
| vibrator_frames.json | `kkl_vibrules.py` | **general rules** (stage `vibrator`): Huku_Vibrator / EnterFrameClass for the picture's step: the step row by item, move (capped by the clothes in the way) and `VibratorStep`, the body's and item's frames, the item's place, the top clip's layers (`relayer`). Folded 2026-11-18 (was engine code with KKL names) |
| copy_lines.json | **by hand** from Chara_ColorClass BeltColor / BeltLineColor | pieces a copy's line colour paints (belts: the `sen` pieces) |
| acc_frame_rules.json | **by hand**, except its `Belt` entry (`kkl_beltrules.py`) and the `Ribon` shadow rule (`kkl_ribbonshadow.py`); run both after any hand edit | copy pieces' frames by copy setting or character tab (line styles, belt extra, belt by waist); `hide_only` rules just show (non-zero) or hide (0) pieces (ribbon shadow switch) |
| state_frames.json | `kkl_buramask.py` writes its own entries (`"src": "kkl_buramask"`: bra/rope chest mask frames by the tops' chest labels); the rest by hand | **general rules** (stage `settle`, field `settle`): resting frames. Folded 2026-11-18 |
| meter_rules.json | **by hand** | **general rules** (stages `meter` for frames, `late`; `replaces` the slider's keys): KKL MeterPersent sliders that set one property of one piece, `from + (to - from) * slider / range` (horn, glasses, wings, tail, back hair). Folded 2026-11-16 |
| synth_tabs.json, ctx_classes.json | **no script found: written by hand** | resting frames, the Body colour tab, class contexts |
| pose_pieces.legs.json | no script writes it and nothing reads it (tracked since 2026-11-10) | a list of leg clothing pieces; not pack data |
| random.json | used by `kkl_random.py` / `kkl_randcheck.py` | pools for random characters (a check input, not pack data) |
| pack_info.json (not tracked) | editor `/pack` answer for the current pack | refresh after a repack; needed by `kkl_randcheck.py` |

Every file is optional to the converter: a missing one gives a pack without those rules and no error. The beta
package script (`uki/release/make_release.py`) therefore takes its list from the converter's source.

Rebuild: `python -I tools/build_pack.py` runs every offline generator in this order, then the converter;
`--check` runs them on a scratch copy and lists files that would change (should be nothing: a generator and its
file must agree). Not run by it: the recorder and its patches, live-KKL dumps (shades, code tables, default copies),
recorded slider keys, kkl_acc_colors, hand-made files.
