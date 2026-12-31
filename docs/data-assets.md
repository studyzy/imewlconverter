# 数据资产清单与净室边界

对应 `rewrite-in-rust` 变更任务 1.1。本文件是净室重置（任务 1.2）前记录的数据资产基线：任何迁移都以本清单与校验和为准，禁止从未经确认的外部来源替换数据。

## 1. 净室边界

- **保留**：`tests/integration/` 全部内容原样保留（集成测试脚本、用例、夹具、期望输出）。任务 5.6 只改其中的执行命令指向新 `imewlconverter` 二进制，不改断言与期望。
- **迁移**：`src/ImeWlConverter.CodeData/Resources/` 下的 10 个码表/简繁映射文件，作为**数据资产**迁入 `data/codetables/`，由 `imewl-codedata` 以 `include_str!` + `OnceLock` 内嵌。它们是兼容性输入数据，不属于 C# 实现代码。
- **不迁移**：`tests/integration/test-cases/` 下的测试夹具与期望文件原地保留，避免产生两份真值；本文件登记其路径与校验和作为回归基准。
- **补迁移**：任务 1.2 净室重置删除整个 `src/` 时误删了 `src/ImeWlConverterCoreTest/Test/`（33 个）与 `src/ImeWlConverterCoreTest/Resources/`（3 个）下的真实测试夹具（数据资产，非 C# 源码）。现按**本仓库自己的 git 历史** `HEAD:` 逐字节恢复到 `data/fixtures/`（36 个，文件名不变），清单、校验和与来源见第 4 节；集成测试与 `cli-baseline.sh` 的引用路径已同步改指该目录。未使用外部参考仓库。
- **已从受跟踪树移除**：`参考/` 目录（15 个历史收集的原始来源资料，含第三方 exe/rar/7z/xls/字典等）已于 2026-12-28 移除，不再随源码分发（仅保留在 git 历史中，可恢复追溯）；原因是这些文件缺少可确认的第三方再分发授权。构建与测试不依赖它们。
- **外部参考**：`/code/studyzy/imewlconverter_csharp` 只读，仅作行为参考；不复制其源码，不进入构建、测试或运行时链路。

## 2. 待迁移码表与简繁映射（10 项）

目标目录 `data/codetables/`，文件名保持不变。校验和为 SHA-256。

| 源路径 | 大小（字节） | SHA-256 | 目标路径 | 用途/来源 |
|---|---|---|---|---|
| `src/ImeWlConverter.CodeData/Resources/Cangjie5.txt` | 788013 | `7a5ff50fcb5c132cb47842f67c4071050f176d24242006e4a49f7df592434e7b` | `data/codetables/Cangjie5.txt` | 仓颉五代编码表；`参考/郑码5_6.6编码表.7z` 等历史资料整理 |
| `src/ImeWlConverter.CodeData/Resources/ChaoyinCodeMapping.txt` | 3401 | `002b74dc01e2d522d58c12529bd9d280fbd2273b28b231087ed9c4bedc2a4b2e` | `data/codetables/ChaoyinCodeMapping.txt` | 超音码映射；`参考/ChaoyinCodeMapping.txt` 同源 |
| `src/ImeWlConverter.CodeData/Resources/ChineseCode.txt` | 741049 | `4ebb64f30855b14d1badb81ef7543721669d6912460a7a3940b36cc7a3f88054` | `data/codetables/ChineseCode.txt` | 汉字编码表 |
| `src/ImeWlConverter.CodeData/Resources/Erbi.txt` | 194177 | `e29789d611802deb4c032d3932157e06a2ea801da02eaeccb447c1349ffa140a` | `data/codetables/Erbi.txt` | 二笔编码表（青松/超强/现代/隐形） |
| `src/ImeWlConverter.CodeData/Resources/S2T.txt` | 32549 | `b2ceecb8b7a11eb8fd9416b48526569671c6e7ae62656786aa3f324556e3a005` | `data/codetables/S2T.txt` | 简→繁映射（OpenCC 映射表整理） |
| `src/ImeWlConverter.CodeData/Resources/Shuangpin.txt` | 13050 | `d75c8e36485105c2816504a853bf70e9814557b513ee64b022e7777582372545` | `data/codetables/Shuangpin.txt` | 9 种双拼方案表头与映射 |
| `src/ImeWlConverter.CodeData/Resources/T2S.txt` | 34314 | `f5b690bce2b3136919f8240910fd3fe99fea64b0892a7c60bd6352b65e468e10` | `data/codetables/T2S.txt` | 繁→简映射（OpenCC 映射表整理） |
| `src/ImeWlConverter.CodeData/Resources/WordPinyin.txt` | 27464 | `5683522f0ea561f3dc59369835e72fae422093e3bfcdaf9cc1acc27c9adbc7b7` | `data/codetables/WordPinyin.txt` | 汉字拼音对照；`参考/GBK.txt`、`参考/8万精准超小词库.txt` 等历史资料整理 |
| `src/ImeWlConverter.CodeData/Resources/Zhengma.txt` | 348981 | `5a42429ac365da5f36518ba6d8af7fe44b186c95f8624ebffed707db7daa0d67` | `data/codetables/Zhengma.txt` | 郑码编码表；`参考/郑码5_6.6编码表.7z` 同源 |
| `src/ImeWlConverter.CodeData/Resources/Zhuyin.txt` | 4940 | `681168ed7415ec76c9ebef8de223d7d56b30f348c8fa113a91be8322068d378e` | `data/codetables/Zhuyin.txt` | 注音符号映射；`参考/注音符号与汉语拼音对照表.xlsx` 同源 |

