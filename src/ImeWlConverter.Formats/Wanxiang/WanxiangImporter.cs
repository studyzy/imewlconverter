namespace ImeWlConverter.Formats.Wanxiang;

using System.Text;
using ImeWlConverter.Abstractions;
using ImeWlConverter.Abstractions.Enums;
using ImeWlConverter.Abstractions.Models;
using ImeWlConverter.Formats.Shared;

/// <summary>万象拼音词典导入器。结构与 Rime 词典一致：word\t带声调拼音\t词频。</summary>
[FormatPlugin("wanxiang", "万象拼音", 152, FileExtension = ".dict.yaml")]
public sealed partial class WanxiangImporter : TextFormatImporter
{
    protected override Encoding FileEncoding => new UTF8Encoding(false);

    protected override bool IsContentLine(string line)
    {
        var trimmed = line.Trim();
        if (trimmed.Length == 0 || trimmed.StartsWith('#'))
            return false;

        if (trimmed == "---" || trimmed == "...")
            return false;

        if (IsYamlKeyLine(trimmed) || trimmed.StartsWith("- ", StringComparison.Ordinal))
            return false;

        return true;
    }

    protected override IEnumerable<WordEntry> ParseLine(string line)
    {
        var parts = line.Split('\t');
        if (parts.Length == 0 || string.IsNullOrWhiteSpace(parts[0]))
            yield break;

        if (parts.Length == 1 && !HasCjkCharacter(parts[0]))
            yield break;

        var word = parts[0];
        var code = parts.Length >= 2 ? parts[1] : "";
        var rank = parts.Length >= 3 && int.TryParse(parts[2], out var r) ? r : 0;
        var codeParts = code.Split(new[] { ' ' }, StringSplitOptions.RemoveEmptyEntries);

        yield return new WordEntry
        {
            Word = word,
            Rank = rank,
            CodeType = CodeType.WanxiangPinyin,
            Code = WordCode.FromSingle(codeParts)
        };
    }

    private static bool IsYamlKeyLine(string text)
    {
        var colon = text.IndexOf(':');
        if (colon <= 0)
            return false;

        if (!(text[0] is (>= 'A' and <= 'Z') or (>= 'a' and <= 'z') or '_'))
            return false;

        for (var i = 1; i < colon; i++)
        {
            var c = text[i];
            if (!(char.IsAsciiLetterOrDigit(c) || c is '_' or '-' or '.' or ' ' or '\t'))
                return false;
        }

        return true;
    }

    private static bool HasCjkCharacter(string text)
    {
        for (var i = 0; i < text.Length; i++)
        {
            int codePoint;
            if (char.IsSurrogatePair(text, i))
            {
                codePoint = char.ConvertToUtf32(text, i);
                i++;
            }
            else
            {
                codePoint = text[i];
            }

            if (codePoint is (>= 0x3400 and <= 0x9FFF)
                or (>= 0xF900 and <= 0xFAFF)
                or (>= 0x20000 and <= 0x323AF)
                or 0x3007)
                return true;
        }

        return false;
    }
}
