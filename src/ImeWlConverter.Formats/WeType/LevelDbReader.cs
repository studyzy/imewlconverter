using System.Buffers.Binary;
using System.Linq;
using System.Text;

namespace ImeWlConverter.Formats.WeType;

/// <summary>最小 LevelDB 读取器：SSTable（.ldb/.sst）+ 写前日志（.log）。</summary>
internal static class LevelDbReader
{
    private const ulong TableMagic = 0xDB4775248B80FB57;
    private const int FooterSize = 48;
    private const int BlockTrailerSize = 5;

    public static IReadOnlyDictionary<string, byte[]> ReadDatabase(string directory)
    {
        var latest = new Dictionary<string, (ulong Seq, int Type, byte[] Value)>(StringComparer.Ordinal);

        foreach (var path in Enumerate(directory, ".ldb", ".sst"))
        {
            foreach (var (key, seq, type, value) in ReadTable(path))
            {
                var name = Encoding.Latin1.GetString(key);
                if (!latest.TryGetValue(name, out var current) || seq > current.Seq)
                    latest[name] = (seq, type, value);
            }
        }

        foreach (var path in Enumerate(directory, ".log"))
        {
            foreach (var (key, seq, type, value) in ReadLog(path))
            {
                var name = Encoding.Latin1.GetString(key);
                if (!latest.TryGetValue(name, out var current) || seq >= current.Seq)
                    latest[name] = (seq, type, value);
            }
        }

        var result = new Dictionary<string, byte[]>(StringComparer.Ordinal);
        foreach (var (key, entry) in latest)
        {
            if (entry.Type == 1)
                result[key] = entry.Value;
        }
        return result;
    }

    public static ulong MaxSequence(string directory)
    {
        ulong max = 0;
        foreach (var path in Enumerate(directory, ".ldb", ".sst"))
        {
            foreach (var (_, seq, _, _) in ReadTable(path))
                if (seq > max) max = seq;
        }
        foreach (var path in Enumerate(directory, ".log"))
        {
            foreach (var (_, seq, _, _) in ReadLog(path))
                if (seq > max) max = seq;
        }
        return max;
    }

    public static IEnumerable<(byte[] Key, ulong Seq, int Type, byte[] Value)> ReadTable(string path)
    {
        using var stream = File.OpenRead(path);
        if (stream.Length < FooterSize)
            yield break;

        stream.Seek(stream.Length - FooterSize, SeekOrigin.Begin);
        var footer = new byte[FooterSize];
        stream.ReadExactly(footer);

        var magic = BinaryPrimitives.ReadUInt64LittleEndian(footer.AsSpan(FooterSize - 8));
        if (magic != TableMagic)
            throw new InvalidDataException($"{path}: 不是有效的 LevelDB SSTable（magic 不匹配）");

        var pos = 0;
        _ = ReadVarint(footer, ref pos); // metaindex offset
        _ = ReadVarint(footer, ref pos); // metaindex size
        var indexOffset = ReadVarint(footer, ref pos);
        var indexSize = ReadVarint(footer, ref pos);

        var indexBlock = ReadBlock(stream, indexOffset, indexSize);
        foreach (var (_, value) in ParseBlock(indexBlock))
        {
            var p = 0;
            var offset = ReadVarint(value, ref p);
            var size = ReadVarint(value, ref p);
            var block = ReadBlock(stream, offset, size);
            foreach (var (internalKey, blockValue) in ParseBlock(block))
            {
                var (userKey, seq, type) = ParseInternalKey(internalKey);
                yield return (userKey, seq, type, blockValue);
            }
        }
    }

