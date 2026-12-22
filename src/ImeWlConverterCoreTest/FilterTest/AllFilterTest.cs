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
using ImeWlConverter.Abstractions.Models;
using ImeWlConverter.Core.Filters;

namespace Studyzy.IMEWLConverter.Test.FilterTest;

public class AllFilterTest
{
    [Theory]
    [InlineData("123.456", true)]
    [InlineData("abc!efg?", true)]
    [InlineData("1《深蓝词库转换》", false)]
    [InlineData("2大家，好", false)]
    [InlineData("3转换成功。", false)]
    public void ChinesePunctuationFilterTest(string word, bool isKeep)
    {
        var entry = new WordEntry { Word = word };
        var filter = new ChinesePunctuationFilter();
        Assert.Equal(isKeep, filter.ShouldKeep(entry));
    }

    [Theory]
    [InlineData("深蓝", true)]
    [InlineData("深 蓝", false)]
    [InlineData(" 深蓝", false)]
    [InlineData("深蓝 ", false)]
    public void SpaceFilterTest(string word, bool isKeep)
    {
        var entry = new WordEntry { Word = word };
        var filter = new SpaceFilter();
        Assert.Equal(isKeep, filter.ShouldKeep(entry));
    }
}
