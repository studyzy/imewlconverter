namespace ImeWlConverter.Formats.Doubao;

using System.Buffers.Binary;
using System.Text;
using ImeWlConverter.Abstractions;
using ImeWlConverter.Abstractions.Contracts;
using ImeWlConverter.Abstractions.Models;
using ImeWlConverter.Abstractions.Options;
using ImeWlConverter.Abstractions.Results;

/// <summary>
/// 豆包输入法用户词库（usr.dat）导出器。
/// 容器尺寸按实际词条数扩容（默认最小 2500 槽 / 80000 字节），不再有固定上限。
/// </summary>
[FormatPlugin("doubao", "豆包输入法用户词库", 1060, IsBinary = true, FileExtension = ".dat",
    DefaultFileName = "usr")]
public sealed partial class DoubaoExporter : IFormatExporter
{
    public Task<ExportResult> ExportAsync(
        IReadOnlyList<WordEntry> entries,
        Stream output,
        ExportOptions? options = null,
        CancellationToken ct = default)
    {
        var records = new List<Record>(entries.Count);
        var errorCount = 0;

        foreach (var entry in entries)
        {
            ct.ThrowIfCancellationRequested();
            if (TryCreateRecord(entry, out var record))
                records.Add(record);
            else
                errorCount++;
        }

        records.Sort(RecordComparer.Instance);

        // 容器尺寸按实际词条数 / 字节数扩容，不再有 2500 条 / 80000 字节上限；
        // Default* 只是新建文件时采用的最小容器，保证小词库仍生成与实测样本一致的布局。
        var totalDataBytes = 0;
        foreach (var record in records)
            totalDataBytes += 20 + record.Key.Length + record.Value.Length;

        var slotCount = Math.Max(DoubaoFormat.DefaultSlotCount, records.Count);
        var dataCapacity = Math.Max(DoubaoFormat.DefaultDataCapacity, totalDataBytes + 64);
        var extSize = DoubaoFormat.DefaultExtSize;
        var indexOffset = DoubaoFormat.HeaderSize + extSize;
        var dataOffset = indexOffset + (slotCount * 4);
        var fileSize = dataOffset + dataCapacity;

        var index = new uint[slotCount];
        var dataUsed = 0;
        for (var i = 0; i < records.Count; i++)
        {
            var record = records[i];
            index[i] = (uint)dataUsed;
            dataUsed += 20 + record.Key.Length + record.Value.Length;
        }

        var now = (uint)Math.Min(DateTimeOffset.UtcNow.ToUnixTimeSeconds(), uint.MaxValue);
        var image = new byte[fileSize];
        WriteHeader(image, records, dataUsed, now, extSize, indexOffset, slotCount,
            dataOffset, dataCapacity, fileSize);
        WriteRecords(image, records, index, now, indexOffset, dataOffset);
        output.Write(image);
        output.Flush();

        return Task.FromResult(new ExportResult
        {
            EntryCount = records.Count,
            ErrorCount = errorCount
        });
    }

    private static bool TryCreateRecord(WordEntry entry, out Record record)
    {
        record = null!;

        var word = entry.Word;
        if (string.IsNullOrEmpty(word) || word.Length > ushort.MaxValue)
            return false;

        for (var i = 0; i < word.Length; i++)
        {
            if (char.IsSurrogate(word[i]))
                return false;
        }

        var segments = entry.Code?.Segments;
        if (segments is null || segments.Count != word.Length)
            return false;

        var codes = new ushort[word.Length];
        var pinyinBuilder = new StringBuilder(word.Length * 4);
        for (var i = 0; i < word.Length; i++)
        {
            if (!TryPickSyllable(segments[i], out var syllable, out var code))
                return false;

            codes[i] = code;
            pinyinBuilder.Append(syllable);
        }

        var pinyin = pinyinBuilder.ToString();
        if (pinyin.Length > ushort.MaxValue)
            return false;

        var key = new byte[codes.Length * 2];
        if (key.Length > ushort.MaxValue)
            return false;

        for (var i = 0; i < codes.Length; i++)
            BinaryPrimitives.WriteUInt16LittleEndian(key.AsSpan(i * 2, 2), codes[i]);

        var pinyinBytes = Encoding.ASCII.GetBytes(pinyin);
        var wordBytes = Encoding.Unicode.GetBytes(word);
        var value = new byte[2 + pinyinBytes.Length + 2 + wordBytes.Length];
        if (value.Length > ushort.MaxValue)
            return false;

        BinaryPrimitives.WriteUInt16LittleEndian(value.AsSpan(0, 2), (ushort)pinyinBytes.Length);
        for (var i = 0; i < pinyinBytes.Length; i++)
            value[2 + i] = DoubaoFormat.EncryptByte(pinyinBytes[i]);

        var wordLengthOffset = 2 + pinyinBytes.Length;
        BinaryPrimitives.WriteUInt16LittleEndian(value.AsSpan(wordLengthOffset, 2), (ushort)word.Length);
        for (var i = 0; i < word.Length; i++)
        {
            var code = BinaryPrimitives.ReadUInt16LittleEndian(wordBytes.AsSpan(i * 2, 2));
            BinaryPrimitives.WriteUInt16LittleEndian(
                value.AsSpan(wordLengthOffset + 2 + (i * 2), 2),
                DoubaoFormat.EncryptUInt16(code));
        }

        record = new Record
        {
            Codes = codes,
            Key = key,
            Value = value,
            Frequency = entry.Rank > 0 ? (uint)entry.Rank : 1u
        };
        return true;
    }

