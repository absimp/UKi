// Mall Day: UKi in Godot 4 (.NET). The scenario is shared/mall.json (the same file the Ren'Py and Twine versions
// read); the girl is a plain UKi character JSON object. UKi is used through the C# library (uki/bindings/csharp);
// pictures are rendered on background tasks and turned into textures on the main thread.
using Godot;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json.Nodes;
using System.Threading.Tasks;

public partial class Main : Control
{
    const int Photo = 112, PerPage = 8;

    Uki.Engine engine;
    MallLogic mall;
    JsonNode girl;
    string where = "home";
    bool undressed, blink = true;
    string anim;
    int fps = 24;

    TextureRect bg, sprite;
    PanelContainer box, panel;
    Label nameLabel, textLabel;
    VBoxContainer choices;
    TaskCompletionSource<bool> click;
    // --autotest (after "--" on the command line): a scripted route for checking the example without clicking
    readonly bool auto = OS.GetCmdlineUserArgs().Contains("--autotest");
    readonly Queue<object> script = new(new object[] { "salon", "boutique", "photobooth", "_home" });

    // ---- setup ----
    public override void _Ready()
    {
        Theme = MakeTheme();
        bg = new TextureRect { ExpandMode = TextureRect.ExpandModeEnum.IgnoreSize, StretchMode = TextureRect.StretchModeEnum.KeepAspectCovered };
        bg.SetAnchorsPreset(LayoutPreset.FullRect);
        AddChild(bg);
        sprite = new TextureRect { Position = new Vector2(30, 0), Size = new Vector2(520, 720), ExpandMode = TextureRect.ExpandModeEnum.IgnoreSize, StretchMode = TextureRect.StretchModeEnum.KeepAspectCentered };
        AddChild(sprite);
        // the room and the girl are shown in a small 3D scene (bg and sprite above only hold their pictures)
        bg.Visible = sprite.Visible = false;
        Make3D();
        choices = new VBoxContainer { Position = new Vector2(560, 20), Size = new Vector2(680, 0), Visible = false };
        choices.AddThemeConstantOverride("separation", 4);
        AddChild(choices);
        panel = new PanelContainer { Position = new Vector2(470, 14), Size = new Vector2(800, 600), Visible = false };
        panel.AddThemeStyleboxOverride("panel", Box(new Color(0.08f, 0.06f, 0.11f, 0.87f)));
        AddChild(panel);
        box = new PanelContainer { Position = new Vector2(80, 540), Size = new Vector2(1120, 160), Visible = false, MouseFilter = MouseFilterEnum.Stop };
        box.AddThemeStyleboxOverride("panel", Box(new Color(0.06f, 0.05f, 0.09f, 0.8f)));
        var v = new VBoxContainer { MouseFilter = MouseFilterEnum.Ignore };
        nameLabel = new Label { MouseFilter = MouseFilterEnum.Ignore };
        nameLabel.AddThemeColorOverride("font_color", new Color("ff9fd0"));
        textLabel = new Label { AutowrapMode = TextServer.AutowrapMode.WordSmart, MouseFilter = MouseFilterEnum.Ignore };
        textLabel.AddThemeFontSizeOverride("font_size", 24);
        v.AddChild(nameLabel);
        v.AddChild(textLabel);
        box.AddChild(v);
        box.GuiInput += e => { if (e is InputEventMouseButton mb && mb.Pressed && mb.ButtonIndex == MouseButton.Left) click?.TrySetResult(true); };
        AddChild(box);
        _ = Start();
    }

    static StyleBoxFlat Box(Color c) => new StyleBoxFlat { BgColor = c, CornerRadiusTopLeft = 10, CornerRadiusTopRight = 10, CornerRadiusBottomLeft = 10, CornerRadiusBottomRight = 10, ContentMarginLeft = 18, ContentMarginRight = 18, ContentMarginTop = 12, ContentMarginBottom = 12 };

    static Theme MakeTheme()
    {
        var t = new Theme { DefaultFontSize = 20 };
        foreach (var type in new[] { "Label", "Button" })
        {
            t.SetConstant("outline_size", type, 5);
            t.SetColor("font_outline_color", type, Colors.Black);
        }
        return t;
    }

