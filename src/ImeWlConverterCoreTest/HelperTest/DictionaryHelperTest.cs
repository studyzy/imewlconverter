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
using ImeWlConverter.CodeData;

namespace Studyzy.IMEWLConverter.Test.HelperTest;

public class DictionaryHelperTest
{
    private readonly ICodeTableLibrary codeTable = new CodeTableLibrary(new EmbeddedResourceProvider());

    [Theory]
    [InlineData('曾', "uljf")]
    [InlineData('〇', "llll")]
    public void TestGetCharCode(char c, string code)
    {
        var codes = codeTable.GetCode(c);
        Assert.Equal(code, codes.Wubi86);
    }
}
