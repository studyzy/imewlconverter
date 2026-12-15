using System.Linq;
using System.Text;
using ImeWlConverter.Abstractions;
using ImeWlConverter.Abstractions.Contracts;
using ImeWlConverter.Abstractions.Enums;
using ImeWlConverter.Abstractions.Models;
using ImeWlConverter.Abstractions.Options;
using ImeWlConverter.Abstractions.Results;

namespace ImeWlConverter.Formats.WeType;

/// <summary>
/// 微信输入法个人词库导出器：直接写入现有 LevelDB 账户库。
/// 合并模式只增不删、同键词频取大；覆盖模式清空个人词条（保留 bigram/prefix 等统计）。
/// 写入前结束输入法进程、备份词库，失败自动回滚。
/// </summary>
[FormatPlugin("wetype", "微信输入法", 170, IsBinary = true, IsDirectory = true, FileExtension = "")]
public sealed partial class WeTypeExporter : IDirectoryFormatExporter
{
    public Task<ExportResult> ExportAsync(
        IReadOnlyList<WordEntry> entries, Stream output,
        ExportOptions? options = null, CancellationToken ct = default) =>
        throw new NotSupportedException("微信输入法词库是目录型格式，请使用目录导出");

    public Task<ExportResult> ExportDirectoryAsync(
        IReadOnlyList<WordEntry> entries, string directory,
        ExportOptions? options = null, CancellationToken ct = default)
    {
        var databaseDirectory = WeTypePathResolver.ResolveExportDirectory(directory);
        var mode = options?.ExistingDataMode ?? ExistingDataMode.Merge;

        // 解析转换已由管道在内存中完成，这里才尝试独占 LevelDB；占用时处理完再写
        var lockHandle = AcquireLock(databaseDirectory, options);
        try
        {
            var backupDirectory = CreateBackup(databaseDirectory);
            try
            {
                var database = LevelDbReader.ReadDatabase(databaseDirectory);
                var variant = WeTypeKeyCodec.DetectVariant(
                    database.Keys.Select(Encoding.Latin1.GetBytes), databaseDirectory);
                var (operations, skipped) = BuildOperations(entries, database, variant, mode, ct);

                if (operations.Count > 0)
                {
                    var sequence = LevelDbReader.MaxSequence(databaseDirectory) + 1;
                    var payload = LevelDbWriter.EncodeBatch(sequence, operations);
                    LevelDbWriter.AppendLog(LevelDbWriter.CurrentLog(databaseDirectory), payload);
                }

                return Task.FromResult(new ExportResult
                {
                    EntryCount = entries.Count - skipped,
                    ErrorCount = skipped,
                });
            }
            catch
            {
                RestoreBackup(databaseDirectory, backupDirectory);
                throw;
            }
        }
        finally
        {
            lockHandle.Dispose();
        }
    }

    /// <summary>先尝试独占 LOCK，占用时由前端回调或 CLI 开关处理后重试。</summary>
    private static FileStream AcquireLock(string databaseDirectory, ExportOptions? options)
    {
        try
        {
            return WeTypeLock.Acquire(databaseDirectory);
        }
        catch (InvalidOperationException)
        {
            if (options?.ResolveWriteLockContention is { } resolve)
            {
                if (!resolve(databaseDirectory))
                    throw;
            }
            else if (options?.AllowProcessTermination == true)
            {
                WeTypeProcessGuard.EnsureStopped(databaseDirectory, allowTermination: true);
            }
            else
            {
                throw;
            }
            return WeTypeLock.Acquire(databaseDirectory);
        }
    }

