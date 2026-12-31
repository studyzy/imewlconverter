# 第三方声明与归属 / Third-Party Notices and Attribution

本文件是 `NOTICE` 与 `LICENSE` 的补充声明，随发布包（zip / tar.gz / `.app`）与源码一并分发。
本项目管理许可证为 GPLNC-1.0（PerryLink edition, revised 2026-12-21；
`LicenseRef-PerryLink-GPLNC-1.0`）；项目版权行：Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)。
本文件中列出的第三方组件与素材仍受各自许可证约束，不得视为由 GPLNC-1.0 重新许可。

## 1. Slint（GUI 依赖，按 Slint Royalty-free 2.0 使用）

本仓库的 GUI crate（`crates/imewl-gui`）依赖 `slint` 1.19.1 系列 crate。这些 crate 的 SPDX
许可表达式为 `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0`
（三选一）。本仓库明确选择 **`LicenseRef-Slint-Royalty-free-2.0`**（Slint Royalty-free Desktop,
Mobile, and Web Applications License, Version 2.0）作为使用方式，不选择 GPL-3.0-only 选项。
为满足该许可 Attribution 条件，GUI 的“关于”对话框显示标准 `AboutSlint` 控件（可从顶层菜单的
“关于”对话框访问），并随包分发本声明。

Slint 归属与来源：
- 作者/版权：Slint Developers / SixtyFPS GmbH <info@slint.dev>
- 项目主页：https://slint.dev/
- 源码仓库：https://github.com/slint-ui/slint

以下为 Slint Royalty-free 2.0 许可全文：

```text
# Slint Royalty-free Desktop, Mobile, and Web Applications License

Version 2.0

## Preamble

Slint is a toolkit that can be used to build user interfaces for applications. Slint (hereafter referred to as **Software**) is made available under different licenses by SixtyFPS GmbH incorporated at Oranienburger Str. 44, 16540 Hohen Neuendorf, Germany (**SixtyFPS**). The **Slint Royalty-free Desktop, Mobile, and Web Applications License** is suitable for those who develop desktop, mobile, or web applications and do not want to use open source components under copyleft licenses.

## 1. Grant of Rights

SixtyFPS hereby grants You a world-wide, royalty-free, non-exclusive license to use, reproduce, make available, modify, display, perform, distribute the Software as part of a Desktop, Mobile, or Web Application.

A **Desktop Application** is a computer program that is designed to run on a general-purpose computer (PC or notebook), typically installed and executed locally on the computer's operating system.

A **Mobile Application** is a computer program that is designed to run on a general-purpose mobile computer (mobile phone or tablet), typically installed and executed locally on the computer's operating system.

A **Web Application** is a computer program that is designed to run in the sandbox environment provided by a web browser.

Desktop Application, Mobile Application, and Web Application are hereafter referred to as **Application**.

## 2. License Conditions - Attribution

You may distribute the Software as part of an Application, modified or unmodified, provided that You do either of the following:

(a) Display the [`AboutSlint`](https://docs.slint.dev/latest/docs/slint/reference/std-widgets/misc/aboutslint/) widget in an "About" screen or dialog that is accessible from the top level menu of the Application. In the absence of such a screen or dialog, display the widget in the "Splash Screen" of the Application.

(b) Display the [Slint attribution badge](https://github.com/slint-ui/slint/tree/master/logo/MadeWithSlint-logo-whitebg.png) on a public webpage, preferably where the binaries of your Application can be downloaded from, in such a way that it can be easily found by any visitor to that page.

## 3. Limitations

The License does not permit to distribute or make the Software publicly available alone and without integration into an Application. For this purpose you may use the Software under the GNU General Public License, version 3.

The License does not permit the use of the Software within Embedded Systems. An **Embedded System** is a computer system designed to perform a specific task within a larger mechanical or electrical system.

The License does not permit the distribution of Application that exposes the APIs, in part or in total, of the Software.

You may not remove or alter any license notices (including copyright notices, disclaimers of warranty, or limitations of liability) contained within the source code form of the Software.

## 4. Warranty and Liability

SixtyFPS is only liable for conflicting rights of third parties if SixtyFPS was aware of these rights without informing you. Unless required by applicable law or agreed to in writing, SixtyFPS provides the Software on an "as is" basis, without warranties or conditions of any kind, either express or implied, including, without limitation, any warranties or conditions of merchantability, or fitness for a particular purpose.

Unless required by law, SixtyFPS won't be liable for any direct, indirect, incidental, or consequential damages arising in any way out of the use of the Software.
```

