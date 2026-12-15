using System.Buffers.Binary;
using System.Text;

namespace ImeWlConverter.Formats.WeType;

/// <summary>WeType 词条 value 的编解码（整体 +6 位移、固定尾部校验）。</summary>
internal static class WeTypeValueCodec
{
    public static byte[] Decode(ReadOnlySpan<byte> stored)
    {
        var result = new byte[stored.Length];
        for (var i = 0; i < stored.Length; i++)
            result[i] = (byte)((stored[i] - WeTypeSpec.ValueShift) & 0xFF);
        return result;
    }

    public static byte[] Encode(ReadOnlySpan<byte> plain)
    {
        var result = new byte[plain.Length];
        for (var i = 0; i < plain.Length; i++)
            result[i] = (byte)((plain[i] + WeTypeSpec.ValueShift) & 0xFF);
        return result;
    }

    /// <summary>校验解码后的记录是否满足固定 8 字节尾部。</summary>
    public static bool IsRecord(ReadOnlySpan<byte> decoded)
    {
        if (decoded.Length < 14)
            return false;
        if (!decoded[^4..].SequenceEqual(WeTypeSpec.FooterMagic[3..]))
            return false;
        if (!decoded[^7..^4].SequenceEqual(WeTypeSpec.FooterMagic[..3]))
            return false;
        return decoded[^8] == (byte)((decoded.Length - 14) & 0xFF);
    }

    /// <summary>解析 !v2u! / !en_fe! 的「词 + 计数 + 时间」记录。</summary>
    public static bool TryParseWordRecord(
        ReadOnlySpan<byte> decoded, out string word, out uint count, out uint timestamp, out uint secondary)
    {
        word = string.Empty;
        count = 0;
        timestamp = 0;
        secondary = 0;

        if (decoded.Length < 16 || decoded[0] != 0 || !IsRecord(decoded))
            return false;

        var wordLength = decoded[1];
        var wordOffset = decoded.Length - 8 - wordLength;
        if (wordOffset < 15)
            return false;

        try
        {
            word = Encoding.UTF8.GetString(decoded.Slice(wordOffset, wordLength));
        }
        catch (DecoderFallbackException)
        {
            return false;
        }

        count = BinaryPrimitives.ReadUInt32LittleEndian(decoded.Slice(3, 4));
        timestamp = BinaryPrimitives.ReadUInt32LittleEndian(decoded.Slice(7, 4));
        secondary = BinaryPrimitives.ReadUInt32LittleEndian(decoded.Slice(11, 4));
        return true;
    }

    /// <summary>解析 !u_d_v_p! 的词计数（解码后载荷第 2 字节）。</summary>
    public static bool TryParseIndexRecord(ReadOnlySpan<byte> decoded, out int frequency)
    {
        frequency = 0;
        if (decoded.Length < WeTypeSpec.IndexPayloadLength + 8 || decoded[0] != 1 || !IsRecord(decoded))
            return false;
        frequency = decoded[1];
        return true;
    }

    /// <summary>
    /// 构造 !v2u! / !en_fe! 记录：优先克隆同表模板（仅替换计数/时间/词面/长度），
    /// 无模板时使用 40 字节零统计区。
    /// </summary>
    public static byte[] BuildWordValue(ReadOnlySpan<byte> template, string word, uint count, uint timestamp)
    {
        var wordBytes = Encoding.UTF8.GetBytes(word);
        if (wordBytes.Length is 0 or > byte.MaxValue)
            throw new InvalidDataException($"词面长度超出一个字节：{wordBytes.Length}");

        byte[] body;
        if (template.Length >= 19 && IsRecord(template))
        {
            var oldWordLength = template[1];
            var bodyEnd = template.Length - 8 - oldWordLength;
            if (bodyEnd >= 11)
            {
                body = template[11..bodyEnd].ToArray();
                var delta = wordBytes.Length - oldWordLength;
                if (delta > 0)
                    Array.Resize(ref body, body.Length + delta);
                else if (delta < 0)
                    body = body[..Math.Max(0, body.Length + delta)];
            }
            else
            {
                body = new byte[WeTypeSpec.MinimalBodyLength];
            }
        }
        else
        {
            body = new byte[WeTypeSpec.MinimalBodyLength];
        }

        if (body.Length >= 4)
            body.AsSpan(0, 4).Clear(); // 副计数归零，避免继承模板的词频

        var decoded = new byte[11 + body.Length + wordBytes.Length + 8];
        decoded[0] = 0;
        decoded[1] = (byte)wordBytes.Length;
        decoded[2] = 0;
        BinaryPrimitives.WriteUInt32LittleEndian(decoded.AsSpan(3, 4), count);
        BinaryPrimitives.WriteUInt32LittleEndian(decoded.AsSpan(7, 4), timestamp);
        body.CopyTo(decoded, 11);
        wordBytes.CopyTo(decoded, 11 + body.Length);
        WriteFooter(decoded, 11 + body.Length + wordBytes.Length);

        return Encode(decoded);
    }

    /// <summary>构造 !u_d_v_p! 记录（65 字节载荷 + 尾部），词频写入载荷第 2 字节。</summary>
    public static byte[] BuildIndexValue(int frequency, ReadOnlySpan<byte> template)
    {
        byte[] payload;
        if (template.Length >= WeTypeSpec.IndexPayloadLength + 8 && IsRecord(template))
        {
            payload = template[..WeTypeSpec.IndexPayloadLength].ToArray();
        }
        else
        {
            payload = new byte[WeTypeSpec.IndexPayloadLength];
        }

        payload[0] = 1;
        payload[1] = (byte)Math.Clamp(frequency, 0, byte.MaxValue);

        var decoded = new byte[payload.Length + 8];
        payload.CopyTo(decoded, 0);
        WriteFooter(decoded, payload.Length);
        return Encode(decoded);
    }

    private static void WriteFooter(Span<byte> decoded, int payloadLength)
    {
        decoded[payloadLength] = (byte)((decoded.Length - 14) & 0xFF);
        WeTypeSpec.FooterMagic.CopyTo(decoded[(payloadLength + 1)..]);
    }
}