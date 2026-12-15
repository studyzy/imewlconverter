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
/// 微信输入法（WeType）个人词库导入器。
/// 读取 LevelDB 中的 !v2u!（词 + 词频）、!u_d_v_p!（多候选索引）与 !en_fe!（英文词）。
/// </summary>
[FormatPlugin("wetype", "微信输入法（WeType）", 170, IsBinary = true, IsDirectory = true, FileExtension = "")]
public sealed partial class WeTypeImporter : IDirectoryFormatImporter
{
    public Task<ImportResult> ImportAsync(
        Stream input, ImportOptions? options = null, CancellationToken ct = default) =>
        throw new NotSupportedException("微信输入法词库是目录型格式，请使用目录导入");

    public Task<ImportResult> ImportDirectoryAsync(
        string directory, ImportOptions? options = null, CancellationToken ct = default)
    {
        var databaseDirectories = WeTypePathResolver.ResolveDatabaseDirectories(directory);
        var chinese = new Dictionary<(string Pinyin, string Word), int>();
        var english = new Dictionary<string, int>(StringComparer.Ordinal);
        var errors = new List<string>();

        foreach (var dbDirectory in databaseDirectories)
        {
            ct.ThrowIfCancellationRequested();
            var database = LevelDbReader.ReadDatabase(dbDirectory);
            var variant = WeTypeKeyCodec.DetectVariant(
                database.Keys.Select(Encoding.Latin1.GetBytes), dbDirectory);

            ReadV2uRecords(database, chinese, errors);
            ReadIndexRecords(database, variant, chinese, errors);
            ReadEnglishRecords(database, english, errors);
        }

        var entries = new List<WordEntry>(chinese.Count + english.Count);

        foreach (var ((pinyin, word), rank) in chinese)
        {
            var segments = pinyin.Split(',', StringSplitOptions.RemoveEmptyEntries);
            if (segments.Length == 0)
            {
                errors.Add($"拼音为空：{word}");
                continue;
            }

            entries.Add(new WordEntry
            {
                Word = word,
                CodeType = CodeType.Pinyin,
                Code = WordCode.FromSingle(segments),
                Rank = rank,
            });
        }

        foreach (var (word, rank) in english)
        {
            entries.Add(new WordEntry
            {
                Word = word,
                CodeType = CodeType.NoCode,
                Code = null,
                Rank = rank,
            });
        }

        return Task.FromResult(new ImportResult
        {
            Entries = entries,
            ErrorCount = errors.Count,
            Errors = errors,
        });
    }

    private static void ReadV2uRecords(
        IReadOnlyDictionary<string, byte[]> database,
        Dictionary<(string, string), int> chinese,
        List<string> errors)
    {
        foreach (var (key, stored) in database)
        {
            var keyBytes = Encoding.Latin1.GetBytes(key);
            if (!WeTypeKeyCodec.TryParseV2uKey(keyBytes, out var pinyin))
                continue;

            var decoded = WeTypeValueCodec.Decode(stored);
            if (!WeTypeValueCodec.TryParseWordRecord(decoded, out var word, out var count, out _, out _))
            {
                errors.Add($"无法解析 !v2u! 记录：{pinyin}");
                continue;
            }

            MergeMax(chinese, (pinyin, word), ToRank(count));
        }
    }

    private static void ReadIndexRecords(
        IReadOnlyDictionary<string, byte[]> database,
        WeTypeVariant variant,
        Dictionary<(string, string), int> chinese,
        List<string> errors)
    {
        foreach (var (key, stored) in database)
        {
            var keyBytes = Encoding.Latin1.GetBytes(key);
            if (!keyBytes.AsSpan().StartsWith(Encoding.ASCII.GetBytes(WeTypeSpec.UdpPrefix)))
                continue;

            if (!WeTypeKeyCodec.TryParseIndexKey(
                    keyBytes, variant, out var pinyin, out var word, out var keyFrequency, out _))
            {
                errors.Add("无法解析 !u_d_v_p! 键");
                continue;
            }

            var frequency = variant == WeTypeVariant.Windows
                ? keyFrequency
                : ReadIndexValueFrequency(stored);

            // v2u 的词频是拼音级计数，优先保留；索引条目只补缺。
            chinese.TryAdd((pinyin, word), Math.Clamp(frequency, 0, byte.MaxValue));
        }
    }

    private static void ReadEnglishRecords(
        IReadOnlyDictionary<string, byte[]> database,
        Dictionary<string, int> english,
        List<string> errors)
    {
        foreach (var (key, stored) in database)
        {
            var keyBytes = Encoding.Latin1.GetBytes(key);
            if (!WeTypeKeyCodec.TryParseEnFeKey(keyBytes, out var keyWord))
                continue;

            var decoded = WeTypeValueCodec.Decode(stored);
            if (!WeTypeValueCodec.TryParseWordRecord(decoded, out var word, out var count, out _, out _))
            {
                errors.Add($"无法解析 !en_fe! 记录：{keyWord}");
                continue;
            }

            MergeMax(english, word, ToRank(count));
        }
    }

    private static int ReadIndexValueFrequency(byte[] stored)
    {
        var decoded = WeTypeValueCodec.Decode(stored);
        return WeTypeValueCodec.TryParseIndexRecord(decoded, out var frequency) ? frequency : 0;
    }

    private static int ToRank(uint value) => value > int.MaxValue ? int.MaxValue : (int)value;

    private static void MergeMax<TKey>(Dictionary<TKey, int> map, TKey key, int value)
        where TKey : notnull
    {
        if (map.TryGetValue(key, out var existing))
            map[key] = Math.Max(existing, value);
        else
            map[key] = value;
    }
}