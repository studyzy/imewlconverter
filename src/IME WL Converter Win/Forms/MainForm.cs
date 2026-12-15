/*
 *   Copyright © 2009-2020 studyzy(深蓝,曾毅)
 *
 *   This program "IME WL Converter(深蓝词库转换)" is free software: you can redistribute it and/or modify
 *   it under the terms of the GNU General Public License as published by
 *   the Free Software Foundation, either version 3 of the License, or
 *   (at your option) any later version.
 *
 *   This program is distributed in the hope that it will be useful,
 *   but WITHOUT ANY WARRANTY; without even the implied warranty of
 *   MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 *   GNU General Public License for more details.
 *
 *   You should have received a copy of the GNU General Public License
 *   along with this program.  If not, see <https://www.gnu.org/licenses/>.
 */

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Windows.Forms;
using ImeWlConverter.Abstractions.Contracts;
using ImeWlConverter.Abstractions.Enums;
using ImeWlConverter.Abstractions.Models;
using ImeWlConverter.Abstractions.Options;
using ImeWlConverter.Application.FormatDetection;
using ImeWlConverter.Application.Preview;
using ImeWlConverter.Core.Helpers;
using ImeWlConverter.Core.WordRank;
using ImeWlConverter.Formats.SelfDefining;
using ImeWlConverter.Formats.WeType;

namespace Studyzy.IMEWLConverter;

public partial class MainForm : Form
{
    private readonly IConversionPipeline _pipeline;
    private IWordRankGenerator _wordRankGenerator;
    private readonly FormatDetectionService _formatDetection;
    private readonly IDictionary<string, IFormatImporter> _importers = new Dictionary<string, IFormatImporter>();
    private readonly IDictionary<string, IFormatExporter> _exporters = new Dictionary<string, IFormatExporter>();

    private IFormatImporter? _selectedImporter;
    private IFormatExporter? _selectedExporter;

    private ChineseConversionMode _chineseConversionMode = ChineseConversionMode.None;
    private CodeType _selectedCodeType = CodeType.NoCode;
    private string? _selectedShuangpinScheme;

    private FilterConfig filterConfig = new();
    private CodeGenerationOptions codeGenOptions = new();

    private string exportPath = "";
    private string outputDir = "";
    private int _convertedCount;

    private string? _exportContent;
    private byte[]? _exportData;
    // 导出文本的原始编码: 预览保存时必须按它写文件, 否则 UTF-16LE 词库
    // (如百度拼音) 会被默认写成 UTF-8 导致目标输入法导入失败 (issue #415)
    private Encoding? _exportEncoding;

    private CancellationTokenSource? _cts;

    private bool exportDirectly => toolStripMenuItemExportDirectly.Checked;
    private bool mergeTo1File => toolStripMenuItemMergeToOneFile.Checked;
    private bool streamExport => toolStripMenuItemStreamExport.Checked;

    /// <summary>依赖由组合根显式注入（不再持有 IServiceProvider / Service Locator）。</summary>
    public MainForm(
        IConversionPipeline pipeline,
        IWordRankGenerator wordRankGenerator,
        IEnumerable<IFormatImporter> importers,
        IEnumerable<IFormatExporter> exporters,
        FormatDetectionService formatDetection)
    {
        InitializeComponent();
        LoadTitle();
        _pipeline = pipeline;
        _wordRankGenerator = wordRankGenerator;
        _formatDetection = formatDetection;

        foreach (var imp in importers.OrderBy(i => i.Metadata.SortOrder))
            _importers[imp.Metadata.DisplayName] = imp;
        foreach (var exp in exporters.OrderBy(e => e.Metadata.SortOrder))
            _exporters[exp.Metadata.DisplayName] = exp;
    }

    private void LoadTitle()
    {
        var assembly = Assembly.GetExecutingAssembly();
        var infoVersion = assembly
            .GetCustomAttribute<AssemblyInformationalVersionAttribute>()?
            .InformationalVersion ?? "3.3.1";
        if (infoVersion.Contains('+'))
            infoVersion = infoVersion.Split('+')[0];
        if (infoVersion.Contains('-'))
            infoVersion = infoVersion.Split('-')[0];

        Text = "深蓝词库转换" + infoVersion;
    }

    private void LoadImeList()
    {
        cbxFrom.Items.Clear();
        foreach (var imp in _importers.Values.OrderBy(i => i.Metadata.SortOrder))
            cbxFrom.Items.Add(imp.Metadata.DisplayName);

        cbxTo.Items.Clear();
        foreach (var exp in _exporters.Values.OrderBy(e => e.Metadata.SortOrder))
            cbxTo.Items.Add(exp.Metadata.DisplayName);
    }

