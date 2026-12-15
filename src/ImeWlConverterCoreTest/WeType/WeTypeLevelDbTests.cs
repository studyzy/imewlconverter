#nullable enable
using System;
using System.Buffers.Binary;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using ImeWlConverter.Formats.WeType;
using Xunit;

namespace Studyzy.IMEWLConverter.Test.WeType;

/// <summary>最小 LevelDB 读写器的单元测试（合成 SSTable + WAL）。</summary>
public class WeTypeLevelDbTests : IDisposable
{
    private readonly string _dir;

    public WeTypeLevelDbTests()
    {
        _dir = Path.Combine(Path.GetTempPath(), "wetype-ldb-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(_dir);
    }

    public void Dispose()
    {
        try { Directory.Delete(_dir, recursive: true); } catch { /* ignore */ }
    }

    [Fact]
    public void ReadLog_ReassemblesWriteBatch()
    {
        var log = Path.Combine(_dir, "000001.log");
        File.WriteAllBytes(log, []);
        var key = Encoding.ASCII.GetBytes("!v2u!a");
        var value = new byte[] { 1, 2, 3 };
        LevelDbWriter.AppendLog(log, LevelDbWriter.EncodeBatch(5, [(key, value)]));

        var entries = LevelDbReader.ReadLog(log).ToList();

        Assert.Single(entries);
        Assert.Equal(key, entries[0].Key);
        Assert.Equal(5u, (uint)entries[0].Seq);
        Assert.Equal(value, entries[0].Value);
    }

    [Fact]
    public void AppendLog_WritesRecordHeaderIdenticalToLevelDb()
    {
        var log = Path.Combine(_dir, "000001.log");
        File.WriteAllBytes(log, []);
        var key = Encoding.ASCII.GetBytes("!v2u!a");
        LevelDbWriter.AppendLog(log, LevelDbWriter.EncodeBatch(5, [(key, new byte[] { 1, 2, 3 })]));

        var bytes = File.ReadAllBytes(log);

        // 期望头由独立 CRC32C 实现算出：CRC 覆盖 FULL(0x01) + 24 字节 payload，
        // 不含物理记录头里的长度字段。断言逐字节可防住 CRC 覆盖范围回归。
        Assert.Equal(new byte[] { 0xFA, 0xE4, 0x12, 0xA9, 0x18, 0x00, 0x01 }, bytes[..7]);
        Assert.Equal(31, bytes.Length);
    }

    [Fact]
    public void ReadDatabase_LatestSequenceWins_AndDeletionRemovesKey()
    {
        var log = Path.Combine(_dir, "000001.log");
        File.WriteAllBytes(log, []);
        var key = Encoding.ASCII.GetBytes("!v2u!a");

        LevelDbWriter.AppendLog(log, LevelDbWriter.EncodeBatch(5, [(key, new byte[] { 1 })]));
        LevelDbWriter.AppendLog(log, LevelDbWriter.EncodeBatch(6, [(key, new byte[] { 2 })]));

        var db = LevelDbReader.ReadDatabase(_dir);
        Assert.Equal(new byte[] { 2 }, db["!v2u!a"]);
        Assert.Equal(6u, (uint)LevelDbReader.MaxSequence(_dir));

        LevelDbWriter.AppendLog(log, LevelDbWriter.EncodeBatch(7, [(key, null)]));
        Assert.False(LevelDbReader.ReadDatabase(_dir).ContainsKey("!v2u!a"));
    }

    [Fact]
    public void ReadTable_ParsesSyntheticSstable()
    {
        var path = Path.Combine(_dir, "000005.ldb");
        File.WriteAllBytes(path, BuildTable(
            ("aaa", 3, 1, "A"),
            ("bbb", 4, 1, "B")));

        var entries = LevelDbReader.ReadTable(path).ToList();

        Assert.Equal(2, entries.Count);
        Assert.Equal("aaa", Encoding.ASCII.GetString(entries[0].Key));
        Assert.Equal(3u, (uint)entries[0].Seq);
        Assert.Equal("A", Encoding.UTF8.GetString(entries[0].Value));
        Assert.Equal("bbb", Encoding.ASCII.GetString(entries[1].Key));
    }

    // ---------------------------------------------------------------- 合成 SSTable

    private static byte[] BuildTable(params (string Key, ulong Seq, int Type, string Value)[] entries)
    {
        var dataBlock = BuildBlock(entries.Select(e =>
        {
            var userKey = Encoding.UTF8.GetBytes(e.Key);
            var internalKey = new byte[userKey.Length + 8];
            userKey.CopyTo(internalKey, 0);
            BinaryPrimitives.WriteUInt64LittleEndian(
                internalKey.AsSpan(userKey.Length), (e.Seq << 8) | (uint)e.Type);
            return (internalKey, Encoding.UTF8.GetBytes(e.Value));
        }));

        var lastKey = BuildInternalKey(entries[^1].Key, entries[^1].Seq, entries[^1].Type);
        var indexBlock = BuildBlock([(lastKey, EncodeHandle(0, dataBlock.Length))]);

        using var buffer = new MemoryStream();
        buffer.Write(dataBlock);
        buffer.Write([0, 0, 0, 0, 0]); // data block trailer: no compression + crc placeholder

        var indexOffset = buffer.Length;
        buffer.Write(indexBlock);
        buffer.Write([0, 0, 0, 0, 0]); // index block trailer

        var footer = new byte[48];
        var pos = 0;
        WriteVarint(footer, ref pos, 0);          // metaindex offset
        WriteVarint(footer, ref pos, 0);          // metaindex size
        WriteVarint(footer, ref pos, (int)indexOffset);
        WriteVarint(footer, ref pos, indexBlock.Length);
        BinaryPrimitives.WriteUInt64LittleEndian(footer.AsSpan(40), 0xDB4775248B80FB57);
        buffer.Write(footer);

        return buffer.ToArray();
    }

    private static byte[] BuildBlock(IEnumerable<(byte[] Key, byte[] Value)> entries)
    {
        using var buffer = new MemoryStream();
        foreach (var (key, value) in entries)
        {
            WriteVarint(buffer, 0); // shared
            WriteVarint(buffer, key.Length);
            WriteVarint(buffer, value.Length);
            buffer.Write(key);
            buffer.Write(value);
        }

        Span<byte> tail = stackalloc byte[8];
        BinaryPrimitives.WriteUInt32LittleEndian(tail, 0); // restart offset
        BinaryPrimitives.WriteUInt32LittleEndian(tail[4..], 1); // restart count
        buffer.Write(tail);
        return buffer.ToArray();
    }

    private static byte[] BuildInternalKey(string key, ulong seq, int type)
    {
        var userKey = Encoding.UTF8.GetBytes(key);
        var internalKey = new byte[userKey.Length + 8];
        userKey.CopyTo(internalKey, 0);
        BinaryPrimitives.WriteUInt64LittleEndian(
            internalKey.AsSpan(userKey.Length), (seq << 8) | (uint)type);
        return internalKey;
    }

    private static byte[] EncodeHandle(int offset, int size)
    {
        using var buffer = new MemoryStream();
        WriteVarint(buffer, offset);
        WriteVarint(buffer, size);
        return buffer.ToArray();
    }

    private static void WriteVarint(Stream stream, int value)
    {
        var v = (uint)value;
        while (v >= 0x80)
        {
            stream.WriteByte((byte)(v | 0x80));
            v >>= 7;
        }
        stream.WriteByte((byte)v);
    }

    private static void WriteVarint(byte[] buffer, ref int pos, int value)
    {
        var v = (uint)value;
        while (v >= 0x80)
        {
            buffer[pos++] = (byte)(v | 0x80);
            v >>= 7;
        }
        buffer[pos++] = (byte)v;
    }
}