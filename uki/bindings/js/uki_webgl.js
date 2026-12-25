/* UKi WebGL2 drawer: draws engine draw lists (Engine.drawList, Engine.layerDrawLists) on the graphics card in a
 * browser. A JavaScript port of the Rust uki-gpu drawer: path triangles made once per pack path (Engine.pathMesh),
 * 4x multisampled edges, clips in the stencil buffer, blend modes in layers, see-through mixes added up on the card.
 *
 *   const gl = new UKI.WebGL(engine, canvas);       // canvas: HTMLCanvasElement or OffscreenCanvas
 *   gl.draw(engine.drawList(character, options));   // the picture into the canvas (resized to the list's frame)
 *   const layers = engine.layerDrawLists(character, options);
 *   gl.drawLayers(layers, { Tsyatu: 0.5 });         // items see-through; call again when only opacities change
 *
 * UKI.WebGL.supported(canvas) says whether the canvas can do WebGL2. The canvas holds premultiplied pixels. */
(function (root) {
  "use strict";
  const TOL = 0.02; // curve flattening in path units, as uki-gpu
  const MAX_STOPS = 16;
  const MAX_EXACT_MIX = 6;

  // A transform's stretch in rough steps, and the transform with it taken off (uki-format Affine::stretch_steps, stretch):
  // an outline is made from the stretched path, so a slanted transform does not flatten the line.
  function stretchSteps([a, b, c, d]) {
    const p = a * a + b * b, q = c * c + d * d, r = a * c + b * d;
    const mid = (p + q) / 2, dev = Math.sqrt((p - q) * (p - q) / 4 + r * r);
    const k = Math.round(Math.log2(Math.sqrt((mid + dev) / Math.max(mid - dev, mid * 1e-4))) * 4);
    if (!(k >= 1)) return [0, 0];
    return [k, ((Math.round(0.5 * Math.atan2(2 * r, p - q) * 32 / Math.PI) % 32) + 32) % 32];
  }
  function unstretch(t, [k, angle]) {
    if (!k) return t;
    const g = Math.pow(2, -k / 8), s = Math.sin(angle * Math.PI / 32), co = Math.cos(angle * Math.PI / 32);
    const a = co * co * g + s * s / g, m = co * s * (g - 1 / g), d = s * s * g + co * co / g;
    return [a * t[0] + m * t[2], a * t[1] + m * t[3], m * t[0] + d * t[2], m * t[1] + d * t[3], t[4], t[5]];
  }

  const VS = `#version 300 es
in vec2 p;
uniform vec4 u_m; uniform vec2 u_t; uniform vec2 u_view;
void main() {
  vec2 px = vec2(u_m.x * p.x + u_m.z * p.y + u_t.x, u_m.y * p.x + u_m.w * p.y + u_t.y);
  gl_Position = vec4(px.x / u_view.x * 2.0 - 1.0, 1.0 - px.y / u_view.y * 2.0, 0.0, 1.0);
}`;
  const FS = `#version 300 es
precision highp float; precision highp int;
uniform vec2 u_view; uniform int u_kind; uniform float u_spread; uniform vec4 u_color;
uniform vec4 u_inv; uniform vec4 u_invt; // pixels -> paint space a b c d; tx ty focal alpha
uniform int u_n; uniform float u_st[${MAX_STOPS}]; uniform vec4 u_sc[${MAX_STOPS}];
uniform sampler2D u_img; uniform ivec2 u_isize; uniform int u_imode;
out vec4 o;
float spread(float t) {
  if (u_spread < 0.5) return clamp(t, 0.0, 1.0);
  if (u_spread < 1.5) { float r = t - 2.0 * floor(t * 0.5); return r > 1.0 ? 2.0 - r : r; }
  return t - floor(t);
}
vec4 grad(float t) {
  vec4 c = u_sc[0];
  if (t <= u_st[0]) return c;
  c = u_sc[u_n - 1];
  for (int i = 1; i < ${MAX_STOPS}; i++) {
    if (i >= u_n) break;
    if (t <= u_st[i]) {
      float t0 = u_st[i - 1], t1 = u_st[i];
      float f = t1 <= t0 ? 0.0 : (t - t0) / (t1 - t0);
      return mix(u_sc[i - 1], u_sc[i], f);
    }
  }
  return c;
}
vec4 pm(vec4 c) { return vec4(c.rgb * c.a, c.a); }
vec4 texel(int x, int y) {
  int w = u_isize.x, h = u_isize.y;
  if ((u_imode & 1) == 1) { x = ((x % w) + w) % w; y = ((y % h) + h) % h; }
  else { x = clamp(x, 0, w - 1); y = clamp(y, 0, h - 1); }
  return texelFetch(u_img, ivec2(x, y), 0);
}
void main() {
  vec2 p = vec2(gl_FragCoord.x, u_view.y - gl_FragCoord.y);
  vec2 q = vec2(u_inv.x * p.x + u_inv.z * p.y + u_invt.x, u_inv.y * p.x + u_inv.w * p.y + u_invt.y);
  if (u_kind == 0) { o = pm(u_color); return; }
  if (u_kind == 1) { o = pm(grad(spread((q.x + 1.0) * 0.5))); return; }
  if (u_kind == 2) {
    vec2 f = vec2(u_invt.z, 0.0); vec2 v = q - f; float len = length(v); float t = 0.0;
    if (len > 0.0) { vec2 dir = v / len; float b = dot(f, dir); float s = -b + sqrt(max(b * b - (dot(f, f) - 1.0), 0.0)); t = s <= 0.0 ? 0.0 : len / s; }
    o = pm(grad(spread(t))); return;
  }
  vec4 c;
  if ((u_imode & 2) == 0) c = texel(int(floor(q.x)), int(floor(q.y)));
  else {
    vec2 s = q - 0.5; vec2 b = floor(s); vec2 fr = s - b; int x = int(b.x), y = int(b.y);
    c = mix(mix(texel(x, y), texel(x + 1, y), fr.x), mix(texel(x, y + 1), texel(x + 1, y + 1), fr.x), fr.y);
  }
  o = c * u_invt.w;
}`;
  const VS_FULL = `#version 300 es
void main() { vec2 xy[3] = vec2[3](vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0)); gl_Position = vec4(xy[gl_VertexID], 0.0, 1.0); }`;
  const FS_FULL = `#version 300 es
precision highp float; uniform sampler2D u_tex; uniform float u_alpha; out vec4 o;
void main() { o = texelFetch(u_tex, ivec2(gl_FragCoord.xy), 0) * u_alpha; }`;

  function inverse(m) {
    const [a, b, c, d, tx, ty] = m, det = a * d - b * c;
    if (Math.abs(det) < 1e-12) return [0, 0, 0, 0, 0, 0];
    const ia = d / det, ib = -b / det, ic = -c / det, id = a / det;
    return [ia, ib, ic, id, -(ia * tx + ic * ty), -(ib * tx + id * ty)];
  }
  const SPREAD = { pad: 0, reflect: 1, repeat: 2 };

  class WebGL {
    static supported(canvas) {
      try { return !!(canvas || new OffscreenCanvas(1, 1)).getContext("webgl2"); } catch (e) { return false; }
    }

    constructor(engine, canvas) {
      this.engine = engine;
      this.canvas = canvas;
      const gl = canvas.getContext("webgl2", { alpha: true, premultipliedAlpha: true, antialias: false, depth: false, stencil: false, preserveDrawingBuffer: true });
      if (!gl) throw new Error("UKi: no WebGL2");
      this.gl = gl;
      this.samples = Math.min(4, gl.getParameter(gl.MAX_SAMPLES));
      const prog = (vs, fs) => {
        const p = gl.createProgram();
        for (const [t, src] of [[gl.VERTEX_SHADER, vs], [gl.FRAGMENT_SHADER, fs]]) {
          const s = gl.createShader(t); gl.shaderSource(s, src); gl.compileShader(s);
          if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error("UKi WebGL shader: " + gl.getShaderInfoLog(s));
          gl.attachShader(p, s);
        }
        gl.linkProgram(p);
        if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error("UKi WebGL link: " + gl.getProgramInfoLog(p));
        const u = {};
        const n = gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS);
        for (let i = 0; i < n; i++) { const name = gl.getActiveUniform(p, i).name.replace(/\[0\]$/, ""); u[name] = gl.getUniformLocation(p, name); }
        return { p, u };
      };
      this.drawProg = prog(VS, FS);
      this.fullProg = prog(VS_FULL, FS_FULL);
      this.empty = gl.createVertexArray();
      this.meshes = new Map(); // "s,p" or "s,p,round,step" -> {vao, count} | null
      this.images = new Map(); // "s,i" -> {tex, w, h} | null
      this.size = [0, 0];
      this.levels = [];
      this.stencil = null;
      this.accum = null;
      // a 1x1 texture for draws without an image (the sampler must point somewhere)
      this.blank = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, this.blank);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(4));
    }

    /** Another engine (a new pack or add-ons): path and bitmap numbers change, so their triangles are made again. */
    setEngine(engine) {
      const gl = this.gl;
      for (const m of this.meshes.values()) if (m) gl.deleteVertexArray(m.vao);
      for (const i of this.images.values()) if (i) gl.deleteTexture(i.tex);
      this.meshes.clear(); this.images.clear();
      this.engine = engine;
    }

    /** Draw one list into the canvas. */
    draw(list) { this.drawMix([{ list, weight: 1 }]); }

    /** Layers stacked with these item opacities (owner -> 0..1, missing = 1): see mix. */
    drawLayers(layers, alpha) { this.drawMix(WebGL.mix(layers, alpha || {})); }

    /** The see-through mix as weighted draw lists (as the Rust DrawLayers::mix): up to 6 items between 0 and 1 are
     * every worn / off combination (an item fades as a whole and shows what it hides); more: each item's layers fade
     * alone. Returns [{ list, weight }]. */
    static mix(layers, alpha) {
      const a = (o) => Math.min(1, Math.max(0, alpha[o] ?? 1));
      const owners = [...new Set(layers.layers.map((l) => l.owner).filter((o) => o != null))];
      const partial = owners.filter((o) => a(o) > 0 && a(o) < 1);
      const full = owners.filter((o) => a(o) >= 1);
      const list = (cmds) => ({ width: layers.width, height: layers.height, origin: layers.origin, cmds });
      const draw = (on) => {
        const cmds = [];
        for (const l of layers.layers) {
          if (l.owner != null && !on.has(l.owner)) continue;
          if (l.under && l.under.every((t) => on.has(t) || !owners.includes(t))) continue;
          for (const c of l.cmds) cmds.push(c);
        }
        return cmds;
      };
      if (!partial.length) return [{ list: list(draw(new Set(full))), weight: 1 }];
      if (partial.length > MAX_EXACT_MIX) {
        const cmds = [];
        for (const l of layers.layers) {
          if (l.under && !l.under.some((t) => a(t) < 1)) continue;
          const la = l.owner == null ? 1 : a(l.owner);
          if (la <= 0) continue;
          if (la < 1) cmds.push({ layer: "normal", alpha: la }, ...l.cmds, { layer_end: true });
          else cmds.push(...l.cmds);
        }
        return [{ list: list(cmds), weight: 1 }];
      }
      const out = [];
      for (let m = 0; m < 1 << partial.length; m++) {
        const on = new Set(full);
        let w = 1;
        partial.forEach((o, i) => { if (m & (1 << i)) { on.add(o); w *= a(o); } else w *= 1 - a(o); });
        if (w > 0) out.push({ list: list(draw(on)), weight: w });
      }
      return out;
    }

    // ------------------------------------------------------------------ resources
    _upload(m) {
      const gl = this.gl;
      if (!m || !m.indices.length) return null;
      const vao = gl.createVertexArray();
      gl.bindVertexArray(vao);
      const vb = gl.createBuffer();
      gl.bindBuffer(gl.ARRAY_BUFFER, vb);
      gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(m.vertices), gl.STATIC_DRAW);
      gl.enableVertexAttribArray(0);
      gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
      const ib = gl.createBuffer();
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, ib);
      gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint32Array(m.indices), gl.STATIC_DRAW);
      gl.bindVertexArray(null);
      return { vao, count: m.indices.length };
    }
    _fill(s, p) {
      const k = s + "," + p;
      if (!this.meshes.has(k)) {
        let m = null;
        try { m = this._upload(this.engine.pathMesh(s, p, 0, true, TOL)); } catch (e) { m = null; }
        this.meshes.set(k, m);
      }
      return this.meshes.get(k);
    }
    // a stroke in path space, its width rounded to steps of ~9% (as uki-gpu) so animated scales reuse meshes
    _stroke(s, p, round, step, stretch) {
      const k = s + "," + p + "," + round + "," + step + "," + stretch;
      if (!this.meshes.has(k)) {
        let m = null;
        const w = Math.pow(2, step / 8);
        try { m = this._upload(this.engine._strokeMesh(s, p, w, round, Math.min(w * 0.05, TOL), stretch)); } catch (e) { m = null; }
        this.meshes.set(k, m);
      }
      return this.meshes.get(k);
    }
    _image(s, i) {
      const k = s + "," + i;
      if (!this.images.has(k)) {
        let r = null;
        try {
          const b = this.engine.bitmap(s, i), gl = this.gl;
          const px = new Uint8Array(b.rgba.length);
          for (let j = 0; j < px.length; j += 4) {
            const al = b.rgba[j + 3];
            px[j] = Math.round(b.rgba[j] * al / 255); px[j + 1] = Math.round(b.rgba[j + 1] * al / 255); px[j + 2] = Math.round(b.rgba[j + 2] * al / 255); px[j + 3] = al;
          }
          const tex = gl.createTexture();
          gl.bindTexture(gl.TEXTURE_2D, tex);
          gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, b.width, b.height, 0, gl.RGBA, gl.UNSIGNED_BYTE, px);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
          r = { tex, w: b.width, h: b.height };
        } catch (e) { r = null; }
        this.images.set(k, r);
      }
      return this.images.get(k);
    }
    _target(w, h, msaa) {
      const gl = this.gl;
      const t = { fbo: gl.createFramebuffer(), tex: gl.createTexture(), rfbo: null, rb: null };
      gl.bindTexture(gl.TEXTURE_2D, t.tex);
      gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA8, w, h);
      if (msaa) {
        t.rb = gl.createRenderbuffer();
        gl.bindRenderbuffer(gl.RENDERBUFFER, t.rb);
        gl.renderbufferStorageMultisample(gl.RENDERBUFFER, this.samples, gl.RGBA8, w, h);
        gl.bindFramebuffer(gl.FRAMEBUFFER, t.fbo);
        gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.RENDERBUFFER, t.rb);
        gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.STENCIL_ATTACHMENT, gl.RENDERBUFFER, this.stencil);
        t.rfbo = gl.createFramebuffer();
        gl.bindFramebuffer(gl.FRAMEBUFFER, t.rfbo);
        gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, t.tex, 0);
      } else {
        gl.bindFramebuffer(gl.FRAMEBUFFER, t.fbo);
        gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, t.tex, 0);
      }
      return t;
    }
    _free(t) {
      const gl = this.gl;
      gl.deleteFramebuffer(t.fbo); gl.deleteTexture(t.tex);
      if (t.rfbo) gl.deleteFramebuffer(t.rfbo);
      if (t.rb) gl.deleteRenderbuffer(t.rb);
    }
    _resize(w, h) {
      if (this.size[0] === w && this.size[1] === h) return;
      const gl = this.gl;
      this.levels.forEach((t) => this._free(t)); this.levels = [];
      if (this.accum) this._free(this.accum); this.accum = null;
      if (this.stencil) gl.deleteRenderbuffer(this.stencil);
      this.stencil = gl.createRenderbuffer();
      gl.bindRenderbuffer(gl.RENDERBUFFER, this.stencil);
      gl.renderbufferStorageMultisample(gl.RENDERBUFFER, this.samples, gl.STENCIL_INDEX8, w, h);
      this.size = [w, h];
      this.canvas.width = w; this.canvas.height = h;
    }
    _level(i) {
      while (this.levels.length <= i) this.levels.push(this._target(this.size[0], this.size[1], true));
      return this.levels[i];
    }

    // ------------------------------------------------------------------ drawing
    /** Weighted lists added up into the canvas ([{ list, weight }], one frame: the first list's). */
    drawMix(lists) {
      if (!lists.length) return;
      const gl = this.gl, [w, h] = [Math.max(1, lists[0].list.width), Math.max(1, lists[0].list.height)];
      this._resize(w, h);
      gl.viewport(0, 0, w, h);
      const single = lists.length === 1 && lists[0].weight >= 1;
      if (!single && !this.accum) this.accum = this._target(w, h, false);
      for (let k = 0; k < lists.length; k++) {
        this._encode(lists[k].list, w, h);
        if (single) break;
        // resolve, then add it with its weight
        const l0 = this._level(0);
        gl.bindFramebuffer(gl.READ_FRAMEBUFFER, l0.fbo); gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, l0.rfbo);
        gl.blitFramebuffer(0, 0, w, h, 0, 0, w, h, gl.COLOR_BUFFER_BIT, gl.NEAREST);
        gl.bindFramebuffer(gl.FRAMEBUFFER, this.accum.fbo);
        if (k === 0) { gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT); }
        this._composite(l0.tex, lists[k].weight, [[gl.ONE, gl.ONE, gl.ONE, gl.ONE]]);
      }
      // onto the canvas
      gl.bindFramebuffer(gl.READ_FRAMEBUFFER, single ? this._level(0).fbo : this.accum.fbo);
      gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, null);
      gl.blitFramebuffer(0, 0, w, h, 0, 0, w, h, gl.COLOR_BUFFER_BIT, gl.NEAREST);
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    }

    // a full-frame texture onto the bound framebuffer (stencil off) with each blend step
    _composite(tex, alpha, steps) {
      const gl = this.gl, P = this.fullProg;
      gl.disable(gl.STENCIL_TEST);
      gl.colorMask(true, true, true, true);
      gl.useProgram(P.p);
      gl.bindVertexArray(this.empty);
      gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, tex);
      gl.uniform1i(P.u.u_tex, 0); gl.uniform1f(P.u.u_alpha, alpha);
      gl.enable(gl.BLEND);
      for (const s of steps) { gl.blendFuncSeparate(s[0], s[1], s[2], s[3]); gl.drawArrays(gl.TRIANGLES, 0, 3); }
    }

    _encode(list, w, h) {
      const gl = this.gl, P = this.drawProg, U = P.u;
      const premul = [gl.ONE, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA];
      const BLENDS = {
        normal: [premul],
        screen: [[gl.ONE_MINUS_DST_COLOR, gl.ONE, gl.ONE_MINUS_DST_ALPHA, gl.ONE]],
        multiply: [[gl.DST_COLOR, gl.ONE_MINUS_SRC_ALPHA, gl.DST_ALPHA, gl.ONE_MINUS_SRC_ALPHA], [gl.ONE_MINUS_DST_ALPHA, gl.ONE, gl.ONE_MINUS_DST_ALPHA, gl.ONE]],
      };
      let level = 0, depth = 0;
      const begin = () => {
        gl.bindFramebuffer(gl.FRAMEBUFFER, this._level(level).fbo);
        gl.useProgram(P.p);
        gl.uniform2f(U.u_view, w, h);
        gl.uniform1i(U.u_img, 0);
        gl.enable(gl.STENCIL_TEST);
        gl.enable(gl.BLEND);
        gl.blendFuncSeparate(...premul);
      };
      gl.bindFramebuffer(gl.FRAMEBUFFER, this._level(0).fbo);
      gl.clearColor(0, 0, 0, 0); gl.clearStencil(0);
      gl.clear(gl.COLOR_BUFFER_BIT | gl.STENCIL_BUFFER_BIT);
      begin();
      const setM = (m) => { gl.uniform4f(U.u_m, m[0], m[1], m[2], m[3]); gl.uniform2f(U.u_t, m[4], m[5]); };
      const col = (c) => [c[0] / 255, c[1] / 255, c[2] / 255, c[3] / 255];
      const drawMesh = (mesh) => { gl.bindVertexArray(mesh.vao); gl.drawElements(gl.TRIANGLES, mesh.count, gl.UNSIGNED_INT, 0); };
      const paint = (p) => {
        gl.activeTexture(gl.TEXTURE0);
        gl.bindTexture(gl.TEXTURE_2D, this.blank);
        if (p.solid) { gl.uniform1i(U.u_kind, 0); gl.uniform4f(U.u_color, ...col(p.solid)); return true; }
        const g = p.linear || p.radial;
        if (g) {
          gl.uniform1i(U.u_kind, p.linear ? 1 : 2);
          gl.uniform1f(U.u_spread, SPREAD[g.spread] || 0);
          const i = inverse(g.transform);
          gl.uniform4f(U.u_inv, i[0], i[1], i[2], i[3]);
          gl.uniform4f(U.u_invt, i[4], i[5], p.radial ? p.radial.focal : 0, 1);
          const st = g.stops.slice(0, MAX_STOPS);
          const ts = new Float32Array(MAX_STOPS), cs = new Float32Array(MAX_STOPS * 4);
          st.forEach((s, k) => { ts[k] = s[0]; cs.set([s[1] / 255, s[2] / 255, s[3] / 255, s[4] / 255], k * 4); });
          gl.uniform1i(U.u_n, st.length); gl.uniform1fv(U.u_st, ts); gl.uniform4fv(U.u_sc, cs);
          return true;
        }
        if (p.image) {
          const im = this._image(p.image.shape, p.image.image);
          if (!im) return false;
          gl.uniform1i(U.u_kind, 3);
          gl.bindTexture(gl.TEXTURE_2D, im.tex);
          gl.uniform2i(U.u_isize, im.w, im.h);
          gl.uniform1i(U.u_imode, (p.image.repeat ? 1 : 0) + (p.image.smooth ? 2 : 0));
          const i = inverse(p.image.transform);
          gl.uniform4f(U.u_inv, i[0], i[1], i[2], i[3]);
          gl.uniform4f(U.u_invt, i[4], i[5], 0, p.image.alpha);
          return true;
        }
        return false;
      };
      const clipStack = [], layerStack = [];
      const stencilDraw = () => { gl.colorMask(true, true, true, true); gl.stencilFunc(gl.EQUAL, depth, 0xff); gl.stencilOp(gl.KEEP, gl.KEEP, gl.KEEP); };
      const clipPaths = (paths, op) => {
        gl.colorMask(false, false, false, false);
        gl.stencilFunc(gl.EQUAL, depth, 0xff);
        gl.stencilOp(gl.KEEP, gl.KEEP, op);
        for (const [s, p, m] of paths) {
          const mesh = this._fill(s, p);
          if (!mesh) continue;
          setM(m); drawMesh(mesh);
        }
      };
      stencilDraw();
      for (const c of list.cmds) {
        if (c.fill || c.stroke) {
          const [s, p] = c.fill || c.stroke;
          let mesh, tr = c.transform;
          if (c.fill) mesh = this._fill(s, p);
          else {
            const stretch = stretchSteps(tr);
            tr = unstretch(tr, stretch);
            const [a, b, cc, d] = tr;
            const rms = Math.sqrt((a * a + b * b + cc * cc + d * d) / 2);
            if (rms <= 1e-6) continue;
            mesh = this._stroke(s, p, !!c.round, Math.round(Math.log2(Math.max(1, c.width) / rms) * 8), stretch);
          }
          if (!mesh || !paint(c.paint)) continue;
          setM(tr); drawMesh(mesh);
        } else if (c.clip) {
          clipPaths(c.clip, gl.INCR);
          clipStack.push(c.clip);
          depth++;
          stencilDraw();
        } else if (c.clip_end) {
          const paths = clipStack.pop();
          if (!paths) continue;
          clipPaths(paths, gl.DECR);
          depth = Math.max(0, depth - 1);
          stencilDraw();
        } else if (c.layer) {
          layerStack.push(c);
          level++;
          gl.bindFramebuffer(gl.FRAMEBUFFER, this._level(level).fbo);
          gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT);
          begin(); stencilDraw();
        } else if (c.layer_end) {
          const push = layerStack.pop();
          if (!push) continue;
          const src = this._level(level);
          gl.bindFramebuffer(gl.READ_FRAMEBUFFER, src.fbo); gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, src.rfbo);
          gl.blitFramebuffer(0, 0, w, h, 0, 0, w, h, gl.COLOR_BUFFER_BIT, gl.NEAREST);
          level--;
          gl.bindFramebuffer(gl.FRAMEBUFFER, this._level(level).fbo);
          this._composite(src.tex, push.alpha ?? 1, BLENDS[push.layer] || BLENDS.normal);
          begin(); stencilDraw();
        }
      }
      gl.bindVertexArray(null);
    }
  }
  root.UKI = root.UKI || {};
  root.UKI.WebGL = WebGL;
})(typeof self !== "undefined" ? self : this);
