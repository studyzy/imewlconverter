using System.Linq;
namespace ImeWlConverter.Formats.WeType;

/// <summary>
/// 解析微信输入法词库目录：兼容 macOS（userDict/v5）与 Windows（DictDir2/v5），
/// 也接受数据根、v5 目录或具体账户目录。
/// </summary>
public static class WeTypePathResolver
{
    private static readonly string[] KnownSubPaths =
    [
        Path.Combine("userDict", "v5"),
        Path.Combine("DictDir2", "v5"),
        Path.Combine("userDict"),
        Path.Combine("DictDir2"),
        "v5",
    ];

    private const string CurrentFile = "CURRENT";

    /// <summary>当前平台的微信输入法数据根目录。</summary>
    public static string DefaultRoot()
    {
        var profile = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
        if (OperatingSystem.IsWindows())
            return Path.Combine(profile, "AppData", "LocalLow", "TENCENT", "WeType");
        if (OperatingSystem.IsMacOS())
            return Path.Combine(profile, "Library", "Application Support", "WeType");
        throw new PlatformNotSupportedException("微信输入法仅支持 macOS / Windows");
    }

    public static IReadOnlyList<string> ResolveDatabaseDirectories(string path)
    {
        if (!Directory.Exists(path))
            throw new DirectoryNotFoundException($"目录不存在：{path}");

        if (IsDatabaseDirectory(path))
            return [path];

        var found = new HashSet<string>(StringComparer.Ordinal);

        foreach (var subPath in KnownSubPaths)
        {
            var candidate = Path.Combine(path, subPath);
            if (!Directory.Exists(candidate))
                continue;

            if (IsDatabaseDirectory(candidate))
                found.Add(candidate);

            foreach (var child in Directory.EnumerateDirectories(candidate))
            {
                if (IsDatabaseDirectory(child))
                    found.Add(child);
            }
        }

        if (found.Count == 0)
        {
            foreach (var directory in EnumerateBounded(path, maxDepth: 5))
            {
                if (IsDatabaseDirectory(directory))
                    found.Add(directory);
            }
        }

        if (found.Count == 0)
            throw new InvalidOperationException(
                $"未在 {path} 下找到微信输入法用户词库（需要包含 {CurrentFile} 的 LevelDB 目录）");

        return found.OrderBy(p => p, StringComparer.Ordinal).ToList();
    }

    /// <summary>导出目标必须唯一：数据根下存在多个账户库时要求用户指定具体目录。</summary>
    public static string ResolveExportDirectory(string path)
    {
        var directories = ResolveDatabaseDirectories(path);
        if (directories.Count == 1)
            return directories[0];

        // 数据根下还会找到 user_hot_word 等非账户库，写回目标只取 v5 下的账户词库
        var accounts = directories
            .Where(directory => string.Equals(
                Path.GetFileName(Path.GetDirectoryName(directory)), "v5",
                StringComparison.OrdinalIgnoreCase))
            .ToList();
        if (accounts.Count == 1)
            return accounts[0];

        throw new InvalidOperationException(
            $"找到 {directories.Count} 个微信输入法账户词库，请指定具体目录：{string.Join("、", directories)}");
    }

    public static bool IsDatabaseDirectory(string path) =>
        Directory.Exists(path) && File.Exists(Path.Combine(path, CurrentFile));

    /// <summary>判断目录是否位于当前平台的真实微信输入法数据根之下（用于进程保护的范围判定）。</summary>
    public static bool IsUnderDefaultRoot(string path)
    {
        try
        {
            var root = Path.GetFullPath(DefaultRoot());
            var target = Path.GetFullPath(path);
            var comparison = OperatingSystem.IsWindows()
                ? StringComparison.OrdinalIgnoreCase
                : StringComparison.Ordinal;
            return target.Equals(root, comparison) ||
                   target.StartsWith(root + Path.DirectorySeparatorChar, comparison);
        }
        catch (PlatformNotSupportedException)
        {
            return false;
        }
    }

    private static IEnumerable<string> EnumerateBounded(string root, int maxDepth)
    {
        var queue = new Queue<(string Path, int Depth)>();
        queue.Enqueue((root, 0));
        while (queue.Count > 0)
        {
            var (current, depth) = queue.Dequeue();
            yield return current;
            if (depth >= maxDepth)
                continue;

            IEnumerable<string> children;
            try
            {
                children = Directory.EnumerateDirectories(current);
            }
            catch (UnauthorizedAccessException)
            {
                continue;
            }
            catch (IOException)
            {
                continue;
            }

            foreach (var child in children)
                queue.Enqueue((child, depth + 1));
        }
    }
}