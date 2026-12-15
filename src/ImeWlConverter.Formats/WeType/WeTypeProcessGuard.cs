using System.Diagnostics;

namespace ImeWlConverter.Formats.WeType;

/// <summary>读取/写入前确保微信输入法进程已退出（仅针对真实数据根，避免测试目录误伤）。</summary>
public static class WeTypeProcessGuard
{
    private static readonly string[] ProcessNames =
        ["WeType", "wetype_server", "WeTypeServer", "WeTypeSettings"];

    public static void EnsureStopped(string databaseDirectory, bool allowTermination)
    {
        if (!WeTypePathResolver.IsUnderDefaultRoot(databaseDirectory))
            return;

        var running = ProcessNames
            .SelectMany(Process.GetProcessesByName)
            .Where(p => !p.HasExited)
            .ToList();
        if (running.Count == 0)
            return;

        if (!allowTermination)
        {
            foreach (var process in running)
                process.Dispose();
            throw new InvalidOperationException(
                "微信输入法正在运行，访问词库前请先退出微信输入法（或允许自动结束其进程）");
        }

        foreach (var process in running)
        {
            try
            {
                process.Kill(entireProcessTree: true);
                process.WaitForExit(5000);
            }
            catch (Exception ex) when (ex is InvalidOperationException or System.ComponentModel.Win32Exception)
            {
                throw new InvalidOperationException(
                    $"无法结束微信输入法进程 {process.ProcessName}：{ex.Message}", ex);
            }
            finally
            {
                process.Dispose();
            }
        }
    }
}