    async Task Start()
    {
        Say(new[] { ("", "Loading UKi...") }, wait: false);
        Uki.Native.LibraryPath = Local("uki.dll");
        var data = JsonNode.Parse(System.IO.File.ReadAllText(Local("shared/mall.json")));
        var pack = System.IO.File.ReadAllBytes(Local("uki/kkl.ukpack"));
        engine = await Task.Run(() => new Uki.Engine(pack));
        mall = new MallLogic(engine.Info, data);
        girl = mall.NewGirl();
        where = (string)data["start"];
        await Visit();
    }

    // ---- pictures ----
    readonly Dictionary<string, Task<Texture2D>> cache = new();

    Task<Texture2D> Picture(string key, (string, Uki.RenderOptions) spec)
    {
        if (cache.TryGetValue(key, out var t)) return t;
        if (cache.Count > 500) cache.Clear();
        return cache[key] = Render(spec);
    }

    async Task<Texture2D> Render((string, Uki.RenderOptions) spec)
    {
        var img = await Task.Run(() =>
        {
            var i = new Image();
            i.LoadPngFromBuffer(engine.RenderPng(spec.Item1, spec.Item2));
            return i;
        });
        return ImageTexture.CreateFromImage(img);
    }

    // the girl's sprite from UKi layers, put together into one picture: layers of pieces an item hides (Under) are
    // kept only while one of those items wears a see-through colour, so it shows what it covers
    async Task<Texture2D> RenderLayered((string, Uki.RenderOptions) spec)
    {
        // UKi renders on a background task; Godot's Image.CreateEmpty crashes off the main thread, so the layers
        // are put together back here
        spec.Item2.Pixels = "rgba"; // raw pixels: no PNG packing and unpacking per layer
        var set = await Task.Run(() => engine.RenderLayers(spec.Item1, spec.Item2));
        var clear = MallLogic.SeeThrough(JsonNode.Parse(spec.Item1));
        var all = Image.CreateEmpty(set.Width, set.Height, false, Image.Format.Rgba8);
        var parts = new List<(int x, int y, int w, int h, byte[] rgba)>();
        foreach (var l in set.Layers)
        {
            if (l.Under != null && l.Under.Count > 0 && !l.Under.Any(clear.Contains)) continue;
            var p = Image.CreateFromData(l.Width, l.Height, false, Image.Format.Rgba8, l.Rgba);
            all.BlendRect(p, new Rect2I(0, 0, p.GetWidth(), p.GetHeight()), new Vector2I(l.X, l.Y));
            parts.Add((l.X, l.Y, p.GetWidth(), p.GetHeight(), p.GetData()));
        }
        var shown = (Image)all.Duplicate();
        shown.GenerateMipmaps(); // she is drawn smaller than her 2x picture: mipmaps keep edges from shimmering
        var tex = ImageTexture.CreateFromImage(shown);
        // the layers as light data: a normal map where each layer bulges softly at its outline
        int W = set.Width, Hh = set.Height;
        var nrm = await Task.Run(() => NormalMap(W, Hh, parts));
        var ni = Image.CreateFromData(W, Hh, false, Image.Format.Rgb8, nrm);
        ni.GenerateMipmaps();
        normals[tex] = ImageTexture.CreateFromImage(ni);
        if (normals.Count > 400) normals.Remove(normals.Keys.First());
        return tex;
    }

    // ---- toon light: the layers give the shape. Each layer's alpha, blurred, is a height (flat inside, sloping
    // down over its last few pixels), so every piece (an arm, a sleeve over it, the hair over the face) gets
    // rounded edges of its own. Upper layers replace lower ones where they are solid. ----
    readonly Dictionary<Texture2D, Texture2D> normals = new();
    const int Bulge = 22; // pixels (at the 2x sprite) over which a piece's outline slopes
    const int Body = 70;   // the same for her whole outline: a big soft roundness over the figure

