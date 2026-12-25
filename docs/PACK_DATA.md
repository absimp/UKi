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
- Reads: `opt(Tab)`, `worn(Tab)`, `tag('x')` and `tag(Tab, 'x')` (1 while something worn, or that tab's item, has the tag), `set(Tab, field)`, `slider(Name)` (raw value), `meter(Name)` (the slider as a share of its range, 0..1), `frame(path)`, `exists(path)`, `index(path)` (place among its siblings, 0 = drawn first),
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
- `"stage"` names the rule's stage. `stages.json` says which stages run at each of the engine's six fixed build
  points, in order; a stage it does not list never runs. The plain stage is `""`. The points:
  - `inputs`: before anything is built. Rules with field `slider:NAME` set that slider's value (the arm frame);
    everything after reads it as the character's own. KKL: `sliders`.
  - `posed`: after the options and sliders are applied. KKL: `hands` (held item grips, their masks, the bare hand,
    the forearm frame), `turns` (head turn of back hair, hat back, earrings), `leg_place`, `chest` (chest frames,
    shoulder masks), `head` (turn, scale, height; wings; emotion marks), `body` (widths and heights by sliders),
    `leg_order`, `thighs` (thigh mask frames).
  - `pieces`: after the pose pieces. KKL: `trousers`, `vibrator`, `checks` (checkbox tabs), `meter` (slider frames,
    before the option sets: KKL moves a holder to its slider frame right after placing pieces in it), `""` (the
    option sets), `chest` again (frame changes bring fresh pieces), `frames` (frames from tables and sliders), `order`
    (draw order, shown state, masks), `skirts` (hit tests with the thighs), `places`, `scales` (values from several
    sliders), `legs` (raised-leg body positions), `settle` (resting frames, picked masks).
  - `framed`: after the character's own frames and alphas. KKL: `late`, `arms` (the arm sprites' draw order).
  - `copies`: at the end, when the accessory copies (ribbons, marks, belts, hairpieces) are in the tree. A rule
    on a copy needs that stage; `*` in its path stands for digits, so `chara/head/mark*_*/faceMask` names that
    piece of every mark copy on both sides.
  - `drawn`: on the coloured character (tan, paint, body part colours done), before patterns. `held` (hand pieces named
    `front` over the held item).

  A new stage is a name in `stages.json`, no engine change.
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
  a tab's options); `lift` (the children of the piece `names[0]` whose names hold the word `names[1]` are drawn in this piece, over all
  of it, in a group of that name; hidden where they were); `enter` (the frame change of `frame` without colouring the pieces the new frame brings); `slider:NAME` (stage `sliders` only); `relayer` (the children take the depth and clip depth that frame of the piece's timeline gives them and
  are drawn in that order; children named in `names` take that frame's own symbol when it differs); `paint` (pieces in the piece with no colour yet, which a frame change brought, take the rule's
  `tab` colours by name: `color<slot>_<n>` its custom colour, else the colour that slot shows on the first of `names`
  that has one; `kage<slot>_<n>` through the tab's shadow shade, else shade number `value`), `slot_color` (the piece takes the colour of slot
  `value` of the rule's `tab`: the character's own, else the one that slot shows on the first of `names` that has one; it keeps its alpha). Variables: `var:NAME`
  keeps a whole number (cut toward zero), `num:NAME` the exact value, `var+:NAME` adds a whole number. The engine sets one itself: `overlay` is 1 while
  the character has an overlay.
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
| parts/set_defoEye__reversal.jsonl, parts/set_EmotionMouth__reversal.jsonl | recorder; then patched in place by `kkl_settingfix.py` | what the flip of a special eye and of the mouth changes; the patch takes out what the recording caught by accident (the default character's whole eye, the tongue's animation frame) |
| colors.json | recorder; then patched in this order: `kkl_zubonleg0.py`, `kkl_glovearm2.py`, `kkl_skirtkage.py`, `kkl_itemslots.py`, `kkl_sodecolors.py`, `kkl_skirtslots.py`, `kkl_muneoption.py`, `kkl_eriura.py`, `kkl_skincolors.py`, `kkl_tanzones.py`, `kkl_fillslots.py`, `kkl_kutuunder.py`, `kkl_kutulong.py` | colour slot -> pieces |
| shades.json | `kkl_shades.py` | exact shade lookup tables |
| stages.json | **by hand** | the rule stages run at each build point, in order (see Formulas, `"stage"`) |
| conventions.json | **by hand** | what art names mean to the engine: piece name prefixes for fill (`color<slot>_<n>`), shade (`kage`) and line (`sen`) pieces, wrapper prefixes (`m_`, `c_`), the forearm pieces items dress (`dress`, kept when a slider swaps the forearm's symbol), the copy setting that mirrors a copy (`mirror_setting`) |
| shared_parts.json | by hand | parts a tab's items can draw although another tab picks the drawing (gloves: the hand, by hand shape): `{"tab", "path", "by"}`; `uki-pack set-shared-parts <pack> <json>` puts it in an existing pack |
| item_clips.json | by hand (2026-12-23) | clips a tab's item draws whose frame the rules work out instead of the recording (the penis: one clip holds all 51 shape x foreskin drawings; the balls: 13 sizes): `{"tab", "path", "note"}`. Each becomes one part of that item with the clip's own frames, nested clips included, and a redraw is kept as the item's copy of the clip (`Stack::sprite_swaps`). `uki-pack set-item-clips <pack> <json>` puts it in an existing pack |
| part_names.json | `tools/kkl_part_names.py` from `cargo run --release -p uki-items --example partpaths -- <pack>` (re-run after a rebuild that changes item parts: adds the missing names, keeps the ones there; `--all` makes every one anew) | readable names of item parts by rig path ("Chest, left: shading"), for the asset editor; stored in the pack's stack data (`Stack::part_names`; `uki-pack set-part-names` patches a built pack) |
| pattern_curves.json | hand-written (2026-12-05): the two breasts' clip outline (`muneMask`) and centre (`Nipple`) | curved surfaces patterns bend over when a layer has `curve` (`Stack::curves`; `uki-pack set-curves` patches a built pack) |
| pattern_spaces.json | hand-written (2026-12-22) from the turns `uki-ffi --example patternspace` prints | the groups patterns move with (`Stack::spaces`): a piece's pattern lies in the nearest one's space; `rest`: lined up with the pieces around it on the default character. `uki-pack set-spaces` patches a pack; check: `uki-ffi --example patterndrift <pack>` |
| flag_sets.json | hand-written (2026-12-06) from `Emotion_EyeOption` / `Emotion_Option` and the clips' frame counts | options read as bit masks (EyeOption = Tears: eye shine, tears, swirl, heart, breath, star eyes; EmotionOption = EmotionIcons: ten marks) with labels and the frame input of each playing piece (`Stack::flags`, inputs added); the menu places them |
| effects.json | made (2026-12-22) from flag_sets.json and check_rules.json | the game's 16 effects (`Stack::effects`): id, label, rig clips (`nodes`: right, left), frames, and the switch each was (`option`, `bit`, `input`, `flip`) for older characters and codes. `uki-pack set-effects` puts this and the next file into a built pack |
| effect_places.json | hand-written (2026-12-22) from the accessories' attach points | where an effect can sit (`Stack::effect_places`): the group it moves with, the same on the other side, and its middle on the default character. Check: `uki-ffi --example effectcheck` |
| tags.json | `kkl_tags.py` from the scan of `uki-items --example tagscan`; hats, collars and flap skirts by eye (`--example tagsheet`, one picture per item) | what KKL's items are (`Stack::links`), for add-ons: sleeve length, what a top, skirt, shoe or hat covers, high collars, and what kind of thing it is. KKL's own rules do not read them. `uki-pack set-tags` puts this into a pack that is there |
| body_parts.json | hand-written (2026-12-09) from the rig: `chara/handm*`, `chara/ashi*`, `chara/head`, `chara/mune`, `chara/dou` (index 0 = the character's right) | body parts a character can colour apart from the skin (`Stack::body_parts`, character `part_colors`): readable name, label, rig paths; whole limbs and their pieces |
| sliders.json | `kkl_sliders.py` / `kkl_sliders_record.py` | recorded slider keys |
| code_tables.json | `kkl_codetables.py` (live KKL dump; copy of `_work/kkcode/code_tables.json`) | code import/export tables |
| option_sets.json | `kkl_optionsets.py` | **general rules**: value/frame/shown from a table by a tab's option, with conditions and vars |
| order_rules.json | `kkl_orderrules.py` | **general rules** (stage `order`): draw order (swapChildren), show/hide and masks by the first case that holds; per rule, var `orderN` = the case picked before any change. Folded 2026-11-18 |
| table_frames.json | `kkl_framerules.py` | **general rules** (stage `frames`, fields `goto` / `place`): chest clips of tops (muneMoveData), sailor collar (SailorKataAr), eyebrows, hand width, turned side burns. Folded 2026-11-18. Also the manual chest pose (BreastManualAuto off; stage `chest`: SetClass breastFc frames and nipple frames; stage `order`: the halves' order after Huku_BreastDepth, a table by Breast / Left / Right). 2026-12-23. Also the genitals (stage `order`, one stage so the rules can read each other's named values): Huku_TinEnter's cover flags, the penis clip's up frame, its drawing (TinData.Kawa + TinKawaData.Kawa[erect]), Tama vs TamaIn, the line pieces and which holder draws what by Tin.depth. 2026-12-23 |
| skirt_rules.json | `kkl_skirtrules.py` | the legs' tables: depth class per pose (also read by `kkl_headrules.py`, `kkl_legsets.py`, `kkl_bodyrules.py`) |
| body_sizes.json | `kkl_bodyrules.py` (after `kkl_skirtrules.py`, `kkl_ashiframes.py`) | **general rules** (stage `body`): Chara_SetSize's width and height code (HipWidthFc: thigh, leg, foot by the leg frame row; haraboteWidthFc, BreastWidthFc, BodyHeightFc, Contour*Fc, MouthYFc) and Move_BodyYClass 29-129 (dou, mune, Collar by douHeight and raised legs). Folded 2026-11-18 (was engine code `body_sizes`); positions now equal KKL's trees |
| leg_place.json | `kkl_skirtrules.py` (reads `recipe.json` for the fresh slot order) | **general rules** (stages `leg_place`, `leg_order`, `thighs`): the legs' x / y by AshiHeight and douHeight (Move_BodyYClass 210-213, leg frame rows); the legs' draw order (Move_AshiClass 57-103: `arrange` to a fresh character's order, then `swap` with the spare slots by depth class); thigh mask frames by the leg's class. Folded 2026-11-18 (was engine code) |
| skirt_frames.json | `kkl_skirtrules.py` | **general rules** (stage `skirts`): Huku_Skirt as formulas: the screen placement from Move_HitLine's ground loop (solved for the step, no loop), each half's frame from `touch()` with the thighs, raised-leg and vibrator frames, hidden halves and leg pieces, `paint` for the pieces a frame brings. Folded 2026-11-18 (was engine code `skirts.rs`) |
| slotoffsets.json | `kkl_slotoffsets.py` | one-piece skirt colour slot offsets |
| leg_sets.json | `kkl_legsets.py` (after `kkl_skirtrules.py`: reads its leg classes) | **general rules** (stage `legs`): body positions by raised legs (Move_AshiClass 109-231, Huku_Pantu). Folded 2026-11-16 |
| ashi_frames.json | `kkl_ashiframes.py` | leg frame table (read by `kkl_bodyrules.py`, not by the converter) |
| trouser_frames.json | `kkl_trouserrule.py` (after `kkl_skirtrules.py`) | **general rules** (stage `trousers`): Huku_ZubonAshi 50-164: each hip half's frame by the legs' classes and a one-piece skirt above (`jump`), its own `right` / `left` piece hidden, the both-raised burumaColor piece, colours for the pieces a frame brings (`paint`), the seam cut by the thigh's douSenMask. Folded 2026-11-18 (was LegFrameRule, engine code in legs.rs) |
| clip_picks.json | hand-written (12-22) after `SetClass.as` (Lowerlash) | clips an option sends to a frame inside a clip another tab picks the frame of: lower lash and eye white per eye shape (`Converter::clip_pick`) |
| pose_pieces.json | `kkl_posepieces.py` | limb clothing pieces that swap art with the pose |
| arm_table.json | `kkl_armtable.py` | arm frame and arm layer tables (read by `kkl_armrules.py`, not by the converter) |
| arm_rules.json | `kkl_armrules.py` | **general rules** (stages `sliders`, `arms`): Move_UdeClass: <Side>ArmFrame from upper arm and forearm (setupAngleAr, the large-breast rows), the arm sprites' layers with their spare slots, crossing arms, depth pins. Folded 2026-11-18 (was DerivedSlider, ArmLayer and arms.rs) |
| bodypart_rules.json | `uki_bodyparts.py` | **general rules** (stages `sliders`, `late`): body parts hidden, flipped forearms and hands, the forearm's offset mirrored past arm frame 220, free elbows (Chara_SetSize HandWidthFc, Move_AshiClass, Move_HeadYClass, Move_UdeClass). Also writes its settings into slider_settings.json and names.json. Check: `kkl_charcheck.py _work/bodypart_cases.json` |
| inputs.json | `kkl_armrules.py` | `inputs` (numbers only rules read: LeftArm2 / RightArm2; BreastSway, the auto chest pose's sway step 0-9, read by the chest rules of `state_frames.json`) and `computed` (sliders rules set: the arm frames; editors hide them) |
| hand_rules.json | `kkl_handrules.py` | **general rules** (stage `hands`): Move_UdeSenClass: the held item's grip frame by the hand option (`jump`), its forearm copy, the grip line cut by the item's MaskMc, the first mask piece of the grip picks the bare hand's frame and masks the item (`mask` / `nomask`), the bare hand takes that recorded hand option (`option`), the forearm frame 1 / 2 by MaskMc0 (`enter`). Not KKL (stage `held`, build point `drawn`): hand pieces named `front` go over the item in place of its cut-out and `sen` (`lift`). Folded 2026-11-18 (was engine code `hands` in body.rs) |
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
| slider_settings.json | by hand | choices the recordings do not list, for editors: a slider's (the arm's layer: which value is in front, whose items lie on that arm, the bare sleeve of each garment) or a tab's (horns behind the hair, hair outline, collar pattern, pocket turn); `default` (else the first value) = default, `range` = a slider, `from` = shown from another setting until set. Found by `control_sweep.js` |
| uki_rules.json | `uki_ownrules.py` (after `kkl_trouserrule.py`; also writes its controls into slider_settings.json) | **general rules** (stage `late`) for what UKi adds to KKL: every pocket's side, turn, size and place; skirt / trouser layer 4 (sweater tucked in) |
| menu.json | `kkl_menu.py` + `kkl_menufix.py` (labels by the checked control names) | KKL's menu layout for editors: pages, rows, readable names, link switches (pairs from `SetLinkData` + each item's own copy function). By hand since: each row is a titled section (`sections`: `title`, `tab` = the page's own tab, `item` = the item that folds it when the row does not hold it), and no two controls share a label |
| layers.json | `kkl_menu.py` | `layer_items`: tabs and accessory families a layered render gives their own layers (switchable items on KKL's clothing header row, Item0/1) |
| check_rules.json | `kkl_checkrules.py` | **general rules** (stage `checks`): FaceOption / EmotionOption / EyeOption boxes as bit tests (`int(opt(Tab) / 2^i) % 2`), played pieces stepped by `<tab><i>Frame`, Emotion reversal (`flip_x`). Folded 2026-11-18 |
| acc_fill.json | written with the KKL-added accessory options; `kkl_acc_colors.py` adds `colors` | accessory options built from art |
| vibrator_frames.json | `kkl_vibrules.py` | **general rules** (stage `vibrator`): Huku_Vibrator / EnterFrameClass for the picture's step: the step row by item, move (capped by the clothes in the way) and `VibratorStep`, the body's and item's frames, the item's place, the top clip's layers (`relayer`). Folded 2026-11-18 (was engine code with KKL names) |
| copy_lines.json | **by hand** from Chara_ColorClass BeltColor / BeltLineColor | pieces a copy's line colour paints (belts: the `sen` pieces) |
| acc_frame_rules.json | **by hand**, except its `Belt` entry (`kkl_beltrules.py`) and the `Ribon` shadow rule (`kkl_ribbonshadow.py`); run both after any hand edit | copy pieces' frames by copy setting or character tab (line styles, belt extra, belt by waist); `hide_only` rules just show (non-zero) or hide (0) pieces (ribbon shadow switch) |
| state_frames.json | `kkl_buramask.py` writes its own entries (`"src": "kkl_buramask"`: bra/rope chest mask frames by the tops' chest labels); the rest by hand | **general rules** (stage `settle`, field `settle`): resting frames. Folded 2026-11-18 |
| meter_rules.json | **by hand** | **general rules** (stages `meter` for frames, `late`; `replaces` the slider's keys): KKL MeterPersent sliders that set one property of one piece, `from + (to - from) * slider / range` (horn, glasses, wings, tail, back hair); Huku_Tin's two branches for the penis and balls, with the erection bonus on TinEx. Folded 2026-11-16 |
| synth_tabs.json, ctx_classes.json | **no script found: written by hand** | resting frames, the Body colour tab, class contexts |
| pose_pieces.legs.json | no script writes it and nothing reads it (tracked since 2026-11-10) | a list of leg clothing pieces; not pack data |
| outfit.json | by hand | which menu pages and single controls (held items) make up an outfit, and the mannequin its picture is drawn on (options, colour, hidden pieces); alone into a pack: `uki-pack set-outfit <pack> <outfit.json>` |
| random.json | used by `kkl_random.py` / `kkl_randcheck.py` | pools for random characters (a check input, not pack data) |
| pack_info.json (not tracked) | editor `/pack` answer for the current pack | refresh after a repack; needed by `kkl_randcheck.py` |

Every file is optional to the converter: a missing one gives a pack without those rules and no error. The beta
package script (`uki/release/make_release.py`) therefore takes its list from the converter's source.

Rebuild: `python -I tools/build_pack.py` runs every offline generator in this order, then the converter;
`--check` runs them on a scratch copy and lists files that would change (should be nothing: a generator and its
file must agree). Not run by it: the recorder and its patches, live-KKL dumps (shades, code tables, default copies),
recorded slider keys, kkl_acc_colors, hand-made files.
