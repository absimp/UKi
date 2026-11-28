# Planned features
Extras the user wants later. PLAN.md holds the current work; see PLAN.md for the agenda.

## See-through colours (user 2026-11-20; planned, parked for the Mall Day demos)
The user wants single colours see-through (an `RRGGBBAA` slot), outlines kept solid, and what the item hides shown
underneath, without turning layers on. Plan:
1. When a worn item has a colour with alpha < 255, also draw the pieces it hides, in place under it (the `under` runs
   of `layer_plan`, cached in `LayerCache`); draw the normal picture split only where those runs go in (1 + 2k draws).
2. Reveal only pieces the item covers, not ones it swaps (tucked shirt hem, `buraSet` breast frame): check how well
   the plan data tells them apart.
3. Outlines: most are fixed (not settable); only families with a `sen` line colour slot (belts etc.) have one, and
   that slot may be see-through too if the user sets alpha there. Just make sure fill alpha never leaks into lines.
   Performance target (user 2026-11-20: a game wants ~100 characters on screen): a see-through colour may cost at
   most ~1.5x a normal render of that character, and a still character costs nothing after its first render.
4. Later, only if visible: even fading per colour where an item's own pieces overlap (now they get darker).
5. `see_through` (whole item fades, `seethrough.rs`) stays for ghosts and fade-outs, but n + 1 renders (each item
   faded over the picture without it) instead of the exact 2^n mix.

