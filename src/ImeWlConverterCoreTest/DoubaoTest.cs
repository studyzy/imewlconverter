using System;
using System.Buffers.Binary;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using ImeWlConverter.Abstractions.Enums;
using ImeWlConverter.Abstractions.Models;
using ImeWlConverter.Formats.Doubao;
using Xunit;

namespace ImeWlConverterCoreTest;

/// <summary>
/// Issue #438: 豆包输入法用户词库（usr.dat）的导入与导出。
/// 容器尺寸写在 header 里、随版本变化；导出的默认最小容器为
/// 64B 头 + 140B 统计 + 2500 槽 + 80000B 记录区，超过时按实际词条数扩容。
/// </summary>
public class DoubaoTest
{
    private static WordEntry Entry(string word, params string[] pinyin) => new()
    {
        Word = word,
        Rank = 1,
        CodeType = CodeType.Pinyin,
        Code = WordCode.FromSingle(pinyin)
    };

    [Fact]
    public void Metadata_IsBinaryUsrDat()
    {
        var importer = new DoubaoImporter();
        var exporter = new DoubaoExporter();

        Assert.Equal("doubao", importer.Metadata.Id);
        Assert.Equal("doubao", exporter.Metadata.Id);
        Assert.True(importer.Metadata.SupportsImport);
        Assert.True(exporter.Metadata.SupportsExport);
        Assert.True(exporter.Metadata.IsBinary);
        Assert.Equal(".dat", exporter.Metadata.FileExtension);
    }

    [Fact]
    public async Task Export_WritesKnownEngineSyllableCodes()
    {
        using var stream = new MemoryStream();
        await new DoubaoExporter().ExportAsync([Entry("输入法", "shu", "ru", "fa")], stream);

        var bytes = stream.ToArray();
        // 引擎音节表：shu=338、ru=313、fa=120
        Assert.Equal(338, BitConverter.ToUInt16(bytes, 10204 + 18));
        Assert.Equal(313, BitConverter.ToUInt16(bytes, 10204 + 20));
        Assert.Equal(120, BitConverter.ToUInt16(bytes, 10204 + 22));
    }

    [Fact]
    public async Task Export_WritesDefaultContainerAndHeader()
    {
        using var stream = new MemoryStream();
        var result = await new DoubaoExporter().ExportAsync(
            [new WordEntry
            {
                Word = "深蓝词库",
                Rank = 7,
                CodeType = CodeType.Pinyin,
                Code = WordCode.FromSingle(["shen", "lan", "ci", "ku"])
            }],
            stream);

        var bytes = stream.ToArray();
        Assert.Equal(1, result.EntryCount);
        Assert.Equal(0, result.ErrorCount);
        Assert.Equal(90204, bytes.Length);

        Assert.Equal(12001u, BitConverter.ToUInt32(bytes, 0x00)); // dict_id
        Assert.Equal(20230630u, BitConverter.ToUInt32(bytes, 0x04)); // build_date
        Assert.Equal(64u, BitConverter.ToUInt32(bytes, 0x08)); // header_size
        Assert.Equal(90204u, BitConverter.ToUInt32(bytes, 0x0C)); // file_size
        Assert.Equal(204u, BitConverter.ToUInt32(bytes, 0x18)); // index_offset
        Assert.Equal(10000u, BitConverter.ToUInt32(bytes, 0x1C)); // word_cap = 2500 * 4
        Assert.Equal(2500u, BitConverter.ToUInt32(bytes, 0x20)); // slot_count
        Assert.Equal(1u, BitConverter.ToUInt32(bytes, 0x24)); // record_count
        Assert.Equal(10204u, BitConverter.ToUInt32(bytes, 0x28)); // data_offset
        Assert.Equal(80000u, BitConverter.ToUInt32(bytes, 0x2C)); // data_capacity
        Assert.True(BitConverter.ToUInt32(bytes, 0x30) > 0); // data_used
        Assert.Equal(0u, BitConverter.ToUInt32(bytes, 204)); // index[0]

        // 记录：attr 16B + key_len 8B（4 音节）
        Assert.Equal(8, BitConverter.ToUInt16(bytes, 10204 + 16));
        // ext：max_pseudo=1，freq_sum=7，pseudo_sum=1
        Assert.Equal(1u, BitConverter.ToUInt32(bytes, 64));
        Assert.Equal(7u, BitConverter.ToUInt32(bytes, 64 + 8));
        Assert.Equal(1u, BitConverter.ToUInt32(bytes, 64 + 16));
    }

