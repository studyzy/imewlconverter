namespace ImeWlConverter.Formats.Doubao;

using System.Text;

/// <summary>
/// 豆包输入法用户词库（usr.dat）的容器常量、音节表与加解密辅助。
/// 64 字节头里记录了扩展区 / 槽表 / 值区的偏移与长度，容器尺寸随豆包版本变化；
/// 导入一律以 header 实读为准，导出按实际词条数扩容，下列 Default* 只是新建文件时
/// 采用的最小容器尺寸（与实测 Windows 版样本一致），不是容量上限。
/// 记录 key 为音节码（36 + 413 音节表下标），value 为"拼音 + UTF-16 词"的移位异或密文。
/// </summary>
internal static class DoubaoFormat
{
    public const int HeaderSize = 64;
    public const int AttrSize = 16;

    public const int DefaultExtSize = 140;
    public const int DefaultSlotCount = 2500;
    public const int DefaultDataCapacity = 80000;

    public const uint DictIdUser = 12001;
    public const uint BuildDate = 20230630;
    // 0x1C word_cap = 槽数 × 4（引擎实测：2500→10000、5000→20000、7500→30000）
    public const int WordCapacityPerSlot = 4;

    private const int SyllableCodeBase = 36;

    /// <summary>OimeEngine 排序后的 413 个拼音音节（含 m / n），code = 36 + 下标。</summary>
    private static readonly string[] Syllables =
        ("a ai an ang ao ba bai ban bang bao bei ben beng bi bian biao bie bin bing bo bu ca cai can cang cao "
         + "ce cen ceng cha chai chan chang chao che chen cheng chi chong chou chu chua chuai chuan chuang chui "
         + "chun chuo ci cong cou cu cuan cui cun cuo da dai dan dang dao de dei den deng di dia dian diao die d"
         + "ing diu dong dou du duan dui dun duo e ei en eng er fa fan fang fei fen feng fiao fo fou fu ga gai g"
         + "an gang gao ge gei gen geng gong gou gu gua guai guan guang gui gun guo ha hai han hang hao he hei h"
         + "en heng hong hou hu hua huai huan huang hui hun huo ji jia jian jiang jiao jie jin jing jiong jiu ju"
         + " juan jue jun ka kai kan kang kao ke kei ken keng kong kou ku kua kuai kuan kuang kui kun kuo la lai"
         + " lan lang lao le lei leng li lia lian liang liao lie lin ling liu lo long lou lu luan lue lun luo lv"
         + " m ma mai man mang mao me mei men meng mi mian miao mie ming miu mo mou mu n na nai nang nao ne nei "
         + "nen neng ni nian niang niao nie nin ning niu nong nou nu nuan nue nun nuo nv o ou pa pai pan pang pa"
         + "o pei pen peng pi pian piao pie pin ping po pou pu qi qia qian qiang qiao qie qin qing qiong qiu qu "
         + "quan que qun ran rang rao re ren reng ri rong rou ru rua ruan rui run ruo sa sai san sang sao se sen"
         + " seng sha shai shan shang shao she shei shen sheng shi shou shu shua shuai shuan shuang shui shun sh"
         + "uo si song sou su suan sui sun suo ta tai tan tang tao te tei teng ti tian tiao tie ting tong tou tu"
         + " tuan tui tun tuo wa wai wan wang wei wen weng wo wu xi xia xian xiang xiao xie xin xing xiong xiu x"
         + "u xuan xue xun ya yan yang yao ye yi yin ying yo yong you yu yuan yue yun za zai zan zang zao ze zei"
         + " zen zeng zha zhai zhan zhang zhao zhe zhei zhen zheng zhi zhong zhou zhu zhua zhuai zhuan zhuang zh"
         + "ui zhun zhuo zi zong zou zu zuan zui zun zuo").Split(' ');

    private static readonly IReadOnlyDictionary<string, ushort> SyllableToCode = BuildSyllableToCode();
    private static readonly string?[] CodeToSyllable = BuildCodeToSyllable();

    /// <summary>把来源拼音规范化为音节表中的写法；支持声调数字、ü/lüe/nüe 等变体。</summary>
    public static bool TryResolveSyllable(string raw, out string syllable, out ushort code)
    {
        syllable = NormalizeSyllable(raw);

        // 音节表只有 lue/nue，没有 lve/nve
        if (syllable == "lve")
            syllable = "lue";
        else if (syllable == "nve")
            syllable = "nue";

        return SyllableToCode.TryGetValue(syllable, out code);
    }

    /// <summary>按音节码查回拼音；保留码（0..35）或越界码返回 null。</summary>
    public static string? GetSyllable(ushort code) =>
        code < CodeToSyllable.Length ? CodeToSyllable[code] : null;

    public static byte EncryptByte(byte value) => RotateLeft8((byte)(value ^ 0xA5), 5);

    public static byte DecryptByte(byte value) => (byte)(RotateLeft8(value, 3) ^ 0xA5);

    public static ushort EncryptUInt16(ushort value) => RotateLeft16((ushort)(value ^ 0x65C9), 9);

    public static ushort DecryptUInt16(ushort value) => (ushort)(RotateLeft16(value, 7) ^ 0x65C9);

    private static string NormalizeSyllable(string raw)
    {
        var sb = new StringBuilder(raw.Length);
        foreach (var ch in raw)
        {
            // 去掉声调数字与分隔符
            if (ch is >= '1' and <= '5' or '\'' or ' ' or '\t' or '\r' or '\n')
                continue;

            sb.Append(ch switch
            {
                'ā' or 'á' or 'ǎ' or 'à' => 'a',
                'ē' or 'é' or 'ě' or 'è' => 'e',
                'ī' or 'í' or 'ǐ' or 'ì' => 'i',
                'ō' or 'ó' or 'ǒ' or 'ò' => 'o',
                'ū' or 'ú' or 'ǔ' or 'ù' => 'u',
                'ü' or 'ǖ' or 'ǘ' or 'ǚ' or 'ǜ' => 'v',
                'ń' or 'ň' or 'ǹ' => 'n',
                'ḿ' => 'm',
                _ => char.ToLowerInvariant(ch)
            });
        }

        return sb.ToString().Replace("u:", "v", StringComparison.Ordinal);
    }

    private static IReadOnlyDictionary<string, ushort> BuildSyllableToCode()
    {
        var map = new Dictionary<string, ushort>(Syllables.Length, StringComparer.Ordinal);
        for (var i = 0; i < Syllables.Length; i++)
            map[Syllables[i]] = (ushort)(SyllableCodeBase + i);
        return map;
    }

    private static string?[] BuildCodeToSyllable()
    {
        var map = new string?[SyllableCodeBase + Syllables.Length];
        for (var i = 0; i < Syllables.Length; i++)
            map[SyllableCodeBase + i] = Syllables[i];
        return map;
    }

    private static byte RotateLeft8(byte value, int count) =>
        (byte)((value << count) | (value >> (8 - count)));

    private static ushort RotateLeft16(ushort value, int count) =>
        (ushort)((value << count) | (value >> (16 - count)));
}