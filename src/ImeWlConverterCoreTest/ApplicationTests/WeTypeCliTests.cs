#nullable enable
using System.Collections.Generic;
using System;
using System.IO;
using System.Linq;
using ImeWlConverter.Abstractions.Contracts;
using ImeWlConverter.Abstractions.Enums;
using ImeWlConverter.Application.Bootstrap;
using ImeWlConverter.Application.Cli;
using ImeWlConverter.Application.Requests;
using ImeWlConverter.Formats;
using Microsoft.Extensions.DependencyInjection;
using Xunit;

namespace Studyzy.IMEWLConverter.Tests.Application;

/// <summary>微信输入法 CLI 接入：目录型校验、合并/覆盖参数、目录元数据。</summary>
public class WeTypeCliTests : IDisposable
{
    private readonly string _dir;

    public WeTypeCliTests()
    {
        _dir = Path.Combine(Path.GetTempPath(), "wetype-cli-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(_dir);
    }

    public void Dispose()
    {
        try { Directory.Delete(_dir, recursive: true); } catch { /* ignore */ }
    }

    [Fact]
    public void WeType_Metadata_IsDirectory()
    {
        var (importers, exporters) = Resolve();
        Assert.True(importers.Single(i => i.Metadata.Id == "wetype").Metadata.IsDirectory);
        Assert.True(exporters.Single(e => e.Metadata.Id == "wetype").Metadata.IsDirectory);
    }

    [Fact]
    public void Request_DirectoryFormat_KeepsDirectoryOutput_AndMergeModeByDefault()
    {
        var (importers, exporters) = Resolve();

        var request = ConversionRequestFactory.Create(Options(), importers, exporters).Value;

        Assert.True(request.MergeToOneFile);
        Assert.Equal(_dir, request.OutputPath);
        Assert.Equal(ExistingDataMode.Merge, request.Options.Export.ExistingDataMode);
        Assert.False(request.Options.Export.AllowProcessTermination);
    }

    [Fact]
    public void Request_ReplaceMode_AndKillIme_ArePropagated()
    {
        var (importers, exporters) = Resolve();
        var options = Options() with { WeTypeMode = "replace", KillIme = true };

        var request = ConversionRequestFactory.Create(options, importers, exporters).Value;

        Assert.Equal(ExistingDataMode.Replace, request.Options.Export.ExistingDataMode);
        Assert.True(request.Options.Export.AllowProcessTermination);
    }

    [Fact]
    public void Request_InvalidWeTypeMode_Fails()
    {
        var (importers, exporters) = Resolve();
        var result = ConversionRequestFactory.Create(
            Options() with { WeTypeMode = "unknown" }, importers, exporters);

        Assert.True(result.IsFailure);
        Assert.Contains("wetype-mode", result.Error);
    }

    [Fact]
    public void Validator_DirectoryFormat_AcceptsDirectory()
    {
        var (importers, exporters) = Resolve();

        var error = CliValidator.Validate(
            "wetype", "wetype", _dir, [_dir], importers, exporters);

        Assert.Null(error);
    }

    [Fact]
    public void Validator_DirectoryFormat_RejectsMissingDirectory()
    {
        var (importers, exporters) = Resolve();
        var missing = Path.Combine(_dir, "missing");

        var error = CliValidator.Validate(
            "wetype", "wetype", missing, [missing], importers, exporters);

        Assert.NotNull(error);
    }

    private CliConversionOptions Options() => new()
    {
        InputFormatId = "wetype",
        OutputFormatId = "wetype",
        OutputPath = _dir,
        InputFiles = [_dir],
    };

    private static (IReadOnlyList<IFormatImporter> Importers, IReadOnlyList<IFormatExporter> Exporters) Resolve()
    {
        using var sp = ImeWlConverterBootstrapper.CreateServiceProvider();
        return (sp.GetServices<IFormatImporter>().ToList(), sp.GetServices<IFormatExporter>().ToList());
    }
}