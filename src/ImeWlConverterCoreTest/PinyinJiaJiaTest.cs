/*
 *   Copyright © 2009-2020 studyzy(深蓝,曾毅)

 *   This program "IME WL Converter(深蓝词库转换)" is licensed under
 *   GPLNC-1.0 (GPLv3-Derived Copyleft + NO CLAUDE License, PerryLink edition,
 *   revised 2026-12-21; LicenseRef-PerryLink-GPLNC-1.0).
 *   See LICENSE and NOTICE for the full terms.
 *   No license is granted to Anthropic, PBC or any other Excluded Party.
 *   There is NO WARRANTY.
 */

using System.IO;
using System.Text;
using Xunit;
using ImeWlConverter.Formats.PinyinJiaJia;

namespace Studyzy.IMEWLConverter.Test;

public class PinyinJiaJiaTest : BaseTest
{
    public PinyinJiaJiaTest()
    {
        importer = new PinyinJiaJiaImporter();
        exporter = new PinyinJiaJiaExporter();
    }

    protected override string StringData => Resource4Test.PinyinJiajia;

    [Fact]
    public void ImportWithPinyinFull()
    {
        var text = "深shen蓝lan居ju";
        var bytes = Encoding.Unicode.GetBytes(text);
        using var ms = new MemoryStream(bytes);
        var result = importer!.ImportAsync(ms).GetAwaiter().GetResult();
        Assert.Single(result.Entries);
        Assert.Equal("深蓝居", result.Entries[0].Word);
    }

    [Fact]
    public void ImportFromResource()
    {
        var bytes = Encoding.Unicode.GetBytes(StringData);
        using var ms = new MemoryStream(bytes);
        var result = importer!.ImportAsync(ms).GetAwaiter().GetResult();
        Assert.True(result.Entries.Count >= 8);
    }
}
