#nullable enable
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading.Tasks;
using ImeWlConverter.Abstractions.Enums;
using ImeWlConverter.Formats.WeType;
using Xunit;

namespace Studyzy.IMEWLConverter.Test.WeType;

/// <summary>微信输入法目录识别与导入器测试（合成 LevelDB，不含真实个人数据）。</summary>
public class WeTypeImporterTests : IDisposable
{
    private readonly string _root;

    public WeTypeImporterTests()
    {
        _root = Path.Combine(Path.GetTempPath(), "wetype-import-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(_root);
    }

    public void Dispose()
    {
        try { Directory.Delete(_root, recursive: true); } catch { /* ignore */ }
    }

    [Fact]
    public void Resolve_MacRoot_FindsAccountDirectory()
    {
        var dbDir = CreateDatabase(Path.Combine(_root, "userDict", "v5", "123456"));

        var resolved = WeTypePathResolver.ResolveDatabaseDirectories(_root);

        Assert.Single(resolved);
        Assert.Equal(dbDir, resolved[0]);
    }

    [Fact]
    public void Resolve_WindowsRoot_FindsAccountDirectory()
    {
        var dbDir = CreateDatabase(Path.Combine(_root, "DictDir2", "v5", "987654"));

        var resolved = WeTypePathResolver.ResolveDatabaseDirectories(_root);

        Assert.Single(resolved);
        Assert.Equal(dbDir, resolved[0]);
    }

    [Fact]
    public void ResolveExport_RootWithHotWord_PicksAccountDirectory()
    {
        CreateDatabase(Path.Combine(_root, "DictDir2", "user_hot_word"));
        var account = CreateDatabase(Path.Combine(_root, "DictDir2", "v5", "987654"));

        Assert.Equal(account, WeTypePathResolver.ResolveExportDirectory(_root));
    }

    [Fact]
    public void ResolveMultiple_ForExport_Throws()
    {
        CreateDatabase(Path.Combine(_root, "userDict", "v5", "111"));
        CreateDatabase(Path.Combine(_root, "userDict", "v5", "222"));

        Assert.Throws<InvalidOperationException>(
            () => WeTypePathResolver.ResolveExportDirectory(_root));
    }

    [Fact]
    public async Task Import_MacOS_PrefersV2uCount_AndKeepsIndexCandidates()
    {
        var dbDir = CreateDatabase(Path.Combine(_root, "userDict", "v5", "123456"));
        AddEntry(dbDir, Encoding.UTF8.GetBytes("!v2u!ni,hao"), BuildWordValue("你好", 10));
        AddEntry(dbDir, Encoding.UTF8.GetBytes("!u_d_v_p!ni,hao\u0001你好"), BuildIndexValue(5));
        AddEntry(dbDir, Encoding.UTF8.GetBytes("!u_d_v_p!ni,hao\u0001拟好"), BuildIndexValue(3));

        var result = await new WeTypeImporter().ImportDirectoryAsync(dbDir);

        Assert.Equal(2, result.Entries.Count);
        var good = result.Entries.Single(e => e.Word == "你好");
        var alternative = result.Entries.Single(e => e.Word == "拟好");
        Assert.Equal(10, good.Rank);
        Assert.Equal(3, alternative.Rank);
        Assert.Equal("ni", good.Code!.Segments[0][0]);
        Assert.Equal("hao", good.Code!.Segments[1][0]);
        Assert.Equal(CodeType.Pinyin, good.CodeType);
    }

    [Fact]
    public async Task Import_English_HasNoCode()
    {
        var dbDir = CreateDatabase(Path.Combine(_root, "userDict", "v5", "123456"));
        AddEntry(dbDir, Encoding.UTF8.GetBytes("!en_fe!hello"), BuildWordValue("Hello", 2));

        var result = await new WeTypeImporter().ImportDirectoryAsync(dbDir);

        var entry = Assert.Single(result.Entries);
        Assert.Equal("Hello", entry.Word);
        Assert.Equal(2, entry.Rank);
        Assert.Equal(CodeType.NoCode, entry.CodeType);
        Assert.Null(entry.Code);
    }

    [Fact]
    public async Task Import_Windows_ReadsFrequencyFromKeyTail()
    {
        var dbDir = CreateDatabase(Path.Combine(_root, "DictDir2", "v5", "987654"));
        var key = WeTypeKeyCodec.BuildIndexKey("ni,hao", "你好", WeTypeVariant.Windows, 9, 42);
        AddEntry(dbDir, Encoding.Latin1.GetBytes(key), BuildIndexValue(0));

        var result = await new WeTypeImporter().ImportDirectoryAsync(dbDir);

        var entry = Assert.Single(result.Entries);
        Assert.Equal("你好", entry.Word);
        Assert.Equal(9, entry.Rank);
        Assert.Equal("ni", entry.Code!.Segments[0][0]);
    }

    // ---------------------------------------------------------------- 测试库构造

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
        var payload = LevelDbWriter.EncodeBatch(
            LevelDbReader.MaxSequence(dbDir) + 1,
            [(key, value)]);
        LevelDbWriter.AppendLog(log, payload);
    }

    private static byte[] BuildWordValue(string word, uint count) =>
        WeTypeValueCodec.BuildWordValue(null, word, count, 1_700_000_000);

    private static byte[] BuildIndexValue(int frequency) =>
        WeTypeValueCodec.BuildIndexValue(frequency, null);
}