    private void MainForm_Load(object sender, EventArgs e)
    {
        LoadImeList();
        InitOpenFileDialogFilter("");
    }

    private void InitOpenFileDialogFilter(string select)
    {
        var types = new[]
        {
            "文本文件|*.txt",
            "细胞词库|*.scel",
            "QQ分类词库|*.qpyd",
            "百度分类词库|*.bdict",
            "百度分类词库|*.bcd",
            "搜狗备份词库|*.bin",
            "紫光分类词库|*.uwl",
            "微软拼音词库|*.dat",
            "Gboard词库|*.zip",
            "灵格斯词库|*.ld2",
            "所有文件|*.*"
        };
        var idx = 0;
        for (var i = 0; i < types.Length; i++)
            if (!string.IsNullOrEmpty(select) && types[i].Contains(select))
                idx = i;
        openFileDialog1.Filter = string.Join("|", types);
        openFileDialog1.FilterIndex = idx;
    }

    #region 选择格式

    private void cbxFrom_SelectedIndexChanged(object sender, EventArgs e)
    {
        if (_importers.TryGetValue(cbxFrom.Text, out var imp))
        {
            _selectedImporter = imp;
            // 目录型格式（微信输入法）带出默认数据目录，避免用户还得手填路径
            if (imp.Metadata.IsDirectory && !Directory.Exists(txbWLPath.Text.Trim()))
            {
                var defaultRoot = WeTypePathResolver.DefaultRoot();
                if (Directory.Exists(defaultRoot))
                    txbWLPath.Text = defaultRoot;
            }
            var form = new CoreWinFormMapping().GetConfigForm(imp.Metadata.Id);
            if (form != null)
            {
                form.ShowDialog();
                // 自定义格式的解析配置需写回导入器实例（格式为单例，管道使用同一实例）。
                // 此接线在架构迁移时丢失，导致「自定义词库编码」配置不生效（issue #421）。
                if (form is SelfDefiningConfigForm selfDefForm
                    && form.DialogResult == DialogResult.OK
                    && imp is SelfDefiningImporter selfImporter)
                {
                    ApplyParsePattern(selfImporter, selfDefForm.SelectedParsePattern);
                }
            }
        }
    }

    private void cbxTo_SelectedIndexChanged(object sender, EventArgs e)
    {
        // 切换目标格式时先清空，避免沿用上一次选择的双拼方案
        _selectedShuangpinScheme = null;
        if (_exporters.TryGetValue(cbxTo.Text, out var exp))
        {
            _selectedExporter = exp;
            var form = new CoreWinFormMapping().GetConfigForm(exp.Metadata.Id);
            if (form != null)
            {
                if (form is SelfDefiningConfigForm selfDefForm)
                {
                    selfDefForm.ShowDialog();

                    if (form.DialogResult == DialogResult.OK)
                    {
                        if (exp is SelfDefiningExporter selfExporter)
                            ApplyParsePattern(selfExporter, selfDefForm.SelectedParsePattern);
                        _selectedCodeType = selfDefForm.SelectedParsePattern.CodeType;
                    }
                }
                else
                {
                    form.ShowDialog();

                    if (form.DialogResult == DialogResult.OK)
                    {
                        _selectedCodeType = form switch
                        {
                            RimeConfigForm f => f.SelectedCodeType,
                            XiaoxiaoConfigForm f => f.SelectedCodeType,
                            ErbiTypeForm f => f.SelectedCodeType,
                            PinyinConfigForm f => f.SelectedCodeType,
                            PhraseFormatConfigForm f => f.SelectedCodeType,
                            _ => CodeType.NoCode
                        };
                        if (form is PinyinConfigForm pinyinForm)
                            _selectedShuangpinScheme = pinyinForm.SelectedShuangpinScheme;
                    }
                }
            }
        }
    }

    private static void ApplyParsePattern(SelfDefiningImporter importer, ParsePattern pattern)
    {
        importer.OrderSpec = BuildOrderSpec(pattern);
        importer.FieldSeparator = FirstChar(pattern.SplitString, ',');
        importer.PinyinSeparator = FirstChar(pattern.CodeSplitString, '\'');
        importer.ShowPinyin = pattern.ContainCode;
        importer.ShowRank = pattern.ContainRank;
    }

