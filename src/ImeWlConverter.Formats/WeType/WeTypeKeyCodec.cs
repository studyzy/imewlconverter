using System.Buffers.Binary;
using System.Linq;
using System.Text;

namespace ImeWlConverter.Formats.WeType;

/// <summary>WeType 个人词库在 macOS / Windows 下的存储差异。</summary>
internal enum WeTypeVariant
{
    /// <summary>macOS：userDict/v5/&lt;dbid&gt;，词频在 value 与 !v2u! 中。</summary>
    MacOS,

    /// <summary>Windows：DictDir2/v5/&lt;account&gt;，!u_d_v_p! 键末尾带 7 字节频次/ID。</summary>
    Windows,
}

/// <summary>WeType 键的构造与解析（macOS / Windows 两套 !u_d_v_p! 布局）。</summary>
internal static class WeTypeKeyCodec
{
    private const byte Separator = 0x01;
    private const int WindowsTailLength = 7;

    public static string BuildV2uKey(string pinyin) => WeTypeSpec.V2uPrefix + pinyin;

    public static string BuildEnFeKey(string word) => WeTypeSpec.EnFePrefix + word.ToLowerInvariant();

    public static bool TryParseV2uKey(ReadOnlySpan<byte> key, out string pinyin)
    {
        pinyin = string.Empty;
        return TrySliceAfterPrefix(key, WeTypeSpec.V2uPrefix, out var body) && TryDecodeAscii(body, out pinyin);
    }

    public static bool TryParseEnFeKey(ReadOnlySpan<byte> key, out string word)
    {
        word = string.Empty;
        return TrySliceAfterPrefix(key, WeTypeSpec.EnFePrefix, out var body) && TryDecodeUtf8(body, out word);
    }

    public static string BuildIndexKey(
        string pinyin, string word, WeTypeVariant variant, int frequency, uint wordId) =>
        Encoding.Latin1.GetString(BuildIndexKeyBytes(pinyin, word, variant, frequency, wordId));

    public static byte[] BuildIndexKeyBytes(
        string pinyin, string word, WeTypeVariant variant, int frequency, uint wordId)
    {
        var pinyinBytes = Encoding.UTF8.GetBytes(pinyin);
        var wordBytes = Encoding.UTF8.GetBytes(word);
        var tailLength = variant == WeTypeVariant.Windows ? WindowsTailLength + 1 : 0;
        var buffer = new byte[WeTypeSpec.UdpPrefix.Length + pinyinBytes.Length + 1 + wordBytes.Length + tailLength];

        var offset = 0;
        Encoding.ASCII.GetBytes(WeTypeSpec.UdpPrefix).CopyTo(buffer, offset);
        offset += WeTypeSpec.UdpPrefix.Length;
        pinyinBytes.CopyTo(buffer, offset);
        offset += pinyinBytes.Length;
        buffer[offset++] = Separator;
        wordBytes.CopyTo(buffer, offset);
        offset += wordBytes.Length;

        if (variant == WeTypeVariant.Windows)
        {
            buffer[offset++] = Separator;
            buffer[offset++] = (byte)Math.Clamp(frequency, 0, byte.MaxValue);
            BinaryPrimitives.WriteUInt32LittleEndian(buffer.AsSpan(offset, 4), wordId);
            offset += 4;
            buffer[offset] = 0;
            buffer[offset + 1] = 0;
        }

        return buffer;
    }

    public static bool TryParseIndexKey(
        string key, WeTypeVariant variant,
        out string pinyin, out string word, out int frequency, out uint wordId) =>
        TryParseIndexKey(Encoding.Latin1.GetBytes(key), variant, out pinyin, out word, out frequency, out wordId);

    public static bool TryParseIndexKey(
        ReadOnlySpan<byte> key, WeTypeVariant variant,
        out string pinyin, out string word, out int frequency, out uint wordId)
    {
        pinyin = string.Empty;
        word = string.Empty;
        frequency = 0;
        wordId = 0;

        if (!TrySliceAfterPrefix(key, WeTypeSpec.UdpPrefix, out var body))
            return false;

        if (variant == WeTypeVariant.Windows)
        {
            if (body.Length <= WindowsTailLength)
                return false;
            var tail = body[^WindowsTailLength..];
            if (tail[5] != 0 || tail[6] != 0)
                return false;
            frequency = tail[0];
            wordId = BinaryPrimitives.ReadUInt32LittleEndian(tail.Slice(1, 4));
            body = body[..^WindowsTailLength];
            // Windows key = <拼音>\x01<词>\x01<7B>；剥掉尾部后还有一个分隔符。
            if (body.Length > 0 && body[^1] == Separator)
                body = body[..^1];
        }

        var separator = body.IndexOf(Separator);
        if (separator <= 0 || separator >= body.Length - 1)
            return false;

        return TryDecodeUtf8(body[..separator], out pinyin) &&
               TryDecodeUtf8(body[(separator + 1)..], out word);
    }

    /// <summary>
    /// 按键形状判定平台变体：多数 !u_d_v_p! 键满足 Windows 尾部（末两字节为 0）即视为 Windows。
    /// </summary>
    public static WeTypeVariant DetectVariant(IEnumerable<string> keys, string? directory = null) =>
        DetectVariant(keys.Select(Encoding.Latin1.GetBytes), directory);

    public static WeTypeVariant DetectVariant(IEnumerable<byte[]> keys, string? directory = null)
    {
        var windows = 0;
        var mac = 0;
        foreach (var key in keys)
        {
            if (!key.AsSpan().StartsWith(Encoding.ASCII.GetBytes(WeTypeSpec.UdpPrefix)))
                continue;
            if (TryParseIndexKey(key, WeTypeVariant.Windows, out _, out _, out _, out _))
                windows++;
            else if (TryParseIndexKey(key, WeTypeVariant.MacOS, out _, out _, out _, out _))
                mac++;
        }

        if (windows == 0 && mac == 0 && directory is not null)
        {
            var normalized = directory.Replace('\\', '/');
            return normalized.Contains("/DictDir2/", StringComparison.OrdinalIgnoreCase)
                ? WeTypeVariant.Windows
                : WeTypeVariant.MacOS;
        }

        return windows > 0 && windows >= mac ? WeTypeVariant.Windows : WeTypeVariant.MacOS;
    }

    private static bool TrySliceAfterPrefix(ReadOnlySpan<byte> key, string prefix, out ReadOnlySpan<byte> body)
    {
        var prefixBytes = Encoding.ASCII.GetBytes(prefix);
        if (!key.StartsWith(prefixBytes))
        {
            body = default;
            return false;
        }
        body = key[prefixBytes.Length..];
        return body.Length > 0;
    }

    private static bool TryDecodeAscii(ReadOnlySpan<byte> bytes, out string value)
    {
        try
        {
            value = Encoding.ASCII.GetString(bytes);
            return true;
        }
        catch (DecoderFallbackException)
        {
            value = string.Empty;
            return false;
        }
    }

    private static bool TryDecodeUtf8(ReadOnlySpan<byte> bytes, out string value)
    {
        try
        {
            value = new UTF8Encoding(false, true).GetString(bytes);
            return true;
        }
        catch (DecoderFallbackException)
        {
            value = string.Empty;
            return false;
        }
    }
}