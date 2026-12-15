using ImeWlConverter.Abstractions.Enums;

namespace ImeWlConverter.Abstractions.Options;

/// <summary>Options for format export operations.</summary>
public sealed record ExportOptions
{
    /// <summary>The target code type for the output.</summary>
    public CodeType TargetCodeType { get; init; } = CodeType.Pinyin;

    /// <summary>Text encoding name for text-based formats.</summary>
    public string? EncodingName { get; init; }

    /// <summary>Sort type for the output.</summary>
    public SortType SortType { get; init; } = SortType.Default;

    /// <summary>Whether to sort descending.</summary>
    public bool SortDescending { get; init; }

    /// <summary>词库编号（如 scel 格式内嵌的文件 ID，不设置则随机生成）。</summary>
    public string? DictionaryId { get; init; }

    /// <summary>词库名称（如 scel 格式内嵌的元数据，不设置则使用格式默认值）。</summary>
    public string? DictionaryName { get; init; }

    /// <summary>词库类别（如 scel 格式内嵌的元数据，不设置则使用格式默认值）。</summary>
    public string? DictionaryCategory { get; init; }

    /// <summary>词库描述（如 scel 格式内嵌的元数据，不设置则使用格式默认值）。</summary>
    public string? DictionaryDescription { get; init; }

    /// <summary>
    /// 源词库文件名（不含路径，含扩展名）。由转换管道注入，供需要以源文件命名的导出格式使用；
    /// 显式指定的 <see cref="DictionaryName"/> 优先于它。
    /// </summary>
    public string? SourceFileName { get; init; }

    /// <summary>
    /// 写入已有词库时的模式（合并 / 覆盖）。仅对目录型、支持增量写入的格式生效。
    /// </summary>
    public ExistingDataMode ExistingDataMode { get; init; } = ExistingDataMode.Merge;

    /// <summary>
    /// 目标输入法正在运行且写入需要独占访问时，是否允许结束其进程。
    /// 默认 false：直接报错并提示用户手动退出。
    /// </summary>
    public bool AllowProcessTermination { get; init; }

    /// <summary>
    /// 目录型格式写入前无法取得独占锁时的回调（参数为词库目录）。
    /// 返回 true 表示占用已解除可重试写入，false 表示放弃。
    /// 供 GUI 在真正写入时再提示用户关闭输入法进程；CLI 用 <see cref="AllowProcessTermination"/>。
    /// </summary>
    public Func<string, bool>? ResolveWriteLockContention { get; init; }
}
