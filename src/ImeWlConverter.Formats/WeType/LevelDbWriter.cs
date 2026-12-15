using System.Buffers.Binary;
using System.Linq;

namespace ImeWlConverter.Formats.WeType;

/// <summary>
/// 向 LevelDB 的写前日志（.log）追加 WriteBatch。
/// LevelDB 打开时会重放所有存活日志，因此无需改写 SSTable / MANIFEST。
/// </summary>
internal static class LevelDbWriter
{
    private const int BlockSize = 32768;
    private const byte TypeFull = 1;
    private const byte TypeFirst = 2;
    private const byte TypeMiddle = 3;
    private const byte TypeLast = 4;

    public static byte[] EncodeBatch(
        ulong sequence, IReadOnlyList<(byte[] Key, byte[]? Value)> entries)
    {
        using var buffer = new MemoryStream();
        Span<byte> header = stackalloc byte[12];
        BinaryPrimitives.WriteUInt64LittleEndian(header, sequence);
        BinaryPrimitives.WriteUInt32LittleEndian(header[8..], (uint)entries.Count);
        buffer.Write(header);

        foreach (var (key, value) in entries)
        {
            if (value is null)
            {
                buffer.WriteByte(0);
                WriteVarint(buffer, (uint)key.Length);
                buffer.Write(key);
            }
            else
            {
                buffer.WriteByte(1);
                WriteVarint(buffer, (uint)key.Length);
                buffer.Write(key);
                WriteVarint(buffer, (uint)value.Length);
                buffer.Write(value);
            }
        }

        return buffer.ToArray();
    }

    public static void AppendLog(string path, byte[] payload)
    {
        using var stream = new FileStream(path, FileMode.Append, FileAccess.Write, FileShare.Read);
        var position = stream.Length;
        var remaining = payload.AsSpan();
        var first = true;
        var header = new byte[7];
        var written = new byte[7];

        while (first || remaining.Length > 0)
        {
            var blockLeft = BlockSize - (int)(position % BlockSize);
            if (blockLeft < 7)
            {
                stream.Write(new byte[blockLeft]);
                position += blockLeft;
                continue;
            }

            var take = Math.Min(remaining.Length, blockLeft - 7);
            var chunk = remaining[..take];
            remaining = remaining[take..];

            byte recordType;
            if (first && remaining.Length == 0)
                recordType = TypeFull;
            else if (first)
                recordType = TypeFirst;
            else if (remaining.Length > 0)
                recordType = TypeMiddle;
            else
                recordType = TypeLast;

            Array.Clear(header);
            BinaryPrimitives.WriteUInt16LittleEndian(header.AsSpan(4, 2), (ushort)chunk.Length);
            header[6] = recordType;
            var crc = Crc32C.Mask(Crc32C.Compute(Concat(header, chunk)));

            BinaryPrimitives.WriteUInt32LittleEndian(written, crc);
            BinaryPrimitives.WriteUInt16LittleEndian(written.AsSpan(4, 2), (ushort)chunk.Length);
            written[6] = recordType;

            stream.Write(written);
            stream.Write(chunk);
            position += 7 + take;
            first = false;
        }
    }

    /// <summary>选择当前 WAL：文件名最大的 .log。</summary>
    public static string CurrentLog(string directory)
    {
        var logs = Directory.EnumerateFiles(directory, "*.log")
            .OrderBy(path => path, StringComparer.Ordinal)
            .ToList();
        if (logs.Count == 0)
            throw new FileNotFoundException($"目录中没有 .log 文件：{directory}");
        return logs[^1];
    }

    private static void WriteVarint(Stream stream, uint value)
    {
        while (value >= 0x80)
        {
            stream.WriteByte((byte)(value | 0x80));
            value >>= 7;
        }
        stream.WriteByte((byte)value);
    }

    private static byte[] Concat(ReadOnlySpan<byte> a, ReadOnlySpan<byte> b)
    {
        var result = new byte[a.Length + b.Length];
        a.CopyTo(result);
        b.CopyTo(result.AsSpan(a.Length));
        return result;
    }
}