## 2. OpenCC（简繁转换码表整理来源，Apache-2.0）

`data/codetables/S2T.txt` 与 `data/codetables/T2S.txt` 的文档标注为本仓库历史资料中的
OpenCC 映射表整理结果（见 `docs/data-assets.md`）。OpenCC（Open Chinese Convert / 開放中文轉換）
采用 Apache License 2.0；本项目保留其项目归属与许可声明如下。若这些码表包含对本仓库历史数据的
再加工，原始来源的其他权利仍应由 owner 按 `docs/data-assets.md` 核实。

OpenCC 项目归属：
- 项目：Open Chinese Convert (OpenCC, 開放中文轉換)
- 仓库：https://github.com/BYVoid/OpenCC
- 作者与贡献者（来自 OpenCC AUTHORS）：
```text
Author:
Carbo Kuo <byvoid@byvoid.com>

Contributors:
Peng Huang <shawn.p.huang@gmail.com>
Kefu Chai <tchaikov@gmail.com>
LI Daobing <lidaobing@gmail.com>
Asias <asias.hejun@gmail.com>
Peng Wu <alexepico@gmail.com>
Xiaojun Ma <damage3025@gmail.com>
佛振 <chen.sst@gmail.com>
Frank Lin <github@linshuang.info>
```

以下为 Apache License 2.0 许可全文（来自 OpenCC 仓库 `LICENSE`）：

