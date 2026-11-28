// Mall Day game rules over UKi: the C# twin of mall-renpy/game/mall_logic.py and mall-twine/src/mall_logic.js.
// The girl is a plain UKi character JSON object; pictures are render requests (character JSON + options).
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json.Nodes;

public class MallLogic
{
    public readonly JsonNode Info, Data;
    public readonly Dictionary<string, JsonNode> Places = new(), Tabs = new(), Sliders = new(), Families = new();

    public MallLogic(JsonNode info, JsonNode data)
    {
        Info = info;
        Data = data;
        foreach (var p in data["places"].AsArray()) Places[(string)p["id"]] = p;
        foreach (var t in info["tabs"].AsArray()) Tabs[(string)t["name"]] = t;
        foreach (var s in info["sliders"].AsArray()) Sliders[(string)s["name"]] = s;
        foreach (var a in info["accessories"].AsArray()) Families[(string)a["name"]] = a;
    }

    public static JsonNode Clone(JsonNode n) => n == null ? null : JsonNode.Parse(n.ToJsonString());
    static bool Has(JsonNode o, string k) => o is JsonObject j && j.ContainsKey(k);
    static IEnumerable<string> Strings(JsonNode n) => n == null ? Enumerable.Empty<string>() : n.AsArray().Select(x => (string)x);
    static int Int(JsonNode n) => (int)Math.Round(Num(n));
    // numbers parsed from JSON read as double; numbers the game stored itself are ints
    static double Num(JsonNode n)
    {
        var v = n.AsValue();
        if (v.TryGetValue<double>(out var d)) return d;
        if (v.TryGetValue<int>(out var i)) return i;
        if (v.TryGetValue<long>(out var l)) return l;
        if (v.TryGetValue<float>(out var f)) return f;
        return double.Parse(n.ToJsonString(), System.Globalization.CultureInfo.InvariantCulture);
    }

    // ---- the girl ----
    public JsonObject NewGirl() => new JsonObject
    {
        ["options"] = new JsonObject(), ["worn"] = new JsonObject(), ["settings"] = new JsonObject(),
        ["colors"] = new JsonObject(), ["sliders"] = new JsonObject(), ["copies"] = Clone(Info["default_copies"]),
    };

    public List<string> Palette(JsonNode rack)
    {
        var p = rack["palette"];
        if (p == null) return new List<string>();
        if (p is JsonValue v && v.TryGetValue<string>(out var name)) return Strings(Data["palettes"][name]).ToList();
        return Strings(p).ToList();
    }

    /// <summary>Colour slots that get a swatch row (null = a dye's own slots).</summary>
    public List<int?> ColorRows(JsonNode rack)
    {
        if (Palette(rack).Count == 0) return new List<int?>();
        if (rack["dye"] != null) return new List<int?> { null };
        if (rack["family"] != null) return new List<int?> { 0 };
        int n = Math.Max(1, Int(Tabs[(string)rack["tabs"][0]]["slots"]));
        return Enumerable.Range(0, n).Select(i => (int?)i).ToList();
    }

    public int Count(JsonNode rack)
    {
        if (rack["presets"] != null) return rack["presets"].AsArray().Count;
        if (rack["family"] != null) return Int(Families[(string)rack["family"]]["count"]) + 1; // 0 = none
        return Int(Tabs[(string)rack["tabs"][0]]["count"]);
    }

    int TabOption(JsonNode girl, string t) => Has(girl["options"], t) ? Int(girl["options"][t]) : Int(Tabs[t]["default"]);
    int SliderValue(JsonNode girl, string s) => Has(girl["sliders"], s) ? Int(girl["sliders"][s]) : Int(Sliders[s]["default"]);

    public int Current(JsonNode girl, JsonNode rack)
    {
        if (rack["presets"] != null)
        {
            var ps = rack["presets"].AsArray();
            for (int i = 0; i < ps.Count; i++)
                if ((ps[i]["sliders"]?.AsObject() ?? new JsonObject()).All(kv => SliderValue(girl, kv.Key) == Int(kv.Value))) return i;
            return -1;
        }
        if (rack["family"] != null)
        {
            var c = girl["copies"].AsArray().FirstOrDefault(c => (string)c["family"] == (string)rack["family"]);
            return c == null ? 0 : Int(c["option"]) + 1;
        }
        return TabOption(girl, (string)rack["tabs"][0]);
    }

