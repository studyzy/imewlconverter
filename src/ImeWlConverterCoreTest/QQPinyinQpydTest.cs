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
using ImeWlConverter.Formats.QQPinyinQpyd;

namespace Studyzy.IMEWLConverter.Test;

public class QQPinyinQpydTest : BaseTest
{
    public QQPinyinQpydTest()
    {
        importer = new QQPinyinQpydImporter();
    }

    protected override string StringData => throw new NotImplementedException();

    [Theory]
    [InlineData("成语.qpyd")]
    public void TestParseQypd(string file)
    {
        var result = ImportFromFile(GetFullPath(file));
        Assert.True(result.Entries.Count > 0);
    }
}