    private static (List<(byte[] Key, byte[]? Value)> Operations, int Skipped) BuildOperations(
        IReadOnlyList<WordEntry> entries,
        IReadOnlyDictionary<string, byte[]> database,
        WeTypeVariant variant,
        ExistingDataMode mode,
        CancellationToken ct)
    {
        var operations = new List<(byte[] Key, byte[]? Value)>();

        if (mode == ExistingDataMode.Replace)
        {
            foreach (var key in database.Keys)
            {
                if (IsPersonalEntry(key))
                    operations.Add((Encoding.Latin1.GetBytes(key), null));
            }
        }

        var plannedV2u = new Dictionary<string, (string Word, uint Count)>(StringComparer.Ordinal);
        var existingIds = ReadIndexEntries(database, variant);
        var nextWordId = existingIds.Count == 0 ? 1u : existingIds.Values.Max(v => v.Id) + 1;
        var timestamp = (uint)Math.Min(DateTimeOffset.UtcNow.ToUnixTimeSeconds(), uint.MaxValue);
        var skipped = 0;

        foreach (var entry in entries)
        {
            ct.ThrowIfCancellationRequested();
            if (string.IsNullOrWhiteSpace(entry.Word))
            {
                skipped++;
                continue;
            }

            var word = entry.Word;
            var pinyin = NormalizePinyin(entry.Code?.GetPrimaryCode(",") ?? "");
            var count = (uint)Math.Max(entry.Rank, 0);

            if (word.All(c => c < 128))
            {
                AddEnglish(operations, database, word, count, timestamp, mode);
                continue;
            }

            if (pinyin.Length == 0)
            {
                // 无拼音的中文词条无法归属到 v2u/u_d_v_p，跳过而不是污染英文词库
                skipped++;
                continue;
            }

            AddChinese(
                operations, database, variant, mode,
                pinyin, word, count, timestamp,
                existingIds, plannedV2u, ref nextWordId);
        }

        foreach (var (pinyin, (word, count)) in plannedV2u)
        {
            var keyString = WeTypeKeyCodec.BuildV2uKey(pinyin);
            var template = database.TryGetValue(keyString, out var stored)
                ? WeTypeValueCodec.Decode(stored)
                : FindWordTemplate(database, WeTypeSpec.V2uPrefix, Encoding.UTF8.GetByteCount(word));
            operations.Add((
                Encoding.UTF8.GetBytes(keyString),
                WeTypeValueCodec.BuildWordValue(template, word, count, timestamp)));
        }

        return (operations, skipped);
    }

    private static void AddEnglish(
        List<(byte[] Key, byte[]? Value)> operations,
        IReadOnlyDictionary<string, byte[]> database,
        string word, uint count, uint timestamp, ExistingDataMode mode)
    {
        var keyString = WeTypeKeyCodec.BuildEnFeKey(word);
        uint existingCount = 0;
        var hasExisting = database.TryGetValue(keyString, out var stored) &&
                          WeTypeValueCodec.TryParseWordRecord(
                              WeTypeValueCodec.Decode(stored!), out _, out existingCount, out _, out _);

        if (mode == ExistingDataMode.Merge && hasExisting && existingCount >= count)
            return;

        var template = stored is not null
            ? WeTypeValueCodec.Decode(stored)
            : FindWordTemplate(database, WeTypeSpec.EnFePrefix, Encoding.UTF8.GetByteCount(word));

        operations.Add((
            Encoding.UTF8.GetBytes(keyString),
            WeTypeValueCodec.BuildWordValue(template, word, count, timestamp)));
    }

    private static void AddChinese(
        List<(byte[] Key, byte[]? Value)> operations,
        IReadOnlyDictionary<string, byte[]> database,
        WeTypeVariant variant,
        ExistingDataMode mode,
        string pinyin, string word, uint count, uint timestamp,
        IReadOnlyDictionary<string, IndexEntry> existingIndex,
        Dictionary<string, (string Word, uint Count)> plannedV2u,
        ref uint nextWordId)
    {
        var identity = WeTypeKeyCodec.BuildIndexKey(pinyin, word, WeTypeVariant.MacOS, 0, 0);
        IndexEntry? index = existingIndex.TryGetValue(identity, out var found) ? found : null;
        var wordId = index?.Id ?? nextWordId++;

        var shouldWriteIndex = mode == ExistingDataMode.Replace ||
                               (index?.Frequency ?? -1) < (int)count;
        if (shouldWriteIndex)
        {
            var keyBytes = WeTypeKeyCodec.BuildIndexKeyBytes(
                pinyin, word, variant, (int)Math.Min(count, byte.MaxValue), wordId);
            var template = index is not null
                ? WeTypeValueCodec.Decode(index.Value.Stored)
                : FindIndexTemplate(database);
            operations.Add((
                keyBytes,
                WeTypeValueCodec.BuildIndexValue((int)Math.Min(count, byte.MaxValue), template)));
        }

        if (variant != WeTypeVariant.MacOS)
            return;

        var v2uKeyString = WeTypeKeyCodec.BuildV2uKey(pinyin);
        uint existingCount = 0;
        var hasV2u = database.TryGetValue(v2uKeyString, out var existingV2uStored) &&
                     WeTypeValueCodec.TryParseWordRecord(
                         WeTypeValueCodec.Decode(existingV2uStored!), out _, out existingCount, out _, out _);

        if (mode == ExistingDataMode.Merge && hasV2u && existingCount >= count)
            return;

        // 同一拼音在 macOS 的 !v2u! 里只能有一个首选词：批内取词频最大者。
        if (!plannedV2u.TryGetValue(pinyin, out var planned) || count > planned.Count)
            plannedV2u[pinyin] = (word, count);
    }