    public bool Worn(JsonNode girl, JsonNode rack)
    {
        if (rack["presets"] != null) return true;
        if (rack["family"] != null) return Current(girl, rack) > 0;
        var t = (string)rack["tabs"][0];
        if (Has(girl["worn"], t)) return (bool)girl["worn"][t];
        if (Has(girl["options"], t)) return Int(girl["options"][t]) != Int(Tabs[t]["default"]);
        return (bool)Tabs[t]["worn"];
    }

    public void Apply(JsonNode girl, JsonNode rack, int i)
    {
        if (rack["presets"] != null)
        {
            var p = rack["presets"][i];
            foreach (var kv in p["sliders"]?.AsObject() ?? new JsonObject()) girl["sliders"][kv.Key] = Int(kv.Value);
            foreach (var kv in p["options"]?.AsObject() ?? new JsonObject()) girl["options"][kv.Key] = Int(kv.Value);
            return;
        }
        if (rack["family"] != null)
        {
            var fam = (string)rack["family"];
            var copies = girl["copies"].AsArray();
            var old = copies.Where(c => (string)c["family"] == fam).Select(Clone).ToList();
            var keep = copies.Where(c => (string)c["family"] != fam).Select(Clone).ToList();
            var arr = new JsonArray();
            foreach (var c in keep) arr.Add(c);
            if (i > 0)
            {
                JsonNode c = old.FirstOrDefault();
                if (c == null)
                {
                    var seed = Info["default_copies"].AsArray().FirstOrDefault(d => (string)d["family"] == fam);
                    var f = Families[fam];
                    c = seed != null ? Clone(seed) : new JsonObject { ["family"] = fam, ["attach"] = Int(f["default_attach"]), ["depth"] = Int(f["default_depth"]), ["sides"] = 0, ["sliders"] = new JsonObject(), ["colors"] = new JsonArray(null, null, null) };
                }
                c["option"] = i - 1;
                arr.Add(c);
            }
            girl["copies"] = arr;
            return;
        }
        foreach (var t in Strings(rack["tabs"]).Concat(Strings(rack["with"]))) girl["worn"][t] = true;
        foreach (var kv in rack["set"]?.AsObject() ?? new JsonObject()) { girl["options"][kv.Key] = Int(kv.Value); girl["worn"][kv.Key] = true; }
        foreach (var t in Strings(rack["tabs"])) girl["options"][t] = i;
    }

    public void Toggle(JsonNode girl, JsonNode rack)
    {
        if (rack["family"] != null) { Apply(girl, rack, Worn(girl, rack) ? 0 : 1); return; }
        bool w = !Worn(girl, rack);
        foreach (var t in Strings(rack["tabs"])) girl["worn"][t] = w;
    }

    public List<string> SlotColors(JsonNode girl, JsonNode rack, int? slot)
    {
        int k = slot ?? (rack["slots"] != null ? Int(rack["slots"][0]) : 0);
        var fams = Strings(rack["families"]).ToList();
        if (rack["family"] != null) fams.Add((string)rack["family"]);
        var out_ = Strings(rack["tabs"]).Select(t => Has(girl["colors"], t) ? (string)girl["colors"][t][k] : null).ToList();
        foreach (var c in girl["copies"].AsArray())
            if (fams.Contains((string)c["family"])) out_.Add(c["colors"] != null ? (string)c["colors"][k] : null);
        return out_;
    }

    /// <summary>Opacity (0..255) of a rack's colour slot: the AA of an RRGGBBAA colour, 255 when solid or unset.</summary>
    public int AlphaOf(JsonNode girl, JsonNode rack, int? slot)
    {
        var h = SlotColors(girl, rack, slot).FirstOrDefault(x => x != null);
        return h != null && h.Length == 8 ? Convert.ToInt32(h.Substring(6), 16) : 255;
    }

    /// <summary>Make a colour slot see-through, keeping its colour (the rack's first swatch when none is picked).</summary>
    public void SetAlpha(JsonNode girl, JsonNode rack, int? slot, int a)
    {
        var b = SlotColors(girl, rack, slot).FirstOrDefault(x => x != null) ?? Palette(rack).FirstOrDefault();
        if (b != null) Paint(girl, rack, b.Substring(0, 6), slot, a);
    }