    static byte[] NormalMap(int W, int H, List<(int x, int y, int w, int h, byte[] rgba)> parts)
    {
        var outp = new byte[W * H * 3];
        for (int i = 0; i < W * H; i++) { outp[i * 3] = 128; outp[i * 3 + 1] = 128; outp[i * 3 + 2] = 255; }
        // her whole outline, blurred wide: added to every piece's slope so the figure reads as one rounded volume
        var sil = new float[W * H];
        foreach (var (px, py, w, h, rgba) in parts)
            for (int y = 0; y < h; y++)
                for (int x = 0; x < w; x++)
                {
                    int X = px + x, Y = py + y;
                    if (X >= 0 && Y >= 0 && X < W && Y < H) sil[Y * W + X] = Math.Max(sil[Y * W + X], rgba[(y * w + x) * 4 + 3] / 255f);
                }
        var tmp = new float[W * H];
        for (int pass = 0; pass < 2; pass++) { Blur(sil, tmp, W, H, Body / 2, true); Blur(tmp, sil, W, H, Body / 2, false); }
        foreach (var (px, py, w, h, rgba) in parts)
        {
            // the layer's alpha with a margin for the slope, box-blurred twice (close to a gaussian)
            int m = Bulge * 2, bw = w + 2 * m, bh = h + 2 * m;
            var a = new float[bw * bh];
            for (int y = 0; y < h; y++)
                for (int x = 0; x < w; x++)
                    a[(y + m) * bw + x + m] = rgba[(y * w + x) * 4 + 3] / 255f;
            var t = new float[bw * bh];
            for (int pass = 0; pass < 2; pass++) { Blur(a, t, bw, bh, Bulge / 2, true); Blur(t, a, bw, bh, Bulge / 2, false); }
            for (int y = 0; y < h; y++)
                for (int x = 0; x < w; x++)
                {
                    if (rgba[(y * w + x) * 4 + 3] < 128) continue; // only where this layer is solid
                    int X = px + x, Y = py + y;
                    if (X < 0 || Y < 0 || X >= W || Y >= H) continue;
                    int k = (y + m) * bw + x + m;
                    int g = Y * W + X;
                    float sx = X > 0 && X < W - 1 ? sil[g + 1] - sil[g - 1] : 0, sy = Y > 0 && Y < H - 1 ? sil[g + W] - sil[g - W] : 0;
                    float dx = (a[k + 1] - a[k - 1]) * Bulge * 0.9f + sx * Body * 0.6f;
                    float dy = (a[k + bw] - a[k - bw]) * Bulge * 0.9f + sy * Body * 0.6f;
                    var n = new Vector3(-dx, dy, 1).Normalized(); // y up
                    int o = (Y * W + X) * 3;
                    outp[o] = (byte)(n.X * 127.5f + 127.5f);
                    outp[o + 1] = (byte)(n.Y * 127.5f + 127.5f);
                    outp[o + 2] = (byte)(n.Z * 127.5f + 127.5f);
                }
        }
        return outp;
    }

    static void Blur(float[] src, float[] dst, int w, int h, int r, bool horizontal)
    {
        if (r < 1) r = 1;
        float inv = 1f / (2 * r + 1);
        int lines = horizontal ? h : w, len = horizontal ? w : h, step = horizontal ? 1 : w;
        for (int l = 0; l < lines; l++)
        {
            int start = horizontal ? l * w : l;
            float sum = 0;
            for (int i = -r; i <= r; i++) sum += src[start + Math.Clamp(i, 0, len - 1) * step];
            for (int i = 0; i < len; i++)
            {
                dst[start + i * step] = sum * inv;
                sum += src[start + Math.Min(i + r + 1, len - 1) * step] - src[start + Math.Max(i - r, 0) * step];
            }
        }
    }

    const string ToonShader = @"
shader_type spatial;
render_mode unshaded, cull_disabled, blend_mix, depth_draw_never;
uniform sampler2D albedo : source_color, filter_linear_mipmap;
uniform sampler2D nmap : filter_linear_mipmap;
uniform vec3 light_dir = vec3(-0.8, 0.55, 0.45);
uniform float on = 1.0;
uniform vec4 light_color : source_color = vec4(1.0, 1.0, 1.0, 0.5);
void fragment() {
    vec4 c = texture(albedo, UV);
    vec3 n = normalize(texture(nmap, UV).xyz * 2.0 - 1.0);
    vec3 l = normalize(light_dir);
    float d = dot(n, l);
    // three hard bands: lit, half, shade
    // (slightly soft steps, so band borders do not crawl when the light moves)
    float band = mix(0.55, 0.8, smoothstep(0.02, 0.08, d)) + 0.2 * smoothstep(0.42, 0.48, d);
    // a bright rim on outlines facing the light
    float rim = smoothstep(0.3, 0.6, 1.0 - n.z) * smoothstep(0.0, 0.2, dot(normalize(n.xy + 1e-4), normalize(l.xy)));
    // the light's colour tints what it lights; its alpha sets the strength (0.5 = as drawn)
    vec3 tint = light_color.rgb * light_color.a * 2.0;
    vec3 lit = c.rgb * band * tint + rim * 0.3 * light_color.rgb * light_color.a * 2.0;
    ALBEDO = mix(c.rgb, lit, on);
    ALPHA = c.a;
}";