合计 2 187 938 字节。任务 1.2 迁移后应以 `sha256sum data/codetables/*` 逐项复核；任务 3.2 的 `imewl-codedata` 测试应断言条目数量与关键样例，防止静默丢数据。

### 2.1 许可与来源状态

- `S2T.txt`、`T2S.txt` 标注为 OpenCC 映射表整理，OpenCC 采用 Apache-2.0；其项目归属与 Apache License 2.0 全文见 [`THIRD_PARTY_NOTICES.md`](../THIRD_PARTY_NOTICES.md)。
- 其余 8 个码表由本仓库历史 `ImeWlConverter.CodeData/Resources/` 迁入，来源为仓库内历史资料整理；仓库内没有逐项第三方许可证文件，再分发范围应由 owner 确认。
- `data/codetables/` 与 `data/fixtures/` 是 GPLNC-1.0 项目中的兼容性数据/测试资产；第三方原始权利不因本项目的 GPLNC 许可而消失，详见 `THIRD_PARTY_NOTICES.md` 与 `NOTICE`。

## 3. `tests/integration/` 保留基线（59 个文件）

采集命令：`find tests/integration -type f -print0 | sort -z | xargs -0 sha256sum`。
任务 1.1 与 1.2 的验收条件「`tests/integration` 内容未改动」即以本清单逐项比对；任务 5.6 修改脚本后，本节作为「哪些文件被允许改动」的对照基线。夹具迁移时，把引用路径改为 `data/fixtures/` 的脚本/配置/文档的校验和更新为当前值（断言、期望文件、用例数量均不变），并同步任务 5.6 已改动的 `lib/test-helpers.sh` 与 `run-tests.sh`；其余条目保持基线值（`reports/test-results.xml` 允许变化）。

2026-12-28 清理 .NET/C# 遗留：把集成测试文档里描述当前操作方式却仍写 `dotnet build` / `ImeWlConverterCmd` / 旧冒号参数的部分改为 Rust CLI 与 GNU 风格参数，并把孤儿脚本 `4-regression/verify-list-formats.sh` 改为复用 `IMEWL_CLI` 约定；上述 5 个文件的校验和已同步更新为当前值，格式清单断言与用例数据未改动。 另：GPLNC-1.0 合规整改为受跟踪源/脚本补充统一许可证文件头后，上述脚本类文件的校验和已按当前内容同步更新。

2026-12-31 跨平台 CI 接入修复：Windows Git Bash 接入原生 `python3` 后，`lib/yaml-parser.sh` 与 `lib/test-helpers.sh` 中涉及 `python3` 的路径需做 MSYS 与原生路径互转（`yaml-parser.sh` 规范化结果转回 `/` 分隔并改用 `sys.argv` 传参，`test-helpers.sh` 掩码比较参数经 `cygpath -w` 转换且在 Python 失败时如实返回失败）。仅改动这两个脚本的路径兼容性代码并同步上述两行 SHA-256，测试断言、期望文件与用例数量均未改动。

### 3.1 测试夹具与期望（40 个，位于 `test-cases/`）