    public static IEnumerable<(byte[] Key, ulong Seq, int Type, byte[] Value)> ReadLog(string path)
    {
        var data = File.ReadAllBytes(path);
        var pending = Array.Empty<byte>();
        var pos = 0;

        while (pos < data.Length)
        {
            var blockLeft = 32768 - pos % 32768;
            if (blockLeft < 7)
            {
                pos += blockLeft;
                continue;
            }

            if (pos + 7 > data.Length)
                break;

            var length = BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan(pos + 4, 2));
            var recordType = data[pos + 6];
            pos += 7;

            if (length == 0 && recordType == 0)
            {
                pos += blockLeft - 7;
                continue;
            }

            var payload = data.AsSpan(pos, length).ToArray();
            pos += length;

            switch (recordType)
            {
                case 1:
                    foreach (var item in ParseBatch(payload))
                        yield return item;
                    pending = [];
                    break;
                case 2:
                    pending = payload;
                    break;
                case 3:
                    pending = Concat(pending, payload);
                    break;
                case 4:
                    foreach (var item in ParseBatch(Concat(pending, payload)))
                        yield return item;
                    pending = [];
                    break;
            }
        }
    }

    private static IEnumerable<(byte[] Key, ulong Seq, int Type, byte[] Value)> ParseBatch(byte[] payload)
    {
        if (payload.Length < 12)
            yield break;

        var sequence = BinaryPrimitives.ReadUInt64LittleEndian(payload);
        var count = BinaryPrimitives.ReadUInt32LittleEndian(payload.AsSpan(8, 4));
        var pos = 12;
        var current = sequence;

        for (var i = 0; i < count && pos < payload.Length; i++)
        {
            var tag = payload[pos++];
            var keyLength = ReadVarint(payload, ref pos);
            var key = payload.AsSpan(pos, keyLength).ToArray();
            pos += keyLength;

            if (tag == 1)
            {
                var valueLength = ReadVarint(payload, ref pos);
                var value = payload.AsSpan(pos, valueLength).ToArray();
                pos += valueLength;
                yield return (key, current, 1, value);
            }
            else if (tag == 0)
            {
                yield return (key, current, 0, []);
            }
            else
            {
                yield break;
            }
            current++;
        }
    }

    private static byte[] ReadBlock(Stream stream, long offset, int size)
    {
        stream.Seek(offset, SeekOrigin.Begin);
        var content = new byte[size];
        stream.ReadExactly(content);
        var trailer = new byte[BlockTrailerSize];
        stream.ReadExactly(trailer);

        return trailer[0] switch
        {
            0 => content,
            1 => Snappy.Decompress(content),
            _ => throw new InvalidDataException($"不支持的 LevelDB 块压缩类型：{trailer[0]}")
        };
    }

    private static IEnumerable<(byte[] Key, byte[] Value)> ParseBlock(byte[] content)
    {
        if (content.Length < 4)
            yield break;

        var restartCount = BinaryPrimitives.ReadUInt32LittleEndian(content.AsSpan(content.Length - 4));
        var end = content.Length - 4 - (int)restartCount * 4;
        var pos = 0;
        var key = Array.Empty<byte>();

        while (pos < end)
        {
            var shared = ReadVarint(content, ref pos);
            var nonShared = ReadVarint(content, ref pos);
            var valueLength = ReadVarint(content, ref pos);

            var nextKey = new byte[shared + nonShared];
            key.AsSpan(0, shared).CopyTo(nextKey);
            content.AsSpan(pos, nonShared).CopyTo(nextKey.AsSpan(shared));
            pos += nonShared;
            key = nextKey;

            yield return (key, content.AsSpan(pos, valueLength).ToArray());
            pos += valueLength;
        }
    }

    private static (byte[] UserKey, ulong Seq, int Type) ParseInternalKey(byte[] internalKey)
    {
        if (internalKey.Length < 8)
            throw new InvalidDataException("LevelDB 内部键长度不足");
        var tag = BinaryPrimitives.ReadUInt64LittleEndian(internalKey.AsSpan(internalKey.Length - 8));
        return (internalKey[..^8], tag >> 8, (int)(tag & 0xFF));
    }

    private static IEnumerable<string> Enumerate(string directory, params string[] extensions) =>
        Directory.EnumerateFiles(directory)
            .Where(path => extensions.Any(ext =>
                path.EndsWith(ext, StringComparison.OrdinalIgnoreCase)))
            .OrderBy(path => path, StringComparer.Ordinal);

    private static int ReadVarint(ReadOnlySpan<byte> data, ref int pos)
    {
        var result = 0;
        var shift = 0;
        while (true)
        {
            var b = data[pos++];
            result |= (b & 0x7F) << shift;
            if ((b & 0x80) == 0)
                return result;
            shift += 7;
        }
    }

    private static byte[] Concat(byte[] a, byte[] b)
    {
        var result = new byte[a.Length + b.Length];
        a.CopyTo(result, 0);
        b.CopyTo(result, a.Length);
        return result;
    }
}