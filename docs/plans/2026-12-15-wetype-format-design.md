# 微信输入法词库导入导出设计

- 日期：2026-12-15
- 状态：已实现（导入 / 合并 / 覆盖，macOS + Windows 目录结构；待真机验证重启后候选排序）
- 格式 ID：`wetype`
- 显示名：微信输入法
- 类型：目录型、二进制（LevelDB）

## 1. 背景与目标

微信输入法的个人词库不是单个文件，而是每个账户一个 **LevelDB 目录**。本设计让 imewlconverter：

- **导入**：读取微信输入法个人词库目录，得到「词 + 拼音 + 词频」。
- **导出**：直接把转换结果写回微信输入法现有账户库，支持「合并 / 覆盖」，重启输入法后生效。
- **跨平台**：同时识别 macOS 与 Windows 的目录结构和键布局。

非目标：常用语（MMKV）、云同步、bigram / prefix 等上下文统计的迁移、Linux。

## 2. 目录与平台差异

| | macOS | Windows |
|---|---|---|
| 数据根 | `~/Library/Application Support/WeType` | `%USERPROFILE%\AppData\LocalLow\TENCENT\WeType` |
| 用户库 | `userDict/v5/<dbid>` | `DictDir2/v5/<account_id>` |
| 热词 / 屏蔽 | `userDict/user_hot_word` | `DictDir2/user_hot_word` |
| 中文键 | `!u_d_v_p!<拼音>\x01<词>` | `!u_d_v_p!<拼音>\x01<词>\x01<7B>` |
| 词频位置 | value 第 2 字节（u8）；另有 `!v2u!<拼音>`（u32 计数） | key 末尾 7B：`[u8 频次][u32 词条ID][u16 pad=0]` |
| 英文键 | `!en_fe!<word>` | `!en_fe!<word>`、`!env2!` |

### 2.1 目录定位

`WeTypePathResolver` 接受三类路径：数据根、`v5` 目录、具体账户目录。在给定路径下寻找包含 `CURRENT` 文件的 LevelDB 目录。未提供路径时使用当前 OS 的默认根目录。

- 导入：允许匹配到多个账户库，合并读取（同拼音同词取最大词频）。
- 导出：必须唯一确定一个目标账户库；多个时报错并要求指定具体目录。

### 2.2 变体判定

不依赖 OS 猜测，按键形状判定：

1. 抽样 `!u_d_v_p!` 键，尝试按 Windows 规则解析末尾 7 字节；
2. 若 `pad == 0` 且词条/拼音合法 → Windows；
3. 否则按 macOS：按键中唯一的 `\x01` 切分为拼音、词条。

Windows 键尾部可能包含 `0x01`，**必须先固定剥掉末尾 7 字节，再按 `\x01` 切分**。

## 3. 值编码

所有词条 value 使用同一混淆与校验：

- 数据区每个字节 = `(明文 + 密钥) mod 256`，解密 = 减去密钥；`u_d_v_p` / `en_fe` / `v2u` 的密钥均为 `0x06`。
- 尾部 8 字节（解密后）：`[(len-14) & 0xFF][FA FA FA][54 9F 54 9F]`。
- `!v2u!` / `!en_fe!` 解密后布局：
  - `[0]` 类型/保留（`v2u` 为 0）
  - `[1]` 词面 UTF-8 字节数
  - `[3:7]` u32 词频
  - `[7:11]` u32 时间戳
  - 中间为统计区（含 float 权重等未知字段）
  - `[len-8-wlen : len-8]` 词面 UTF-8
- `!u_d_v_p!` 解密后为固定 65B 载荷 + 8B 尾部：`[0]=1`、`[1]=u8 词频`，其余大部分为零，含少量未完全验证字段（保留为模板重建，不臆造非零值）。

> 实现中未知统计区以「现有记录模板 + 仅替换词长/词频/时间/词面」重建；不做字节级猜测，先以注入实测确认。

## 4. 导入映射

| 来源键 | 处理 |
|---|---|
| `!u_d_v_p!` | 解析拼音/词条（按平台规则），词频取 value 第 2 字节或 key 尾部 u8 |
| `!v2u!`（macOS） | 同拼音首选词，词频取 u32；用于补齐与提权 |
| `!en_fe!` | 英文词条，无拼音（`CodeType.NoCode`），词频取 u32 |
| `user_bigram*` / `user_prefix*` / `ublockl2` / `disd` | 不导入 |

规则：

- 拼音保持原样：逗号分隔音节、拉丁字母原样（如 `V,bang` → `V榜`），不按汉字重算，避免多音字/混排丢读音。
- 词频优先级：`v2u` u32 > `u_d_v_p` u8 > 0。
- 中英文分流：**词面为纯 ASCII → 英文（`en_fe`）；含汉字 → 中文（`v2u` + `u_d_v_p`）**。
- 缺失词频交给现有 `DefaultWordRankGenerator` 补齐（只补 `Rank == 0`，不覆盖导入值）。

## 5. 导出策略

### 5.1 模式

由用户选择：

- **合并（默认）**：同键 `freq = max(旧, 新)`；只写有变化的键；从不删除已有词。
- **覆盖**：对现有 `v2u` / `u_d_v_p` / `en_fe` 发删除，再写导入项；bigram / prefix 等统计保持不动。

### 5.2 写入键

| 平台 | 中文 | 英文 |
|---|---|---|
| macOS | `!v2u!<拼音>` + `!u_d_v_p!<拼音>\x01<词>` | `!en_fe!<word>` |
| Windows | `!u_d_v_p!<拼音>\x01<词>\x01<7B>`（词条 ID 自动分配、pad=0） | `!en_fe!<word>` |