| SHA-256 | 路径 |
|---|---|
| `fdc4ea2ef2af8f01f3bdeed3cc81e76557d2c4cca3a78ef26621cfabd4d3e800` | `tests/integration/test-cases/1-imports/expected/t01-scel-to-csv.expected` |
| `adce939f8a9d83ebf56899918ca8a8732c1c9965898df0c25a75897d1425e69c` | `tests/integration/test-cases/1-imports/expected/t02-qqtxt-to-csv.expected` |
| `82918a717d3e57d849a8852329ec5afca0703cecfbd939846447acb2b1ab52bd` | `tests/integration/test-cases/1-imports/expected/t03-qpyd-to-csv.expected` |
| `902824799d84e0291c3193f042eb8de94e2e6976f95a30d993cb02130f6da17a` | `tests/integration/test-cases/1-imports/expected/t04-qcel-to-csv.expected` |
| `a670ff8c8efd846ec5cc9a9eabf46dd096a79e2a540269d3954532e2128715df` | `tests/integration/test-cases/1-imports/expected/t05-bdict-to-csv.expected` |
| `99d46881ca5af8b49a3fc2a9eb9b9a5e09a0460c2c04ecca27b069ca9e7d45fe` | `tests/integration/test-cases/1-imports/expected/t06-rime-to-csv.expected` |
| `4cd4b64c7802bb053d392b48ca5b7ad35dd5fc6c19cd191e4db6fb5f760ba70b` | `tests/integration/test-cases/1-imports/expected/t09-word-to-csv.expected` |
| `6e9240383f822c025fe48d72d1e531a86e60c281b1ee1d48887e924c178d7cf4` | `tests/integration/test-cases/1-imports/expected/t12-gbk-to-csv.expected` |
| `6e9240383f822c025fe48d72d1e531a86e60c281b1ee1d48887e924c178d7cf4` | `tests/integration/test-cases/1-imports/expected/t13-utf8nobom-to-csv.expected` |
| `0a85266f2a3c2d7cc72005d976f530dde8af4c132a92aa81cadb0bb5e273a5dc` | `tests/integration/test-cases/1-imports/README.md` |
| `eba01f0a94750601612c9c64599320edeccc0869883b7f1bb6713aefdf504bbd` | `tests/integration/test-cases/1-imports/test-config.yaml` |
| `4ae5b9a4e29a36e000e02ed05d08a050e921f015d7620f426f23b7344ac4fd89` | `tests/integration/test-cases/2-exports/expected/e01-csv-to-sgpy.expected` |
| `e60ca581b01a75deeff4acb896b4c6c294e83e65235f0a673492156fa348abe2` | `tests/integration/test-cases/2-exports/expected/e02-csv-to-qqpy.expected` |
| `bc75fea814a3bb651900aa08bc9b3660e24c0f0be41cd836a1b21b1e16f2271d` | `tests/integration/test-cases/2-exports/expected/e03-csv-to-rime.expected` |
| `0a28070188b05ceaf833712e29376bbb2cf5ff07e3445309ed903f5c4cb61d44` | `tests/integration/test-cases/2-exports/expected/e04-csv-to-mspy.expected` |
| `889cc73623950dd41f454ad244390366f4580b4d57dc7764769023e5e910277f` | `tests/integration/test-cases/2-exports/expected/e06-csv-to-ggpy.expected` |
| `bde367dad93a24ee558e91402d61bb04fb75571f8cc5a372ee8d4f0a1a04a386` | `tests/integration/test-cases/2-exports/expected/e07-csv-to-bdpy.expected` |
| `245d2060703d8f5a49270b22272ad29378830686a2295999cbe43304e0fb77e3` | `tests/integration/test-cases/2-exports/expected/e08-csv-to-pyjj.expected` |
| `999f21ce1beabdefdfc4b43fddd89ee2944b787da7ce4e5e6cf6b3a19d1fe554` | `tests/integration/test-cases/2-exports/expected/e09-csv-to-zgpy.expected` |
| `6b166eed88485a555e58384eebbbfd57385830ecc441fdc7341b4d4de861198f` | `tests/integration/test-cases/2-exports/expected/e14-csv-to-libpy.expected` |
| `af98c26f4c86e8d642db6d8ceb979da8d77f9845cff7f62f50b50b0488b99a7e` | `tests/integration/test-cases/2-exports/expected/e15-csv-to-fit.expected` |
| `b7f3b865a7075a41c29fc84d29adf7cde09b93794d7ba212801472e709f12341` | `tests/integration/test-cases/2-exports/expected/e16-csv-to-plist.expected` |
| `a673c557136dd6e8ba58d91e8c9e486e9668243fd003d4a5bcdc78cc426096ea` | `tests/integration/test-cases/2-exports/expected/e17-csv-to-array30.expected` |
| `7bea51261bd0adac5ed4c967c7aea8dc879ded9983c171e031c43a822bec2229` | `tests/integration/test-cases/2-exports/README.md` |
| `79346f7e4d57e9618943d130b8ff00fc34696220bddddb44c2a582139d8d2451` | `tests/integration/test-cases/2-exports/source/source-data-csv.txt` |
| `44c0a153a6a3871d9dcec231bbb1054c8950be5e957607ffdd48ee6bf32fa002` | `tests/integration/test-cases/2-exports/test-config.yaml` |
| `d2822c63c0de81c1a73b64e479e8fac691e0c15fe3b9eb548d1c6b9f00463208` | `tests/integration/test-cases/3-advanced/expected/a01-freq-filter.expected` |
| `40daade55094c36a36711941a33586534ee0e952c792f628e1fa48d0991d215a` | `tests/integration/test-cases/3-advanced/expected/a02-length-filter-short.expected` |
| `f24c7310c7c49eb04ddc2d7c4f85d736a2e1f081aa3cc995a580e4839a0f7aa4` | `tests/integration/test-cases/3-advanced/expected/a03-length-filter-long.expected` |
| `9338e6b088dbca64dbb84c556d6b8566f11e0fdb50ad516e5d5701542c067264` | `tests/integration/test-cases/3-advanced/README.md` |
| `a6ed2bd3f5fb6c0053547ea114613087fd21bbe4fec04286dc5311926fbe5c90` | `tests/integration/test-cases/3-advanced/source/mock-data.csv` |
| `0e49c035059529708fef085f361d9d79f418f2d137f2e2991e73af4a8c12e8eb` | `tests/integration/test-cases/3-advanced/source/words.txt` |
| `0193e87f64f8f54f459c8adf420e5ad47e9559e27b9848a0ce423b1009e92075` | `tests/integration/test-cases/3-advanced/test-config.yaml` |
| `8a67a62e4225783063dc47a56d97bdef500d24e7f4fd5f0a78637685e8849c16` | `tests/integration/test-cases/4-regression/expected/r01-word-to-wb98.expected` |
| `8a67a62e4225783063dc47a56d97bdef500d24e7f4fd5f0a78637685e8849c16` | `tests/integration/test-cases/4-regression/expected/r02-word-to-wb86.expected` |
| `8a67a62e4225783063dc47a56d97bdef500d24e7f4fd5f0a78637685e8849c16` | `tests/integration/test-cases/4-regression/expected/r03-word-to-jd.expected` |
| `8a67a62e4225783063dc47a56d97bdef500d24e7f4fd5f0a78637685e8849c16` | `tests/integration/test-cases/4-regression/expected/r04-word-to-wbnewage.expected` |
| `795f56cb3ba0990d2ca779ce36ae51f33fcbd4428f57b948585a1fc6b4b2fa38` | `tests/integration/test-cases/4-regression/source/word-list.txt` |
| `9efbb5ded0f80101fd6a9ecfd12f45346aba8de740c70a3489eff87e1e51f56f` | `tests/integration/test-cases/4-regression/test-config.yaml` |
| `3bf5460173dc977c3801bd2478f905f65ee7a866af6348d0e148a39eae42574c` | `tests/integration/test-cases/4-regression/verify-list-formats.sh` |