    [Fact]
    public async Task ExportThenImport_RoundTripsWordsAndPinyin()
    {
        var entries = new List<WordEntry>
        {
            Entry("你好", "ni", "hao"),
            Entry("深蓝词库", "shen", "lan", "ci", "ku") with { Rank = 42 },
            Entry("绿色", "lv", "se"),
            Entry("女儿", "nv", "er"),
            Entry("中国", "zhong", "guo")
        };

        using var stream = new MemoryStream();
        var exportResult = await new DoubaoExporter().ExportAsync(entries, stream);
        Assert.Equal(entries.Count, exportResult.EntryCount);

        stream.Position = 0;
        var imported = (await new DoubaoImporter().ImportAsync(stream)).Entries;
        Assert.Equal(entries.Count, imported.Count);

        var byWord = imported.ToDictionary(e => e.Word);
        Assert.Equal("ni,hao", PinyinOf(byWord["你好"]));
        Assert.Equal("shen,lan,ci,ku", PinyinOf(byWord["深蓝词库"]));
        Assert.Equal("lv,se", PinyinOf(byWord["绿色"]));
        Assert.Equal("nv,er", PinyinOf(byWord["女儿"]));
        Assert.Equal("zhong,guo", PinyinOf(byWord["中国"]));
        Assert.Equal(42, byWord["深蓝词库"].Rank);
    }

    [Fact]
    public async Task Export_NormalizesPinyinVariants()
    {
        var entries = new List<WordEntry>
        {
            Entry("绿色", "lü", "se4"),
            Entry("略微", "lüe", "wei4"),
            Entry("虐待", "nüe", "dai4"),
            Entry("中国", "ZHONG1", "guo2"),
            Entry("旅途", "lu:", "tu")
        };

        using var stream = new MemoryStream();
        await new DoubaoExporter().ExportAsync(entries, stream);
        stream.Position = 0;
        var imported = (await new DoubaoImporter().ImportAsync(stream)).Entries;
        var byWord = imported.ToDictionary(e => e.Word);

        Assert.Equal("lv,se", PinyinOf(byWord["绿色"]));
        Assert.Equal("lue,wei", PinyinOf(byWord["略微"]));
        Assert.Equal("nue,dai", PinyinOf(byWord["虐待"]));
        Assert.Equal("zhong,guo", PinyinOf(byWord["中国"]));
        Assert.Equal("lv,tu", PinyinOf(byWord["旅途"]));
    }

    [Fact]
    public async Task Export_SortsBySyllableCodeNumerically()
    {
        // ni = 255，nian = 256；按原始字节序 nian 会排在 ni 前面，按 u16 数值则相反
        var entries = new List<WordEntry>
        {
            Entry("年", "nian"),
            Entry("你", "ni")
        };

        using var stream = new MemoryStream();
        await new DoubaoExporter().ExportAsync(entries, stream);
        var bytes = stream.ToArray();

        // 第一条记录的 key 码应为 255（ni）
        var firstKeyCode = BitConverter.ToUInt16(bytes, 10204 + 18);
        Assert.Equal(255, firstKeyCode);

        stream.Position = 0;
        var imported = (await new DoubaoImporter().ImportAsync(stream)).Entries;
        Assert.Equal("你", imported[0].Word);
        Assert.Equal("年", imported[1].Word);
    }

    [Fact]
    public async Task Export_SkipsInvalidEntries()
    {
        var entries = new List<WordEntry>
        {
            new() { Word = "无编码词", CodeType = CodeType.Pinyin }, // 空编码
            Entry("OK", "O", "K"), // 非拼音音节
            Entry("音节数不符", "yin", "jie"), // 音节数 != 字数
            Entry("你好", "ni", "hao") // 合法
        };

        using var stream = new MemoryStream();
        var result = await new DoubaoExporter().ExportAsync(entries, stream);

        Assert.Equal(1, result.EntryCount);
        Assert.Equal(3, result.ErrorCount);

        stream.Position = 0;
        var imported = (await new DoubaoImporter().ImportAsync(stream)).Entries;
        Assert.Single(imported);
        Assert.Equal("你好", imported[0].Word);
    }

