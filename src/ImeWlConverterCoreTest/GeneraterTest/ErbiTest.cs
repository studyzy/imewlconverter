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
using ImeWlConverter.CodeData;
using ImeWlConverter.Core.CodeGeneration.Generators;

namespace Studyzy.IMEWLConverter.Test.GeneraterTest;

public class ErbiTest
{
    private readonly ICodeGenerator generator;

    public ErbiTest()
    {
        var resources = new EmbeddedResourceProvider();
        generator = new QingsongErbiCodeGenerator(
            new PinyinTable(new CodeTableLibrary(resources)),
            resources);
    }

    [Theory]
    [InlineData("中国人民", "zgrm")]
    [InlineData("中华人民共和国", "zhrg")]
    public void TestOneWord(string c, string code)
    {
        var result = generator.GenerateCode(c);
        // Erbi is one-word-one-code, all variants are in segment[0]
        Assert.True(result.Segments.Count > 0);
        Assert.Contains(code, result.Segments[0]);
    }

    [Fact(Skip = "Large dataset test, run manually")]
    [Trait("Category", "Explicit")]
    public void BatchTest()
    {
    }
}
