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
using System.IO;
using Xunit;
using ImeWlConverter.Abstractions.Enums;
using ImeWlConverter.Formats.SougouScel;

namespace Studyzy.IMEWLConverter.Test;

public class SougouPinyinScelTest : BaseTest
{
    public SougouPinyinScelTest()
    {
        importer = new SougouScelImporter();
    }

    protected override string StringData => throw new NotImplementedException();

    [Theory(Skip = "Large file test, run manually")]
    [InlineData("诗词名句大全.scel")]
    [Trait("Category", "Explicit")]
    public void TestImportBigScel(string filePath)
    {
        var result = ImportFromFile(GetFullPath(filePath));
        var lib = result.Entries;
        Assert.True(lib.Count > 0);
        Assert.False(string.IsNullOrEmpty(lib[0].Word));

        Assert.Equal(342179, lib.Count);
        Assert.Equal(CodeType.Pinyin, lib[0].CodeType);
        Assert.False(lib[0].IsEnglish);
        Assert.Equal("a'cheng'yi'wen'you'bi'duan", lib[0].Code?.GetPrimaryCode("'"));
        Assert.Equal(0, lib[0].Rank);
        Assert.Equal("阿秤亦闻有笔端", lib[0].Word);
    }

    [Theory]
    [InlineData("唐诗300首【官方推荐】.scel")]
    public void TestImportSmallScel(string filePath)
    {
        var result = ImportFromFile(GetFullPath(filePath));
        var lib = result.Entries;
        Assert.True(lib.Count > 0);
        Assert.False(string.IsNullOrEmpty(lib[0].Word));

        Assert.Equal(3563, lib.Count);
        Assert.Equal(CodeType.Pinyin, lib[0].CodeType);
        Assert.False(lib[0].IsEnglish);
        Assert.Equal("ai'jiang'tou", lib[0].Code?.GetPrimaryCode("'"));
        Assert.Equal(0, lib[0].Rank);
        Assert.Equal("哀江头", lib[0].Word);
    }
}
