# 5-imports-all：导入格式全覆盖

56 个用例，覆盖 `--list-formats --json` 列出的全部 56 种导入格式（`wetype` 因微信输入法词库加密已从列表移除）；每条用例
`-i <format> -o self -F "213 ,nyyy"`，把导入结果统一输出为 CSV 并与 `expected/i-<format>.expected` 逐字节比对。

## 数据来源

- `source/gen/<format>.sample`：由 `6-exports-all/expected/x-<format>.expected` 复制而来，
  即先用统一 CSV 导出成该格式，再回读，构成"导出 → 导入"链路。样本已提交为静态文件。
- `source/real/`：仅可导入格式（bdpybin/qcel/qpyd/bdict/rimedb/uwl/jdmb/ld2）使用
  从 `src/ImeWlConverterCoreTest/Test/` 复制的真实样本，避免依赖各分支不同的样本目录。
- `source/emoji.sample`：按 `emoji\tword` 格式合成的小样本。

样本与金样全部放在本目录内，因此同一份 `test-config.yaml` 可在 C# 与 Rust 两个分支直接运行。

## 维护

- 修改规范数据或 CLI 行为后，在仓库根目录执行
  `bash tests/integration/scripts/regenerate-all-goldens.sh` 重生成全部金样。
- 新增格式时先补 `6-exports-all` 的导出用例，再在 `5-imports-all` 增加对应用例；
  `coverage-report.sh --check` 会把未覆盖格式报为失败。
- `wetype` 是目录型 LevelDB 格式，需要真实微信输入法用户词库目录，CLI 黑盒不可达，
  已在 `TEST-MATRIX.md` 的「已知缺口」登记。
