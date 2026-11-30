namespace ImeWlConverter.Formats.Doubao;

using System.Buffers.Binary;
using ImeWlConverter.Abstractions;
using ImeWlConverter.Abstractions.Enums;
using ImeWlConverter.Abstractions.Models;
using ImeWlConverter.Formats.Shared;

/// <summary>
/// 豆包输入法用户词库（usr.dat）导入器。
/// 读取个人词条：key 为音节码，value 为加密的拼音 + UTF-16 词。
/// </summary>
[FormatPlugin("doubao", "豆包输入法用户词库", 1060, FileExtension = ".dat", DefaultFileName = "usr")]
public sealed partial class DoubaoImporter : BinaryFormatImporter
{
    protected override IReadOnlyList<WordEntry> ParseBinary(Stream input, CancellationToken ct)
    {
        // 容器需要随机访问，先整体读入
        using var ms = new MemoryStream();
        input.CopyTo(ms);
        var buffer = ms.ToArray();

        // 布局全部以 header 实读为准：槽表 / 值区的偏移与长度随豆包版本变化，不能写死
        var layout = ValidateHeader(buffer);
        var entries = new List<WordEntry>(layout.RecordCount);
        var dataEnd = layout.DataOffset + layout.DataCapacity;

        for (var i = 0; i < layout.RecordCount; i++)
        {
            ct.ThrowIfCancellationRequested();

            var relativeOffset = BinaryPrimitives.ReadUInt32LittleEndian(
                buffer.AsSpan(layout.IndexOffset + (i * 4), 4));

            // 至少要有 attr(16) + key_len(2) + value_len(2)
            if (relativeOffset > layout.DataCapacity - 20)
                continue;

            var recordOffset = layout.DataOffset + (int)relativeOffset;
            var keyLength = BinaryPrimitives.ReadUInt16LittleEndian(buffer.AsSpan(recordOffset + 16, 2));
            if (keyLength == 0 || (keyLength & 1) != 0)
                continue;

            var valueLengthOffset = recordOffset + 18 + keyLength;
            if (valueLengthOffset + 2 > dataEnd)
                continue;

            var valueLength = BinaryPrimitives.ReadUInt16LittleEndian(buffer.AsSpan(valueLengthOffset, 2));
            var valueOffset = valueLengthOffset + 2;
            if (valueLength < 6 || valueOffset + valueLength > dataEnd)
                continue;

            if (!TryDecodeWord(buffer, valueOffset, valueLength, out var word))
                continue;

            var syllableCount = keyLength / 2;
            var pinyin = new string[syllableCount];
            for (var j = 0; j < syllableCount; j++)
            {
                var code = BinaryPrimitives.ReadUInt16LittleEndian(
                    buffer.AsSpan(recordOffset + 18 + (j * 2), 2));
                pinyin[j] = DoubaoFormat.GetSyllable(code) ?? string.Empty;
            }

            var frequency = BinaryPrimitives.ReadUInt32LittleEndian(buffer.AsSpan(recordOffset, 4));
            entries.Add(new WordEntry
            {
                Word = word,
                Rank = (int)Math.Min(frequency, int.MaxValue),
                CodeType = CodeType.Pinyin,
                Code = WordCode.FromSingle(pinyin)
            });
        }

        return entries;
    }

    private static Layout ValidateHeader(byte[] buffer)
    {
        if (buffer.Length < DoubaoFormat.HeaderSize)
            throw new InvalidDataException("文件太小，不是有效的豆包输入法用户词库（usr.dat）");

        var headerSize = ReadUInt32(buffer, 0x08);
        var extOffset = ReadUInt32(buffer, 0x10);
        var extSize = ReadUInt32(buffer, 0x14);
        var indexOffset = ReadUInt32(buffer, 0x18);
        var slotCount = ReadUInt32(buffer, 0x20);
        var recordCount = ReadUInt32(buffer, 0x24);
        var dataOffset = ReadUInt32(buffer, 0x28);
        var dataCapacity = ReadUInt32(buffer, 0x2C);
        var keyLengthField = ReadUInt32(buffer, 0x34);
        var valueLengthField = ReadUInt32(buffer, 0x38);
        var attrSize = ReadUInt32(buffer, 0x3C);

        // 只校验结构自洽，不要求容器尺寸等于某个固定值：不同豆包版本的槽数、
        // 扩展区长度、值区大小都可能不同（0.9.7 起槽数扩到 7500 甚至 10000）。
        var valid = headerSize == DoubaoFormat.HeaderSize
                    && attrSize == DoubaoFormat.AttrSize
                    && keyLengthField == 2
                    && valueLengthField == 2
                    && extOffset == headerSize
                    && indexOffset == extOffset + extSize
                    && slotCount is > 0 and <= 1_000_000
                    && recordCount <= slotCount
                    && dataCapacity >= DoubaoFormat.AttrSize + 4
                    && dataOffset == indexOffset + ((ulong)slotCount * 4)
                    && dataOffset + (ulong)dataCapacity <= (ulong)buffer.Length;

        if (!valid)
            throw new InvalidDataException(
                "文件头不符合豆包输入法用户词库（usr.dat）格式，可能是其他文件或输入法版本不兼容");

        return new Layout(
            (int)indexOffset, (int)slotCount, (int)dataOffset,
            (int)dataCapacity, (int)recordCount);
    }

    private readonly record struct Layout(
        int IndexOffset, int SlotCount, int DataOffset, int DataCapacity, int RecordCount);

    private static bool TryDecodeWord(byte[] buffer, int valueOffset, int valueLength, out string word)
    {
        word = string.Empty;

        var pinyinLength = BinaryPrimitives.ReadUInt16LittleEndian(buffer.AsSpan(valueOffset, 2));
        var wordLengthOffset = valueOffset + 2 + pinyinLength;
        if (wordLengthOffset + 2 > valueOffset + valueLength)
            return false;

        var wordLength = BinaryPrimitives.ReadUInt16LittleEndian(buffer.AsSpan(wordLengthOffset, 2));
        var wordOffset = wordLengthOffset + 2;
        if (wordLength == 0 || wordOffset + (wordLength * 2) > valueOffset + valueLength)
            return false;

        var chars = new char[wordLength];
        for (var i = 0; i < wordLength; i++)
        {
            var encrypted = BinaryPrimitives.ReadUInt16LittleEndian(
                buffer.AsSpan(wordOffset + (i * 2), 2));
            chars[i] = (char)DoubaoFormat.DecryptUInt16(encrypted);
        }

        word = new string(chars);
        return !string.IsNullOrWhiteSpace(word);
    }

    private static uint ReadUInt32(byte[] buffer, int offset) =>
        BinaryPrimitives.ReadUInt32LittleEndian(buffer.AsSpan(offset, 4));
}