```text
Apache License
Version 2.0, January 2004
http://www.apache.org/licenses/

TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION

1. Definitions.

"License" shall mean the terms and conditions for use, reproduction, and distribution as defined by Sections 1 through 9 of this document.

"Licensor" shall mean the copyright owner or entity authorized by the copyright owner that is granting the License.

"Legal Entity" shall mean the union of the acting entity and all other entities that control, are controlled by, or are under common control with that entity. For the purposes of this definition, "control" means (i) the power, direct or indirect, to cause the direction or management of such entity, whether by contract or otherwise, or (ii) ownership of fifty percent (50%) or more of the outstanding shares, or (iii) beneficial ownership of such entity.

"You" (or "Your") shall mean an individual or Legal Entity exercising permissions granted by this License.

"Source" form shall mean the preferred form for making modifications, including but not limited to software source code, documentation source, and configuration files.

"Object" form shall mean any form resulting from mechanical transformation or translation of a Source form, including but not limited to compiled object code, generated documentation, and conversions to other media types.

"Work" shall mean the work of authorship, whether in Source or Object form, made available under the License, as indicated by a copyright notice that is included in or attached to the work (an example is provided in the Appendix below).

"Derivative Works" shall mean any work, whether in Source or Object form, that is based on (or derived from) the Work and for which the editorial revisions, annotations, elaborations, or other modifications represent, as a whole, an original work of authorship. For the purposes of this License, Derivative Works shall not include works that remain separable from, or merely link (or bind by name) to the interfaces of, the Work and Derivative Works thereof.

"Contribution" shall mean any work of authorship, including the original version of the Work and any modifications or additions to that Work or Derivative Works thereof, that is intentionally submitted to Licensor for inclusion in the Work by the copyright owner or by an individual or Legal Entity authorized to submit on behalf of the copyright owner. For the purposes of this definition, "submitted" means any form of electronic, verbal, or written communication sent to the Licensor or its representatives, including but not limited to communication on electronic mailing lists, source code control systems, and issue tracking systems that are managed by, or on behalf of, the Licensor for the purpose of discussing and improving the Work, but excluding communication that is conspicuously marked or otherwise designated in writing by the copyright owner as "Not a Contribution."

"Contributor" shall mean Licensor and any individual or Legal Entity on behalf of whom a Contribution has been received by Licensor and subsequently incorporated within the Work.

2. Grant of Copyright License. Subject to the terms and conditions of this License, each Contributor hereby grants to You a perpetual, worldwide, non-exclusive, no-charge, royalty-free, irrevocable copyright license to reproduce, prepare Derivative Works of, publicly display, publicly perform, sublicense, and distribute the Work and such Derivative Works in Source or Object form.

3. Grant of Patent License. Subject to the terms and conditions of this License, each Contributor hereby grants to You a perpetual, worldwide, non-exclusive, no-charge, royalty-free, irrevocable (except as stated in this section) patent license to make, have made, use, offer to sell, sell, import, and otherwise transfer the Work, where such license applies only to those patent claims licensable by such Contributor that are necessarily infringed by their Contribution(s) alone or by combination of their Contribution(s) with the Work to which such Contribution(s) was submitted. If You institute patent litigation against any entity (including a cross-claim or counterclaim in a lawsuit) alleging that the Work or a Contribution incorporated within the Work constitutes direct or contributory patent infringement, then any patent licenses granted to You under this License for that Work shall terminate as of the date such litigation is filed.

4. Redistribution. You may reproduce and distribute copies of the Work or Derivative Works thereof in any medium, with or without modifications, and in Source or Object form, provided that You meet the following conditions:

   1. You must give any other recipients of the Work or Derivative Works a copy of this License; and

   2. You must cause any modified files to carry prominent notices stating that You changed the files; and

   3. You must retain, in the Source form of any Derivative Works that You distribute, all copyright, patent, trademark, and attribution notices from the Source form of the Work, excluding those notices that do not pertain to any part of the Derivative Works; and

   4. If the Work includes a "NOTICE" text file as part of its distribution, then any Derivative Works that You distribute must include a readable copy of the attribution notices contained within such NOTICE file, excluding those notices that do not pertain to any part of the Derivative Works, in at least one of the following places: within a NOTICE text file distributed as part of the Derivative Works; within the Source form or documentation, if provided along with the Derivative Works; or, within a display generated by the Derivative Works, if and wherever such third-party notices normally appear. The contents of the NOTICE file are for informational purposes only and do not modify the License. You may add Your own attribution notices within Derivative Works that You distribute, alongside or as an addendum to the NOTICE text from the Work, provided that such additional attribution notices cannot be construed as modifying the License.

You may add Your own copyright statement to Your modifications and may provide additional or different license terms and conditions for use, reproduction, or distribution of Your modifications, or for any such Derivative Works as a whole, provided Your use, reproduction, and distribution of the Work otherwise complies with the conditions stated in this License.

5. Submission of Contributions. Unless You explicitly state otherwise, any Contribution intentionally submitted for inclusion in the Work by You to the Licensor shall be under the terms and conditions of this License, without any additional terms or conditions. Notwithstanding the above, nothing herein shall supersede or modify the terms of any separate license agreement you may have executed with Licensor regarding such Contributions.

6. Trademarks. This License does not grant permission to use the trade names, trademarks, service marks, or product names of the Licensor, except as required for reasonable and customary use in describing the origin of the Work and reproducing the content of the NOTICE file.

7. Disclaimer of Warranty. Unless required by applicable law or agreed to in writing, Licensor provides the Work (and each Contributor provides its Contributions) on an "AS IS" BASIS, WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied, including, without limitation, any warranties or conditions of TITLE, NON-INFRINGEMENT, MERCHANTABILITY, or FITNESS FOR A PARTICULAR PURPOSE. You are solely responsible for determining the appropriateness of using or redistributing the Work and assume any risks associated with Your exercise of permissions under this License.

8. Limitation of Liability. In no event and under no legal theory, whether in tort (including negligence), contract, or otherwise, unless required by applicable law (such as deliberate and grossly negligent acts) or agreed to in writing, shall any Contributor be liable to You for damages, including any direct, indirect, special, incidental, or consequential damages of any character arising as a result of this License or out of the use or inability to use the Work (including but not limited to damages for loss of goodwill, work stoppage, computer failure or malfunction, or any and all other commercial damages or losses), even if such Contributor has been advised of the possibility of such damages.

9. Accepting Warranty or Additional Liability. While redistributing the Work or Derivative Works thereof, You may choose to offer, and charge a fee for, acceptance of support, warranty, indemnity, or other liability obligations and/or rights consistent with this License. However, in accepting such obligations, You may act only on Your own behalf and on Your sole responsibility, not on behalf of any other Contributor, and only if You agree to indemnify, defend, and hold each Contributor harmless for any liability incurred by, or claims asserted against, such Contributor by reason of your accepting any such warranty or additional liability.

END OF TERMS AND CONDITIONS
```

