namespace ImeWlConverter.Abstractions;

/// <summary>
/// Marks a class as an IME format plugin for compile-time registration via Source Generator.
/// The Source Generator reads these values to auto-generate the <c>Metadata</c> property.
/// </summary>
[AttributeUsage(AttributeTargets.Class, AllowMultiple = false, Inherited = false)]
public sealed class FormatPluginAttribute : Attribute
{
    /// <summary>Short identifier code (e.g., "scel", "ggpy", "rime").</summary>
    public string Id { get; }

    /// <summary>Human-readable display name.</summary>
    public string DisplayName { get; }

    /// <summary>Sort order for UI display.</summary>
    public int SortOrder { get; }

    /// <summary>
    /// Whether this format uses binary encoding. Importers are auto-detected from <c>BinaryFormatImporter</c>;
    /// exporters must set this explicitly, or their output is treated as text and corrupted on save (issue #433).
    /// </summary>
    public bool IsBinary { get; set; }

    /// <summary>Default file extension including the leading dot (e.g., ".txt", ".scel"). Defaults to ".txt".</summary>
    public string FileExtension { get; set; } = ".txt";

    /// <summary>
    /// Preferred file name (without extension) suggested when saving.
    /// Null means the UI uses a generic name. Useful for formats whose file name is fixed
    /// by the target application (e.g. Gboard's <c>user_dict_3_3</c>).
    /// </summary>
    public string? DefaultFileName { get; set; }

    /// <summary>
    /// Whether the dictionary is a directory rather than a single file
    /// (e.g. WeType's LevelDB database). Directory formats implement
    /// <c>IDirectoryFormatImporter</c> / <c>IDirectoryFormatExporter</c>.
    /// </summary>
    public bool IsDirectory { get; set; }

    /// <summary>
    /// Initializes a new instance of the <see cref="FormatPluginAttribute"/> class.
    /// </summary>
    /// <param name="id">Short identifier code.</param>
    /// <param name="displayName">Human-readable display name.</param>
    /// <param name="sortOrder">Sort order for UI display (default: 100).</param>
    public FormatPluginAttribute(string id, string displayName, int sortOrder = 100)
    {
        Id = id;
        DisplayName = displayName;
        SortOrder = sortOrder;
    }
}