    // ---- 3D: the room photo on a wall behind, the girl as a flat sprite in front; the camera turns a little
    // with the mouse, so it shows that she stands in a 3D space ----
    const float H = 7.2f; // the screen's 720 pixels are 7.2 units high where she stands
    Camera3D cam;
    MeshInstance3D wall;
    MeshInstance3D girl3;
    ShaderMaterial toon;
    StandardMaterial3D wallMat;
    Vector2 turn;

    void Make3D()
    {
        var box3 = new SubViewportContainer { Stretch = true, MouseFilter = MouseFilterEnum.Ignore };
        box3.SetAnchorsPreset(LayoutPreset.FullRect);
        AddChild(box3);
        var vp = new SubViewport { OwnWorld3D = true, TransparentBg = false, Msaa3D = Viewport.Msaa.Msaa4X };
        box3.AddChild(vp);
        cam = new Camera3D { Fov = 40 };
        vp.AddChild(cam);
        wallMat = new StandardMaterial3D { ShadingMode = BaseMaterial3D.ShadingModeEnum.Unshaded };
        wall = new MeshInstance3D { Mesh = new QuadMesh(), MaterialOverride = wallMat, Position = new Vector3(0, 0, -3) };
        vp.AddChild(wall);
        toon = new ShaderMaterial { Shader = new Shader { Code = ToonShader } };
        girl3 = new MeshInstance3D { Mesh = new QuadMesh(), MaterialOverride = toon, Position = new Vector3(-3.5f, 0, 0) };
        vp.AddChild(girl3);
        // a slider over her moves the light from left to right
        var lbox = new HBoxContainer { Position = new Vector2(80, 12), Size = new Vector2(420, 30) };
        lbox.AddChild(new Label { Text = "Light" });
        lightSlider = new HSlider { MinValue = 0, MaxValue = 1, Step = 0.01, Value = 0.1, CustomMinimumSize = new Vector2(280, 0), SizeFlagsVertical = Control.SizeFlags.ShrinkCenter };
        lbox.AddChild(lightSlider);
        // the light's colour; its alpha is the strength (half = normal)
        lightColor = new ColorPickerButton { Color = new Color(1, 1, 1, 0.5f), EditAlpha = true, CustomMinimumSize = new Vector2(44, 26) };
        var lp = lightColor.GetPicker();
        lp.SamplerVisible = lp.ColorModesVisible = lp.HexVisible = false;
        lp.PickerShape = ColorPicker.PickerShapeType.None;
        lp.ColorMode = ColorPicker.ColorModeType.Hsv;
        lp.AddPreset(new Color(1, 1, 1, 0.5f)); lp.AddPreset(new Color(1f, 0.85f, 0.6f, 0.55f)); lp.AddPreset(new Color(0.6f, 0.75f, 1f, 0.5f)); lp.AddPreset(new Color(1f, 0.5f, 0.7f, 0.5f));
        lbox.AddChild(lightColor);
        AddChild(lbox);
        // up/down: a vertical slider beside her
        lightY = new VSlider { MinValue = 0, MaxValue = 1, Step = 0.01, Value = 0.8, Position = new Vector2(80, 60), Size = new Vector2(24, 320) };
        AddChild(lightY);
    }
    HSlider lightSlider;
    VSlider lightY;
    ColorPickerButton lightColor;