    [Fact]
    public async Task Export_ExpandsBeyondDefaultSlotCount()
    {
        const int count = DoubaoFormat.DefaultSlotCount + 500;
        var entries = Enumerable.Range(0, count)
            .Select(i => Entry(((char)(0x4E00 + i)).ToString(), "a"))
            .ToList();

        using var stream = new MemoryStream();
        var result = await new DoubaoExporter().ExportAsync(entries, stream);
        Assert.Equal(count, result.EntryCount);
        Assert.Equal(0, result.ErrorCount);

        var bytes = stream.ToArray();
        // 槽表按实际词条数扩容，值区偏移随槽表变长而后移
        Assert.Equal((uint)count, BitConverter.ToUInt32(bytes, 0x20));
        Assert.Equal((uint)(count * DoubaoFormat.WordCapacityPerSlot),
            BitConverter.ToUInt32(bytes, 0x1C));
        Assert.Equal((uint)count, BitConverter.ToUInt32(bytes, 0x24));
        Assert.Equal(
            (uint)(64 + DoubaoFormat.DefaultExtSize + count * 4),
            BitConverter.ToUInt32(bytes, 0x28));
        Assert.Equal((uint)bytes.Length, BitConverter.ToUInt32(bytes, 0x0C));

        stream.Position = 0;
        var imported = (await new DoubaoImporter().ImportAsync(stream)).Entries;
        Assert.Equal(count, imported.Count);
    }

    [Fact]
    public async Task Export_ExpandsDataArea()
    {
        var entries = Enumerable.Range(0, DoubaoFormat.DefaultSlotCount)
            .Select(_ => Entry("深蓝词库", "shen", "lan", "ci", "ku"))
            .ToList();

        using var stream = new MemoryStream();
        var result = await new DoubaoExporter().ExportAsync(entries, stream);
        Assert.Equal(entries.Count, result.EntryCount);

        var bytes = stream.ToArray();
        Assert.True(BitConverter.ToUInt32(bytes, 0x2C) > DoubaoFormat.DefaultDataCapacity);

        stream.Position = 0;
        var imported = (await new DoubaoImporter().ImportAsync(stream)).Entries;
        Assert.Equal(entries.Count, imported.Count);
    }

    [Fact]
    public async Task Import_AcceptsNonDefaultExtensionSize()
    {
        // 构造扩展区只有 8 字节、槽数 2 的变长 usr.dat：
        // 导入必须按 header 实读布局，不能写死 140B 扩展区 / 10204 值区偏移。
        using var normalStream = new MemoryStream();
        await new DoubaoExporter().ExportAsync([Entry("你好", "ni", "hao")], normalStream);
        var normal = normalStream.ToArray();
        var keyLength = BitConverter.ToUInt16(normal, 10204 + 16);
        var valueLength = BitConverter.ToUInt16(normal, 10204 + 18 + keyLength);
        var recordLength = 20 + keyLength + valueLength;
        var record = new byte[recordLength];
        Array.Copy(normal, 10204, record, 0, recordLength);

        const int extSize = 8;
        const int slotCount = 2;
        const int indexOffset = 64 + extSize;
        const int dataOffset = indexOffset + slotCount * 4;
        var dataCapacity = recordLength + 64;
        var image = new byte[dataOffset + dataCapacity];

        WriteHeaderField(image, 0x00, 12001);
        WriteHeaderField(image, 0x04, 20230630);
        WriteHeaderField(image, 0x08, 64);
        WriteHeaderField(image, 0x0C, (uint)image.Length);
        WriteHeaderField(image, 0x10, 64);
        WriteHeaderField(image, 0x14, (uint)extSize);
        WriteHeaderField(image, 0x18, (uint)indexOffset);
        WriteHeaderField(image, 0x1C, 30000);
        WriteHeaderField(image, 0x20, (uint)slotCount);
        WriteHeaderField(image, 0x24, 1);
        WriteHeaderField(image, 0x28, (uint)dataOffset);
        WriteHeaderField(image, 0x2C, (uint)dataCapacity);
        WriteHeaderField(image, 0x30, (uint)recordLength);
        WriteHeaderField(image, 0x34, 2);
        WriteHeaderField(image, 0x38, 2);
        WriteHeaderField(image, 0x3C, 16);
        Array.Copy(record, 0, image, dataOffset, recordLength);

        using var stream = new MemoryStream(image);
        var imported = (await new DoubaoImporter().ImportAsync(stream)).Entries;
        Assert.Single(imported);
        Assert.Equal("你好", imported[0].Word);
    }

    [Fact]
    public async Task Import_RejectsInvalidHeader()
    {
        using var stream = new MemoryStream(new byte[100]);
        await Assert.ThrowsAsync<InvalidDataException>(
            () => new DoubaoImporter().ImportAsync(stream));
    }

    private static void WriteHeaderField(byte[] buffer, int offset, uint value) =>
        BinaryPrimitives.WriteUInt32LittleEndian(buffer.AsSpan(offset, 4), value);

    private static string PinyinOf(WordEntry entry) =>
        string.Join(",", entry.Code!.Segments.Select(segment => segment[0]));
}