    private static void ApplyParsePattern(SelfDefiningExporter exporter, ParsePattern pattern)
    {
        exporter.OrderSpec = BuildOrderSpec(pattern);
        exporter.FieldSeparator = FirstChar(pattern.SplitString, ',');
        exporter.PinyinSeparator = FirstChar(pattern.CodeSplitString, ' ');
        exporter.ShowPinyin = pattern.ContainCode;
        exporter.ShowRank = pattern.ContainRank;
    }

    /// <summary>
    ///     将 ParsePattern.Sort 转换为字段顺序串（'1'=拼音 '2'=词 '3'=词频）。
    ///     兼容两种编码：{1,2,3} 即文件顺序的字段 id；SelfDefiningConfigForm.GetSort()
    ///     生成的 位置*10+槽位（位置 1 起始，槽位 0=拼音 1=词 2=词频）。
    /// </summary>
    private static string BuildOrderSpec(ParsePattern pattern)
    {
        if (pattern.Sort.All(v => v is >= 1 and <= 3))
            return string.Concat(pattern.Sort);

        var slots = new char[3];
        foreach (var v in pattern.Sort)
            if (v is >= 10 and <= 32)
                slots[v / 10 - 1] = (char)('1' + (v % 10));
        return new string(slots);
    }

    private static char FirstChar(string s, char fallback) =>
        string.IsNullOrEmpty(s) ? fallback : s[0];

    #endregion

    #region 文件操作

    private void btnOpenFileDialog_Click(object sender, EventArgs e)
    {
        if (openFileDialog1.ShowDialog() == DialogResult.OK)
        {
            var files = "";
            foreach (var file in openFileDialog1.FileNames) files += file + " | ";
            txbWLPath.Text = files.Remove(files.Length - 3);
            if (_selectedImporter?.Metadata.Id != "self")
            {
                var autoType = AutoMatchImportType(openFileDialog1.FileName);
                if (autoType != null) cbxFrom.Text = autoType;
            }
        }
    }

    private void MainForm_DragEnter(object sender, DragEventArgs e)
    {
        if (e.Data?.GetDataPresent(DataFormats.FileDrop) == true)
            e.Effect = DragDropEffects.Link;
        else
            e.Effect = DragDropEffects.None;
    }

    private void MainForm_DragDrop(object sender, DragEventArgs e)
    {
        var array = e.Data?.GetData(DataFormats.FileDrop) as Array;
        if (array == null || array.Length == 0) return;
        var files = "";

        foreach (var a in array)
        {
            var path = a.ToString();
            files += path + " | ";
        }

        txbWLPath.Text = files.Remove(files.Length - 3);
        if (array.Length == 1)
        {
            var autoType = AutoMatchImportType(array.GetValue(0)?.ToString() ?? "");
            if (autoType != null) cbxFrom.Text = autoType;
        }
    }

    /// <summary>自动识别导入格式：扩展名 → 内容嗅探，返回显示名（识别失败返回 null）。</summary>
    private string? AutoMatchImportType(string filePath)
    {
        if (Directory.Exists(filePath)) return null;
        var formatId = _formatDetection.DetectByExtension(filePath)
                       ?? _formatDetection.DetectByContent(filePath);
        if (formatId == null) return null;

        var match = _importers.Values.FirstOrDefault(i => i.Metadata.Id == formatId);
        return match?.Metadata.DisplayName;
    }

    #endregion

    #region 转换

    private bool CheckCanRun()
    {
        if (_selectedImporter == null || _selectedExporter == null)
        {
            MessageBox.Show(
                "请先选择导入词库类型和导出词库类型",
                "深蓝词库转换",
                MessageBoxButtons.OK,
                MessageBoxIcon.Warning
            );
            return false;
        }

        if (txbWLPath.Text == "")
        {
            MessageBox.Show(
                _selectedImporter.Metadata.IsDirectory ? "请先选择源词库目录" : "请先选择源词库文件",
                "深蓝词库转换",
                MessageBoxButtons.OK,
                MessageBoxIcon.Warning
            );
            return false;
        }

        return true;
    }

