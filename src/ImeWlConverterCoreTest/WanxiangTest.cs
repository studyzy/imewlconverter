#nullable enable
using System.IO;
using System.Linq;
using System.Text;
using System.Threading.Tasks;
using ImeWlConverter.Abstractions.Contracts;
using ImeWlConverter.Abstractions.Enums;
using ImeWlConverter.Abstractions.Models;
using ImeWlConverter.Abstractions.Options;
using ImeWlConverter.Application.Mapping;
using ImeWlConverter.CodeData;
using ImeWlConverter.Core.CodeGeneration;
using ImeWlConverter.Core.Pipeline;
using ImeWlConverter.Formats.Wanxiang;
using Studyzy.IMEWLConverter.Test.GeneraterTest;
using Xunit;

namespace Studyzy.IMEWLConverter.Test;

/// <summary>万象拼音词库（Rime 词典格式、带声调拼音）导入导出测试。</summary>
public class WanxiangTest
{
    private const string Sample =
        "# Rime dictionary\n" +
        "# encoding: utf-8\n" +
        "\n" +
        "---\n" +
        "name: wanxiang\n" +
        "version: \"LTS\"\n" +
        "sort: by_weight\n" +
        "import_tables:\n" +
        "  - dicts/zi\n" +
        "...\n" +
        "曾经\tcéng jīng\t123\n" +
        "女\tnǚ\t100\n" +
        "行李\txíng li\t50\n";

    [Fact]
    public async Task Importer_ReadsDictionaryWithTones()
    {
        using var stream = new MemoryStream(Encoding.UTF8.GetBytes(Sample));
        var result = await new WanxiangImporter().ImportAsync(stream);

        Assert.Equal(0, result.ErrorCount);
        Assert.Equal(3, result.Entries.Count);
        Assert.Equal("曾经", result.Entries[0].Word);
        Assert.Equal("céng jīng", result.Entries[0].Code!.GetPrimaryCode(" "));
        Assert.Equal(123, result.Entries[0].Rank);
        Assert.Equal(CodeType.WanxiangPinyin, result.Entries[0].CodeType);
        Assert.Equal("nǚ", result.Entries[1].Code!.GetPrimaryCode(" "));
        Assert.Equal("xíng li", result.Entries[2].Code!.GetPrimaryCode(" "));
    }

    [Fact]
    public async Task Exporter_WritesRimeHeaderAndEntries()
    {
        var entries = new[]
        {
            new WordEntry
            {
                Word = "女",
                Rank = 100,
                CodeType = CodeType.WanxiangPinyin,
                Code = WordCode.FromSingle(new[] { "nǚ" })
            },
            new WordEntry
            {
                Word = "曾经",
                Rank = 123,
                CodeType = CodeType.WanxiangPinyin,
                Code = WordCode.FromSingle(new[] { "céng", "jīng" })
            }
        };
        using var stream = new MemoryStream();
        var result = await new WanxiangExporter().ExportAsync(entries, stream);

        Assert.Equal(2, result.EntryCount);
        var text = Encoding.UTF8.GetString(stream.ToArray());
        Assert.StartsWith("# Rime dictionary\n# encoding: utf-8\n\n---\nname: wanxiang\n", text);
        Assert.Contains("\n曾经\tcéng jīng\t123\n", text);
        Assert.Contains("\n女\tnǚ\t100\n", text);
    }

    [Fact]
    public async Task ExportThenImport_PreservesWordsAndTones()
    {
        using var source = new MemoryStream(Encoding.UTF8.GetBytes(Sample));
        var imported = await new WanxiangImporter().ImportAsync(source);

        using var output = new MemoryStream();
        await new WanxiangExporter().ExportAsync(imported.Entries, output);
        output.Position = 0;
        var reimported = await new WanxiangImporter().ImportAsync(output);

        Assert.Equal(
            imported.Entries.Select(e => (e.Word, e.Code!.GetPrimaryCode(" "))),
            reimported.Entries.Select(e => (e.Word, e.Code!.GetPrimaryCode(" "))));
    }

    [Theory]
    [InlineData("曾经", "céng jīng")]
    [InlineData("音乐", "yīn yuè")]
    [InlineData("快乐", "kuài lè")]
    [InlineData("女", "nǚ")]
    [InlineData("略", "lüè")]
    [InlineData("行李", "xíng lǐ")]
    public void Generator_ProducesToneMarkedPinyin(string word, string expected)
    {
        var generator = TestCodeData.CreateWanxiangGenerator();
        var code = generator.GenerateCode(word);
        Assert.Equal(expected, code.GetPrimaryCode(" "));
    }

    [Fact]
    public void OutputFormatInfersWanxiangCodeType()
    {
        Assert.Equal(CodeType.WanxiangPinyin, CodeTypeMapper.InferFromOutputFormat("wanxiang", null));
    }

    [Theory]
    [InlineData("zhong1", "zhōng")]
    [InlineData("lv4", "lǜ")]
    [InlineData("lue4", "lüè")]
    [InlineData("liu2", "liú")]
    [InlineData("gui4", "guì")]
    [InlineData("m2", "ḿ")]
    [InlineData("ng4", "ǹg")]
    public void ToneFormatter_PlacesToneMarksCorrectly(string input, string expected)
    {
        Assert.Equal(expected, PinyinToneFormatter.ToToneMarked(input));
    }

    [Fact]
    public async Task Pipeline_GeneratesTonesForUnaccentedInput()
    {
        var service = new EntryTransformationService(
            codeGenerationService: new CodeGenerationService(new[] { TestCodeData.CreateWanxiangGenerator() }));
        var entries = new[]
        {
            new WordEntry
            {
                Word = "曾经",
                Code = null,
                CodeType = CodeType.NoCode
            }
        };
        var options = new ConversionOptions
        {
            CodeGeneration = new CodeGenerationOptions
            {
                TargetCodeType = CodeType.WanxiangPinyin
            }
        };

        var result = await service.ApplyAsync(entries, options, null, null, default);

        var entry = Assert.Single(result);
        Assert.Equal("céng jīng", entry.Code!.GetPrimaryCode(" "));
    }
}
