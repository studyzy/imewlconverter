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
using System.IO;
using System.Text;
using Xunit;
using ImeWlConverter.Formats.GooglePinyin;

namespace Studyzy.IMEWLConverter.Test;

public class GooglePinyinTest : BaseTest
{
    public GooglePinyinTest()
    {
        Encoding.RegisterProvider(CodePagesEncodingProvider.Instance);
        exporter = new GooglePinyinExporter();
        importer = new GooglePinyinImporter();
    }

    protected override string StringData => Resource4Test.GooglePinyin;

    [Fact]
    public void TestExport()
    {
        using var ms = new MemoryStream();
        var result = ExportToStream(WlListData, ms);
        Assert.Equal(2, result.EntryCount);
    }

    [Fact]
    public void TestImport()
    {
        var bytes = Encoding.GetEncoding("GBK").GetBytes(StringData);
        using var ms = new MemoryStream(bytes);
        var result = importer!.ImportAsync(ms).GetAwaiter().GetResult();
        Assert.NotNull(result.Entries);
        Assert.Equal(10, result.Entries.Count);
    }
}
