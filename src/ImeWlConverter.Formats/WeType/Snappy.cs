namespace ImeWlConverter.Formats.WeType;

/// <summary>纯托管 Snappy 原始块解压（仅 LevelDB 读取需要）。</summary>
internal static class Snappy
{
    public static byte[] Decompress(ReadOnlySpan<byte> data)
    {
        if (data.IsEmpty)
            return [];

        var (length, pos) = ReadVarint(data, 0);
        var output = new List<byte>(length);
        var n = data.Length;

        while (pos < n)
        {
            var tag = data[pos++];
            switch (tag & 0x03)
            {
                case 0: // literal
                    {
                        var len = tag >> 2;
                        if (len < 60)
                        {
                            len += 1;
                        }
                        else
                        {
                            var extra = len - 59;
                            len = (int)ReadLittleEndian(data.Slice(pos, extra)) + 1;
                            pos += extra;
                        }
                        output.AddRange(data.Slice(pos, len).ToArray());
                        pos += len;
                        break;
                    }
                case 1:
                    {
                        var len = ((tag >> 2) & 0x07) + 4;
                        var offset = ((tag >> 5) << 8) | data[pos++];
                        Copy(output, offset, len);
                        break;
                    }
                case 2:
                    {
                        var len = (tag >> 2) + 1;
                        var offset = (int)ReadLittleEndian(data.Slice(pos, 2));
                        pos += 2;
                        Copy(output, offset, len);
                        break;
                    }
                default:
                    {
                        var len = (tag >> 2) + 1;
                        var offset = (int)ReadLittleEndian(data.Slice(pos, 4));
                        pos += 4;
                        Copy(output, offset, len);
                        break;
                    }
            }
        }

        if (output.Count != length)
            throw new InvalidDataException($"Snappy 解压长度不匹配：{output.Count} != {length}");
        return output.ToArray();
    }

    private static void Copy(List<byte> output, int offset, int length)
    {
        var start = output.Count - offset;
        if (start < 0)
            throw new InvalidDataException("Snappy 复制偏移越界");
        for (var i = 0; i < length; i++)
            output.Add(output[start + i]);
    }

    private static (int Value, int Position) ReadVarint(ReadOnlySpan<byte> data, int pos)
    {
        var result = 0;
        var shift = 0;
        while (true)
        {
            var b = data[pos++];
            result |= (b & 0x7F) << shift;
            if ((b & 0x80) == 0)
                return (result, pos);
            shift += 7;
        }
    }

    private static uint ReadLittleEndian(ReadOnlySpan<byte> data)
    {
        uint value = 0;
        for (var i = 0; i < data.Length; i++)
            value |= (uint)data[i] << (8 * i);
        return value;
    }
}