    void Update3D(double delta)
    {
        if (cam == null) return;
        // the wall: the room photo, big enough to cover the view from every camera angle
        if (wallMat.AlbedoTexture != bg.Texture) wallMat.AlbedoTexture = bg.Texture;
        float dist = H / 2 / Mathf.Tan(Mathf.DegToRad(20)), wh = H * (dist + 3) / dist * 1.25f;
        float aspect = bg.Texture != null ? bg.Texture.GetWidth() / (float)bg.Texture.GetHeight() : 16f / 9f;
        ((QuadMesh)wall.Mesh).Size = new Vector2(Mathf.Max(wh * aspect, wh * 16f / 9f), Mathf.Max(wh, wh * 16f / 9f / aspect));
        // the girl: full screen height, feet on the bottom edge as in the 2D layout
        var tx = sprite.Texture;
        girl3.Visible = tx != null;
        if (tx != null)
        {
            toon.SetShaderParameter("albedo", tx);
            toon.SetShaderParameter("nmap", normals.TryGetValue(tx, out var nt) ? nt : null);
            toon.SetShaderParameter("on", normals.ContainsKey(tx) ? 1f : 0f);
            ((QuadMesh)girl3.Mesh).Size = new Vector2(H * tx.GetWidth() / tx.GetHeight(), H);
        }
        // the camera: up to 10 degrees left/right and 5 up/down following the mouse, eased
        var size = GetViewportRect().Size;
        var m = GetViewport().GetMousePosition() / size * 2 - Vector2.One;
        var want = new Vector2(Mathf.Clamp(m.X, -1, 1) * 10, Mathf.Clamp(m.Y, -1, 1) * 5);
        turn = turn.Lerp(want, (float)Math.Min(1, delta * 4));
        // the light: left/right and up/down from the sliders by her, colour and strength from the picker
        float lx = Mathf.Lerp(-0.9f, 0.9f, (float)(lightSlider?.Value ?? 0.1));
        float ly = Mathf.Lerp(-0.9f, 0.9f, (float)(lightY?.Value ?? 0.8));
        toon.SetShaderParameter("light_dir", new Vector3(lx, ly, 0.45f));
        if (lightColor != null) toon.SetShaderParameter("light_color", lightColor.Color);
        var at = new Vector3(0, 0, 0);
        var dir = new Vector3(0, 0, dist).Rotated(Vector3.Up, Mathf.DegToRad(-turn.X)).Rotated(Vector3.Right, Mathf.DegToRad(-turn.Y));
        cam.Position = at + dir;
        cam.LookAt(at);
    }

    // files beside the game: the project folder in the editor, the exe's folder in an exported game (the library,
    // the scenario, the photos and the art pack are not packed into the game, so the pack can be built on the
    // player's machine)
    static string Local(string rel) => OS.HasFeature("editor")
        ? ProjectSettings.GlobalizePath("res://" + rel)
        : System.IO.Path.Combine(System.IO.Path.GetDirectoryName(OS.GetExecutablePath()), rel);

    // room photos read straight from the file: setup_examples.py replaces shared/ (and Godot's .import files with
    // it), so they cannot rely on the editor having imported them
    readonly Dictionary<string, Texture2D> bgs = new();
    Texture2D Background(string name)
    {
        if (bgs.TryGetValue(name, out var t)) return t;
        var img = Image.LoadFromFile(Local($"shared/bg/{name}.jpg"));
        return bgs[name] = img == null ? null : ImageTexture.CreateFromImage(img);
    }

    JsonNode Here() => mall.Places.TryGetValue(where, out var p) ? p : null;
    JsonNode Booth() => mall.Data["places"].AsArray().First(p => p["animations"] != null)["animations"];

    // the girl: a still, or a loop of frames rendered ahead on a background task
    string stillKey;
    Texture2D still;
    Loop loop;

    class Loop
    {
        public string Key;
        public Texture2D[] Frames;
        public int Fps;
        public double T;
        public bool Stop;
    }

    async void DrawGirl()
    {
        var key = girl.ToJsonString() + where + undressed;
        stillKey = key;
        StartLoop();
        if (!cache.TryGetValue("s" + key, out var task)) cache["s" + key] = task = RenderLayered(mall.SpriteSpec(girl, Here(), undressed));
        var t = await task;
        if (stillKey != key) return;
        still = t;
        if (loop == null || loop.Frames.All(f => f == null)) sprite.Texture = t;
    }

    void StartLoop()
    {
        var b = Booth();
        var move = b["moves"].AsArray().FirstOrDefault(m => (string)m["name"] == anim);
        var bl = blink ? b["blink"] : null;
        var key = girl.ToJsonString() + where + undressed + anim + fps + blink;
        if (loop != null && loop.Key == key) return;
        if (loop != null) loop.Stop = true;
        loop = null;
        if (move == null && bl == null) return;
        int n = Math.Max(1, (int)Math.Round(mall.LoopLength(move, bl) * fps));
        var l = new Loop { Key = key, Frames = new Texture2D[n], Fps = fps };
        loop = l;
        var g = MallLogic.Clone(girl);
        var place = Here();
        bool und = undressed;
        _ = Bake(l, g, move, bl, place, und);
    }

