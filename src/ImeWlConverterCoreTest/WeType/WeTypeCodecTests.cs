#nullable enable
using System;
using System.Text;
using ImeWlConverter.Formats.WeType;
using Xunit;

namespace Studyzy.IMEWLConverter.Test.WeType;

/// <summary>
/// WeType 词库底层编解码：CRC32C、Snappy、value 位移与记录结构、键布局（macOS/Windows）。
/// 样本取自真实库中的非敏感条目，用于固化字节级格式。
/// </summary>
public class WeTypeCodecTests
{
    // !v2u!a 的真实存储值（词 = 啊，count = 36，ts = 1790568816）
    private const string V2uAHex =
        "0609062a06060676efbf702b060606060606060606060606060606060606060606060623068645060606060606864507060606eb9b90360000005aa55aa5";

    // !en_fe!about 的真实存储值（词 = about，count = 1）
    private const string EnFeAboutHex =
        "060b06070606061641a16e070606060606060606060606060606060606060606060606060686450606060606068645060606066768757b7a380000005aa55aa5";

    // !u_d_v_p!ai\x01爱 的真实存储值（freq = 2）
    private const string UdpAiHex =
        "0708060606060606060606060606060606060606060606060627334348060606060606060606060606060606060606060606060606060606060606060606060606410000005aa55aa5";

    [Fact]
    public void Crc32C_StandardVector()
    {
        Assert.Equal(0xE3069283u, Crc32C.Compute(Encoding.ASCII.GetBytes("123456789")));
    }

    [Fact]
    public void Crc32C_Mask_MatchesLevelDbFormula()
    {
        var crc = Crc32C.Compute([1, 2, 3]);
        var expected = (uint)(((crc >> 15) | (crc << 17)) + 0xA282EAD8);
        Assert.Equal(expected, Crc32C.Mask(crc));
    }

    [Fact]
    public void Snappy_LiteralOnly()
    {
        byte[] compressed = [0x05, 0x10, (byte)'h', (byte)'e', (byte)'l', (byte)'l', (byte)'o'];
        Assert.Equal("hello", Encoding.ASCII.GetString(Snappy.Decompress(compressed)));
    }

    [Fact]
    public void Snappy_CopyWithOverlap()
    {
        // 长度 6：字面 'a' + copy(len=5, offset=1)
        byte[] compressed = [0x06, 0x00, (byte)'a', 0x12, 0x01, 0x00];
        Assert.Equal("aaaaaa", Encoding.ASCII.GetString(Snappy.Decompress(compressed)));
    }

    [Fact]
    public void DecodeV2u_ReadsWordCountAndTimestamp()
    {
        var decoded = WeTypeValueCodec.Decode(Convert.FromHexString(V2uAHex));

        Assert.True(WeTypeValueCodec.IsRecord(decoded));
        Assert.True(WeTypeValueCodec.TryParseWordRecord(decoded, out var word, out var count, out var ts, out _));
        Assert.Equal("啊", word);
        Assert.Equal(36u, count);
        Assert.Equal(1790568816u, ts);
    }

    [Fact]
    public void DecodeEnFe_ReadsWordAndCount()
    {
        var decoded = WeTypeValueCodec.Decode(Convert.FromHexString(EnFeAboutHex));

        Assert.True(WeTypeValueCodec.TryParseWordRecord(decoded, out var word, out var count, out _, out _));
        Assert.Equal("about", word);
        Assert.Equal(1u, count);
    }

    [Fact]
    public void BuildWordValue_CloneTemplate_Roundtrips()
    {
        var template = WeTypeValueCodec.Decode(Convert.FromHexString(V2uAHex));

        var encoded = WeTypeValueCodec.BuildWordValue(template, "哦", 500, 1_700_000_000);
        var decoded = WeTypeValueCodec.Decode(encoded);

        Assert.True(WeTypeValueCodec.IsRecord(decoded));
        Assert.True(WeTypeValueCodec.TryParseWordRecord(decoded, out var word, out var count, out var ts, out _));
        Assert.Equal("哦", word);
        Assert.Equal(500u, count);
        Assert.Equal(1_700_000_000u, ts);
    }

    [Fact]
    public void BuildWordValue_WithoutTemplate_ProducesValidRecord()
    {
        var encoded = WeTypeValueCodec.BuildWordValue(null, "深蓝词库", 7, 42);
        var decoded = WeTypeValueCodec.Decode(encoded);

        Assert.True(WeTypeValueCodec.IsRecord(decoded));
        Assert.True(WeTypeValueCodec.TryParseWordRecord(decoded, out var word, out var count, out _, out _));
        Assert.Equal("深蓝词库", word);
        Assert.Equal(7u, count);
    }

    [Fact]
    public void ParseIndexValue_ReadsFrequency()
    {
        var decoded = WeTypeValueCodec.Decode(Convert.FromHexString(UdpAiHex));
        Assert.True(WeTypeValueCodec.TryParseIndexRecord(decoded, out var frequency));
        Assert.Equal(2, frequency);
    }

    [Fact]
    public void BuildIndexValue_RoundtripsFrequency()
    {
        var encoded = WeTypeValueCodec.BuildIndexValue(200, null);
        var decoded = WeTypeValueCodec.Decode(encoded);

        Assert.True(WeTypeValueCodec.IsRecord(decoded));
        Assert.True(WeTypeValueCodec.TryParseIndexRecord(decoded, out var frequency));
        Assert.Equal(200, frequency);
    }

    [Fact]
    public void IndexKey_MacOS_Roundtrips()
    {
        var key = WeTypeKeyCodec.BuildIndexKey("ai,qing", "爱情", WeTypeVariant.MacOS, 12, 0);

        Assert.True(WeTypeKeyCodec.TryParseIndexKey(key, WeTypeVariant.MacOS, out var pinyin, out var word, out var freq, out _));
        Assert.Equal("ai,qing", pinyin);
        Assert.Equal("爱情", word);
        Assert.Equal(0, freq); // macOS 频次在 value 中
    }

    [Fact]
    public void IndexKey_Windows_RoundtripsWithTail()
    {
        var key = WeTypeKeyCodec.BuildIndexKey("ai,qing", "爱情", WeTypeVariant.Windows, 210, 12345);

        Assert.True(WeTypeKeyCodec.TryParseIndexKey(key, WeTypeVariant.Windows, out var pinyin, out var word, out var freq, out var id));
        Assert.Equal("ai,qing", pinyin);
        Assert.Equal("爱情", word);
        Assert.Equal(210, freq);
        Assert.Equal(12345u, id);
    }

    [Fact]
    public void DetectVariant_FromIndexKeyShape()
    {
        Assert.Equal(WeTypeVariant.Windows, WeTypeKeyCodec.DetectVariant(
            [WeTypeKeyCodec.BuildIndexKey("ai", "爱", WeTypeVariant.Windows, 1, 7)]));
        Assert.Equal(WeTypeVariant.MacOS, WeTypeKeyCodec.DetectVariant(
            [WeTypeKeyCodec.BuildIndexKey("ai", "爱", WeTypeVariant.MacOS, 0, 0)]));
    }

    [Fact]
    public void DetectVariant_DoesNotMisreadMacKeyContainingControlBytes()
    {
        // 词面/拼音里可能出现 0x01 之类的字节，末尾 7 字节不能被误判成 Windows 尾部。
        var macKey = "!u_d_v_p!a\u0001b";
        Assert.Equal(WeTypeVariant.MacOS,
            WeTypeKeyCodec.DetectVariant([macKey]));
    }
}