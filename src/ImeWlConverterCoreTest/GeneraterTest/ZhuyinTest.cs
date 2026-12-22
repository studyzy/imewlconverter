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
using ImeWlConverter.CodeData;
using ImeWlConverter.Core.CodeGeneration.Generators;

namespace Studyzy.IMEWLConverter.Test.GeneraterTest;

public class ZhuyinTest
{
    private readonly ICodeGenerator generator;

    public ZhuyinTest()
    {
        var resources = new EmbeddedResourceProvider();
        generator = new ZhuyinCodeGenerator(
            new TerraPinyinCodeGenerator(
                new PinyinCodeGenerator(
                    new PinyinTable(new CodeTableLibrary(resources)),
                    resources),
                new PinyinTable(new CodeTableLibrary(resources))),
            new ZhuyinTable(resources));
    }

    [Fact]
    public void TestGetOneWordPinyin()
    {
    }

    [Theory]
    [InlineData("曾毅", "ㄗㄥ,ㄧˋ")]
    [InlineData("北京吃饭", "ㄅㄟˇ,ㄐㄧㄥ,ㄔ,ㄈㄢˋ")]
    [InlineData("煤矿", "ㄇㄟˊ,ㄎㄨㄤˋ")]
    [InlineData("故乡", "ㄍㄨˋ,ㄒㄧㄤ")]
    public void TestGetLongWordsPinyin(string str, string py)
    {
        var result = generator.GenerateCode(str);
        var primaryCode = result.GetPrimaryCode(",");
        Assert.Equal(py, primaryCode);
    }
}
