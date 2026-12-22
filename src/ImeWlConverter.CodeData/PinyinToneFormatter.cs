namespace ImeWlConverter.CodeData;

/// <summary>
/// 将带数字声调的拼音（如 zhong1、lv4）转换为带声调符号的拼音（如 zhōng、lǜ）。
/// </summary>
public static class PinyinToneFormatter
{
    private static readonly Dictionary<char, string[]> ToneMarks = new()
    {
        ['a'] = new[] { "ā", "á", "ǎ", "à" },
        ['e'] = new[] { "ē", "é", "ě", "è" },
        ['i'] = new[] { "ī", "í", "ǐ", "ì" },
        ['o'] = new[] { "ō", "ó", "ǒ", "ò" },
        ['u'] = new[] { "ū", "ú", "ǔ", "ù" },
        ['ü'] = new[] { "ǖ", "ǘ", "ǚ", "ǜ" },
        ['n'] = new[] { "n", "ń", "ň", "ǹ" },
        ['m'] = new[] { "m\u0304", "ḿ", "m\u030c", "m\u0300" }
    };

    public static string ToToneMarked(string numberedPinyin)
    {
        if (string.IsNullOrEmpty(numberedPinyin))
            return numberedPinyin;

        var tone = 0;
        var syllable = numberedPinyin;
        var last = syllable[^1];
        if (last is >= '1' and <= '5')
        {
            tone = last - '0';
            syllable = syllable[..^1];
        }

        syllable = NormalizeUmlaut(syllable);
        if (tone == 0 || tone == 5 || syllable.Length == 0)
            return syllable;

        var chars = syllable.ToCharArray();
        var index = FindToneVowel(chars);
        if (index < 0)
            return syllable;

        var lower = char.ToLowerInvariant(chars[index]);
        if (!ToneMarks.TryGetValue(lower, out var marks))
            return syllable;

        return syllable[..index] + marks[tone - 1] + syllable[(index + 1)..];
    }

    private static string NormalizeUmlaut(string syllable)
    {
        if (syllable.IndexOf('v') >= 0)
            syllable = syllable.Replace('v', 'ü');
        if (syllable.IndexOf('V') >= 0)
            syllable = syllable.Replace('V', 'ü');

        // 数据中 lue/nue 表示 lüe/nüe；jue/que/xue/yue 仍保持 u 写法。
        if (syllable.Length >= 3
            && (syllable[0] is 'l' or 'L' or 'n' or 'N')
            && (syllable[1] is 'u' or 'U')
            && (syllable[2] is 'e' or 'E'))
        {
            syllable = syllable[..1] + "ü" + syllable[2..];
        }

        return syllable;
    }

    private static int FindToneVowel(char[] chars)
    {
        for (var i = 0; i < chars.Length; i++)
            if (chars[i] is 'a' or 'A')
                return i;

        for (var i = 0; i < chars.Length; i++)
            if (chars[i] is 'e' or 'E')
                return i;

        for (var i = 0; i + 1 < chars.Length; i++)
            if ((chars[i] is 'o' or 'O') && (chars[i + 1] is 'u' or 'U'))
                return i;

        for (var i = chars.Length - 1; i >= 0; i--)
        {
            var c = char.ToLowerInvariant(chars[i]);
            if (c is 'i' or 'o' or 'u' or 'ü')
                return i;
        }

        // m / n / ng 等无元音音节，声调标在首字母上。
        if (chars.Length > 0 && char.ToLowerInvariant(chars[0]) is 'm' or 'n')
            return 0;

        return -1;
    }
}
