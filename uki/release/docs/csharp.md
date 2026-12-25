# UKi for C# (Godot .NET, Unity, .NET 6+, .NET Framework 4.6.2+)

1. Add `Uki.cs` to your project (it uses only `System.Text.Json`; on .NET Framework add the `System.Text.Json`
   NuGet package. C# 7.3 is enough).
2. Put `runtimes/win-x64/uki.dll` next to your game, or set its full path before the first engine:
   `Uki.Native.LibraryPath = "C:/.../uki.dll";` (Godot: `ProjectSettings.GlobalizePath("res://uki.dll")`).
3. See `Example.cs`.

```csharp
var engine = new Uki.Engine(File.ReadAllBytes("kkl.ukpack"));
var girl = new Uki.Character();
girl.Options["Hair"] = 3;
girl.Colors["Hair"] = new[] { "E04080", null, null };
byte[] png = engine.RenderPng(girl, new Uki.RenderOptions {
    Scale = 1.45f,
    Canvas = new Uki.CanvasSpec { Width = 520, Height = 720, X = 260, Y = 712 },   // steady sprite
});
// Godot: var img = new Image(); img.LoadPngFromBuffer(png); texture = ImageTexture.CreateFromImage(img);
// Unity: var tex = new Texture2D(2, 2); tex.LoadImage(png);
```

Kisekae codes: `Uki.Character c = engine.ImportCode(code);` and `string code = engine.ExportCode(c);`.
Outfits and files (README, "Saving characters and outfits"): `string outfit = engine.Outfit(girl);`,
`other = engine.Wear(other, outfit, add: false);`, `byte[] png = engine.SavePng(girl);`, `engine.Open(png)`.
Per-piece opacity: `new Uki.RenderOptions { Alpha = new Dictionary<string, float> { { "chara/dou", 0.5f } } }`.
SVG (README, "SVG"): `string svg = engine.RenderSvg(girl, options);`, options as RenderPng.
Draw list (README, "Draw lists"): `string list = engine.DrawList(girl, options);` (JSON) and
`engine.PathMesh(shape, path)` for each path's triangles.
Layers (README, "Layers"): `Uki.LayerSet set = engine.RenderLayers(girl, options);` then each `set.Layers[i]` has
`Owner`, `Png`, `X`, `Y`, `Blend`, `Under`.

## Replacing KKL in a KisekaeImporter project

KisekaeImporter builds a code and asks a running KKL for the picture. With UKi the code goes to the engine instead
(no KKL needed, milliseconds per picture). In `ImageImporter.ImportCode`, in place of the remote `import` request:

```csharp
// once: _uki = new Uki.Engine(File.ReadAllBytes(packPath));
Uki.Character ch = _uki.ImportCode(code);           // the merged code, scene form is fine
var alpha = new Dictionary<string, float>();         // was: alpha_direct requests per part path
foreach (var kv in extraData)
    if (float.TryParse(kv.Value, out float v))
        foreach (string part in kv.Key.Split('/')) alpha[UkiPath(part)] = v / 100f;
byte[] png = _uki.RenderPng(ch, new Uki.RenderOptions {
    Scale = 1f,
    Canvas = new Uki.CanvasSpec { Width = 1400, Height = 1400, X = 700, Y = 1300 },  // tune once to your crops
    Alpha = alpha.Count > 0 ? alpha : null,
});
using (var ms = new MemoryStream(png)) return new Bitmap(ms);

// KisekaeImporter's part paths ("head.mouth", "ashi0.thigh.thigh") as UKi paths, the way KKL reads them
static string UkiPath(string part)
{
    var s = new List<string>(part.Split('.'));
    if (s.Count >= 2 && (s[0] == "ashi0" || s[0] == "ashi1") && s[1] != "actual"
        && Array.IndexOf(new[] { "thigh", "leg", "leg_huku", "shiri", "foot" }, s[1]) >= 0 && !(s.Count >= 3 && s[2] == "actual"))
        s.Insert(2, "actual");
    return "chara/" + string.Join("/", s);
}
```

Every part KisekaeImporter offers maps this way (checked in UKi). Only the latest code format is read, so characters
saved in old Kisekae versions should be opened and copied once in current KKL.

Graphics card (README "Draw lists"): `using var gpu = Uki.Gpu.TryOpen();` (null without a card), then
`gpu.RenderRgba(engine, character, options)`, or `using var l = gpu.Layers(engine, character, options);` and
`l.Mix(new Dictionary<string, float> { ["Jacket"] = 0.3f })` for fast opacity changes.

`engine.Info` (a `JsonNode`) lists tabs, sliders and accessory families. `RenderPng` also takes the character as a
JSON string. Rendering is thread-safe: render animation frames on a `Task.Run` and make textures on the main thread.