### 3.2 测试框架与文档（19 个）

| SHA-256 | 路径 |
|---|---|
| `bc002378ee9a1ef5403d019ef20a3d92d458d048c15e066c6eb6f3a80632edcd` | `tests/integration/cli-baseline.sh` |
| `2a8663f564abe538e108d6c15abf56bda12e2772cf938866c042499a5a43a3fd` | `tests/integration/docs/adding-tests.md` |
| `792524b87eb15fe03c833bbc1e5bda0e6c31b8c09c17b14f71b5c5274f282f6b` | `tests/integration/.gitignore` |
| `300309fbdde0359726ea8466b09bd83263a8e4e8bd7084c319c67cc8123a5c2f` | `tests/integration/lib/color-output.sh` |
| `4aa0754a0df8846c1f59467e3d7da9d3485cf7c7c638610ece7b04a7eda81d60` | `tests/integration/lib/gui-automation.ps1` |
| `f0e797ef85ae8b6787ba61b97cc45ed548b387e71601cfe78d39f1ecb06e535d` | `tests/integration/lib/report-generator.sh` |
| `69c476e5a504d9f3d70e95e2b81208300d5bba7fdfcd739364e19c7d697c5515` | `tests/integration/lib/take-screenshot.ps1` |
| `05ac294c21b7f0c06013e46d90c5c4686851a57152d674506e77947101cf5d19` | `tests/integration/lib/test-helpers.sh` |
| `79862cb1eae7e7d089034a048d9686602f9a46d5665917fe688cc087e517003f` | `tests/integration/lib/yaml-parser.sh` |
| `3cb9a674d4f23c199974d8d758b6b583af3a47b58d89c1534ad42894f2c21e46` | `tests/integration/MIGRATION-GUIDE.md` |
| `53c9535c7ee578b1b31d8cc3a54a02cee72618409aeea41a096d45907461b373` | `tests/integration/README.md` |
| `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` | `tests/integration/reports/.gitkeep` |
| `da506b0ca265a14b8839abd8a8db16a27e0dad0c44fe299c06bfade8c952c70a` | `tests/integration/reports/test-results.xml` |
| `8b817debc001d16ee46ffdf604c2b55062da5f6498f39e459f65e4dc475b1491` | `tests/integration/run-tests.sh` |
| `f5cf40a7cd442836174b54b607e3c2fc9d1137f8875488d0889de5e62284bbb8` | `tests/integration/scripts/regenerate-expected-csv.sh` |
| `1314544057beccc1ca447131525fc82d4dfa92ff9b2c272a7a84b5acbc9a2412` | `tests/integration/scripts/regenerate-expected-exports.sh` |
| `728007679c1b877177597a9071bae6f1cf33b88864ae5d51de961f1dc2983c85` | `tests/integration/TEST-MATRIX.md` |
| `21e7fb4148c9c0ef8351405fc628c5ff9c003863aee076fab0805d240a95638f` | `tests/integration/windows-gui-matrix.ps1` |
| `1909e2dcc2c43931f32ef15e772faac006be5220e1bde247431145e7a054c8a6` | `tests/integration/windows-ime-e2e.ps1` |

