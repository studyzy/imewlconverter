#nullable enable
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using ImeWlConverter.Abstractions.Contracts;
using ImeWlConverter.Abstractions.Models;
using ImeWlConverter.Abstractions.Options;
using ImeWlConverter.Abstractions.Results;
using ImeWlConverter.Core.CodeGeneration;
using ImeWlConverter.Core.Pipeline;
using Xunit;

namespace Studyzy.IMEWLConverter.Tests.Pipeline;

/// <summary>
/// 目录型格式（IsDirectory + IDirectoryFormatImporter/Exporter）的路由与元数据测试。
/// 微信输入法这类「一个词库 = 一个目录」的格式依赖这条路径，不能当成单文件打开。
/// </summary>
public class DirectoryFormatRoutingTests : IDisposable
{
    private readonly string _tempDir;

    public DirectoryFormatRoutingTests()
    {
        _tempDir = Path.Combine(Path.GetTempPath(), "imewl-dirfmt-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(_tempDir);
    }

    public void Dispose()
    {
        try { Directory.Delete(_tempDir, recursive: true); } catch { /* ignore */ }
    }

    [Fact]
    public void FormatMetadata_IsDirectory_DefaultsFalse()
    {
        var metadata = new FormatMetadata("x", "X", 1, true, true);
        Assert.False(metadata.IsDirectory);
    }

    [Fact]
    public void FormatMetadata_IsDirectory_CanBeSet()
    {
        var metadata = new FormatMetadata("x", "X", 1, true, true, IsDirectory: true);
        Assert.True(metadata.IsDirectory);
    }

    [Fact]
    public async Task MergedMode_DirectoryInput_RoutesToDirectoryImporter()
    {
        var inputDir = Path.Combine(_tempDir, "in");
        Directory.CreateDirectory(inputDir);
        var importer = new FakeDirectoryImporter();
        var exporter = new FakeExporter();

        var result = await CreatePipeline(importer, exporter).ExecuteAsync(new ConversionRequest
        {
            InputFormatId = FakeDirectoryImporter.FormatId,
            OutputFormatId = FakeExporter.FormatId,
            InputPaths = [inputDir],
            OutputPath = Path.Combine(_tempDir, "out.txt"),
        });

        Assert.True(result.IsSuccess, result.IsSuccess ? string.Empty : result.Error);
        Assert.Equal(inputDir, importer.LastDirectory);
        Assert.Equal(2, result.Value.ImportedCount);
        Assert.Equal(2, result.Value.ExportedCount);
    }

    [Fact]
    public async Task MergedMode_DirectoryOutput_RoutesToDirectoryExporter()
    {
        var inputFile = Path.Combine(_tempDir, "in.txt");
        File.WriteAllText(inputFile, "alpha");
        var outputDir = Path.Combine(_tempDir, "out");
        var importer = new FakeImporter();
        var exporter = new FakeDirectoryExporter();

        var result = await CreatePipeline(importer, exporter).ExecuteAsync(new ConversionRequest
        {
            InputFormatId = FakeImporter.FormatId,
            OutputFormatId = FakeDirectoryExporter.FormatId,
            InputPaths = [inputFile],
            OutputPath = outputDir,
        });

        Assert.True(result.IsSuccess, result.IsSuccess ? string.Empty : result.Error);
        Assert.Equal(outputDir, exporter.LastDirectory);
        Assert.Equal(3, exporter.LastEntryCount);
    }

    private static ConversionPipeline CreatePipeline(IFormatImporter importer, IFormatExporter exporter)
    {
        var filterFactory = new FilterPipelineFactory(DefaultFilterModules.Create());
        var transformation = new EntryTransformationService(
            codeGenerationService: new CodeGenerationService([]));
        return new ConversionPipeline(
            [importer],
            [exporter],
            filterFactory,
            transformation);
    }

    private static IReadOnlyList<WordEntry> TwoEntries() =>
    [
        new() { Word = "甲", Rank = 1 },
        new() { Word = "乙", Rank = 2 },
    ];

    internal sealed class FakeDirectoryImporter : IDirectoryFormatImporter
    {
        public const string FormatId = "fakedirin";

        public FormatMetadata Metadata { get; } =
            new(FormatId, "假目录导入", 1, true, false, IsBinary: true, IsDirectory: true);

        public string? LastDirectory { get; private set; }

        public Task<ImportResult> ImportAsync(Stream input, ImportOptions? options = null, CancellationToken ct = default)
            => throw new NotSupportedException("目录型格式不支持流导入");

        public Task<ImportResult> ImportDirectoryAsync(
            string directory, ImportOptions? options = null, CancellationToken ct = default)
        {
            LastDirectory = directory;
            return Task.FromResult(new ImportResult { Entries = TwoEntries() });
        }
    }

    internal sealed class FakeDirectoryExporter : IDirectoryFormatExporter
    {
        public const string FormatId = "fakedirout";

        public FormatMetadata Metadata { get; } =
            new(FormatId, "假目录导出", 1, false, true, IsBinary: true, IsDirectory: true);

        public string? LastDirectory { get; private set; }
        public int LastEntryCount { get; private set; }

        public Task<ExportResult> ExportAsync(
            IReadOnlyList<WordEntry> entries, Stream output,
            ExportOptions? options = null, CancellationToken ct = default)
            => throw new NotSupportedException("目录型格式不支持流导出");

        public Task<ExportResult> ExportDirectoryAsync(
            IReadOnlyList<WordEntry> entries, string directory,
            ExportOptions? options = null, CancellationToken ct = default)
        {
            LastDirectory = directory;
            LastEntryCount = entries.Count;
            return Task.FromResult(new ExportResult { EntryCount = entries.Count });
        }
    }

    internal sealed class FakeImporter : IFormatImporter
    {
        public const string FormatId = "fakein";

        public FormatMetadata Metadata { get; } = new(FormatId, "假导入", 1, true, false);

        public Task<ImportResult> ImportAsync(Stream input, ImportOptions? options = null, CancellationToken ct = default)
        {
            using var reader = new StreamReader(input);
            _ = reader.ReadLine();
            return Task.FromResult(new ImportResult
            {
                Entries = Enumerable.Range(1, 3)
                    .Select(i => new WordEntry { Word = $"w{i}", Rank = i })
                    .ToList(),
            });
        }
    }

    internal sealed class FakeExporter : IFormatExporter
    {
        public const string FormatId = "fakeout";

        public FormatMetadata Metadata { get; } = new(FormatId, "假导出", 1, false, true, FileExtension: ".out");

        public Task<ExportResult> ExportAsync(
            IReadOnlyList<WordEntry> entries, Stream output,
            ExportOptions? options = null, CancellationToken ct = default)
        {
            using var writer = new StreamWriter(output);
            foreach (var entry in entries)
                writer.WriteLine(entry.Word);
            return Task.FromResult(new ExportResult { EntryCount = entries.Count });
        }
    }
}