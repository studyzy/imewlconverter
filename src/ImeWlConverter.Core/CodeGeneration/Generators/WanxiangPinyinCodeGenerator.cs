using ImeWlConverter.Abstractions.Contracts;
using ImeWlConverter.Abstractions.Enums;
using ImeWlConverter.Abstractions.Models;
using ImeWlConverter.CodeData;

namespace ImeWlConverter.Core.CodeGeneration.Generators;

/// <summary>
/// WanxiangPinyinCodeGenerator 生成万象拼音（带声调符号的全拼）编码，如 "zēng yì"。
/// </summary>
public sealed class WanxiangPinyinCodeGenerator : ICodeGenerator
{
    private readonly PinyinCodeGenerator _pinyinGenerator;
    private readonly IPinyinTable _pinyinTable;

    public WanxiangPinyinCodeGenerator(PinyinCodeGenerator pinyinGenerator, IPinyinTable pinyinTable)
    {
        _pinyinGenerator = pinyinGenerator;
        _pinyinTable = pinyinTable;
    }

    public CodeType SupportedType => CodeType.WanxiangPinyin;

    public bool Is1Char1Code => true;

    public WordCode GenerateCode(string word)
    {
        if (string.IsNullOrEmpty(word))
            return new WordCode { Segments = Array.Empty<IReadOnlyList<string>>() };

        var bareCode = _pinyinGenerator.GenerateCode(word);
        var segments = new List<IReadOnlyList<string>>(bareCode.Segments.Count);
        var segIndex = 0;

        for (var i = 0; i < word.Length; i++)
        {
            var isSurrogatePair = char.IsSurrogatePair(word, i);
            var codePoint = isSurrogatePair ? char.ConvertToUtf32(word, i) : word[i];
            var py = segIndex < bareCode.Segments.Count && bareCode.Segments[segIndex].Count > 0
                ? bareCode.Segments[segIndex][0]
                : "";

            if (!string.IsNullOrEmpty(py) && IsHan(codePoint) && codePoint <= char.MaxValue)
                py = PinyinToneFormatter.ToToneMarked(_pinyinTable.AddTone((char)codePoint, py));

            segments.Add(new[] { py });
            segIndex++;
            if (isSurrogatePair)
                i++;
        }

        for (; segIndex < bareCode.Segments.Count; segIndex++)
            segments.Add(bareCode.Segments[segIndex]);

        return new WordCode { Segments = segments };
    }

    private static bool IsHan(int codePoint) =>
        codePoint is (>= 0x3400 and <= 0x9FFF)
            or (>= 0xF900 and <= 0xFAFF)
            or (>= 0x20000 and <= 0x323AF)
            or 0x3007;
}
