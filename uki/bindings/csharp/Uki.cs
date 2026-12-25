// UKi for C#: renders Kisekae-style characters from a .ukpack (Godot, Unity, plain .NET).
// Needs the native library (uki.dll / libuki.so / libuki.dylib). Call Uki.Native.LibraryPath = "<full path>"
// before the first Engine if it is not next to your executable.
//
//   using var engine = new Uki.Engine(File.ReadAllBytes("kkl.ukpack"));
//   var girl = new Uki.Character();
//   girl.Options["Hair"] = 3;
//   girl.Colors["Hair"] = new string[] { "FF8800", null, null };
//   girl.Sliders["Height"] = 700;
//   byte[] png = engine.RenderPng(girl, 0.5f);
//
// Layers (clothing as separate pictures, for damage / wet / dirty effects your game draws):
//   Uki.LayerSet set = engine.RenderLayers(girl, new Uki.RenderOptions { Scale = 0.5f });
//   foreach (var l in set.Layers) { /* l.Png at (l.X, l.Y), bottom first; l.Owner = tab or "Belt:0", null = body */ }
//
// Kisekae codes (KKL's latest format; KisekaeImporter's scene form with one character works too):
//   Uki.Character c = engine.ImportCode(code);   string back = engine.ExportCode(c);
//
// Runs on .NET Core 3+ / .NET 5+ (Godot, Unity) and on .NET Framework 4.6.2+ (add the System.Text.Json NuGet
// package there; C# 7.3 is enough).
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.Json.Serialization;