> `reports/test-results.xml` 是既有测试产物，非期望数据；迁移/核查时允许其变化。

## 4. 恢复的测试夹具 `data/fixtures/`（36 个）

任务 1.2 净室重置误删的真实测试夹具（数据资产，非 C# 源码）。来源全部为**本仓库自己的 git 历史**（`git show HEAD:<源路径>`），逐字节恢复、文件名不变；未使用外部参考仓库 `/code/studyzy/imewlconverter_csharp`。其中 33 个来自 `HEAD:src/ImeWlConverterCoreTest/Test/`，3 个（`GooglePinyin.txt`、`NoPinyinWordOnly.txt`、`PinyinJiajia.txt`）来自 `HEAD:src/ImeWlConverterCoreTest/Resources/`；全部平铺到 `data/fixtures/`，无重名。

校验和为 SHA-256，已用 `sha256sum data/fixtures/<文件名>` 与 `git show HEAD:<源路径> | sha256sum` 逐项比对一致。采集命令：`find data/fixtures -type f -print0 | sort -z | xargs -0 sha256sum`。

### 4.1 权利状态与来源说明

- 36 个夹具全部从本仓库自身 git 历史逐字节恢复，来源登记为 `HEAD:src/ImeWlConverterCoreTest/Test/` 或 `Resources/`；未使用外部参考仓库的源代码。
- 这些夹具包含真实输入法导出的词库/用户数据样本（如 `.scel`、`.bdict`、`.qcel`、`.uwl`、`.mb`、`.dat`、`.bcd` 等），仓库内没有逐项第三方再分发授权文件；保留用于回归测试，owner 需确认各文件的再分发权，无法确认时应替换为合成夹具或从公开分发移除，不得静默删除导致测试失败。
- `data/fixtures/微软拼音.dctx` 等文件内的 `ns1:Copyright` 字段为格式内容而非本仓库许可声明；本仓库不主张这些第三方数据的所有权。
- `tests/integration/test-cases/` 中的真实词库/样本与 `tests/golden/` 金样同样来自本仓库历史（含旧参考实现采集数据），可能包含第三方输入法数据；其再分发权利未在仓库内逐项确认，需 owner 复核并在无法确认时替换为合成样例。