    private async void btnConvert_Click(object? sender, EventArgs e)
    {
        if (!CheckCanRun()) return;

        var isDirectoryOutput = _selectedExporter?.Metadata.IsDirectory == true;
        var isDirectoryInput = _selectedImporter?.Metadata.IsDirectory == true;
        var existingMode = ExistingDataMode.Merge;
        string? directoryOutputPath = null;

        var inputPaths = isDirectoryInput
            ? txbWLPath.Text.Split('|', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries).ToList()
            : FileOperationHelper.GetFilesPath(txbWLPath.Text).ToList();

        // 目录型词库在输入法运行时独占 WAL/MANIFEST/LOCK，读取前需要进程互斥
        if (isDirectoryInput)
        {
            var allowKillIme = MessageBox.Show(
                "读取微信输入法词库前可能需要退出其进程。是否允许自动结束其进程？",
                "微信输入法", MessageBoxButtons.YesNo, MessageBoxIcon.Question) == DialogResult.Yes;
            try
            {
                foreach (var path in inputPaths)
                    WeTypeProcessGuard.EnsureStopped(path, allowKillIme);
            }
            catch (InvalidOperationException ex)
            {
                ShowStatusMessage(ex.Message, true);
                return;
            }
        }

        if (isDirectoryOutput)
        {
            var choice = MessageBox.Show(
                "写入微信输入法：\n\n是 = 合并（只增不删，同键词频取大）\n否 = 覆盖个人词条（保留上下文统计）",
                "微信输入法词库", MessageBoxButtons.YesNoCancel, MessageBoxIcon.Question);
            if (choice == DialogResult.Cancel) return;
            existingMode = choice == DialogResult.Yes
                ? ExistingDataMode.Merge
                : ExistingDataMode.Replace;

            // 输入不是目录型格式时，写回目标由软件定位到微信输入法默认数据根
            if (_selectedImporter?.Metadata.IsDirectory != true)
            {
                var defaultRoot = WeTypePathResolver.DefaultRoot();
                if (!Directory.Exists(defaultRoot))
                {
                    ShowStatusMessage("未找到微信输入法数据目录：" + defaultRoot, true);
                    return;
                }
                directoryOutputPath = defaultRoot;
            }
        }

        if (streamExport && !isDirectoryOutput)
        {
            if (saveFileDialog1.ShowDialog() == DialogResult.OK)
                exportPath = saveFileDialog1.FileName;
            else
            {
                ShowStatusMessage("请选择词库保存的路径，否则将无法进行词库导出", true);
                return;
            }
        }

        if (!mergeTo1File && !isDirectoryOutput)
        {
            if (folderBrowserDialog1.ShowDialog() == DialogResult.OK)
                outputDir = folderBrowserDialog1.SelectedPath;
            else
            {
                ShowStatusMessage("请选择词库保存的路径，否则将无法进行词库导出", true);
                return;
            }
        }

        richTextBox1.Clear();
        _exportContent = null;
        _exportData = null;
        _exportEncoding = null;
        _cts = new CancellationTokenSource();
        SetConvertingState(true);

        var outputStream = isDirectoryOutput
            ? null
            : (mergeTo1File && !streamExport) ? new MemoryStream() : null;

        var targetCodeType = _selectedCodeType == CodeType.NoCode
            ? CodeTypeInference.InferFromOutputFormat(_selectedExporter!.Metadata.Id)
            : _selectedCodeType;

        var request = new ConversionRequest
        {
            InputFormatId = _selectedImporter!.Metadata.Id,
            OutputFormatId = _selectedExporter!.Metadata.Id,
            InputPaths = inputPaths,
            OutputPath = isDirectoryOutput
                ? directoryOutputPath ?? inputPaths.FirstOrDefault()
                : (streamExport ? exportPath : null),
            OutputStream = outputStream,
            MergeToOneFile = isDirectoryOutput || mergeTo1File,
            OutputDirectory = isDirectoryOutput ? null : outputDir,
            FilterConfig = filterConfig,
            Options = new ConversionOptions
            {
                ChineseConversion = _chineseConversionMode,
                ShuangpinScheme = _selectedShuangpinScheme,
                Export = new ExportOptions
                {
                    ExistingDataMode = existingMode,
                    ResolveWriteLockContention = isDirectoryOutput ? OnWeTypeLockContention : null
                },
                CodeGeneration = new CodeGenerationOptions
                {
                    TargetCodeType = targetCodeType,
                    KeepEnglishInCode = codeGenOptions.KeepEnglishInCode,
                    KeepNumberInCode = codeGenOptions.KeepNumberInCode,
                    KeepPunctuationInCode = codeGenOptions.KeepPunctuationInCode,
                    PrefixEnglishWithUnderscore = codeGenOptions.PrefixEnglishWithUnderscore,
                    TranslateNumbersToChinese = codeGenOptions.TranslateNumbersToChinese,
                    ConvertFullWidth = codeGenOptions.ConvertFullWidth
                }
            }
        };

        var progress = new Progress<ProgressInfo>(OnProgressReported);

        try
        {
            var result = await _pipeline.ExecuteAsync(request, progress, _cts.Token);
            if (result.IsSuccess)
            {
                _convertedCount = result.Value.ExportedCount;
                _exportContent = result.Value.ExportContent;
                _exportData = result.Value.ExportData;
                _exportEncoding = _exportContent is not null && _selectedExporter is not null
                    ? _selectedExporter.OutputEncoding
                    : null;
                HandleConversionCompleted(result.Value);
            }
            else
            {
                MessageBox.Show("转换失败：" + result.Error, "出错",
                    MessageBoxButtons.OK, MessageBoxIcon.Error);
            }
        }
        catch (OperationCanceledException)
        {
            ShowStatusMessage("转换已取消", false);
        }
        catch (Exception ex)
        {
            MessageBox.Show("不好意思，发生了错误：" + ex.Message, "出错",
                MessageBoxButtons.OK, MessageBoxIcon.Error);
        }
        finally
        {
            outputStream?.Dispose();
            SetConvertingState(false);
            _cts?.Dispose();
            _cts = null;
        }
    }

