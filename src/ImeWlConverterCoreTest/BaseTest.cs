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
using System.IO;
using System.Reflection;
using ImeWlConverter.Abstractions.Contracts;
using ImeWlConverter.Abstractions.Enums;
using ImeWlConverter.Abstractions.Models;
using ImeWlConverter.Abstractions.Results;

namespace Studyzy.IMEWLConverter.Test;

public abstract class BaseTest
{
    protected IFormatExporter? exporter;
    protected IFormatImporter? importer;

    /// <summary>
    ///     深蓝测试
    /// </summary>
    protected WordEntry WlData = new()
    {
        Rank = 10,
        Code = WordCode.FromSingle(new[] { "shen", "lan", "ce", "shi" }),
        Word = "深蓝测试",
        CodeType = CodeType.Pinyin
    };

    protected abstract string StringData { get; }

    /// <summary>
    ///     深蓝测试
    ///     词库转换
    /// </summary>
    protected IReadOnlyList<WordEntry> WlListData
    {
        get
        {
            var wordEntry = new WordEntry
            {
                Rank = 80,
                Code = WordCode.FromSingle(new[] { "ci", "ku", "zhuan", "huan" }),
                Word = "词库转换",
                CodeType = CodeType.Pinyin
            };
            return new List<WordEntry> { WlData, wordEntry };
        }
    }

    protected string GetFullPath(string fileName)
    {
        var assemblyLocation = Path.GetDirectoryName(Assembly.GetExecutingAssembly().Location);
        return Path.Combine(assemblyLocation!, "Test", fileName);
    }

    protected ImportResult ImportFromFile(string filePath)
    {
        using var stream = File.OpenRead(filePath);
        return importer!.ImportAsync(stream).GetAwaiter().GetResult();
    }

    protected ExportResult ExportToStream(IReadOnlyList<WordEntry> entries, Stream output)
    {
        return exporter!.ExportAsync(entries, output).GetAwaiter().GetResult();
    }
}