| 文件名（`data/fixtures/` 下） | 大小（字节） | SHA-256 | 来源（本仓库 git 历史） |
|---|---|---|---|
| `array30.txt` | 811384 | `11dbf7d0373c839115d89f3177f687b703de4e2e1608f354be2c3d9f93c1c3bf` | `HEAD:src/ImeWlConverterCoreTest/Test/array30.txt` |
| `gbk-word.txt` | 5 | `a02e7518731bdf52d2c747376fa5ab5622026522ecd898a4e19f340c614cb2fc` | `HEAD:src/ImeWlConverterCoreTest/Test/gbk-word.txt` |
| `GBoard_dictionary.txt` | 146 | `c1b0757aa9110a5f09f926fd25a8a625cde2a4617e250ad3a0c8c60ddb2ab2d1` | `HEAD:src/ImeWlConverterCoreTest/Test/GBoard_dictionary.txt` |
| `gboard_user_dict.dict` | 5312 | `f54592d0b3a61f3fef6597e25ed2b64742c21689cb1b95f093ba2b35fb576902` | `HEAD:src/ImeWlConverterCoreTest/Test/gboard_user_dict.dict` |
| `gbzy.txt` | 16 | `df6f71cca8bdaff00f6fcf908226688dff9639036a320d7845afca637e67ccf5` | `HEAD:src/ImeWlConverterCoreTest/Test/gbzy.txt` |
| `g.ld2` | 1038968 | `b78c95338fd24bd4c0cf845a570c2f7ed830fe91b1a9187bc8c14b03c2fb4db6` | `HEAD:src/ImeWlConverterCoreTest/Test/g.ld2` |
| `GooglePinyin.txt` | 297 | `f23c6a4b25f19dc26aa57c2d1312ef2a0a13e651568baa7b114b38e414ec9aee` | `HEAD:src/ImeWlConverterCoreTest/Resources/GooglePinyin.txt` |
| `i.ld2` | 1649888 | `9555126b55fcbdb98ad66ebde3b554b01805bce5542196bbf518bc480574011c` | `HEAD:src/ImeWlConverterCoreTest/Test/i.ld2` |
| `luna_pinyin_export.txt` | 452 | `84903c366cb63f2c55887482a79629b839e9ce3c147e90868691b8712a40794d` | `HEAD:src/ImeWlConverterCoreTest/Test/luna_pinyin_export.txt` |
| `movie.bdict` | 1566946 | `135c13dbecd8f60b52d9bc1fafaf70db6404f9a1c584ed8952c9f6dc6f4e29d0` | `HEAD:src/ImeWlConverterCoreTest/Test/movie.bdict` |
| `NoPinyinWordOnly.txt` | 100 | `02cc64c55226a08d0216dc186863ce3094b50cf9da9caf2308d2933c1c2bf1ef` | `HEAD:src/ImeWlConverterCoreTest/Resources/NoPinyinWordOnly.txt` |
| `PinyinJiajia.txt` | 180 | `b41b1b6706335801257212d8664bdf630f211fef8c5468d3740db1092ca0ea63` | `HEAD:src/ImeWlConverterCoreTest/Resources/PinyinJiajia.txt` |
| `QQPinyin_English.txt` | 62 | `27ec7f8154d30d951c766e01b34e5bcc92de6964f37303bce348efe5dbba6dbf` | `HEAD:src/ImeWlConverterCoreTest/Test/QQPinyin_English.txt` |
| `QQPinyin.txt` | 374 | `37ef3352344673bf9455d78a4064316158b72af34424d725e567d0e2e38873de` | `HEAD:src/ImeWlConverterCoreTest/Test/QQPinyin.txt` |
| `qqpinyin-自定义短语.ini` | 36 | `00690840ec8c55406748e8783a71a778ae4fea44ed0a0cc94861421be739b2a3` | `HEAD:src/ImeWlConverterCoreTest/Test/qqpinyin-自定义短语.ini` |
| `qqwubi-自定义短语.ini` | 5994 | `9a16de67bf5dc1b1c03f6653d78cee7d676047abdd3f35e98db603485a27deb8` | `HEAD:src/ImeWlConverterCoreTest/Test/qqwubi-自定义短语.ini` |
| `rime_luna_pinyin_export.txt` | 298 | `e784d0155b76ecfd5c837cf015394bdcab9f2a5a1f303a0ada23f2752cb43ae8` | `HEAD:src/ImeWlConverterCoreTest/Test/rime_luna_pinyin_export.txt` |
| `sougoubak.bin` | 1054 | `94e64b179b49d65c37ae1040b9c924bed73346310240cb3cf44c4ad958bdbe4f` | `HEAD:src/ImeWlConverterCoreTest/Test/sougoubak.bin` |
| `travel.bdict` | 6632 | `6a965f45787fbc46085e9e4a572d97349547e0fbdc80fd7288ddf99b4c078843` | `HEAD:src/ImeWlConverterCoreTest/Test/travel.bdict` |
| `u8nobomzy.txt` | 18 | `505d38434567ba1d7ad60ab76648c5b51b704886bf21a67c66509a4b1b436ec6` | `HEAD:src/ImeWlConverterCoreTest/Test/u8nobomzy.txt` |
| `utf8nobom-word.txt` | 6 | `c5a249811af278451b9693726f6810058da4f31a9da14498a88ebe575b094da1` | `HEAD:src/ImeWlConverterCoreTest/Test/utf8nobom-word.txt` |
| `Win10拼音自学习_ChsPinyinUDL.dat` | 10240 | `8c5e1786c79102a9c2d81d40559d9b796f1d7eccd5e8b594af0d57769633f8b8` | `HEAD:src/ImeWlConverterCoreTest/Test/Win10拼音自学习_ChsPinyinUDL.dat` |
| `华宇紫光economics.uwl` | 625664 | `2576b7aef7a323e45aa89fe1fcfc6c793d72f404effbead9551558dbf8fb6cae` | `HEAD:src/ImeWlConverterCoreTest/Test/华宇紫光economics.uwl` |
| `唐诗300首【官方推荐】.scel` | 157720 | `410d8d6c0b4167337f5f70e72febd3c078e47f45eea859caf9f3e3a3544bffbe` | `HEAD:src/ImeWlConverterCoreTest/Test/唐诗300首【官方推荐】.scel` |
| `微软五笔UserDefinedPhrase.dat` | 144 | `f4e259b7e7454c1320a8a91d6eeabdb1ac20aaa4d53ea356bf00ec6eaeec5764` | `HEAD:src/ImeWlConverterCoreTest/Test/微软五笔UserDefinedPhrase.dat` |
| `微软拼音.dctx` | 2051 | `997238cf7f4d332dad18fac9fc2d192c0577d506d35437e14a1c3980160ae073` | `HEAD:src/ImeWlConverterCoreTest/Test/微软拼音.dctx` |
| `成语.qpyd` | 28470 | `3fa4d18953705989af26206f5e4fd14a2737a2a12267135bd12fd0683e680445` | `HEAD:src/ImeWlConverterCoreTest/Test/成语.qpyd` |
| `搜狗备份.bin` | 440140 | `8d0d98c038951bcea2a7b23aebb036e9dd45d1b04faa4e0b606753f1f3298543` | `HEAD:src/ImeWlConverterCoreTest/Test/搜狗备份.bin` |
| `星际战甲.qcel` | 181958 | `fc3527bc4db9da4933b0fa9daddc49a7e12c7c58eb1eb6f7a94b14a42884d221` | `HEAD:src/ImeWlConverterCoreTest/Test/星际战甲.qcel` |
| `极点五笔_freeime_user.txt` | 822 | `45958805e395d46c473f0c23c605568f9094220d2c5e1b2ca9c5568dd2dd0724` | `HEAD:src/ImeWlConverterCoreTest/Test/极点五笔_freeime_user.txt` |
| `极点五笔.mb` | 112198 | `b62aadb847667b4b3a607163693f7927ddb28b7779f17132472c8ab16d0f81ef` | `HEAD:src/ImeWlConverterCoreTest/Test/极点五笔.mb` |
| `百度官网.bdict` | 976 | `9fb57828784893ca785555352a264c7988ddff49087a1ae8c2bf23c223365d7e` | `HEAD:src/ImeWlConverterCoreTest/Test/百度官网.bdict` |
| `百度拼音备份.bin` | 182 | `84e18f9be0216d912dd9046d27fd24978d4e39c651df03911e72a9781a62ae6d` | `HEAD:src/ImeWlConverterCoreTest/Test/百度拼音备份.bin` |
| `纯汉字.txt` | 467 | `5fa1f2116e2788d58e974c207e729edf8b9fd8c12de4ef02def1fb152214a1af` | `HEAD:src/ImeWlConverterCoreTest/Test/纯汉字.txt` |
| `记者必备.bcd` | 33564 | `0097b048c5f21d31e573ac3938cd2fb6d3d69e2ded590e38f3f8d0baa2837f1b` | `HEAD:src/ImeWlConverterCoreTest/Test/记者必备.bcd` |
| `诗词名句大全.scel` | 13666348 | `0369d601f116fb2d7821bf7de454ecd08ebde3de1655cdc93368038735a38077` | `HEAD:src/ImeWlConverterCoreTest/Test/诗词名句大全.scel` |

