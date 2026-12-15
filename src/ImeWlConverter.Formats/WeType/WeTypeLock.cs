namespace ImeWlConverter.Formats.WeType;

/// <summary>LevelDB 的 LOCK 文件独占打开（写入期间持有）。</summary>
internal static class WeTypeLock
{
    public const string FileName = "LOCK";

    public static FileStream Acquire(string databaseDirectory)
    {
        var lockPath = Path.Combine(databaseDirectory, FileName);
        try
        {
            return new FileStream(lockPath, FileMode.OpenOrCreate, FileAccess.ReadWrite, FileShare.None);
        }
        catch (IOException ex)
        {
            throw new InvalidOperationException(
                $"词库被占用，无法写入：{lockPath}。请确认微信输入法及其设置进程已退出。", ex);
        }
        catch (UnauthorizedAccessException ex)
        {
            throw new InvalidOperationException($"没有权限写入词库：{lockPath}", ex);
        }
    }
}