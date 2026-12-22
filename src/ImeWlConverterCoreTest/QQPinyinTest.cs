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
using ImeWlConverter.Formats.QQPinyin;

namespace Studyzy.IMEWLConverter.Test;

public class QQPinyinTest : BaseTest
{
    public QQPinyinTest()
    {
        exporter = new QQPinyinExporter();
        importer = new QQPinyinImporter();
    }

    protected override string StringData => throw new NotImplementedException();

    [Fact]
    public void TestImport()
    {
        var result = ImportFromFile(GetFullPath("QQPinyin.txt"));
        Assert.True(result.Entries.Count > 0);
    }
}
