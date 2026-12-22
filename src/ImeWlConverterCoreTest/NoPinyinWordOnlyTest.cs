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
using ImeWlConverter.Formats.NoPinyinWordOnly;

namespace Studyzy.IMEWLConverter.Test;

public class NoPinyinWordOnlyTest : BaseTest
{
    public NoPinyinWordOnlyTest()
    {
        importer = new NoPinyinWordOnlyImporter();
        exporter = new NoPinyinWordOnlyExporter();
    }

    protected override string StringData => Resource4Test.NoPinyinWordOnly;

    [Fact]
    public void TestExport()
    {
        using var ms = new MemoryStream();
        var result = ExportToStream(WlListData, ms);
        Assert.Equal(2, result.EntryCount);

        ms.Position = 0;
        var text = new StreamReader(ms, Encoding.UTF8).ReadToEnd();
        Assert.Contains("深蓝测试", text);
        Assert.Contains("词库转换", text);
    }

    [Fact]
    public void TestImport()
    {
        var bytes = Encoding.UTF8.GetBytes(StringData);
        using var ms = new MemoryStream(bytes);
        var result = importer!.ImportAsync(ms).GetAwaiter().GetResult();
        Assert.Equal(10, result.Entries.Count);
    }

    [Fact]
    public void TestImportFile()
    {
        var result = ImportFromFile(GetFullPath("纯汉字.txt"));
        Assert.True(result.Entries.Count > 0);
    }

    /// <summary>
    /// 带 UTF-8 BOM 的文件：BOM 不应混入第一个词条（否则拼音编码生成后
    /// U+FEFF 被当作标点清空 segment，导出阶段崩溃）。
    /// </summary>
    [Fact]
    public void TestImportUtf8Bom()
    {
        var body = Encoding.UTF8.GetBytes("深蓝词库转换\r\n集成测试词库\r\n");
        var bytes = new byte[body.Length + 3];
        bytes[0] = 0xEF; bytes[1] = 0xBB; bytes[2] = 0xBF;
        body.CopyTo(bytes, 3);

        using var ms = new MemoryStream(bytes);
        var result = importer!.ImportAsync(ms).GetAwaiter().GetResult();

        Assert.Equal(2, result.Entries.Count);
        var first = result.Entries[0].Word;
        Assert.Equal("深蓝词库转换", first);
        Assert.DoesNotContain('\uFEFF', first);
    }
}
