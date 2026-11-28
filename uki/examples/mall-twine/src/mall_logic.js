/* Mall Day game rules over UKi: the JS twin of mall-renpy/game/mall_logic.py (and the C# one in Godot).
 * The girl is a plain UKi character object. Pictures are returned as render requests ({character, options})
 * so a Web Worker can draw them; `info` is the engine's pack description (UKI.Engine.info). */
(function (root) {
  "use strict";
  const clone = (x) => JSON.parse(JSON.stringify(x));

  class Mall {
    constructor(info, data) {
      this.info = info;
      this.data = data;
      this.places = {};
      for (const p of data.places) this.places[p.id] = p;
      this.families = {};
      for (const a of info.accessories) this.families[a.name] = a;
      this.tabs = {};
      for (const t of info.tabs) this.tabs[t.name] = t;
      this.sliders = {};
      for (const s of info.sliders) this.sliders[s.name] = s;
    }

    // ---- the girl ----
    newGirl() {
      return { options: {}, worn: {}, settings: {}, colors: {}, sliders: {}, copies: clone(this.info.default_copies) };
    }
    palette(rack) {
      const p = rack.palette;
      return typeof p === "string" ? (this.data.palettes[p] || []) : (p || []);
    }
    /** colour slots that get a swatch row (null = a dye's own slots) */
    colorRows(rack) {
      if (!this.palette(rack).length) return [];
      if (rack.dye) return [null];
      if (rack.family) return [0];
      const n = Math.max(1, this.tabs[rack.tabs[0]].slots);
      return Array.from({ length: n }, (_, i) => i);
    }
    count(rack) {
      if (rack.presets) return rack.presets.length;
      if (rack.family) return this.families[rack.family].count + 1; // 0 = none
      return this.tabs[rack.tabs[0]].count;
    }
    current(girl, rack) {
      if (rack.presets) {
        return rack.presets.findIndex((p) => Object.entries(p.sliders || {}).every(([k, v]) =>
          (k in girl.sliders ? girl.sliders[k] : this.sliders[k].default) === v));
      }
      if (rack.family) {
        const c = girl.copies.find((c) => c.family === rack.family);
        return c ? c.option + 1 : 0;
      }
      const t = rack.tabs[0];
      return t in girl.options ? girl.options[t] : this.tabs[t].default;
    }
    worn(girl, rack) {
      if (rack.presets) return true;
      if (rack.family) return this.current(girl, rack) > 0;
      const t = rack.tabs[0];
      if (t in girl.worn) return girl.worn[t];
      if (t in girl.options) return girl.options[t] !== this.tabs[t].default;
      return this.tabs[t].worn;
    }
    apply(girl, rack, i) {
      if (rack.presets) {
        const p = rack.presets[i];
        Object.assign(girl.sliders, p.sliders || {});
        Object.assign(girl.options, p.options || {});
        return;
      }
      if (rack.family) {
        const fam = rack.family;
        const old = girl.copies.filter((c) => c.family === fam);
        girl.copies = girl.copies.filter((c) => c.family !== fam);
        if (i > 0) {
          let c;
          if (old.length) c = clone(old[0]);
          else {
            const seed = this.info.default_copies.find((c) => c.family === fam);
            const f = this.families[fam];
            c = seed ? clone(seed) : { family: fam, attach: f.default_attach, depth: f.default_depth, sides: 0, sliders: {}, colors: [null, null, null] };
          }
          c.option = i - 1;
          girl.copies.push(c);
        }
        return;
      }
      for (const t of rack.tabs.concat(rack.with || [])) girl.worn[t] = true;
      for (const [t, o] of Object.entries(rack.set || {})) { girl.options[t] = o; girl.worn[t] = true; }
      for (const t of rack.tabs) girl.options[t] = i;
    }
    toggle(girl, rack) {
      if (rack.family) { this.apply(girl, rack, this.worn(girl, rack) ? 0 : 1); return; }
      const w = !this.worn(girl, rack);
      for (const t of rack.tabs) girl.worn[t] = w;
    }
    /** opacity (0..255) of a rack's colour slot: the "AA" of an "RRGGBBAA" colour, 255 when solid or unset */
    alphaOf(girl, rack, slot) {
      const h = this.slotColors(girl, rack, slot).find((x) => x);
      return h && h.length === 8 ? parseInt(h.slice(6), 16) : 255;
    }
    slotColors(girl, rack, slot) {
      const k = slot === null || slot === undefined ? (rack.slots || [0])[0] : slot;
      const out = (rack.tabs || []).map((t) => (girl.colors[t] || [])[k]);
      const fams = (rack.families || []).concat(rack.family ? [rack.family] : []);
      for (const c of girl.copies) if (fams.includes(c.family)) out.push((c.colors || [])[k]);
      return out;
    }
    /** make a colour slot see-through: keeps the colour (or the rack's first swatch when none is picked yet) */
    setAlpha(girl, rack, slot, a) {
      const base = this.slotColors(girl, rack, slot).find((x) => x) || this.palette(rack)[0];
      if (!base) return;
      this.paint(girl, rack, base.slice(0, 6), slot, a);
    }
    paint(girl, rack, hex, slot, alpha) {
      const a = alpha === undefined ? this.alphaOf(girl, rack, slot) : alpha;
      hex = hex.slice(0, 6) + (a < 255 ? a.toString(16).padStart(2, "0").toUpperCase() : "");
      const slots = slot === null || slot === undefined ? (rack.slots || [0]) : [slot];
      for (const t of rack.tabs || []) {
        const c = (girl.colors[t] || [null, null, null]).slice();
        const ks = slot === null || slot === undefined ? ((rack.tab_slots || {})[t] || slots) : slots;
        for (const k of ks) c[k] = hex;
        girl.colors[t] = c;
        if ("wear_option" in rack && !girl.worn[t]) girl.options[t] = rack.wear_option;
        if (!rack.dye || "wear_option" in rack) girl.worn[t] = true;
      }
      const fams = (rack.families || []).concat(rack.family ? [rack.family] : []);
      for (const c of girl.copies) {
        if (!fams.includes(c.family)) continue;
        const cols = (c.colors || [null, null, null]).slice();
        for (const k of slots) cols[k] = hex;
        c.colors = cols;
      }
    }
    takePill(girl, pill) {
      if (pill.tab) {
        const t = this.tabs[pill.tab];
        const o = (pill.tab in girl.options ? girl.options[pill.tab] : t.default) + pill.step;
        girl.options[pill.tab] = Math.max(0, Math.min(t.count - 1, o));
        return;
      }
      const s = this.sliders[pill.slider];
      const v = (pill.slider in girl.sliders ? girl.sliders[pill.slider] : s.default) + pill.step;
      girl.sliders[pill.slider] = Math.max(0, Math.min(s.range, v));
    }

    // ---- animation: the game samples keys over time; UKi draws single frames ----
    poseAt(girl, move, t, blink) {
      const g = clone(girl);
      if (move) {
        const keys = move.keys, t0 = t % move.length;
        for (let i = 0; i + 1 < keys.length; i++) {
          const [ta, a] = keys[i], [tb, b] = keys[i + 1];
          if (ta <= t0 && t0 <= tb) {
            const f = tb === ta ? 0 : (t0 - ta) / (tb - ta);
            for (const k in a) g.sliders[k] = Math.round(a[k] + ((k in b ? b[k] : a[k]) - a[k]) * f);
            break;
          }
        }
      }
      if (blink) {
        const ph = (t % blink.every) - (blink.every - blink.length); // blink at the end of the cycle
        if (ph >= 0) {
          const f = 1 - Math.abs((ph / blink.length) * 2 - 1);
          const v = Math.round(blink.open + (blink.closed - blink.open) * f);
          for (const s of blink.slider) g.sliders[s] = v;
        }
      }
      return g;
    }
    loopLength(move, blink) {
      const m = move ? move.length : 0;
      if (!blink) return m || 1;
      if (!m) return blink.every;
      let n = 1;
      while (n * m < blink.every - 1e-6) n++;
      return n * m;
    }

    // ---- pictures (render requests) ----
    hidden(place, undressed) {
      const u = place && place.undress;
      return u && undressed ? u.tabs : [];
    }
    spriteSpec(girl, place, undressed) {
      const sp = this.data.sprite;
      return { character: girl, options: { scale: sp.scale, hide: this.hidden(place, undressed), canvas: sp.canvas } };
    }
    mannequin(girl, withTabs) {
      const m = this.data.mannequin;
      const g = { options: Object.assign({}, m.options), worn: {}, settings: {}, colors: clone(m.colors), sliders: {}, copies: [] };
      for (const t of this.info.tabs) if (t.switch) g.worn[t.name] = m.wear.includes(t.name);
      for (const t of withTabs || []) {
        g.worn[t] = true;
        if (girl && t in girl.options) g.options[t] = girl.options[t];
        if (girl && t in girl.colors) g.colors[t] = girl.colors[t];
      }
      return g;
    }
    photoSpec(girl, place, rack, i, size, undressed) {
      const view = this.data.views[rack.view || "full"];
      const scale = size / view.size;
      if (place.photos === "girl") {
        const g = clone(girl);
        this.apply(g, rack, i);
        return { character: g, options: { scale, focus: view, padding: 0, hide: this.hidden(place, undressed || rack.undressed) } };
      }
      const g = this.mannequin(girl, rack.with);
      Object.assign(g.colors, clone(rack.mannequin_colors || {}));
      this.apply(g, rack, i);
      const m = this.data.mannequin, keep = rack.keep_nodes || [];
      const nodes = m.hide_nodes.concat(m.hair_nodes.filter((n) => !keep.includes(n)));
      return { character: g, options: { scale, focus: view, padding: 0, hide_nodes: nodes } };
    }
  }

  root.MallLogic = { Mall };
})(typeof globalThis !== "undefined" ? globalThis : this);