namespace Uki
{
    /// <summary>A character: chosen option per tab, worn switches, settings, colours, sliders, accessory copies.
    /// Anything not set keeps the pack's default. Copies = null wears the pack's default accessories.</summary>
    public class Character
    {
        /// <summary>Per tab: an option number, or an add-on pack item's stable name ("pack.id:item"; an int converts
        /// either way, so <c>Options["Hair"] = 3</c> works).</summary>
        [JsonPropertyName("options")] public Dictionary<string, ItemRef> Options { get; set; } = new Dictionary<string, ItemRef>();
        [JsonPropertyName("worn")] public Dictionary<string, bool> Worn { get; set; } = new Dictionary<string, bool>();
        [JsonPropertyName("settings")] public Dictionary<string, Dictionary<string, int>> Settings { get; set; } = new Dictionary<string, Dictionary<string, int>>();
        /// <summary>Per tab the item's colours (Kisekae's have up to 3, add-on items any number) as "RRGGBB", or "RRGGBBAA" for a see-through colour (null = the
        /// item's own colour).</summary>
        [JsonPropertyName("colors")] public Dictionary<string, string[]> Colors { get; set; } = new Dictionary<string, string[]>();
        [JsonPropertyName("sliders")] public Dictionary<string, int> Sliders { get; set; } = new Dictionary<string, int>();
        [JsonPropertyName("copies"), JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
        public List<JsonObject> Copies { get; set; }
        /// <summary>Opacity per rig piece by path, 0..1 (like KKL's per-part alpha).</summary>
        [JsonPropertyName("alphas"), JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
        public Dictionary<string, float> Alphas { get; set; }
        /// <summary>Effects shown (tears, sparkles, a pack's own), any number: {"effect": "kk:tears", "frame": 4,
        /// "place": "Hand", "sides", "x", "y", "scale", "angle", "opacity", "behind", "colors"}; only "effect" is needed
        /// (README "Effects").</summary>
        [JsonPropertyName("effects"), JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
        public List<JsonObject> Effects { get; set; }
        /// <summary>Pattern layers (README "Patterns").</summary>
        [JsonPropertyName("patterns"), JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
        public List<JsonObject> Patterns { get; set; }
        /// <summary>What else a character's JSON holds (tan_lines, paint, part_colors...), kept as it is.</summary>
        [JsonExtensionData] public Dictionary<string, JsonElement> More { get; set; }

        public string ToJson() => JsonSerializer.Serialize(this);
        public static Character FromJson(string json) => JsonSerializer.Deserialize<Character>(json);
        public Character Clone() => FromJson(ToJson());
    }

    /// <summary>A tab's choice: an option number (the base pack's items), or an add-on pack item's stable name
    /// ("pack.id:item"). Converts from int and string; to int gives the number (-1 for a name).</summary>
    [JsonConverter(typeof(ItemRefConverter))]
    public struct ItemRef : IEquatable<ItemRef>
    {
        public int Number { get; }
        public string Name { get; }
        public ItemRef(int number) { Number = number; Name = null; }
        public ItemRef(string name) { Number = -1; Name = name; }
        public bool IsName => Name != null;
        public static implicit operator ItemRef(int n) => new ItemRef(n);
        public static implicit operator ItemRef(string s) => new ItemRef(s);
        public static implicit operator int(ItemRef r) => r.Number;
        public bool Equals(ItemRef o) => Number == o.Number && Name == o.Name;
        public override bool Equals(object o) => o is ItemRef r && Equals(r);
        public override int GetHashCode() => Name != null ? Name.GetHashCode() : Number;
        public override string ToString() => Name ?? Number.ToString();
    }

    public class ItemRefConverter : JsonConverter<ItemRef>
    {
        public override ItemRef Read(ref Utf8JsonReader r, Type t, JsonSerializerOptions o) =>
            r.TokenType == JsonTokenType.String ? new ItemRef(r.GetString()) : new ItemRef((int)r.GetDouble());
        public override void Write(Utf8JsonWriter w, ItemRef v, JsonSerializerOptions o)
        {
            if (v.Name != null) w.WriteStringValue(v.Name); else w.WriteNumberValue(v.Number);
        }
    }

    /// <summary>A square window around a rig node (portraits, close-ups), in art pixels.</summary>
    public class Focus
    {
        [JsonPropertyName("node")] public string Node { get; set; }
        [JsonPropertyName("size")] public float Size { get; set; } = 200;
        [JsonPropertyName("dx")] public float Dx { get; set; }
        [JsonPropertyName("dy")] public float Dy { get; set; }
    }

    /// <summary>A fixed picture size with the character's anchor at (X, Y): steady sprites while poses change.</summary>
    public class CanvasSpec
    {
        [JsonPropertyName("width")] public int Width { get; set; }
        [JsonPropertyName("height")] public int Height { get; set; }
        [JsonPropertyName("x")] public float X { get; set; }
        [JsonPropertyName("y")] public float Y { get; set; }
    }

    public class RenderOptions
    {
        [JsonPropertyName("scale")] public float Scale { get; set; } = 0.5f;
        [JsonPropertyName("padding")] public int Padding { get; set; } = 4;
        /// <summary>Tabs taken off for this picture only (the character is unchanged).</summary>
        [JsonPropertyName("hide"), JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] public List<string> Hide { get; set; }
        /// <summary>Rig pieces left out of this picture by path (e.g. a faceless mannequin).</summary>
        [JsonPropertyName("hide_nodes"), JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] public List<string> HideNodes { get; set; }
        [JsonPropertyName("focus"), JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] public Focus Focus { get; set; }
        [JsonPropertyName("canvas"), JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] public CanvasSpec Canvas { get; set; }
        /// <summary>Opacity per rig piece by path (0..1) for this picture only, e.g. a see-through sleeve.</summary>
        [JsonPropertyName("alpha"), JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] public Dictionary<string, float> Alpha { get; set; }
        /// <summary>Whole items see-through (tab or "Family:n" -> 0..1), showing what they hide; at most 4.</summary>
        [JsonPropertyName("see_through"), JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] public Dictionary<string, float> SeeThrough { get; set; }
        /// <summary>RenderLayers only: the tabs and accessory families that get their own layers; null = the pack's
        /// list (clothing and held items).</summary>
        [JsonPropertyName("layers"), JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] public List<string> Layers { get; set; }
        /// <summary>RenderSvg only: no lines in browsers where clothes meet; null = on, for an SVG with Layers off (its
        /// patches show when you fade a layer yourself).</summary>
        [JsonPropertyName("seam_fix"), JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] public bool? SeamFix { get; set; }
        /// <summary>RenderLayers only: "rgba" = each layer's Rgba (raw pixels) instead of Png; much faster per frame.</summary>
        [JsonPropertyName("pixels"), JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] public string Pixels { get; set; }
    }

    /// <summary>One layer of a layered picture: a run of pieces with the same owner, cropped, at (X, Y) in the frame.</summary>
    public class Layer
    {
        [JsonPropertyName("z")] public int Z { get; set; }
        /// <summary>The tab whose pieces these are, or "&lt;family&gt;:&lt;n&gt;" for the n-th accessory copy of that family
        /// (from 0); null = body.</summary>
        [JsonPropertyName("owner")] public string Owner { get; set; }
        /// <summary>Not null: pieces these items hide while worn (a bare foot under a sock). Not part of the normal
        /// picture: draw it only when one of those items is see-through, torn or gone.</summary>
        [JsonPropertyName("under")] public List<string> Under { get; set; }
        /// <summary>null = normal; "multiply" or "screen": composite with that blend mode.</summary>
        [JsonPropertyName("blend")] public string Blend { get; set; }
        [JsonPropertyName("x")] public int X { get; set; }
        [JsonPropertyName("y")] public int Y { get; set; }
        [JsonPropertyName("width")] public int Width { get; set; }
        [JsonPropertyName("height")] public int Height { get; set; }
        [JsonPropertyName("png")] public byte[] Png { get; set; }
        /// <summary>With RenderOptions.Pixels = "rgba": raw straight-alpha RGBA8 (Width x Height) instead of Png; no
        /// PNG packing, much faster for per-frame redraws.</summary>
        [JsonPropertyName("rgba")] public byte[] Rgba { get; set; }
    }

    /// <summary>A picture as layers, bottom first, all in one Width x Height frame. Drawing every layer whose Under is
    /// null in order (each with its Blend) gives the normal picture.</summary>
    public class LayerSet
    {
        [JsonPropertyName("width")] public int Width { get; set; }
        [JsonPropertyName("height")] public int Height { get; set; }
        /// <summary>Where the character's anchor landed, in picture pixels.</summary>
        [JsonPropertyName("origin")] public float[] Origin { get; set; }
        [JsonPropertyName("layers")] public List<Layer> Layers { get; set; }
    }

    public static class Native
    {
        /// <summary>Full path of the native library; null = let .NET find "uki".</summary>
        public static string LibraryPath;
        static bool resolverSet;

        internal static void EnsureResolver()
        {
            if (resolverSet) return;
            resolverSet = true;
#if NETCOREAPP3_0_OR_GREATER
            try
            {
                NativeLibrary.SetDllImportResolver(typeof(Native).Assembly, (name, asm, path) =>
                    name == "uki" && LibraryPath != null ? NativeLibrary.Load(LibraryPath) : IntPtr.Zero);
            }
            catch (InvalidOperationException) { /* a resolver is already set for this assembly */ }
#else
            // .NET Framework: load the library by its full path first; [DllImport("uki")] then finds it loaded
            if (LibraryPath != null && LoadLibraryW(LibraryPath) == IntPtr.Zero)
                throw new DllNotFoundException("UKi: cannot load " + LibraryPath);
#endif
        }

#if !NETCOREAPP3_0_OR_GREATER
        [DllImport("kernel32", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr LoadLibraryW(string path);
#endif

        [DllImport("uki")] internal static extern IntPtr uki_load(byte[] pack, UIntPtr len);
        [DllImport("uki")] internal static extern IntPtr uki_load_bare(byte[] pack, UIntPtr len);
        [DllImport("uki")] internal static extern void uki_unload(IntPtr engine);
        [DllImport("uki")] internal static extern IntPtr uki_info(IntPtr engine, out UIntPtr outLen);
        [DllImport("uki")] internal static extern IntPtr uki_render_png(IntPtr engine, byte[] json, UIntPtr jsonLen, float scale, out UIntPtr outLen);
        [DllImport("uki")] internal static extern IntPtr uki_render_png_with(IntPtr engine, byte[] json, UIntPtr jsonLen, byte[] options, UIntPtr optionsLen, out UIntPtr outLen);
        [DllImport("uki")] internal static extern IntPtr uki_render_rgba(IntPtr engine, byte[] json, UIntPtr jsonLen, byte[] options, UIntPtr optionsLen, out UIntPtr outLen);
        [DllImport("uki")] internal static extern IntPtr uki_render_svg(IntPtr engine, byte[] json, UIntPtr jsonLen, byte[] options, UIntPtr optionsLen, out UIntPtr outLen);
        [DllImport("uki")] internal static extern IntPtr uki_draw_list(IntPtr engine, byte[] json, UIntPtr jsonLen, byte[] options, UIntPtr optionsLen, out UIntPtr outLen);
        [DllImport("uki")] internal static extern IntPtr uki_layer_draw_lists(IntPtr engine, byte[] json, UIntPtr jsonLen, byte[] options, UIntPtr optionsLen, out UIntPtr outLen);
        [DllImport("uki")] internal static extern IntPtr uki_bitmap(IntPtr engine, uint shape, uint image, out UIntPtr outLen);
        [DllImport("uki")] internal static extern IntPtr uki_path_mesh(IntPtr engine, uint shape, uint path, float strokeWidth, [MarshalAs(UnmanagedType.I1)] bool round, float tolerance, out UIntPtr outLen);
        [DllImport("uki")] internal static extern IntPtr uki_add_pattern(IntPtr engine, byte[] json, UIntPtr jsonLen, out UIntPtr outLen);
        [DllImport("uki")] internal static extern IntPtr uki_gpu_new();
        [DllImport("uki")] internal static extern void uki_gpu_free(IntPtr gpu);
        [DllImport("uki")] internal static extern IntPtr uki_gpu_info(IntPtr gpu, out UIntPtr outLen);
        [DllImport("uki")] internal static extern IntPtr uki_gpu_render_rgba(IntPtr gpu, IntPtr engine, byte[] json, UIntPtr jsonLen, byte[] options, UIntPtr optionsLen, out UIntPtr outLen);
        [DllImport("uki")] internal static extern IntPtr uki_gpu_layers(IntPtr engine, byte[] json, UIntPtr jsonLen, byte[] options, UIntPtr optionsLen);
        [DllImport("uki")] internal static extern IntPtr uki_gpu_layers_owners(IntPtr engine, IntPtr layers, out UIntPtr outLen);
        [DllImport("uki")] internal static extern void uki_gpu_layers_free(IntPtr layers);
        [DllImport("uki")] internal static extern IntPtr uki_gpu_mix(IntPtr gpu, IntPtr engine, IntPtr layers, byte[] alpha, UIntPtr alphaLen, out UIntPtr outLen);
        [DllImport("uki")] internal static extern IntPtr uki_render_layers(IntPtr engine, byte[] json, UIntPtr jsonLen, byte[] options, UIntPtr optionsLen, out UIntPtr outLen);
        [DllImport("uki")] internal static extern IntPtr uki_add_items(IntPtr engine, byte[] bundle, UIntPtr bundleLen, out UIntPtr outLen);
        [DllImport("uki")] internal static extern IntPtr uki_add_packs(IntPtr engine, byte[] json, UIntPtr jsonLen, out UIntPtr outLen);
        [DllImport("uki")] internal static extern IntPtr uki_add_packs_folder(IntPtr engine, byte[] path, UIntPtr pathLen, out UIntPtr outLen);
        [DllImport("uki")] internal static extern IntPtr uki_import_code(IntPtr engine, byte[] code, UIntPtr codeLen, out UIntPtr outLen);
        [DllImport("uki")] internal static extern IntPtr uki_export_code(IntPtr engine, byte[] json, UIntPtr jsonLen, out UIntPtr outLen);
        [DllImport("uki")] internal static extern IntPtr uki_outfit(IntPtr engine, byte[] json, UIntPtr jsonLen, out UIntPtr outLen);
        [DllImport("uki")] internal static extern IntPtr uki_wear(IntPtr engine, byte[] json, UIntPtr jsonLen, byte[] outfit, UIntPtr outfitLen, int add, out UIntPtr outLen);
        [DllImport("uki")] internal static extern IntPtr uki_save(IntPtr engine, byte[] json, UIntPtr jsonLen, byte[] options, UIntPtr optionsLen, out UIntPtr outLen);
        [DllImport("uki")] internal static extern IntPtr uki_tag_png(IntPtr engine, byte[] png, UIntPtr pngLen, byte[] json, UIntPtr jsonLen, out UIntPtr outLen);
        [DllImport("uki")] internal static extern IntPtr uki_open(IntPtr engine, byte[] file, UIntPtr fileLen, out UIntPtr outLen);
        [DllImport("uki")] internal static extern IntPtr uki_last_error(out UIntPtr outLen);
        [DllImport("uki")] internal static extern void uki_free_bytes(IntPtr ptr, UIntPtr len);

        internal static byte[] Take(IntPtr ptr, UIntPtr len)
        {
            if (ptr == IntPtr.Zero) return null;
            var b = new byte[(int)(ulong)len];
            Marshal.Copy(ptr, b, 0, b.Length);
            uki_free_bytes(ptr, len);
            return b;
        }

        internal static string LastError()
        {
            var p = uki_last_error(out var n);
            return Encoding.UTF8.GetString(Take(p, n) ?? Array.Empty<byte>());
        }
    }

    /// <summary>What Engine.Open read from a saved file.</summary>
    public sealed class SavedFile
    {
        /// <summary>"character" or "outfit".</summary>
        public string Kind { get; internal set; }
        /// <summary>The character's or outfit's JSON (Character.FromJson(Json) for a character, Engine.Wear for an outfit).</summary>
        public string Json { get; internal set; }
        /// <summary>Packs it needs that are not loaded: id and label.</summary>
        public List<(string Id, string Label)> MissingPacks { get; } = new List<(string, string)>();
        /// <summary>Its items and pattern tiles no loaded pack has. It works without them: they are not drawn.</summary>
        public List<string> MissingItems { get; } = new List<string>();
    }

    public sealed class Engine : IDisposable
    {
        IntPtr handle;
        internal IntPtr Handle => handle;

        /// <summary>What the pack offers: tabs, sliders, accessory families, default copies.</summary>
        public JsonNode Info { get; private set; }

        /// <summary>Load a pack. The built-in add-ons (UKiAddons: preset patterns) are stacked on unless
        /// builtinAddons is false.</summary>
        public Engine(byte[] pack, bool builtinAddons = true)
        {
            Native.EnsureResolver();
            handle = builtinAddons ? Native.uki_load(pack, (UIntPtr)pack.Length) : Native.uki_load_bare(pack, (UIntPtr)pack.Length);
            if (handle == IntPtr.Zero) throw new Exception("UKi: cannot load pack: " + Native.LastError());
            var p = Native.uki_info(handle, out var n);
            Info = JsonNode.Parse(Encoding.UTF8.GetString(Native.Take(p, n)));
        }

        public JsonNode Tab(string name)
        {
            foreach (var t in Info["tabs"].AsArray()) if ((string)t["name"] == name) return t;
            return null;
        }

        public JsonNode Slider(string name)
        {
            foreach (var s in Info["sliders"].AsArray()) if ((string)s["name"] == name) return s;
            return null;
        }

        /// <summary>PNG bytes of the character. scale 1 = art pixels.</summary>
        public byte[] RenderPng(Character character, float scale = 0.5f) => RenderPng(character.ToJson(), scale);

        public byte[] RenderPng(string characterJson, float scale = 0.5f) => RenderPng(characterJson, new RenderOptions { Scale = scale });

        /// <summary>PNG bytes with options: focus window, tabs hidden for this picture.</summary>
        public byte[] RenderPng(Character character, RenderOptions options) => RenderPng(character.ToJson(), options);

        public byte[] RenderPng(string characterJson, RenderOptions options)
        {
            var js = Encoding.UTF8.GetBytes(characterJson);
            var op = Encoding.UTF8.GetBytes(JsonSerializer.Serialize(options));
            var p = Native.uki_render_png_with(handle, js, (UIntPtr)js.Length, op, (UIntPtr)op.Length, out var n);
            if (p == IntPtr.Zero) throw new Exception("UKi: render failed: " + Native.LastError());
            return Native.Take(p, n);
        }

        /// <summary>Raw pixels: straight-alpha RGBA8 rows, top to bottom (e.g. Texture2D.LoadRawTextureData after a
        /// vertical flip, Godot Image.CreateFromData). Options as RenderPng; no PNG packing, so faster per frame.</summary>
        public (int Width, int Height, byte[] Rgba) RenderRgba(Character character, RenderOptions options) => RenderRgba(character.ToJson(), options);

        public (int Width, int Height, byte[] Rgba) RenderRgba(string characterJson, RenderOptions options)
        {
            var js = Encoding.UTF8.GetBytes(characterJson);
            var op = Encoding.UTF8.GetBytes(JsonSerializer.Serialize(options ?? new RenderOptions()));
            var p = Native.uki_render_rgba(handle, js, (UIntPtr)js.Length, op, (UIntPtr)op.Length, out var n);
            if (p == IntPtr.Zero) throw new Exception("UKi: render failed: " + Native.LastError());
            var b = Native.Take(p, n);
            int w = BitConverter.ToInt32(b, 0), h = BitConverter.ToInt32(b, 4);
            var rgba = new byte[b.Length - 8];
            Buffer.BlockCopy(b, 8, rgba, 0, rgba.Length);
            return (w, h, rgba);
        }

        /// <summary>The picture as SVG text (vector paths, sharp at any zoom). Options, size and anchor as RenderPng.</summary>
        public string RenderSvg(Character character, RenderOptions options) => RenderSvg(character.ToJson(), options);

        public string RenderSvg(string characterJson, RenderOptions options)
        {
            var js = Encoding.UTF8.GetBytes(characterJson);
            var op = Encoding.UTF8.GetBytes(JsonSerializer.Serialize(options ?? new RenderOptions()));
            var p = Native.uki_render_svg(handle, js, (UIntPtr)js.Length, op, (UIntPtr)op.Length, out var n);
            if (p == IntPtr.Zero) throw new Exception("UKi: SVG render failed: " + Native.LastError());
            return Encoding.UTF8.GetString(Native.Take(p, n));
        }

        /// <summary>The picture as drawing commands for a game's own graphics card (JSON text): {"width", "height",
        /// "origin", "cmds": [...]}; each command fills or strokes a pack path ([shape, path]) with a transform to output
        /// pixels and a final colour, or opens / closes a clip or a blend layer. Turn each path into triangles once with
        /// PathMesh. Options as RenderPng. Format: uki-ffi drawlist.rs.</summary>
        public string DrawList(Character character, RenderOptions options) => DrawList(character.ToJson(), options);

        public string DrawList(string characterJson, RenderOptions options)
        {
            var js = Encoding.UTF8.GetBytes(characterJson);
            var op = Encoding.UTF8.GetBytes(JsonSerializer.Serialize(options ?? new RenderOptions()));
            var p = Native.uki_draw_list(handle, js, (UIntPtr)js.Length, op, (UIntPtr)op.Length, out var n);
            if (p == IntPtr.Zero) throw new Exception("UKi: draw list failed: " + Native.LastError());
            return Encoding.UTF8.GetString(Native.Take(p, n));
        }

        /// <summary>The picture's layers as draw lists (JSON text {"width", "height", "origin", "layers": [{"owner",
        /// "under", "blend", "cmds"}]}): owners as RenderLayers, commands as DrawList.</summary>
        public string LayerDrawLists(string characterJson, RenderOptions options)
        {
            var js = Encoding.UTF8.GetBytes(characterJson);
            var op = Encoding.UTF8.GetBytes(JsonSerializer.Serialize(options ?? new RenderOptions()));
            var p = Native.uki_layer_draw_lists(handle, js, (UIntPtr)js.Length, op, (UIntPtr)op.Length, out var n);
            if (p == IntPtr.Zero) throw new Exception("UKi: layer draw lists failed: " + Native.LastError());
            return Encoding.UTF8.GetString(Native.Take(p, n));
        }

        /// <summary>One pack path as triangles in path space (JSON text {"vertices": [x, y, ...], "indices": [...]}):
        /// its fill (even-odd) when strokeWidth is 0, else its stroke of that width in path units. tolerance 0 = 0.05.</summary>
        public string PathMesh(uint shape, uint path, float strokeWidth = 0, bool round = true, float tolerance = 0)
        {
            var p = Native.uki_path_mesh(handle, shape, path, strokeWidth, round, tolerance, out var n);
            if (p == IntPtr.Zero) throw new Exception("UKi: path mesh failed: " + Native.LastError());
            return Encoding.UTF8.GetString(Native.Take(p, n));
        }

        /// <summary>A pack bitmap a draw list's image paint names: straight RGBA8, rows top to bottom.</summary>
        public (int Width, int Height, byte[] Rgba) Bitmap(uint shape, uint image)
        {
            var p = Native.uki_bitmap(handle, shape, image, out var n);
            if (p == IntPtr.Zero) throw new Exception("UKi: bitmap failed: " + Native.LastError());
            var b = Native.Take(p, n);
            int w = BitConverter.ToInt32(b, 0), h = BitConverter.ToInt32(b, 4);
            var rgba = new byte[b.Length - 8];
            Buffer.BlockCopy(b, 8, rgba, 0, rgba.Length);
            return (w, h, rgba);
        }

        /// <summary>The picture as layers (clothing, held items and accessory copies each on their own; see LayerSet).
        /// Options as RenderPng (Focus and Canvas work too) plus Layers.</summary>
        public LayerSet RenderLayers(Character character, RenderOptions options) => RenderLayers(character.ToJson(), options);

        public LayerSet RenderLayers(string characterJson, RenderOptions options)
        {
            var js = Encoding.UTF8.GetBytes(characterJson);
            var op = Encoding.UTF8.GetBytes(JsonSerializer.Serialize(options ?? new RenderOptions()));
            var p = Native.uki_render_layers(handle, js, (UIntPtr)js.Length, op, (UIntPtr)op.Length, out var n);
            if (p == IntPtr.Zero) throw new Exception("UKi: layer render failed: " + Native.LastError());
            return JsonSerializer.Deserialize<LayerSet>(Encoding.UTF8.GetString(Native.Take(p, n)));
        }

        /// <summary>A Kisekae character code as a character (KKL's latest code format). One character only: a
        /// whole-scene code is read when exactly one character slot is filled (KisekaeImporter's form); the scene
        /// part (camera, background) is ignored.</summary>
        public Character ImportCode(string code) => Character.FromJson(ImportCodeJson(code));

        /// <summary>Like ImportCode, as the character JSON text.</summary>
        public string ImportCodeJson(string code)
        {
            var b = Encoding.UTF8.GetBytes(code);
            var p = Native.uki_import_code(handle, b, (UIntPtr)b.Length, out var n);
            if (p == IntPtr.Zero) throw new Exception("UKi: cannot read the code: " + Native.LastError());
            return Encoding.UTF8.GetString(Native.Take(p, n));
        }

        /// <summary>Add the custom items of a loose folder (items.json + SVG art; see ITEM_FORMAT.md) to the loaded pack.
        /// Each becomes a new option of its tab. Returns JSON [{"id", "label", "tab", "option"}]; Info is updated.</summary>
        public JsonArray AddItemsFolder(string folder)
        {
            var items = JsonNode.Parse(System.IO.File.ReadAllText(System.IO.Path.Combine(folder, "items.json")));
            var files = new JsonObject();
            foreach (var it in items["items"].AsArray())
            {
                var art = (string)it["art"];
                var file = System.IO.Path.Combine(folder, art);
                if (!files.ContainsKey(art)) files[art] = art.EndsWith(".png", StringComparison.OrdinalIgnoreCase)
                    ? "data:image/png;base64," + Convert.ToBase64String(System.IO.File.ReadAllBytes(file))
                    : System.IO.File.ReadAllText(file);
            }
            return AddItems(new JsonObject { ["items"] = items, ["files"] = files }.ToJsonString());
        }

        /// <summary>Like AddItemsFolder, from memory: {"items": &lt;items.json&gt;, "files": {"&lt;art&gt;": "&lt;svg text&gt;"}}
        /// (a PNG as "data:image/png;base64,...").</summary>
        public JsonArray AddItems(string bundleJson)
        {
            var b = Encoding.UTF8.GetBytes(bundleJson);
            var p = Native.uki_add_items(handle, b, (UIntPtr)b.Length, out var n);
            if (p == IntPtr.Zero) throw new Exception("UKi: cannot add the items: " + Native.LastError());
            var added = JsonNode.Parse(Encoding.UTF8.GetString(Native.Take(p, n))).AsArray();
            var ip = Native.uki_info(handle, out var inLen);
            Info = JsonNode.Parse(Encoding.UTF8.GetString(Native.Take(ip, inLen)));
            return added;
        }

        /// <summary>Stack every add-on pack of a packs folder onto the loaded pack (packed .ukpack add-ons, folders
        /// with a pack.json, its load-order.txt; see PACKS.md). Returns the report: {"loaded", "skipped", "conflicts",
        /// "errors", "items"}.</summary>
        public JsonNode AddPacksFolder(string folder) => Stack(Native.uki_add_packs_folder, folder);

        /// <summary>Like AddPacksFolder, from memory: {"packs": [{"pack": &lt;pack.json&gt;, "files": {"&lt;name&gt;":
        /// "&lt;text or data URL&gt;"}} or {"packed": "&lt;base64&gt;"}, ...], "order": ["&lt;pack id&gt;", ...]}.</summary>
        public JsonNode AddPacks(string json) => Stack(Native.uki_add_packs, json);

        delegate IntPtr StackCall(IntPtr engine, byte[] arg, UIntPtr len, out UIntPtr outLen);

        /// <summary>A pattern tile from an SVG or PNG file, no add-on pack needed. Characters then use it:
        /// "patterns": [{"tab": "Skirt", "slot": 0, "pattern": id, "scale": 1, "angle": 0, "x": 0, "y": 0}]. Pieces
        /// with ids color0_0 / color1_0 / color2_0 take the item's colours. width / height (the repeat cell) default to
        /// the file's own size. Returns {"id", "width", "height"}; Info is updated.</summary>
        public JsonNode AddPattern(string id, string path, float width = 0, float height = 0, string label = null) =>
            Stack(Native.uki_add_pattern, JsonSerializer.Serialize(new Dictionary<string, object> { ["id"] = id, ["path"] = path, ["width"] = width, ["height"] = height, ["label"] = label ?? "" }));

        /// <summary>AddPattern from memory: fileName says SVG or PNG ("dots.svg", "tile.png").</summary>
        public JsonNode AddPattern(string id, string fileName, byte[] data, float width = 0, float height = 0, string label = null) =>
            Stack(Native.uki_add_pattern, JsonSerializer.Serialize(new Dictionary<string, object> { ["id"] = id, ["file"] = fileName, ["width"] = width, ["height"] = height, ["label"] = label ?? "",
                ["data"] = fileName.EndsWith(".png", StringComparison.OrdinalIgnoreCase) ? "data:image/png;base64," + Convert.ToBase64String(data) : Encoding.UTF8.GetString(data) }));

        JsonNode Stack(StackCall call, string arg)
        {
            var b = Encoding.UTF8.GetBytes(arg);
            var p = call(handle, b, (UIntPtr)b.Length, out var n);
            if (p == IntPtr.Zero) throw new Exception("UKi: cannot add: " + Native.LastError());
            var report = JsonNode.Parse(Encoding.UTF8.GetString(Native.Take(p, n)));
            var ip = Native.uki_info(handle, out var inLen);
            Info = JsonNode.Parse(Encoding.UTF8.GetString(Native.Take(ip, inLen)));
            return report;
        }

        /// <summary>The character as a Kisekae code (KKL's latest format). Custom items have no code form and
        /// are left out.</summary>
        public string ExportCode(Character character) => ExportCode(character.ToJson());

        public string ExportCode(string characterJson)
        {
            var b = Encoding.UTF8.GetBytes(characterJson);
            var p = Native.uki_export_code(handle, b, (UIntPtr)b.Length, out var n);
            if (p == IntPtr.Zero) throw new Exception("UKi: cannot write the code: " + Native.LastError());
            return Encoding.UTF8.GetString(Native.Take(p, n));
        }

        static byte[] Taken(IntPtr p, UIntPtr n, string what) =>
            p != IntPtr.Zero ? Native.Take(p, n) : throw new Exception("UKi: " + what + ": " + Native.LastError());

        /// <summary>The outfit of a character as JSON: clothes, accessories, ears, horns, tail, wings, held items and their patterns, in
        /// the character's shape with "kind": "outfit". README "Saving characters and outfits".</summary>
        public string Outfit(Character character) => Outfit(character.ToJson());

        public string Outfit(string characterJson)
        {
            var b = Encoding.UTF8.GetBytes(characterJson);
            var p = Native.uki_outfit(handle, b, (UIntPtr)b.Length, out var n);
            return Encoding.UTF8.GetString(Taken(p, n, "no outfit"));
        }

        /// <summary>The character in an outfit (or in another character's), as a new one. add false: its clothes come off
        /// first, it wears exactly the outfit; true: the outfit's items go on in place of the same items, the rest
        /// stays.</summary>
        public Character Wear(Character character, string outfitJson, bool add = false) => Character.FromJson(Wear(character.ToJson(), outfitJson, add));

        public string Wear(string characterJson, string outfitJson, bool add = false)
        {
            byte[] b = Encoding.UTF8.GetBytes(characterJson), o = Encoding.UTF8.GetBytes(outfitJson);
            var p = Native.uki_wear(handle, b, (UIntPtr)b.Length, o, (UIntPtr)o.Length, add ? 1 : 0, out var n);
            return Encoding.UTF8.GetString(Taken(p, n, "cannot put the outfit on"));
        }

        /// <summary>A character's or outfit's JSON as the bytes of a PNG file: its picture (an outfit on a gray mannequin)
        /// with the data inside. Open reads it back.</summary>
        public byte[] SavePng(string json, RenderOptions options = null) => Save(json, JsonSerializer.Serialize(options ?? new RenderOptions()));

        public byte[] SavePng(Character character, RenderOptions options = null) => SavePng(character.ToJson(), options);

        /// <summary>A character's or outfit's JSON as the bytes of a JSON file (add-on items by name, the packs it
        /// needs listed).</summary>
        public byte[] SaveJson(string json) => Save(json, "{\"format\":\"json\"}");

        public byte[] SaveJson(Character character) => SaveJson(character.ToJson());

        byte[] Save(string json, string options)
        {
            byte[] b = Encoding.UTF8.GetBytes(json), o = Encoding.UTF8.GetBytes(options);
            var p = Native.uki_save(handle, b, (UIntPtr)b.Length, o, (UIntPtr)o.Length, out var n);
            return Taken(p, n, "cannot save");
        }

        /// <summary>Your own PNG with a character or outfit put inside, for Open.</summary>
        public byte[] TagPng(byte[] png, string json)
        {
            var b = Encoding.UTF8.GetBytes(json);
            var p = Native.uki_tag_png(handle, png, (UIntPtr)png.Length, b, (UIntPtr)b.Length, out var n);
            return Taken(p, n, "cannot save");
        }

        /// <summary>A saved file's bytes (PNG or JSON). Throws for any other file, an ordinary picture too.</summary>
        public SavedFile Open(byte[] file)
        {
            var p = Native.uki_open(handle, file, (UIntPtr)file.Length, out var n);
            var v = JsonNode.Parse(Encoding.UTF8.GetString(Taken(p, n, "cannot open the file")));
            var r = new SavedFile { Kind = (string)v["kind"], Json = v["data"].ToJsonString() };
            foreach (var x in v["missing"]["packs"].AsArray()) r.MissingPacks.Add(((string)x["id"], (string)x["label"]));
            foreach (var x in v["missing"]["items"].AsArray()) r.MissingItems.Add((string)x);
            return r;
        }

        public void Dispose()
        {
            if (handle != IntPtr.Zero) { Native.uki_unload(handle); handle = IntPtr.Zero; }
        }
    }

    /// <summary>The graphics card path (desktop): the same pictures as Engine.RenderRgba, drawn on the card. Open
    /// with Gpu.TryOpen (null when there is no usable card: use the CPU calls). One thread at a time per Gpu.</summary>
    public sealed class Gpu : IDisposable
    {
        IntPtr handle;

        /// <summary>{"adapter": "name (backend)", "samples": 4}</summary>
        public JsonNode Info { get; }

        Gpu(IntPtr h)
        {
            handle = h;
            var p = Native.uki_gpu_info(h, out var n);
            Info = JsonNode.Parse(Encoding.UTF8.GetString(Native.Take(p, n)));
        }

        /// <summary>The best graphics card, or null when there is none.</summary>
        public static Gpu TryOpen()
        {
            Native.EnsureResolver();
            var h = Native.uki_gpu_new();
            return h == IntPtr.Zero ? null : new Gpu(h);
        }

        internal IntPtr Handle => handle;

        /// <summary>Engine.RenderRgba drawn on the card (same options, SeeThrough included).</summary>
        public (int Width, int Height, byte[] Rgba) RenderRgba(Engine engine, Character character, RenderOptions options) => RenderRgba(engine, character.ToJson(), options);

        public (int Width, int Height, byte[] Rgba) RenderRgba(Engine engine, string characterJson, RenderOptions options)
        {
            var js = Encoding.UTF8.GetBytes(characterJson);
            var op = Encoding.UTF8.GetBytes(JsonSerializer.Serialize(options ?? new RenderOptions()));
            var p = Native.uki_gpu_render_rgba(handle, engine.Handle, js, (UIntPtr)js.Length, op, (UIntPtr)op.Length, out var n);
            if (p == IntPtr.Zero) throw new Exception("UKi: GPU render failed: " + Native.LastError());
            return GpuLayers.Split(Native.Take(p, n));
        }

        /// <summary>Build a character's layers once, to redraw them with other item opacities (GpuLayers.Mix) without
        /// building her again. Options as RenderLayers (Layers: the tabs / families that get their own layer).</summary>
        public GpuLayers Layers(Engine engine, Character character, RenderOptions options) => Layers(engine, character.ToJson(), options);

        public GpuLayers Layers(Engine engine, string characterJson, RenderOptions options)
        {
            var js = Encoding.UTF8.GetBytes(characterJson);
            var op = Encoding.UTF8.GetBytes(JsonSerializer.Serialize(options ?? new RenderOptions()));
            var h = Native.uki_gpu_layers(engine.Handle, js, (UIntPtr)js.Length, op, (UIntPtr)op.Length);
            if (h == IntPtr.Zero) throw new Exception("UKi: layers failed: " + Native.LastError());
            return new GpuLayers(this, engine, h);
        }

        public void Dispose()
        {
            if (handle != IntPtr.Zero) { Native.uki_gpu_free(handle); handle = IntPtr.Zero; }
        }
    }

    /// <summary>A character's layers kept on the CPU side; Mix draws them on the card with item opacities.</summary>
    public sealed class GpuLayers : IDisposable
    {
        readonly Gpu gpu;
        readonly Engine engine;
        IntPtr handle;

        /// <summary>The items that own layers ("Tab" or "family:n"): the keys Mix takes.</summary>
        public string[] Owners { get; }

        internal GpuLayers(Gpu gpu, Engine engine, IntPtr h)
        {
            this.gpu = gpu;
            this.engine = engine;
            handle = h;
            var p = Native.uki_gpu_layers_owners(engine.Handle, h, out var n);
            Owners = JsonSerializer.Deserialize<string[]>(Encoding.UTF8.GetString(Native.Take(p, n)));
        }

        /// <summary>The picture with these item opacities (0 = off, between = see-through, missing = 1), drawn on the
        /// card: straight RGBA8 rows of the layers' whole frame.</summary>
        public (int Width, int Height, byte[] Rgba) Mix(IDictionary<string, float> opacity = null)
        {
            var a = Encoding.UTF8.GetBytes(JsonSerializer.Serialize(opacity ?? new Dictionary<string, float>()));
            var p = Native.uki_gpu_mix(gpu.Handle, engine.Handle, handle, a, (UIntPtr)a.Length, out var n);
            if (p == IntPtr.Zero) throw new Exception("UKi: GPU mix failed: " + Native.LastError());
            return Split(Native.Take(p, n));
        }

        internal static (int, int, byte[]) Split(byte[] b)
        {
            int w = BitConverter.ToInt32(b, 0), h = BitConverter.ToInt32(b, 4);
            var rgba = new byte[b.Length - 8];
            Buffer.BlockCopy(b, 8, rgba, 0, rgba.Length);
            return (w, h, rgba);
        }

        public void Dispose()
        {
            if (handle != IntPtr.Zero) { Native.uki_gpu_layers_free(handle); handle = IntPtr.Zero; }
        }
    }
}