    private static bool TryPickSyllable(
        IReadOnlyList<string> candidates, out string syllable, out ushort code)
    {
        foreach (var candidate in candidates)
        {
            if (DoubaoFormat.TryResolveSyllable(candidate, out syllable, out code))
                return true;
        }

        syllable = string.Empty;
        code = 0;
        return false;
    }

    private static void WriteHeader(
        byte[] image, IReadOnlyList<Record> records, int dataUsed, uint now,
        int extSize, int indexOffset, int slotCount, int dataOffset,
        int dataCapacity, int fileSize)
    {
        Span<byte> header = image.AsSpan(0, DoubaoFormat.HeaderSize);
        WriteUInt32(header, 0x00, DoubaoFormat.DictIdUser);
        WriteUInt32(header, 0x04, DoubaoFormat.BuildDate);
        WriteUInt32(header, 0x08, DoubaoFormat.HeaderSize);
        WriteUInt32(header, 0x0C, (uint)fileSize);
        WriteUInt32(header, 0x10, DoubaoFormat.HeaderSize);
        WriteUInt32(header, 0x14, (uint)extSize);
        WriteUInt32(header, 0x18, (uint)indexOffset);
        WriteUInt32(header, 0x1C, (uint)(slotCount * DoubaoFormat.WordCapacityPerSlot));
        WriteUInt32(header, 0x20, (uint)slotCount);
        WriteUInt32(header, 0x24, (uint)records.Count);
        WriteUInt32(header, 0x28, (uint)dataOffset);
        WriteUInt32(header, 0x2C, (uint)dataCapacity);
        WriteUInt32(header, 0x30, (uint)dataUsed);
        WriteUInt32(header, 0x34, 2);
        WriteUInt32(header, 0x38, 2);
        WriteUInt32(header, 0x3C, DoubaoFormat.AttrSize);

        var frequencySum = 0L;
        var singleSyllableCount = 0;
        foreach (var record in records)
        {
            frequencySum += record.Frequency;
            if (record.Codes.Length == 1)
                singleSyllableCount++;
        }

        var ext = image.AsSpan(DoubaoFormat.HeaderSize, extSize);
        WriteUInt32(ext, 0x00, (uint)records.Count); // max_pseudo_time
        WriteUInt32(ext, 0x04, now); // last_update_time
        WriteUInt32(ext, 0x08, (uint)Math.Min(frequencySum, uint.MaxValue)); // freq_sum
        WriteUInt32(ext, 0x0C, (uint)singleSyllableCount);
        WriteUInt32(ext, 0x10, (uint)Math.Min((long)records.Count * (records.Count + 1) / 2, uint.MaxValue));
    }

    private static void WriteRecords(
        byte[] image, IReadOnlyList<Record> records, uint[] index, uint now,
        int indexOffset, int dataOffset)
    {
        for (var i = 0; i < index.Length; i++)
        {
            BinaryPrimitives.WriteUInt32LittleEndian(
                image.AsSpan(indexOffset + (i * 4), 4), index[i]);
        }

        for (var i = 0; i < records.Count; i++)
        {
            var record = records[i];
            var offset = dataOffset + (int)index[i];

            BinaryPrimitives.WriteUInt32LittleEndian(image.AsSpan(offset, 4), record.Frequency);
            BinaryPrimitives.WriteUInt32LittleEndian(image.AsSpan(offset + 4, 4), (uint)(i + 1));
            BinaryPrimitives.WriteUInt32LittleEndian(image.AsSpan(offset + 8, 4), now);
            BinaryPrimitives.WriteUInt16LittleEndian(image.AsSpan(offset + 12, 2), 0);
            BinaryPrimitives.WriteUInt16LittleEndian(image.AsSpan(offset + 14, 2), 0);
            BinaryPrimitives.WriteUInt16LittleEndian(image.AsSpan(offset + 16, 2), (ushort)record.Key.Length);

            record.Key.CopyTo(image.AsSpan(offset + 18, record.Key.Length));

            var valueLengthOffset = offset + 18 + record.Key.Length;
            BinaryPrimitives.WriteUInt16LittleEndian(
                image.AsSpan(valueLengthOffset, 2), (ushort)record.Value.Length);
            record.Value.CopyTo(image.AsSpan(valueLengthOffset + 2, record.Value.Length));
        }
    }

    private static void WriteUInt32(Span<byte> buffer, int offset, uint value) =>
        BinaryPrimitives.WriteUInt32LittleEndian(buffer.Slice(offset, 4), value);

    private sealed class Record
    {
        public required ushort[] Codes { get; init; }
        public required byte[] Key { get; init; }
        public required byte[] Value { get; init; }
        public required uint Frequency { get; init; }
    }

    private sealed class RecordComparer : IComparer<Record>
    {
        public static readonly RecordComparer Instance = new();

        public int Compare(Record? x, Record? y)
        {
            if (ReferenceEquals(x, y))
                return 0;
            if (x is null)
                return -1;
            if (y is null)
                return 1;

            var length = Math.Min(x.Codes.Length, y.Codes.Length);
            for (var i = 0; i < length; i++)
            {
                var result = x.Codes[i].CompareTo(y.Codes[i]);
                if (result != 0)
                    return result;
            }

            var lengthResult = x.Codes.Length.CompareTo(y.Codes.Length);
            return lengthResult != 0
                ? lengthResult
                : x.Value.AsSpan().SequenceCompareTo(y.Value);
        }
    }
}