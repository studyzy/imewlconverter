using ImeWlConverter.Abstractions.Models;
using ImeWlConverter.Abstractions.Options;
using ImeWlConverter.Abstractions.Results;

namespace ImeWlConverter.Abstractions.Contracts;

/// <summary>
/// Contract for exporters whose dictionary is a directory (e.g. a LevelDB database)
/// rather than a single file.
/// </summary>
public interface IDirectoryFormatExporter : IFormatExporter
{
    /// <summary>Export word entries into a dictionary directory.</summary>
    Task<ExportResult> ExportDirectoryAsync(
        IReadOnlyList<WordEntry> entries,
        string directory,
        ExportOptions? options = null,
        CancellationToken ct = default);
}