    async Task Bake(Loop l, JsonNode g, JsonNode move, JsonNode bl, JsonNode place, bool und)
    {
        var same = new Dictionary<string, Texture2D>(); // frames with the same pose (eyes open between blinks) are rendered once
        for (int i = 0; i < l.Frames.Length && !l.Stop; i++)
        {
            var pose = mall.PoseAt(g, move, i / (double)l.Fps, bl);
            var k = pose.ToJsonString();
            if (!same.TryGetValue(k, out var tex)) same[k] = tex = await RenderLayered(mall.SpriteSpec(pose, place, und));
            l.Frames[i] = tex;
        }
    }

    public override void _Process(double delta)
    {
        Update3D(delta);
        if (loop == null) return;
        // play the loop once all of it is rendered (a part-made loop would replay its first frames too often)
        bool done = loop.Frames[^1] != null;
        if (done) loop.T += delta;
        var f = done ? loop.Frames[(int)(loop.T * loop.Fps) % loop.Frames.Length] : still;
        if (f != null && sprite.Texture != f) sprite.Texture = f;
    }

    // ---- visual novel pieces ----
    Task Say(IEnumerable<(string, string)> lines, bool wait = true) => SayAll(lines.ToList(), wait);

    async Task SayAll(List<(string, string)> lines, bool wait)
    {
        foreach (var (who, what) in lines)
        {
            box.Visible = true;
            nameLabel.Text = who;
            nameLabel.Visible = who != "";
            textLabel.Text = what;
            if (!wait) return;
            if (auto) { await Task.Delay(400); continue; }
            click = new TaskCompletionSource<bool>();
            await click.Task;
        }
        box.Visible = false;
    }

    static IEnumerable<(string, string)> Lines(JsonNode n) =>
        n == null ? Enumerable.Empty<(string, string)>() : n.AsArray().Select(l => ((string)l[0], (string)l[1]));

    Task<T> Choose<T>(IEnumerable<(string, T)> items)
    {
        var tcs = new TaskCompletionSource<T>();
        foreach (var c in choices.GetChildren()) c.QueueFree();
        foreach (var (label, value) in items)
        {
            var b = new Button { Text = label, CustomMinimumSize = new Vector2(680, 40) };
            b.Pressed += () => { choices.Visible = false; tcs.TrySetResult(value); };
            choices.AddChild(b);
        }
        choices.Visible = true;
        if (auto && script.Count > 0 && items.Any(i => Equals(i.Item2, script.Peek())))
        {
            var want = (T)script.Dequeue();
            int idx = items.ToList().FindIndex(i => Equals(i.Item2, want));
            _ = Task.Delay(800).ContinueWith(_ => CallDeferred(nameof(AutoChoose), idx));
        }
        else if (auto) _ = Task.Delay(800).ContinueWith(_ => CallDeferred(nameof(AutoChoose), 0));
        return tcs.Task;
    }

    void AutoChoose(int i) => ((Button)choices.GetChild(i)).EmitSignal(Button.SignalName.Pressed);

    async Task AutoShop(JsonNode place, TaskCompletionSource<bool> done, Action changed)
    {
        await Task.Delay(3000);
        var racks = place["racks"].AsArray();
        if (place["animations"] != null)
        {
            anim = "Wave";
            changed();
            await Task.Delay(4000);
            for (int k = 0; k < 6; k++)
            {
                Shot($"wave{k}.png");
                GD.Print($"autotest: loop {loop?.Frames.Length} frames, ready {loop?.Frames.Count(f => f != null)}, t {loop?.T:0.00}, texture {sprite.Texture?.GetInstanceId()}");
                await Task.Delay(130);
            }
        }
        else
        {
            mall.Apply(girl, racks[0], 5);
            var dye = racks.FirstOrDefault(rk => rk["dye"] != null);
            if (dye != null) mall.Paint(girl, dye, "E04080", null);
            // a see-through blazer: the vest and shirt under it show
            if (mall.Places.TryGetValue("boutique", out var bq)) mall.SetAlpha(girl, bq["racks"][0], 0, 64);
            changed();
            await Task.Delay(6000);
        }
        Shot(place["id"] + ".png");
        panel.Visible = false;
        done.TrySetResult(true);
    }

    void Shot(string name)
    {
        var dir = OS.GetEnvironment("MALL_SHOTS");
        if (dir == "") return;
        // --headless has no screen to grab: save the girl's sprite instead
        var img = DisplayServer.GetName() == "headless" ? sprite.Texture?.GetImage() : GetViewport().GetTexture().GetImage();
        img?.SavePng(System.IO.Path.Combine(dir, name));
        if (sprite.Texture != null && normals.TryGetValue(sprite.Texture, out var nt)) nt.GetImage().SavePng(System.IO.Path.Combine(dir, "normals_" + name));
    }

