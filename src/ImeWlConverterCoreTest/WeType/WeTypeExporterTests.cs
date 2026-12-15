#nullable enable
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading.Tasks;
using ImeWlConverter.Abstractions.Enums;
using ImeWlConverter.Abstractions.Models;
using ImeWlConverter.Abstractions.Options;
using ImeWlConverter.Abstractions.Results;
using ImeWlConverter.Formats.WeType;
using Xunit;

namespace Studyzy.IMEWLConverter.Test.WeType;

/// <summary>微信输入法导出器：合并/覆盖、英文分流、Windows 键尾部、备份与幂等。</summary>
public class WeTypeExporterTests : IDisposable
{
    private readonly string _root;

    public WeTypeExporterTests()
    {
        _root = Path.Combine(Path.GetTempPath(), "wetype-export-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(_root);
    }

    public void Dispose()
    {
        try { Directory.Delete(_root, recursive: true); } catch { /* ignore */ }
    }

    [Fact]
    public async Task Merge_KeepsHigherCount_AndAddsIndexCandidate()
    {
        var dbDir = CreateDatabase(Path.Combine(_root, "userDict", "v5", "1"));
        AddV2u(dbDir, "ni,hao", "你好", 10);
        AddIndexMac(dbDir, "ni,hao", "你好", 5);

        var result = await Export(dbDir,
            Chinese("你好", "ni hao", 5),
            Chinese("拟好", "ni hao", 3));

        Assert.Equal(2, result.EntryCount);
        var db = LevelDbReader.ReadDatabase(dbDir);
        var (word, count) = ReadV2u(db, "ni,hao")!.Value;
        Assert.Equal("你好", word);
        Assert.Equal(10u, count);
        Assert.Equal(5, ReadIndexFreqMac(db, "ni,hao", "你好"));
        Assert.Equal(3, ReadIndexFreqMac(db, "ni,hao", "拟好"));
    }

    [Fact]
    public async Task Merge_RaisesCount_WhenNewIsHigher()
    {
        var dbDir = CreateDatabase(Path.Combine(_root, "userDict", "v5", "1"));
        AddV2u(dbDir, "ni,hao", "你好", 2);

        await Export(dbDir, Chinese("你好", "ni hao", 20));

        var db = LevelDbReader.ReadDatabase(dbDir);
        Assert.Equal(20u, ReadV2u(db, "ni,hao")!.Value.Count);
    }

    [Fact]
    public async Task Merge_IsIdempotent()
    {
        var dbDir = CreateDatabase(Path.Combine(_root, "userDict", "v5", "1"));
        await Export(dbDir, Chinese("你好", "ni hao", 5), Chinese("拟好", "ni hao", 3));
        var sequence = LevelDbReader.MaxSequence(dbDir);

        await Export(dbDir, Chinese("你好", "ni hao", 5), Chinese("拟好", "ni hao", 3));

        Assert.Equal(sequence, LevelDbReader.MaxSequence(dbDir));
    }

    [Fact]
    public async Task Replace_RemovesOldPersonalEntries_ButKeepsStatistics()
    {
        var dbDir = CreateDatabase(Path.Combine(_root, "userDict", "v5", "1"));
        AddV2u(dbDir, "jiu,ci", "旧词", 5);
        AddIndexMac(dbDir, "jiu,ci", "旧词", 5);
        AddEntry(dbDir, Encoding.UTF8.GetBytes("!user_bigram2!keep"), [1, 2, 3]);

        await new WeTypeExporter().ExportDirectoryAsync(
            [Chinese("新词", "xin ci", 7)], dbDir,
            new ExportOptions { ExistingDataMode = ExistingDataMode.Replace });

        var db = LevelDbReader.ReadDatabase(dbDir);
        Assert.Null(ReadV2u(db, "jiu,ci"));
        Assert.DoesNotContain(db.Keys, k => k.StartsWith("!u_d_v_p!jiu,ci"));
        Assert.True(db.ContainsKey("!user_bigram2!keep"));
        Assert.Equal(7u, ReadV2u(db, "xin,ci")!.Value.Count);
    }

    [Fact]
    public async Task Export_English_WritesEnFe()
    {
        var dbDir = CreateDatabase(Path.Combine(_root, "userDict", "v5", "1"));

        await Export(dbDir, English("Hello", 2));

        var db = LevelDbReader.ReadDatabase(dbDir);
        Assert.True(db.ContainsKey("!en_fe!hello"));
        var decoded = WeTypeValueCodec.Decode(db["!en_fe!hello"]);
        Assert.True(WeTypeValueCodec.TryParseWordRecord(decoded, out var word, out var count, out _, out _));
        Assert.Equal("Hello", word);
        Assert.Equal(2u, count);
    }

    [Fact]
    public async Task Export_Windows_WritesIndexTail_AndNoV2u()
    {
        var dbDir = CreateDatabase(Path.Combine(_root, "DictDir2", "v5", "9"));

        await Export(dbDir, Chinese("你好", "ni hao", 9));

        var db = LevelDbReader.ReadDatabase(dbDir);
        Assert.DoesNotContain(db.Keys, k => k.StartsWith("!v2u!"));
        var indexKey = db.Keys.Single(k => k.StartsWith("!u_d_v_p!"));
        Assert.True(WeTypeKeyCodec.TryParseIndexKey(
            Encoding.Latin1.GetBytes(indexKey), WeTypeVariant.Windows,
            out var pinyin, out var word, out var frequency, out var id));
        Assert.Equal("ni,hao", pinyin);
        Assert.Equal("你好", word);
        Assert.Equal(9, frequency);
        Assert.NotEqual(0u, id);
    }

    [Fact]
    public async Task Export_ChineseWithoutPinyin_IsSkipped_InsteadOfWrittenAsEnglish()
    {
        var dbDir = CreateDatabase(Path.Combine(_root, "userDict", "v5", "1"));

        var result = await Export(dbDir, new WordEntry
        {
            Word = "你好",
            CodeType = CodeType.NoCode,
            Rank = 5,
        });

        Assert.Equal(0, result.EntryCount);
        Assert.Equal(1, result.ErrorCount);
        var db = LevelDbReader.ReadDatabase(dbDir);
        Assert.DoesNotContain(db.Keys, k => k.StartsWith("!en_fe!", StringComparison.Ordinal));
    }

    [Fact]
    public async Task Export_LockContention_ResolvesThenWrites()
    {
        var dbDir = CreateDatabase(Path.Combine(_root, "userDict", "v5", "1"));
        using var held = new FileStream(Path.Combine(dbDir, "LOCK"),
            FileMode.OpenOrCreate, FileAccess.ReadWrite, FileShare.None);
        var prompted = false;

        var result = await new WeTypeExporter().ExportDirectoryAsync(
            [Chinese("你好", "ni hao", 5)], dbDir,
            new ExportOptions
            {
                ResolveWriteLockContention = _ =>
                {
                    prompted = true;
                    held.Dispose(); // 模拟用户关闭输入法进程后释放 LOCK
                    return true;
                }
            });

        Assert.True(prompted);
        Assert.Equal(1, result.EntryCount);
        var db = LevelDbReader.ReadDatabase(dbDir);
        Assert.Equal("你好", ReadV2u(db, "ni,hao")!.Value.Word);
    }

    [Fact]
    public async Task Export_LockContention_UserCancels_DoesNotWrite()
    {
        var dbDir = CreateDatabase(Path.Combine(_root, "userDict", "v5", "1"));
        using var held = new FileStream(Path.Combine(dbDir, "LOCK"),
            FileMode.OpenOrCreate, FileAccess.ReadWrite, FileShare.None);

        await Assert.ThrowsAsync<InvalidOperationException>(() =>
            new WeTypeExporter().ExportDirectoryAsync(
                [Chinese("你好", "ni hao", 5)], dbDir,
                new ExportOptions { ResolveWriteLockContention = _ => false }));

        var db = LevelDbReader.ReadDatabase(dbDir);
        Assert.Null(ReadV2u(db, "ni,hao"));
    }

    [Fact]
    public async Task Export_CreatesBackupDirectory()
    {
        var dbDir = CreateDatabase(Path.Combine(_root, "userDict", "v5", "1"));

        await Export(dbDir, Chinese("你好", "ni hao", 5));

        var backups = Directory.GetDirectories(Path.GetDirectoryName(dbDir)!, "*_backup_*");
        Assert.Single(backups);
        Assert.True(File.Exists(Path.Combine(backups[0], "000001.log")));
    }

    // ---------------------------------------------------------------- 辅助

    private static Task<ExportResult> Export(string dbDir, params WordEntry[] entries) =>
        new WeTypeExporter().ExportDirectoryAsync(entries, dbDir, new ExportOptions());

    private static WordEntry Chinese(string word, string pinyin, int rank) => new()
    {
        Word = word,
        CodeType = CodeType.Pinyin,
        Code = WordCode.FromSingle(pinyin.Split(' ')),
        Rank = rank,
    };

    private static WordEntry English(string word, int rank) => new()
    {
        Word = word,
        CodeType = CodeType.NoCode,
        Rank = rank,
    };

    private string CreateDatabase(string dir)
    {
        Directory.CreateDirectory(dir);
        File.WriteAllText(Path.Combine(dir, "CURRENT"), "MANIFEST-000001\n");
        File.WriteAllBytes(Path.Combine(dir, "000001.log"), []);
        return dir;
    }

    private static void AddEntry(string dbDir, byte[] key, byte[] value)
    {
        var log = Path.Combine(dbDir, "000001.log");
        LevelDbWriter.AppendLog(log, LevelDbWriter.EncodeBatch(
            LevelDbReader.MaxSequence(dbDir) + 1, [(key, value)]));
    }

    private static void AddV2u(string dbDir, string pinyin, string word, uint count) =>
        AddEntry(dbDir, Encoding.UTF8.GetBytes("!v2u!" + pinyin),
            WeTypeValueCodec.BuildWordValue(null, word, count, 1));

    private static void AddIndexMac(string dbDir, string pinyin, string word, int frequency) =>
        AddEntry(dbDir,
            Encoding.UTF8.GetBytes($"!u_d_v_p!{pinyin}\u0001{word}"),
            WeTypeValueCodec.BuildIndexValue(frequency, null));

    private static (string Word, uint Count)? ReadV2u(
        IReadOnlyDictionary<string, byte[]> db, string pinyin)
    {
        if (!db.TryGetValue("!v2u!" + pinyin, out var stored))
            return null;
        var decoded = WeTypeValueCodec.Decode(stored);
        return WeTypeValueCodec.TryParseWordRecord(decoded, out var word, out var count, out _, out _)
            ? (word, count)
            : null;
    }

    private static string IndexKey(string pinyin, string word) =>
        Encoding.Latin1.GetString(Encoding.UTF8.GetBytes($"!u_d_v_p!{pinyin}\u0001{word}"));

    private static int? ReadIndexFreqMac(
        IReadOnlyDictionary<string, byte[]> db, string pinyin, string word)
    {
        var key = IndexKey(pinyin, word);
        if (!db.TryGetValue(key, out var stored))
            return null;
        var decoded = WeTypeValueCodec.Decode(stored);
        return WeTypeValueCodec.TryParseIndexRecord(decoded, out var frequency) ? frequency : null;
    }
}