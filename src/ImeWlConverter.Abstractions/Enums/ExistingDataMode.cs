namespace ImeWlConverter.Abstractions.Enums;

/// <summary>导出到已有词库时对既有数据的处理方式。</summary>
public enum ExistingDataMode
{
    /// <summary>合并：保留已有词条，同键词频取较大值。</summary>
    Merge,

    /// <summary>覆盖：删除已有的个人词条后写入导入内容。</summary>
    Replace,
}