    // ---- one place: lines, then its menu / shop / pills, then the next place ----
    async Task Visit()
    {
        for (;;)
        {
            var p = Here();
            bg.Texture = Background((string)p["bg"]);
            DrawGirl();
            await Say(Lines(p["say"]));
            string next = (string)p["next"] ?? "mall";
            if (p["hub"] != null && (bool)p["hub"])
            {
                var items = mall.Data["places"].AsArray().Where(q => q["name"] != null).Select(q => ((string)q["name"], (string)q["id"])).ToList();
                items.Add(((string)p["leave"], "_home"));
                next = await Choose(items);
                if (next == "_home")
                {
                    where = "home";
                    bg.Texture = Background("home");
                    DrawGirl();
                    await Say(Lines(mall.Data["ending"]));
                    if (auto) { GetTree().Quit(); return; }
                    await Choose(new[] { ("Play again", 1) });
                    girl = mall.NewGirl();
                    where = (string)mall.Data["start"];
                    continue;
                }
            }
            else if (p["racks"] != null)
            {
                await Shop(p);
                undressed = false;
                anim = null;
                DrawGirl();
                await Say(Lines(p["bye"]));
            }
            else if (p["pills"] != null)
            {
                for (;;)
                {
                    var items = p["pills"].AsArray().Select(x => ((string)x["name"], x)).ToList();
                    items.Add(("That's enough for today", null));
                    var pick = await Choose(items);
                    if (pick == null) break;
                    mall.TakePill(girl, pick);
                    DrawGirl();
                }
                await Say(Lines(p["bye"]));
            }
            where = next;
        }
    }