- `!v2u!` 每个拼音只能容纳一个首选词；其余同拼音候选靠 `!u_d_v_p!` 保留。
- 空编码 / 无拼音且非 ASCII 的词条跳过并计入 `skipped`。

## 6. 架构改动

### 6.1 目录型格式契约（新增可选接口，不破坏现有实现）

```csharp
public interface IDirectoryFormatImporter : IFormatImporter
{
    Task<ImportResult> ImportDirectoryAsync(
        string directory, ImportOptions? options = null, CancellationToken ct = default);
}

public interface IDirectoryFormatExporter : IFormatExporter
{
    Task<ExportResult> ExportDirectoryAsync(
        IReadOnlyList<WordEntry> entries, string directory,
        ExportOptions? options = null, CancellationToken ct = default);
}
```

- `FormatPluginAttribute` / `FormatMetadata` 增加 `IsDirectory`；Source Generator 负责带出。
- `ConversionPipeline` 路由：输入路径为目录且 importer 实现该接口时走目录导入；输出同理。
- `WeTypeImporter` / `WeTypeExporter` 的 Stream 方法抛 `NotSupportedException`，避免被误当文件格式。

### 6.2 CLI / GUI

- CLI：`-i wetype <目录>`、`-o wetype --output <目录>`，新增 `--wetype-mode merge|replace`（默认 `merge`）与 `--kill-ime`。
- GUI（macOS / WinForms）：选中 `wetype` 作源时自动带出默认数据目录，「...」仍为选文件；导出到 `wetype` 时由软件定位默认数据根，不再选目录；写入前弹「合并 / 覆盖」选择框，仅在 LOCK 获取失败时才提示结束输入法进程。
- `--list-formats` 标注该格式为目录型。

## 7. 写入流程与安全

1. 解析目标变体、读取现有 `v2u` / `u_d_v_p` / `en_fe`。
2. **独占 LOCK**：管道在内存中完成解析转换后，导出器先独占打开 `LOCK`。失败时 GUI 通过 `ResolveWriteLockContention` 回调提示用户并结束 `WeType` / `wetype_server` 等进程，CLI 需显式 `--kill-ime`；处理后重试获取锁。用户放弃则直接报错。
3. **备份**：复制账户库目录（跳过 `LOCK`）到同级 `userDict_backup_yyyyMMdd_HHmmss`；写入异常时自动回滚，写完在 `finally` 释放锁。
4. **计算差异**（见第 5 节）。
5. **追加 WAL**：
   - 读取 `CURRENT` → `MANIFEST`，取当前 last sequence；
   - 构造 `WriteBatch(seq+1)`，按 LevelDB 32KB 块规则（FULL / FIRST / MIDDLE / LAST）与 **CRC32C（LevelDB mask）** 追加到当前 `.log`；
   - 不重写 SST / MANIFEST，交由引擎下次启动自行 compaction。
6. 输出统计：`added` / `updated` / `unchanged` / `deleted` / `skipped` 与备份路径。

## 8. 错误处理

- 目录不存在、缺少 `CURRENT`、未找到账户库：明确报错。
- 单键解析失败：计数并跳过，不中断整体导入。
- 写入失败：自动用备份回滚，并报告原始异常。
- 云同步：提示导入期间断网或退出登录，避免被云端覆盖。

## 9. 实现要点

不引入原生 LevelDB 依赖，全部纯托管实现，放在 `src/ImeWlConverter.Formats/WeType/`：

- `WeTypeSpec.cs`：路径、键前缀、值编码、常量。
- `WeTypePathResolver.cs`：跨平台目录识别与变体判定。
- `LevelDbReader.cs`：`.ldb`（Snappy 块）与 `.log`（WAL）解析。
- `LevelDbWriter.cs`：WAL 追加与 WriteBatch 编码。
- `Crc32C.cs`：Castagnoli，表驱动 + 硬件加速回退。
- `Snappy.cs`：仅解压的最小实现。
- `WeTypeImporter.cs` / `WeTypeExporter.cs`。

## 10. 测试计划

- 单元：
  - macOS / Windows 两种 `u_d_v_p`、`en_fe` 编解码往返；
  - 路径解析（根 / v5 / 账户目录、单/多账户）；
  - 合并、覆盖差异计算；
  - CRC32C 已知向量、WAL 分块边界、Snappy 解压。
- 集成：
  - 用自写库构造临时 LevelDB → 导入 → 导出 → 再导入，校验条目与词频；
  - 幂等：同一输入重复导入应 0 变更；
  - `--list-formats` 基线加入 `wetype`。
- 实机（人工，记录在实现 PR）：
  - 注入测试词 → 重启微信输入法 → 验证候选排序与上屏；
  - macOS 与 Windows 各验证一次。

## 11. 风险与限制

- `u_d_v_p` / `v2u` 值中的统计区存在未完全验证字段，写入依赖模板重建，需实机确认引擎接受。
- `_bloom_filter.bin`、`engine/user_dict/tmp_mmap_*` 为派生缓存；写入后不主动修改，若引擎不重建可能短期漏词，需验证。
- 覆盖只清理个人词条，不清理统计表，可能出现残留上下文。
- 多账户、云同步冲突、输入法版本升级导致的格式变化需持续跟进。

## 12. 参考

- macOS 本机实测：`userDict/v5/<dbid>/`，`!v2u!` 携带 u32 词频，`!u_d_v_p!` value 第 2 字节为词计数。
- imefuse 验证报告（三家 macOS 输入法词频互通）：`!v2u!` 写入与重启生效。
- wetype-dict-format（Windows 逆向）：`%LocalLow%\TENCENT\WeType\DictDir2\v5`，`u_d_v_p` 键尾部 7 字节布局，值单字节 +6 混淆与 `A55AA55A` 尾。