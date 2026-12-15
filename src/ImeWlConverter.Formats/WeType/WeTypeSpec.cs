namespace ImeWlConverter.Formats.WeType;

/// <summary>WeType（微信输入法）词库的字节级常量。</summary>
internal static class WeTypeSpec
{
    /// <summary>LevelDB 值中每个字节相对明文的偏移量（解码 = 减 6）。</summary>
    public const byte ValueShift = 6;

    public const string UdpPrefix = "!u_d_v_p!";
    public const string V2uPrefix = "!v2u!";
    public const string EnFePrefix = "!en_fe!";

    /// <summary>固定尾部魔数（解码后）。</summary>
    public static ReadOnlySpan<byte> FooterMagic => [0xFA, 0xFA, 0xFA, 0x54, 0x9F, 0x54, 0x9F];

    /// <summary>value 记录的最小统计区长度（v2u/enfe 模板的中间零区）。</summary>
    public const int MinimalBodyLength = 40;

    /// <summary>u_d_v_p 值载荷长度（不含 8 字节尾）。</summary>
    public const int IndexPayloadLength = 65;
}