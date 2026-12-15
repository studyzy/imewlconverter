using ImeWlConverter.Abstractions.Options;
using ImeWlConverter.Abstractions.Results;

namespace ImeWlConverter.Abstractions.Contracts;

/// <summary>
/// Contract for importers whose dictionary is a directory (e.g. a LevelDB database)
/// rather than a single file.
/// </summary>
public interface IDirectoryFormatImporter : IFormatImporter
{
    /// <summary>Import word entries from a dictionary directory.</summary>
    Task<ImportResult> ImportDirectoryAsync(
        string directory,
        ImportOptions? options = null,
        CancellationToken ct = default);
}