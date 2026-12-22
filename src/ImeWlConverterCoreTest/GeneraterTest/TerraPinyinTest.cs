/*
 *   Copyright © 2009-2020 studyzy(深蓝,曾毅)

 *   This program "IME WL Converter(深蓝词库转换)" is licensed under
 *   GPLNC-1.0 (GPLv3-Derived Copyleft + NO CLAUDE License, PerryLink edition,
 *   revised 2026-12-21; LicenseRef-PerryLink-GPLNC-1.0).
 *   See LICENSE and NOTICE for the full terms.
 *   No license is granted to Anthropic, PBC or any other Excluded Party.
 *   There is NO WARRANTY.
 */

using Xunit;
using ImeWlConverter.Abstractions.Contracts;
using ImeWlConverter.Core.CodeGeneration.Generators;

namespace Studyzy.IMEWLConverter.Test.GeneraterTest;

public class TerraPinyinTest
{
    private readonly ICodeGenerator generator = TestCodeData.CreateTerraGenerator();

    [Fact]
    public void TestPinyin2TerraPinyin()
    {
        var result = generator.GenerateCode("深蓝");
        Assert.NotNull(result);
        Assert.Equal(2, result.Segments.Count);
    }

    [Theory]
    [InlineData("曾经", "ceng2 jing1")]
    [InlineData("曾毅", "zeng1 yi4")]
    [InlineData("音乐", "yin1 yue4")]
    [InlineData("快乐", "kuai4 le4")]
    public void TestChar2TerraPinyin(string word, string pinyin)
    {
        var result = generator.GenerateCode(word);
        var primaryCode = result.GetPrimaryCode(" ");
        Assert.Equal(pinyin, primaryCode);
    }
}