    /// <summary>写回微信输入法时 LOCK 获取失败才提示，确认后结束进程继续写入。</summary>
    private bool OnWeTypeLockContention(string databaseDirectory)
    {
        var answer = MessageBox.Show(
            "微信输入法正在运行，无法获取词库的写入锁。\n是否结束微信输入法进程后继续写入？",
            "微信输入法词库", MessageBoxButtons.YesNo, MessageBoxIcon.Question);
        if (answer != DialogResult.Yes) return false;

        WeTypeProcessGuard.EnsureStopped(databaseDirectory, allowTermination: true);
        return true;
    }

    private void OnProgressReported(ProgressInfo info)
    {
        if (info.Total > 0)
        {
            toolStripProgressBar1.Maximum = info.Total;
            toolStripProgressBar1.Value = Math.Min(info.Current, info.Total);
        }
        if (info.Message is not null)
        {
            toolStripStatusLabel1.Text = info.Message;
            richTextBox1.AppendText(info.Message + "\r\n");
        }
    }

    private void SetConvertingState(bool converting)
    {
        if (converting)
        {
            btnConvert.Text = "取 消";
            btnConvert.Click -= btnConvert_Click;
            btnConvert.Click += btnCancel_Click;
            cbxFrom.Enabled = false;
            cbxTo.Enabled = false;
            btnOpenFileDialog.Enabled = false;
            toolStripProgressBar1.Value = 0;
        }
        else
        {
            btnConvert.Text = "转 换";
            btnConvert.Click -= btnCancel_Click;
            btnConvert.Click += btnConvert_Click;
            cbxFrom.Enabled = true;
            cbxTo.Enabled = true;
            btnOpenFileDialog.Enabled = true;
        }
    }

    private void btnCancel_Click(object? sender, EventArgs e)
    {
        _cts?.Cancel();
        ShowStatusMessage("正在取消...", false);
    }