引用关系：`test-config.yaml` 的 `input.file` 由 `lib/yaml-parser.sh` 以**配置文件所在目录**为基准解析，故 `1-imports` 用 `../../../../data/fixtures/<文件名>`；`2-exports` 的 `extra_args` 中 `-c` 路径不被 yaml 解析器改写，按 `run-tests.sh` 的工作目录（`tests/integration`，见 Makefile `integration-test`）解析为 `../../data/fixtures/array30.txt`。脚本中基于 `REPO_ROOT` 的绝对路径统一改为 `${REPO_ROOT}/data/fixtures/`。

## 5. 来源资料 `参考/`（15 个，已移除，仅存于 git 历史）

以下 15 个文件曾用于说明第 2 节码表数据的历史来源，已于 2026-12-28 从当前受跟踪树移除，
不再随源码分发（保留 git 历史可恢复）；原因是其中包含第三方工具/归档/表格与来源不明的字典，
缺少可确认的再分发授权。构建、测试与 Rust 工程不依赖它们。下表为历史清单，仅作追溯记录。

| SHA-256 | 路径 | 大小（字节） |
|---|---|---|
| `845e55350f5d256290553ce28d37c0243fbfb6754c1795047ac9fa9aec46bd0a` | `参考/6763字频表(基数10亿).xls` | 967680 |
| `f04d2484e192013d715bc513e5594f39fc83ee6d8b4cb21528f2eddc471d9524` | `参考/8万精准超小词库.txt` | 941150 |
| `1719a5eec033a0d6a4aa70a1e5eee0d3e5b76dc1a5caeeb726444ee1f5938225` | `参考/ChaoyinCodeMapping.txt` | 3381 |
| `fe72f31d5eaba8b0f380ebc5d93b573ac1ff0095c8166163958d2b55f83231c2` | `参考/GBK.txt` | 168823 |
| `0b5c11e302fc62fb1657bea29895e49f96c1197cf43eb328e84a0ee8366f21d4` | `参考/GBK_准确拼音_固顶字库.zip` | 60290 |
| `3e66de1fcbc8e3300af5d7d492ac96476988e558c9bc8b9e792564e4465827e7` | `参考/MsPinyinData.txt` | 369933 |
| `3ab86de1227c028823c9773dbba0093d43dc159e68af3f757d1eeffa82a28680` | `参考/sun pinyin dict.txt` | 4497298 |
| `fef8e5f3228fa1667bb4f5d1044a6033dfae7df953a7103d3f27c5aad168cb11` | `参考/SunWb_mb.rar` | 8014440 |
| `eefeccab007b4b7bd785af0f2227915bf23ab237d3b89b761dcc78429e927b11` | `参考/UniFonts6.0.exe` | 26669018 |
| `7c20354d62a36f9155aa3f42a478874e3938053cd32e7808356011c0876c0f37` | `参考/加加单字默认注音.txt` | 252946 |
| `bc401786407cacf8c9f24d88a576034fa91ecaaab7bdbff57010c775ddd659e6` | `参考/加加多音字默认注音.txt` | 22729 |
| `586183895ff0291e408d9385f06ee83e9375cec8936079e0894726c879da6dfa` | `参考/加加词组工具.rar` | 1105774 |
| `501843511f801f1da71c3856d2b1ccca992bba7bf063609c9280c37cd62d26cb` | `参考/注音符号与汉语拼音对照表.xlsx` | 26242 |
| `a78a305fa30502831ef8cca351545a3d6e79c05dd3f3151d831bf5305a563073` | `参考/郑码5_6.6编码表.7z` | 2391282 |
| `b4f4eb698e8f09074430df141bf8b2cb34e1aaedb28e3ce5a6bdcce9b2bb1c21` | `参考/郑码二级简码.xls` | 77312 |