    private static Dictionary<string, IndexEntry> ReadIndexEntries(
        IReadOnlyDictionary<string, byte[]> database, WeTypeVariant variant)
    {
        var entries = new Dictionary<string, IndexEntry>(StringComparer.Ordinal);
        foreach (var (key, stored) in database)
        {
            if (!key.StartsWith(WeTypeSpec.UdpPrefix, StringComparison.Ordinal))
                continue;

            var keyBytes = Encoding.Latin1.GetBytes(key);
            if (!WeTypeKeyCodec.TryParseIndexKey(
                    keyBytes, variant, out var pinyin, out var word, out var keyFrequency, out var id))
                continue;

            var frequency = variant == WeTypeVariant.Windows
                ? keyFrequency
                : ReadMacIndexFrequency(stored);
            var identity = WeTypeKeyCodec.BuildIndexKey(pinyin, word, WeTypeVariant.MacOS, 0, 0);

            if (entries.TryGetValue(identity, out var existing) && existing.Frequency >= frequency)
                continue;
            entries[identity] = new IndexEntry(id, frequency, stored);
        }
        return entries;
    }

    private static int ReadMacIndexFrequency(byte[] stored) =>
        WeTypeValueCodec.TryParseIndexRecord(WeTypeValueCodec.Decode(stored), out var frequency)
            ? frequency
            : -1;

    private readonly record struct IndexEntry(uint Id, int Frequency, byte[] Stored);

    private static byte[] FindWordTemplate(
        IReadOnlyDictionary<string, byte[]> database, string prefix, int wordByteLength)
    {
        byte[]? fallback = null;
        foreach (var (key, stored) in database)
        {
            if (!key.StartsWith(prefix, StringComparison.Ordinal))
                continue;
            var decoded = WeTypeValueCodec.Decode(stored);
            if (!WeTypeValueCodec.TryParseWordRecord(decoded, out _, out _, out _, out _))
                continue;
            if (decoded[1] == wordByteLength)
                return decoded;
            fallback ??= decoded;
        }
        return fallback ?? [];
    }

    private static byte[] FindIndexTemplate(IReadOnlyDictionary<string, byte[]> database)
    {
        foreach (var (key, stored) in database)
        {
            if (!key.StartsWith(WeTypeSpec.UdpPrefix, StringComparison.Ordinal))
                continue;
            var decoded = WeTypeValueCodec.Decode(stored);
            if (WeTypeValueCodec.TryParseIndexRecord(decoded, out _))
                return decoded;
        }
        return [];
    }

    private static bool IsPersonalEntry(string key) =>
        key.StartsWith(WeTypeSpec.V2uPrefix, StringComparison.Ordinal) ||
        key.StartsWith(WeTypeSpec.UdpPrefix, StringComparison.Ordinal) ||
        key.StartsWith(WeTypeSpec.EnFePrefix, StringComparison.Ordinal);

    private static string NormalizePinyin(string pinyin) =>
        pinyin.Replace(' ', ',').Replace('\'', ',').Trim(',');

    private static string CreateBackup(string databaseDirectory)
    {
        var parent = Path.GetDirectoryName(databaseDirectory)
                     ?? throw new InvalidOperationException($"无法确定词库父目录：{databaseDirectory}");
        var name = Path.GetFileName(databaseDirectory);
        var stamp = DateTime.Now.ToString("yyyyMMdd_HHmmss");
        var backup = Path.Combine(parent, $"{name}_backup_{stamp}");
        var suffix = 1;
        while (Directory.Exists(backup))
            backup = Path.Combine(parent, $"{name}_backup_{stamp}_{suffix++}");

        Directory.CreateDirectory(backup);
        // LOCK 已被本进程独占打开，备份/回滚都不能动它
        foreach (var file in Directory.EnumerateFiles(databaseDirectory).Where(f => !IsLockFile(f)))
            File.Copy(file, Path.Combine(backup, Path.GetFileName(file)), overwrite: true);
        return backup;
    }

    private static void RestoreBackup(string databaseDirectory, string backupDirectory)
    {
        try
        {
            foreach (var file in Directory.EnumerateFiles(databaseDirectory).Where(f => !IsLockFile(f)))
                File.Delete(file);
            foreach (var file in Directory.EnumerateFiles(backupDirectory))
                File.Copy(file, Path.Combine(databaseDirectory, Path.GetFileName(file)), overwrite: true);
        }
        catch
        {
            // 回滚失败时保留备份目录，避免进一步破坏用户数据。
        }
    }

    private static bool IsLockFile(string path) =>
        string.Equals(Path.GetFileName(path), WeTypeLock.FileName, StringComparison.OrdinalIgnoreCase);
}