    private void HandleConversionCompleted(ConversionResult result)
    {
        toolStripProgressBar1.Value = toolStripProgressBar1.Maximum;
        ShowStatusMessage("转换完成", false);

        if (!string.IsNullOrEmpty(result.ErrorMessages))
        {
            var errForm = new ErrorLogForm(result.ErrorMessages);
            errForm.ShowDialog();
        }

        if (_selectedExporter?.Metadata.IsDirectory == true)
        {
            richTextBox1.Text =
                $"已写入微信输入法，共 {_convertedCount} 条。原词库已备份到同级目录，重启输入法后生效。";
            ShowStatusMessage("已写入微信输入法", false);
            MessageBox.Show("转换完成!", "深蓝词库转换",
                MessageBoxButtons.OK, MessageBoxIcon.Information);
            return;
        }

        if (!mergeTo1File)
        {
            MessageBox.Show(
                "转换完成!",
                "深蓝词库转换",
                MessageBoxButtons.OK,
                MessageBoxIcon.Information
            );
            return;
        }

        if (exportDirectly)
        {
            richTextBox1.Text =
                "为提高处理速度，\u201c高级设置\u201d中选中了\u201c不显示结果，直接导出\u201d，本文本框中不显示转换后的结果，若要查看转换后的结果再确定是否保存请取消该设置。";
        }
        else if (_exportContent != null)
        {
            richTextBox1.Text = PreviewService.BuildTextPreview(
                _exportContent, toolStripMenuItemShowLess.Checked);
        }
        else if (_exportData is { Length: > 0 })
        {
            // 二进制格式(如 Gboard 词典)没有文本内容可预览, 显示摘要
            var meta = _selectedExporter?.Metadata;
            richTextBox1.Text = PreviewService.BuildBinarySummary(
                meta?.DisplayName, _convertedCount, _exportData, meta?.DefaultFileName);
        }

        if (_convertedCount > 0)
        {
            if (
                MessageBox.Show(
                    "是否将导入的" + _convertedCount + "条词库保存到本地硬盘上？",
                    "是否保存",
                    MessageBoxButtons.YesNo,
                    MessageBoxIcon.Question
                ) == DialogResult.No
            )
                return;

            var ext = _selectedExporter?.Metadata.FileExtension ?? ".txt";
            var filterName = ext == ".txt" ? "文本文件" : _selectedExporter!.Metadata.DisplayName;
            saveFileDialog1.DefaultExt = ext;
            saveFileDialog1.Filter = $"{filterName}|*{ext}|所有文件|*.*";
            // 格式指定了默认文件名时原样使用(如 Gboard 的 user_dict_3_3 不带扩展名)
            var defName = _selectedExporter?.Metadata.DefaultFileName;
            if (string.IsNullOrEmpty(defName))
            {
                saveFileDialog1.FileName = "";
            }
            else
            {
                saveFileDialog1.FileName = defName;
                saveFileDialog1.DefaultExt = "";
                saveFileDialog1.AddExtension = false;
            }

            if (saveFileDialog1.ShowDialog() == DialogResult.OK)
            {
                if (_exportData != null)
                {
                    File.WriteAllBytes(saveFileDialog1.FileName, _exportData);
                }
                else if (_exportContent != null)
                {
                    File.WriteAllText(saveFileDialog1.FileName, _exportContent,
                        _exportEncoding ?? System.Text.Encoding.UTF8);
                }

                ShowStatusMessage("保存成功，词库路径：" + saveFileDialog1.FileName, true);
            }
        }
        else
        {
            MessageBox.Show(
                "转换失败，没有找到词条",
                "深蓝词库转换",
                MessageBoxButtons.OK,
                MessageBoxIcon.Warning
            );
        }
    }

    #endregion

    #region UI 辅助

    private void ShowStatusMessage(string statusMessage, bool showMessageBox)
    {
        toolStripStatusLabel1.Text = statusMessage;
        if (showMessageBox)
            MessageBox.Show(
                statusMessage,
                "深蓝词库转换",
                MessageBoxButtons.OK,
                MessageBoxIcon.Information
            );
    }

    #endregion

    #region 菜单操作

    private void ToolStripMenuItemSplitFile_Click(object sender, EventArgs e)
    {
        new SplitFileForm().ShowDialog();
    }

    private void ToolStripMenuItemChineseTransConfig_Click(object sender, EventArgs e)
    {
        var form = new ChineseConverterSelectForm();
        if (form.ShowDialog() == DialogResult.OK)
        {
            _chineseConversionMode = form.SelectedConversionMode;
        }
    }

    private void ToolStripMenuItemAccessWebSite_Click(object sender, EventArgs e)
    {
        Process.Start(
            new ProcessStartInfo("https://github.com/studyzy/imewlconverter/releases")
            {
                UseShellExecute = true
            }
        );
    }

    private void ToolStripMenuItemDonate_Click(object sender, EventArgs e)
    {
        new DonateForm().ShowDialog();
    }

    private void btnAbout_Click(object sender, EventArgs e)
    {
        new AboutBox().ShowDialog();
    }

    private void ToolStripMenuItemHelp_Click(object sender, EventArgs e)
    {
        new HelpForm().ShowDialog();
    }

    private void toolStripMenuItemFilterConfig_Click(object sender, EventArgs e)
    {
        var form = new FilterConfigForm();

        if (form.ShowDialog() == DialogResult.OK)
        {
            filterConfig = form.FilterConfig;
            codeGenOptions = form.CodeGenerationOptions;
        }
    }

    private void ToolStripMenuItemMergeWL_Click(object sender, EventArgs e)
    {
        new MergeWLForm().ShowDialog();
    }

    private void ToolStripMenuItemRankGenerate_Click(object sender, EventArgs e)
    {
        var form = new WordRankGenerateForm();
        if (form.ShowDialog() == DialogResult.OK) _wordRankGenerator = form.SelectedWordRankGenerator;
    }

    #endregion
}
