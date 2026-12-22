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
using System.Diagnostics;
using System.IO;
using Xunit;
using ImeWlConverter.Formats.SougouScel;

namespace Studyzy.IMEWLConverter.Test;

public class PerformanceTest
{
    [Fact(Skip = "Performance test, run manually")]
    [Trait("Category", "Explicit")]
    public void TestLoadHugeNumberWL()
    {
        Debug.WriteLine("Start:" + DateTime.Now);
        var importer = new SougouScelImporter();
        using var stream = File.OpenRead("Test/诗词名句大全.scel");
        var result = importer.ImportAsync(stream).GetAwaiter().GetResult();
        Debug.WriteLine("Load Words count:" + result.Entries.Count);
        Debug.WriteLine("End:" + DateTime.Now);
    }
}