### 2.1 winresource（Windows 构建期资源嵌入工具，MIT）

`crates/imewl-gui/build.rs` 在构建 Windows GUI 可执行文件时使用 `winresource` crate（`0.1` 系列）
将 `.ico` 图标与版本信息嵌入 PE 资源。`winresource` 仅在构建期执行，其代码不链接进发布的可执行文件。
其采用 MIT 许可证，其依赖 `toml`、`version_check` 许可分别为 `MIT OR Apache-2.0` / `MIT/Apache-2.0`，与 GPLNC-1.0 兼容。

- 项目主页：https://github.com/BenjaminRi/winresource
- 版权归属与 MIT 许可全文：

```text
Copyright 2016 Max Resch

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and
associated documentation files (the "Software"), to deal in the Software without restriction, including
without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the
following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial
portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT
LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.
IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY,
WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE
SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
```

## 3. 仓库自创素材

- `assets/logo.png` 与 `crates/imewl-gui/ui/app-icon.png`、`crates/imewl-gui/ui/app-icon.ico`：深蓝词库转换官方应用图标
  （蓝绿词典转换图案），主图 `assets/logo.png` 为项目维护者提供的 `蓝绿词典转换图标.png` 原始字节
  （1254×1254 RGBA，SHA-256 `1462ddce91acbe82280127d9f1f45bc6c6e4f0eaad7ead12e975c8f705dcc6d2`）。
  原文件内嵌 C2PA 凭证记录由 `ChatGPT`（`gpt-image`）/`OpenAI Media Service API` 于 2026-12-26 生成；
  2026-12-31 项目维护者（owner）明确确认为本软件官方图标并授权随项目按 GPLNC-1.0 分发。
  该图案此前见于提交 `4e9bbe5`，曾在 `af46581` 被替换为临时几何占位图，现已恢复并取代全部旧占位图标。
  `app-icon.png` 为 256×256 缩放版；`app-icon.ico` 由同一主图按 16/24/32/48/64/128/256 七档尺寸编码为 PNG 帧组成；
  macOS `AppIcon.icns` 亦由同一主图生成。统一生成脚本为 `scripts/update-app-icons.sh`，详见 `assets/README.md`。
- `crates/imewl-gui/ui/alipay-qr.png` 与 `crates/imewl-gui/ui/wechat-qr.png`：作者本人的支付宝收款码与
  微信打赏码图片，逐字节恢复自本仓库自身 git 历史提交 `c92d98a~1` 的
  `src/IME WL Converter Win/Resources/支付宝收钱码.png` 与 `微信打赏码.png`（原 WinForms 捐赠窗体与
  Avalonia 捐赠窗口使用的同一组素材），以 `@image-url` 编译内嵌到「帮助 → 捐赠」窗口；图片中的
  支付宝/微信支付图形仅作收款渠道指示，相关商标与图形权利归对应厂商所有，不按 GPLNC-1.0 重新许可。
