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
        [JsonPropertyName("options")] public Dictionary<string, int> Options { get; set; } = new Dictionary<string, int>();
        [JsonPropertyName("worn")] public Dictionary<string, bool> Worn { get; set; } = new Dictionary<string, bool>();
        [JsonPropertyName("settings")] public Dictionary<string, Dictionary<string, int>> Settings { get; set; } = new Dictionary<string, Dictionary<string, int>>();
        /// <summary>Per tab up to 3 colour slots as "RRGGBB", or "RRGGBBAA" for a see-through colour (null = the
        /// item's own colour).</summary>
        [JsonPropertyName("colors")] public Dictionary<string, string[]> Colors { get; set; } = new Dictionary<string, string[]>();
        [JsonPropertyName("sliders")] public Dictionary<string, int> Sliders { get; set; } = new Dictionary<string, int>();
        [JsonPropertyName("copies"), JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
        public List<JsonObject> Copies { get; set; }
        /// <summary>Opacity per rig piece by path, 0..1 (like KKL's per-part alpha).</summary>
        [JsonPropertyName("alphas"), JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
        public Dictionary<string, float> Alphas { get; set; }

        public string ToJson() => JsonSerializer.Serialize(this);
        public static Character FromJson(string json) => JsonSerializer.Deserialize<Character>(json);
        public Character Clone() => FromJson(ToJson());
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
        [DllImport("uki")] internal static extern void uki_unload(IntPtr engine);
        [DllImport("uki")] internal static extern IntPtr uki_info(IntPtr engine, out UIntPtr outLen);
        [DllImport("uki")] internal static extern IntPtr uki_render_png(IntPtr engine, byte[] json, UIntPtr jsonLen, float scale, out UIntPtr outLen);
        [DllImport("uki")] internal static extern IntPtr uki_render_png_with(IntPtr engine, byte[] json, UIntPtr jsonLen, byte[] options, UIntPtr optionsLen, out UIntPtr outLen);
        [DllImport("uki")] internal static extern IntPtr uki_render_rgba(IntPtr engine, byte[] json, UIntPtr jsonLen, byte[] options, UIntPtr optionsLen, out UIntPtr outLen);
        [DllImport("uki")] internal static extern IntPtr uki_render_svg(IntPtr engine, byte[] json, UIntPtr jsonLen, byte[] options, UIntPtr optionsLen, out UIntPtr outLen);
        [DllImport("uki")] internal static extern IntPtr uki_render_layers(IntPtr engine, byte[] json, UIntPtr jsonLen, byte[] options, UIntPtr optionsLen, out UIntPtr outLen);
        [DllImport("uki")] internal static extern IntPtr uki_import_code(IntPtr engine, byte[] code, UIntPtr codeLen, out UIntPtr outLen);
        [DllImport("uki")] internal static extern IntPtr uki_export_code(IntPtr engine, byte[] json, UIntPtr jsonLen, out UIntPtr outLen);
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

    public sealed class Engine : IDisposable
    {
        IntPtr handle;

        /// <summary>What the pack offers: tabs, sliders, accessory families, default copies.</summary>
        public JsonNode Info { get; }

        public Engine(byte[] pack)
        {
            Native.EnsureResolver();
            handle = Native.uki_load(pack, (UIntPtr)pack.Length);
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

        public void Dispose()
        {
            if (handle != IntPtr.Zero) { Native.uki_unload(handle); handle = IntPtr.Zero; }
        }
    }
}
