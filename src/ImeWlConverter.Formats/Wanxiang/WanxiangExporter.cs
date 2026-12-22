namespace ImeWlConverter.Formats.Wanxiang;

using System.Text;
using ImeWlConverter.Abstractions;
using ImeWlConverter.Abstractions.Contracts;
using ImeWlConverter.Abstractions.Models;
using ImeWlConverter.Abstractions.Options;
using ImeWlConverter.Abstractions.Results;
using ImeWlConverter.Formats.Shared;

/// <summary>万象拼音词典导出器。输出 Rime 词典格式，拼音编码带声调符号。</summary>
[FormatPlugin("wanxiang", "万象拼音", 152, FileExtension = ".dict.yaml")]
public sealed partial class WanxiangExporter : TextFormatExporter
{
    protected override Encoding FileEncoding => new UTF8Encoding(false);

    protected override string LineEnding => "\n";

    protected override string? GetHeader() =>
        "# Rime dictionary\n" +
        "# encoding: utf-8\n" +
        "\n" +
        "---\n" +
        "name: wanxiang\n" +
        "version: \"LTS\"\n" +
        "sort: by_weight\n" +
        "...";

    protected override string? FormatEntry(WordEntry entry)
    {
        var code = entry.Code?.GetPrimaryCode(" ") ?? "";
        if (string.IsNullOrEmpty(code))
            return null;
        return $"{entry.Word}\t{code}\t{entry.Rank}";
    }

    public override async Task<ExportResult> ExportAsync(
        IReadOnlyList<WordEntry> entries, Stream output,
        ExportOptions? options = null, CancellationToken ct = default)
    {
        var sorted = entries.OrderByDescending(e => e.Rank).ToList();
        return await base.ExportAsync(sorted, output, options, ct);
    }
}