    /// <summary>The items (tabs and "family:n" copies) wearing a see-through colour.</summary>
    public static HashSet<string> SeeThrough(JsonNode girl)
    {
        static bool Clear(JsonNode cs) => cs != null && cs.AsArray().Any(x => x != null && ((string)x).Length == 8 && !((string)x).EndsWith("FF", StringComparison.OrdinalIgnoreCase));
        var s = new HashSet<string>();
        foreach (var kv in girl["colors"].AsObject()) if (Clear(kv.Value)) s.Add(kv.Key);
        var n = new Dictionary<string, int>();
        foreach (var c in girl["copies"].AsArray())
        {
            var f = (string)c["family"];
            n[f] = n.TryGetValue(f, out var i) ? i + 1 : 0;
            if (Clear(c["colors"])) s.Add(f + ":" + n[f]);
        }
        return s;
    }

    public void Paint(JsonNode girl, JsonNode rack, string hex, int? slot, int? alpha = null)
    {
        int a = alpha ?? AlphaOf(girl, rack, slot);
        hex = hex.Substring(0, 6) + (a < 255 ? a.ToString("X2") : "");
        var slots = slot == null ? (rack["slots"] != null ? rack["slots"].AsArray().Select(Int).ToList() : new List<int> { 0 }) : new List<int> { slot.Value };
        foreach (var t in Strings(rack["tabs"]))
        {
            var c = Has(girl["colors"], t) ? Clone(girl["colors"][t]).AsArray() : new JsonArray(null, null, null);
            var ks = slot == null && rack["tab_slots"]?[t] != null ? rack["tab_slots"][t].AsArray().Select(Int).ToList() : slots;
            foreach (var k in ks) c[k] = hex;
            girl["colors"][t] = c;
            bool wearOpt = rack["wear_option"] != null;
            if (wearOpt && !(Has(girl["worn"], t) && (bool)girl["worn"][t])) girl["options"][t] = Int(rack["wear_option"]);
            if (rack["dye"] == null || wearOpt) girl["worn"][t] = true;
        }
        var fams = Strings(rack["families"]).ToList();
        if (rack["family"] != null) fams.Add((string)rack["family"]);
        foreach (var c in girl["copies"].AsArray())
        {
            if (!fams.Contains((string)c["family"])) continue;
            var cols = c["colors"] != null ? Clone(c["colors"]).AsArray() : new JsonArray(null, null, null);
            foreach (var k in slots) cols[k] = hex;
            c["colors"] = cols;
        }
    }

    public void TakePill(JsonNode girl, JsonNode pill)
    {
        if (pill["tab"] != null)
        {
            var t = (string)pill["tab"];
            girl["options"][t] = Math.Clamp(TabOption(girl, t) + Int(pill["step"]), 0, Int(Tabs[t]["count"]) - 1);
            return;
        }
        var s = (string)pill["slider"];
        girl["sliders"][s] = Math.Clamp(SliderValue(girl, s) + Int(pill["step"]), 0, Int(Sliders[s]["range"]));
    }

    // ---- animation: the game samples keys over time; UKi draws single frames ----
    public JsonNode PoseAt(JsonNode girl, JsonNode move, double t, JsonNode blink)
    {
        var g = Clone(girl);
        if (move != null)
        {
            var keys = move["keys"].AsArray();
            double t0 = t % Num(move["length"]);
            for (int i = 0; i + 1 < keys.Count; i++)
            {
                double ta = Num(keys[i][0]), tb = Num(keys[i + 1][0]);
                if (ta <= t0 && t0 <= tb)
                {
                    double f = tb == ta ? 0 : (t0 - ta) / (tb - ta);
                    var a = keys[i][1].AsObject();
                    var b = keys[i + 1][1];
                    foreach (var kv in a)
                    {
                        double va = Num(kv.Value), vb = b[kv.Key] != null ? Num(b[kv.Key]) : va;
                        g["sliders"][kv.Key] = (int)Math.Round(va + (vb - va) * f);
                    }
                    break;
                }
            }
        }
        if (blink != null)
        {
            double len = Num(blink["length"]), ph = (t % Num(blink["every"])) - (Num(blink["every"]) - len); // blink at the end of the cycle
            if (ph >= 0)
            {
                double f = 1 - Math.Abs(ph / len * 2 - 1);
                int v = (int)Math.Round(Num(blink["open"]) + (Num(blink["closed"]) - Num(blink["open"])) * f);
                foreach (var s in Strings(blink["slider"])) g["sliders"][s] = v;
            }
        }
        return g;
    }

