/*
 *   Copyright © 2009-2020 studyzy(深蓝,曾毅)

 *   This program "IME WL Converter(深蓝词库转换)" is licensed under
 *   GPLNC-1.0 (GPLv3-Derived Copyleft + NO CLAUDE License, PerryLink edition,
 *   revised 2026-12-21; LicenseRef-PerryLink-GPLNC-1.0).
 *   See LICENSE and NOTICE for the full terms.
 *   No license is granted to Anthropic, PBC or any other Excluded Party.
 *   There is NO WARRANTY.
 */

using System.Collections.Generic;
using System.Linq;
using Xunit;
using ImeWlConverter.Core.Helpers;

namespace Studyzy.IMEWLConverter.Test.HelperTest;

public class CollectionHelperTest
{
    [Fact]
    public void TestCartesianProduct1()
    {
        IList<IList<string>> list = new List<IList<string>>();
        list.Add(new List<string> { "a" });
        list.Add(new List<string> { "b", "c", "d" });
        list.Add(new List<string> { "e", "f" });
        var result = CollectionHelper.CartesianProduct(list, ",");
        var array = result.ToArray();
        Assert.Contains("a,b,e", array);
        Assert.Contains("a,b,f", array);
        Assert.Contains("a,c,e", array);
        Assert.Contains("a,c,f", array);
        Assert.Contains("a,d,e", array);
        Assert.Contains("a,d,f", array);
        Assert.Equal(6, result.Count);
    }

    [Fact]
    public void TestCartesianProduct2()
    {
        IList<IList<string>> list = new List<IList<string>>();
        list.Add(new List<string> { "a" });
        list.Add(new List<string> { "b" });
        list.Add(new List<string> { "e" });
        var result = CollectionHelper.CartesianProduct(list, ",");
        var array = result.ToArray();
        Assert.Contains("a,b,e", array);

        Assert.Single(result);
    }
}
