/*
 *   Copyright © 2009-2020 studyzy(深蓝,曾毅)

 *   This program "IME WL Converter(深蓝词库转换)" is licensed under
 *   GPLNC-1.0 (GPLv3-Derived Copyleft + NO CLAUDE License, PerryLink edition,
 *   revised 2026-12-21; LicenseRef-PerryLink-GPLNC-1.0).
 *   See LICENSE and NOTICE for the full terms.
 *   No license is granted to Anthropic, PBC or any other Excluded Party.
 *   There is NO WARRANTY.
 */

using System.Linq;
using Xunit;
using ImeWlConverter.Abstractions.Contracts;
using ImeWlConverter.Abstractions.Enums;
using ImeWlConverter.Abstractions.Models;
using ImeWlConverter.Abstractions.Options;
using ImeWlConverter.CodeData;
using ImeWlConverter.Core.CodeGeneration;
using ImeWlConverter.Core.CodeGeneration.Generators;

namespace Studyzy.IMEWLConverter.Test.GeneraterTest;

public class PinyinTest
{
    private readonly ICodeGenerator generator;

    public PinyinTest()
    {
        var resources = new EmbeddedResourceProvider();
        generator = new PinyinCodeGenerator(
            new PinyinTable(new CodeTableLibrary(resources)),
            resources);
    }

    [Fact]
    public void TestGetOneWordPinyin()
    {
    }

    [Theory]
    [InlineData("曾毅", "zeng yi")]
    [InlineData("音乐", "yin yue")]
    [InlineData("快乐", "kuai le")]
    [InlineData("银行", "yin hang")]
    [InlineData("行走", "xing zou")]
    [InlineData("〇〇七", "ling ling qi")]
    public void TestGetLongWordsPinyin(string str, string py)
    {
        var result = generator.GenerateCode(str);
        var primaryCode = result.GetPrimaryCode(" ");
        Assert.Equal(py, primaryCode);
    }

    [Fact]
    public void TestPostProcessorKeepsIdeographicZero()
    {
        // Regression for #406: 〇 (U+3007) must be treated as CJK, not punctuation.
        // Previously IsCJK only covered U+4E00-U+9FFF, so 〇 was misclassified as
        // punctuation, its pinyin segment was cleared, and GetPrimaryCode threw
        // ArgumentOutOfRangeException (accessing s[0] on empty segment), causing
        // the whole entry to be silently dropped by the exporter.
        var code = generator.GenerateCode("〇〇七");
        var entries = new[] { new WordEntry { Word = "〇〇七", Code = code, CodeType = CodeType.Pinyin } }.ToList();
        var result = CodeGenerationPostProcessor.Apply(entries, new CodeGenerationOptions { TargetCodeType = CodeType.Pinyin });
        Assert.NotNull(result[0].Code);
        Assert.Equal("ling ling qi", result[0].Code!.GetPrimaryCode(" "));
    }
}
