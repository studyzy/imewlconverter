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
using ImeWlConverter.Formats.Rime;

namespace Studyzy.IMEWLConverter.Test;

public class RimeTest : BaseTest
{
    public RimeTest()
    {
        exporter = new RimeExporter();
        importer = new RimeImporter();
    }

    protected override string StringData => throw new NotImplementedException();

    [Theory]
    [InlineData("luna_pinyin_export.txt")]
    public void TestImport(string path)
    {
        var result = ImportFromFile(GetFullPath(path));
        Assert.True(result.Entries.Count > 0);
    }
}
