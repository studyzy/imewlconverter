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
using System.Reflection;

public class Resource4Test
{
    public static string NoPinyinWordOnly => GetResourceContent("NoPinyinWordOnly.txt");

    public static string GooglePinyin => GetResourceContent("GooglePinyin.txt");

    public static string PinyinJiajia => GetResourceContent("PinyinJiajia.txt");

    private static string GetResourceContent(string fileName)
    {
        string file;
        var assembly = typeof(Resource4Test).GetTypeInfo().Assembly;

        using (
            var stream = assembly.GetManifestResourceStream(
                "ImeWlConverterCoreTest.Resources." + fileName
            )
        )
        {
            using (var reader = new StreamReader(stream, true))
            {
                file = reader.ReadToEnd();
            }
        }

        return file;
    }
}
