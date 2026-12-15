namespace ImeWlConverter.Formats.WeType;

/// <summary>CRC32C（Castagnoli）+ LevelDB 日志记录校验掩码。</summary>
internal static class Crc32C
{
    private const uint Polynomial = 0x82F63B78;
    private static readonly uint[] Table = BuildTable();

    private static uint[] BuildTable()
    {
        var table = new uint[256];
        for (uint i = 0; i < 256; i++)
        {
            var c = i;
            for (var k = 0; k < 8; k++)
                c = (c >> 1) ^ ((c & 1) != 0 ? Polynomial : 0);
            table[i] = c;
        }
        return table;
    }

    public static uint Compute(ReadOnlySpan<byte> data)
    {
        var crc = 0xFFFFFFFFu;
        foreach (var b in data)
            crc = Table[(crc ^ b) & 0xFF] ^ (crc >> 8);
        return crc ^ 0xFFFFFFFFu;
    }

    /// <summary>LevelDB 对日志记录 CRC 的掩码：((crc >> 15) | (crc &lt;&lt; 17)) + 0xA282EAD8。</summary>
    public static uint Mask(uint crc) => ((crc >> 15) | (crc << 17)) + 0xA282EAD8u;
}