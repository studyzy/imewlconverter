/*
 *   Copyright © 2022 yfdyh000

 *   This program "IME WL Converter(深蓝词库转换)" is licensed under
 *   GPLNC-1.0 (GPLv3-Derived Copyleft + NO CLAUDE License, PerryLink edition,
 *   revised 2026-12-21; LicenseRef-PerryLink-GPLNC-1.0).
 *   See LICENSE and NOTICE for the full terms.
 *   No license is granted to Anthropic, PBC or any other Excluded Party.
 *   There is NO WARRANTY.
 */

using System;
using Xunit;
using ImeWlConverter.Abstractions.Enums;
using ImeWlConverter.Formats.QQPinyinQcel;

namespace Studyzy.IMEWLConverter.Test;

public class QQPinyinQcelTest : BaseTest
{
    public QQPinyinQcelTest()
    {
        importer = new QQPinyinQcelImporter();
    }

    protected override string StringData => throw new NotImplementedException();

    [Theory]
    [InlineData("星际战甲.qcel")]
    public void TestImportQcelWithAlphabet(string filePath)
    {
        var result = ImportFromFile(GetFullPath(filePath));
        var lib = result.Entries;
        Assert.True(lib.Count > 0);

        Assert.Equal(4675, lib.Count);
        Assert.Equal(CodeType.Pinyin, lib[0].CodeType);
        Assert.Equal("a'ka'ta", lib[2].Code?.GetPrimaryCode("'"));
        Assert.Equal(0, lib[0].Rank);
        Assert.Equal("阿卡塔", lib[2].Word);
    }
}