## 6. 验证

```bash
# 任务 1.1 / 1.2 验收：集成测试未被改动
find tests/integration -type f -print0 | sort -z | xargs -0 sha256sum   # 与第 3 节逐项比对
# 任务 1.2 验收：码表迁移后校验和一致
sha256sum data/codetables/*
# 夹具迁移验收：逐个文件与 git 历史内容比对
find data/fixtures -type f -print0 | sort -z | xargs -0 sha256sum   # 与第 4 节逐项比对
rg -n "ImeWlConverterCoreTest/Test" tests/integration/ data/ docs/ | grep -v "^docs/data-assets.md"   # 应无残留引用（本文件登记的历史来源除外）
# 任务 1.2 验收：无 .NET 工程残留
find . -name '*.cs' -o -name '*.csproj' -o -name '*.sln' -o -name 'Directory.Build.props' -o -name 'test.runsettings'
```

## 7. GUI 格式列表品牌图标

- `crates/imewl-gui/ui/icons/` 下的 SVG/PNG 格式图标随 `imewl-gui` 编译内嵌，用于下拉列表标示对应输入法词库格式。
- 这些品牌图标恢复自本仓库历史提交 `ade1f8a` 与 `18ac4a4`（部分矢量图来自公开图标库/品牌公开素材，部分为厂商品牌 PNG），商标与图形权利归各自权利人所有，不按 GPLNC-1.0 重新许可；仓库内无逐项再分发授权文件，再分发范围需 owner 确认。来源与权利说明见该目录 `README.md` 及 `THIRD_PARTY_NOTICES.md` 第 4 节。

## 8. GUI 捐赠收款二维码

- `crates/imewl-gui/ui/alipay-qr.png`（226×226 PNG，12 025 字节）：SHA-256 `4131fab48796c875b92437f9c57f847836f6fc7fa08f4a66842eab47f7fdb277`，逐字节取自本仓库 git 历史 `c92d98a~1:src/IME WL Converter Win/Resources/支付宝收钱码.png`。
- `crates/imewl-gui/ui/wechat-qr.png`（313×307 PNG，67 193 字节）：SHA-256 `51feeb1ef3ab39f0098bc8e11c377ca68cf15bd59a0e89332c24a634991861d1`，逐字节取自本仓库 git 历史 `c92d98a~1:src/IME WL Converter Win/Resources/微信打赏码.png`。
- 两者均为作者本人的收款/打赏二维码，随 `imewl-gui` 以 Slint `@image-url` 编译内嵌，用于「帮助 → 捐赠」窗口；支付宝/微信标识权利归对应平台所有，说明见 `THIRD_PARTY_NOTICES.md` 第 3 节。

## 9. 应用图标（Logo）

- `assets/logo.png`：1254×1254 RGBA PNG，716 084 字节，SHA-256 `1462ddce91acbe82280127d9f1f45bc6c6e4f0eaad7ead12e975c8f705dcc6d2`，逐字节复制自项目维护者提供的 `蓝绿词典转换图标.png`（内嵌 C2PA 生成凭证，owner 于 2026-12-31 确认为官方图标并授权随 GPLNC-1.0 分发）。
- `crates/imewl-gui/ui/app-icon.png`：由主图生成的 256×256 RGBA PNG（42 343 字节，SHA-256 `290251e958ec64d4fe8875e9c2de58a0291d3b8dc845d2059e6095ba7b1d5640`），供 Slint 窗口/界面徽标与 macOS Dock 使用。
- `crates/imewl-gui/ui/app-icon.ico`：由主图生成的七档尺寸（16/24/32/48/64/128/256）PNG 帧 ICO（67 556 字节，SHA-256 `9dbf5c0583270473be2cdbbb4196e387f00d6a271b0f0935e40ce090ed2324b3`），由 `crates/imewl-gui/build.rs` 嵌入 Windows GUI 可执行文件。
- macOS `assets/AppIcon.icns` 不纳入 Git 跟踪，由 `scripts/create-icon.sh` 从 `assets/logo.png` 生成；全套图标统一用 `scripts/update-app-icons.sh` 再生成。