    public double LoopLength(JsonNode move, JsonNode blink)
    {
        double m = move != null ? Num(move["length"]) : 0;
        if (blink == null) return m > 0 ? m : 1;
        if (m == 0) return Num(blink["every"]);
        int n = 1;
        while (n * m < Num(blink["every"]) - 1e-6) n++;
        return n * m;
    }

    // ---- pictures (render requests) ----
    List<string> Hidden(JsonNode place, bool undressed) =>
        place?["undress"] != null && undressed ? Strings(place["undress"]["tabs"]).ToList() : new List<string>();

    /// <summary>The sprite is drawn this many times the scenario's size: the 3D view stretches it to the window
    /// (often far bigger than 720 pixels high), so a 1:1 picture looks blurry. Its on-screen size stays the same.</summary>
    public float SpriteDetail = 2f;

    public (string, Uki.RenderOptions) SpriteSpec(JsonNode girl, JsonNode place, bool undressed)
    {
        var sp = Data["sprite"];
        var c = sp["canvas"];
        float k = SpriteDetail;
        return (girl.ToJsonString(), new Uki.RenderOptions
        {
            Scale = (float)Num(sp["scale"]) * k, Hide = Hidden(place, undressed),
            Canvas = new Uki.CanvasSpec { Width = (int)(Int(c["width"]) * k), Height = (int)(Int(c["height"]) * k), X = (float)Num(c["x"]) * k, Y = (float)Num(c["y"]) * k },
        });
    }

    public JsonNode Mannequin(JsonNode girl, IEnumerable<string> withTabs)
    {
        var m = Data["mannequin"];
        var g = new JsonObject
        {
            ["options"] = Clone(m["options"]), ["worn"] = new JsonObject(), ["settings"] = new JsonObject(),
            ["colors"] = Clone(m["colors"]), ["sliders"] = new JsonObject(), ["copies"] = new JsonArray(),
        };
        var wear = Strings(m["wear"]).ToHashSet();
        foreach (var t in Info["tabs"].AsArray())
            if ((bool)t["switch"]) g["worn"][(string)t["name"]] = wear.Contains((string)t["name"]);
        foreach (var t in withTabs)
        {
            g["worn"][t] = true;
            if (girl != null && Has(girl["options"], t)) g["options"][t] = Int(girl["options"][t]);
            if (girl != null && Has(girl["colors"], t)) g["colors"][t] = Clone(girl["colors"][t]);
        }
        return g;
    }

    public (string, Uki.RenderOptions) PhotoSpec(JsonNode girl, JsonNode place, JsonNode rack, int i, int size, bool undressed)
    {
        var view = Data["views"][(string)rack["view"] ?? "full"];
        var focus = new Uki.Focus { Node = (string)view["node"], Size = (float)Num(view["size"]), Dx = view["dx"] != null ? (float)Num(view["dx"]) : 0, Dy = view["dy"] != null ? (float)Num(view["dy"]) : 0 };
        float scale = size / focus.Size;
        if ((string)place["photos"] == "girl")
        {
            var g = Clone(girl);
            Apply(g, rack, i);
            return (g.ToJsonString(), new Uki.RenderOptions { Scale = scale, Padding = 0, Focus = focus, Hide = Hidden(place, undressed || rack["undressed"] != null) });
        }
        var mq = Mannequin(girl, Strings(rack["with"]));
        foreach (var kv in rack["mannequin_colors"]?.AsObject() ?? new JsonObject()) mq["colors"][kv.Key] = Clone(kv.Value);
        Apply(mq, rack, i);
        var m = Data["mannequin"];
        var keep = Strings(rack["keep_nodes"]).ToHashSet();
        var nodes = Strings(m["hide_nodes"]).Concat(Strings(m["hair_nodes"]).Where(n => !keep.Contains(n))).ToList();
        return (mq.ToJsonString(), new Uki.RenderOptions { Scale = scale, Padding = 0, Focus = focus, HideNodes = nodes });
    }
}