    // ---- a shop: racks, catalogue photos, colours, toggles ----
    Task Shop(JsonNode place)
    {
        var done = new TaskCompletionSource<bool>();
        int r = 0, page = 0;
        void Changed() { Build(); DrawGirl(); }
        Button Btn(Control parent, string text, Action act, bool on = false)
        {
            var b = new Button { Text = text };
            if (on) b.AddThemeStyleboxOverride("normal", Box(new Color(0.78f, 0.31f, 0.59f, 0.9f)));
            b.Pressed += act;
            parent.AddChild(b);
            return b;
        }
        string openPick = null; // the colour slot whose picker is unfolded
        ColorPicker pickerRow = null;
        void Build()
        {
            try { BuildPanel(); } catch (Exception e) { GD.PrintErr("shop panel: " + e); }
        }
        void BuildPanel()
        {
            foreach (var c in panel.GetChildren()) c.QueueFree();
            var racks = place["racks"].AsArray();
            var rack = racks[r];
            int n = mall.Count(rack), pages = (n + PerPage - 1) / PerPage;
            // the panel scrolls when an unfolded colour picker makes it taller than the screen
            var scroll = new ScrollContainer { HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled, CustomMinimumSize = new Vector2(0, 580) };
            panel.AddChild(scroll);
            var v = new VBoxContainer { SizeFlagsHorizontal = Control.SizeFlags.ExpandFill };
            v.AddThemeConstantOverride("separation", 8);
            scroll.AddChild(v);
            var tabs = new HFlowContainer();
            v.AddChild(tabs);
            for (int k = 0; k < racks.Count; k++) { int kk = k; Btn(tabs, (string)racks[k]["name"], () => { r = kk; page = 0; Build(); }, k == r); }
            if (rack["dye"] == null)
            {
                var row = new HBoxContainer();
                v.AddChild(row);
                Btn(row, "‹", () => { page = (page + pages - 1) % pages; Build(); }).CustomMinimumSize = new Vector2(36, 120);
                var grid = new GridContainer { Columns = 4 };
                row.AddChild(grid);
                int cur = mall.Current(girl, rack);
                for (int i = page * PerPage; i < Math.Min(n, page * PerPage + PerPage); i++)
                {
                    int ii = i;
                    var b = Btn(grid, "", () => { mall.Apply(girl, rack, ii); Changed(); }, i == cur);
                    b.CustomMinimumSize = new Vector2(Photo + 8, Photo + 8);
                    var img = new TextureRect { Position = new Vector2(4, 4), Size = new Vector2(Photo, Photo), MouseFilter = MouseFilterEnum.Ignore };
                    b.AddChild(img);
                    var key = "p" + girl.ToJsonString() + place["id"] + rack["name"] + i + undressed;
                    Picture(key, mall.PhotoSpec(girl, place, rack, i, Photo, undressed)).ContinueWith(t => img.CallDeferred("set_texture", t.Result));
                }
                Btn(row, "›", () => { page = (page + 1) % pages; Build(); }).CustomMinimumSize = new Vector2(36, 120);
            }
            if (rack["fixed"] == null && rack["dye"] == null && rack["presets"] == null)
            {
                var row = new HBoxContainer();
                v.AddChild(row);
                Btn(row, mall.Worn(girl, rack) ? "Take off" : "Put on", () => { mall.Toggle(girl, rack); Changed(); });
            }
            // colours: one button per colour slot unfolds Godot's own colour picker inside the panel (HSV sliders with
            // the wheel off, alpha included: below full the item turns see-through and shows what it covers), with the
            // scenario's palette as its saved colours. Applied once the user stops adjusting for a moment; only the
            // girl is redrawn meanwhile, so the picker stays open
            var colours = new HBoxContainer();
            colours.AddThemeConstantOverride("separation", 14);
            if (mall.ColorRows(rack).Any()) v.AddChild(colours);
            foreach (var slot in mall.ColorRows(rack))
            {
                var now = mall.SlotColors(girl, rack, slot).FirstOrDefault(x => x != null) ?? mall.Palette(rack).FirstOrDefault() ?? "FFFFFF";
                bool first = slot == 0 || slot == null;
                var key = rack["name"] + "/" + slot;
                var open = Btn(colours, rack["dye"] != null ? "Dye" : first ? "Colour" : $"Colour {slot + 1}", () => { openPick = openPick == key ? null : key; Build(); }, openPick == key);
                var swatch = new StyleBoxFlat { BgColor = new Color(now) };
                swatch.SetBorderWidthAll(0);
                var chip = new Panel { CustomMinimumSize = new Vector2(30, 30), SizeFlagsVertical = Control.SizeFlags.ShrinkCenter };
                chip.AddThemeStyleboxOverride("panel", swatch);
                colours.AddChild(chip);
                if (openPick != key) continue;
                var picker = new ColorPicker
                {
                    Color = new Color(now), EditAlpha = rack["dye"] == null, PickerShape = ColorPicker.PickerShapeType.None,
                    ColorMode = ColorPicker.ColorModeType.Hsv, SamplerVisible = false, ColorModesVisible = false, HexVisible = false,
                    PresetsVisible = true, CanAddSwatches = true, CustomMinimumSize = new Vector2(420, 0),
                };
                foreach (var hex in mall.Palette(rack)) picker.AddPreset(new Color(hex));
                var wait = new Timer { OneShot = true, WaitTime = 0.3 };
                picker.AddChild(wait);
                wait.Timeout += () =>
                {
                    var c = picker.Color;
                    mall.Paint(girl, rack, c.ToHtml(false).ToUpper(), slot, (int)Math.Round(c.A * 255));
                    swatch.BgColor = c;
                    DrawGirl();
                };
                picker.ColorChanged += _ => wait.Start();
                pickerRow = picker;
            }
            if (pickerRow != null) { v.AddChild(pickerRow); pickerRow = null; }
            if (place["animations"] != null)
            {
                var a = place["animations"];
                var row = new HBoxContainer();
                v.AddChild(row);
                foreach (var mv in a["moves"].AsArray())
                {
                    var name = (string)mv["name"];
                    Btn(row, name, () => { anim = anim == name ? null : name; Changed(); }, anim == name);
                }
                Btn(row, "Blink", () => { blink = !blink; Changed(); }, blink);
                var fr = new HBoxContainer();
                v.AddChild(fr);
                foreach (var f in a["fps"].AsArray().Select(x => (int)x))
                    Btn(fr, f + " fps", () => { fps = f; Changed(); }, fps == f);
            }
            var foot = new HBoxContainer();
            v.AddChild(foot);
            if (place["undress"] != null)
                Btn(foot, undressed ? (string)place["undress"]["off"] : (string)place["undress"]["on"], () => { undressed = !undressed; Changed(); });
            Btn(foot, "Done", () => { panel.Visible = false; done.TrySetResult(true); });
            panel.Visible = true;
        }
        Build();
        if (auto) _ = AutoShop(place, done, Changed);
        return done.Task;
    }
}
