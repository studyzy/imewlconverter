/*
 *   Copyright © 2009-2020 studyzy(深蓝,曾毅)

 *   This program "IME WL Converter(深蓝词库转换)" is licensed under
 *   GPLNC-1.0 (GPLv3-Derived Copyleft + NO CLAUDE License, PerryLink edition,
 *   revised 2026-12-21; LicenseRef-PerryLink-GPLNC-1.0).
 *   See LICENSE and NOTICE for the full terms.
 *   No license is granted to Anthropic, PBC or any other Excluded Party.
 *   There is NO WARRANTY.
 */

using System;
using Xunit;
using ImeWlConverter.Formats.BaiduBdict;

namespace Studyzy.IMEWLConverter.Test;

public class BaiduBdictTest : BaseTest
{
    public BaiduBdictTest()
    {
        importer = new BaiduBdictImporter();
    }

    protected override string StringData => throw new NotImplementedException();

    [Theory]
    [InlineData("movie.bdict", 60000)] // 新版头部（0x60 处有词条区结束偏移）
    [InlineData("travel.bdict", 300)] // 旧版头部（0x60 为 0，用 0x44 长度推算），旅游词库 302 条
    [InlineData("百度官网.bdict", 9)] // 百度官网下载，编程词汇 9 条
    public void TestImport(string file, int minCount)
    {
        var result = ImportFromFile(GetFullPath(file));
        Assert.NotNull(result.Entries);
        Assert.True(result.Entries.Count >= minCount, $"{file} 仅导入 {result.Entries.Count} 条（预期 >= {minCount}）");
    }
}
