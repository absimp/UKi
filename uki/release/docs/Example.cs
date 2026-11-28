// UKi from C#: a few pictures of one girl. In a console project: add Uki.cs and this file, copy uki.dll next to the
// program, run: dotnet run -- ..\extractor\kkl.ukpack
using System.IO;

static class Example
{
    static void Main(string[] args)
    {
        using var engine = new Uki.Engine(File.ReadAllBytes(args.Length > 0 ? args[0] : "kkl.ukpack"));
        var girl = new Uki.Character();
        girl.Options["Hair"] = 3;
        girl.Worn["Jacket"] = false;
        girl.Colors["Hair"] = new[] { "E04080", "E04080", null };
        girl.Colors["Skin"] = new[] { "F6D2B8" };
        girl.Sliders["LeftShoulder"] = 60;
        girl.Sliders["LeftElbow"] = 60;
        File.WriteAllBytes("girl.png", engine.RenderPng(girl, new Uki.RenderOptions { Scale = 1f }));
        File.WriteAllBytes("portrait.png", engine.RenderPng(girl, new Uki.RenderOptions
        {
            Scale = 1.5f, Focus = new Uki.Focus { Node = "chara/head", Size = 170, Dy = -15 },
        }));
        System.Console.WriteLine("wrote girl.png, portrait.png");
    }
}