- `crates/imewl-gui/ui/icons/` 中的格式图标已恢复为第三方品牌牌标，**不属于**仓库自创素材，见第 4 节。

## 4. GUI 格式列表第三方品牌图标

- `crates/imewl-gui/ui/icons/` 下的品牌 SVG 与品牌 PNG（如 `sogou.svg`、`qq.png`、`baidu.png`、
  `cangjie.png`、`msime.png` 等，完整清单见该目录 `README.md`）：恢复自本仓库历史提交
  `ade1f8a` 与 `18ac4a4`（曾于 `af46581` 被替换为自创中性几何图标，后按 owner 决定恢复）。
- 部分矢量牌标源自公开图标库（如 Simple Icons / Iconify 收录的品牌图标，Simple Icons 本体为 CC0 1.0），
  另有部分 PNG/SVG 为对应输入法厂商的官方或品牌图形；仓库内未逐项附带其独立授权文件。
- 权利归属：各品牌名称、商标与图形权利归各自厂商/权利人所有，**不受 GPLNC-1.0 重新许可**。
  在本软件中仅作指示性使用，用于在格式下拉列表中标示对应输入法/词库格式，不代表厂商背书。
  第三方图形的再分发权利状态与码表/测试夹具类似，需由 owner 在公开发布前确认。

## 5. 数据资产来源与权利状态

详见 `docs/data-assets.md` 与 `NOTICE`：

- `data/codetables/`（10 个码表）：由本仓库历史 `ImeWlConverter.CodeData/Resources/` 文件迁入；
  其中 S2T/T2S 标注整理自 OpenCC（Apache-2.0，见第 2 节），其余码表为本仓库历史资料整理，
  仓库内无逐项第三方授权文件，再分发范围应由 owner 确认。
- `data/fixtures/`（36 个真实输入法测试夹具）：由本仓库自身 git 历史恢复，用于回归测试；
  其中部分为输入法导出的真实词库/用户数据，仓库内无逐项第三方再分发授权文件。保留测试夹具以
  避免破坏测试，owner 需逐项确认可再分发权；如无法确认，应替换为合成夹具或从公开分发移除。
- `tests/integration/test-cases/` 与 `tests/golden/` 中的真实样本/金样来自本仓库历史与旧参考实现采集
  数据，可能包含第三方输入法数据；仓库内无逐项再分发授权文件，owner 需复核，无法确认时应替换为合成样例。
- 原 `参考/` 目录（15 个历史第三方来源文件，含 exe/rar/7z/xls 等）已于 2026-12-28 从当前
  受跟踪树移除，不再随源码分发（仅保留在 git 历史中）；详见 `docs/data-assets.md`。

## 6. 其他 Rust 依赖

`Cargo.lock` 锁定的其余第三方 Rust crate 使用 MIT / Apache-2.0（部分带 LLVM-exception）/ BSD /
ISC / Unicode-3.0 / Zlib / BSL-1.0 / CC0 / Unlicense / MIT-0 / 0BSD / CDLA-Permissive-2.0 等
宽松许可（`cargo metadata` 可复现）；`r-efi` 为 `MIT OR Apache-2.0 OR LGPL-2.1-or-later`
三选一，本仓库选择宽松项。`ring`（微信输入法 3.0.4+ 加密词库容器的 AES-256-GCM / HMAC-SHA256 原语）
使用 ISC / Apache-2.0（BoringSSL 部分）/ MIT 宽松许可组合。除 Slint 外，本次整改已移除引入 MPL-2.0 依赖的 `option-ext`
（经 `directories` 间接引入）。各 crate 的完整许可文本由 Cargo 依赖分发时随附，可按
`Cargo.lock` 核对。
