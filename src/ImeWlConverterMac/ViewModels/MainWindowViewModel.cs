using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Input;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Layout;
using Avalonia.Media;
using Avalonia.Platform.Storage;
using Avalonia.Threading;
using ImeWlConverter.Abstractions.Contracts;
using ImeWlConverter.Abstractions.Enums;
using ImeWlConverter.Abstractions.Models;
using ImeWlConverter.Abstractions.Options;
using ImeWlConverter.Application.FormatDetection;
using ImeWlConverter.Core.Helpers;
using ImeWlConverter.Formats.WeType;
using Microsoft.Extensions.DependencyInjection;

namespace ImeWlConverterMac.ViewModels;

public class MainWindowViewModel : ViewModelBase
{
    private readonly IServiceProvider _serviceProvider;
    private readonly IConversionPipeline _pipeline;
    private readonly FormatDetectionService _formatDetection;
    private readonly IDictionary<string, IFormatImporter> _importers = new Dictionary<string, IFormatImporter>();
    private readonly IDictionary<string, IFormatExporter> _exporters = new Dictionary<string, IFormatExporter>();

    private string _filePath = "";
    private string _resultText = "";
    private string _statusMessage = "欢迎使用深蓝词库转换工具";
    private double _progress;
    private bool _isConverting;
    private bool _showLess = true;
    private bool _exportDirectly;
    private bool _streamExport;
    private bool _mergeToOneFile = true;

    private IFormatImporter? _selectedImporter;
    private IFormatExporter? _selectedExporter;
    private ChineseConversionMode _chineseConversion = ChineseConversionMode.None;
    private FilterConfig _filterConfig = new();
    private CodeGenerationOptions _codeGenOptions = new();
    private string? _lastExportContent;
    private byte[]? _lastExportData;
    // 导出文本的原始编码: 保存时必须按它写文件, 否则 UTF-16LE 词库
    // (如百度拼音) 会被默认写成 UTF-8 导致目标输入法导入失败 (issue #415)
    private Encoding? _lastExportEncoding;
    private CancellationTokenSource? _cts;

    public MainWindowViewModel(IServiceProvider serviceProvider)
    {
        _serviceProvider = serviceProvider;
        _pipeline = serviceProvider.GetRequiredService<IConversionPipeline>();
        _formatDetection = new FormatDetectionService(serviceProvider.GetServices<IFormatImporter>());

        LoadImeList();

        // 初始化命令
        OpenFileCommand = new RelayCommand(async () => await OpenFileAsync());
        ConvertCommand = new RelayCommand(async () => await ConvertAsync(), () => CanConvert());
        CancelCommand = new RelayCommand(() => _cts?.Cancel());
        FilterConfigCommand = new RelayCommand(() => ShowFilterConfig());
        RankGenerateCommand = new RelayCommand(() => ShowRankGenerate());
        ChineseTransConfigCommand = new RelayCommand(() => ShowChineseTransConfig());
        DonateCommand = new RelayCommand(() => ShowDonate());
        HelpCommand = new RelayCommand(() => ShowHelp());
        AboutCommand = new RelayCommand(() => ShowAbout());
        AccessWebSiteCommand = new RelayCommand(() => AccessWebSite());
        SplitFileCommand = new RelayCommand(() => ShowSplitFile());
        MergeWLCommand = new RelayCommand(() => ShowMergeWL());

        // 切换命令
        ToggleShowLessCommand = new RelayCommand(() => ShowLess = !ShowLess);
        ToggleExportDirectlyCommand = new RelayCommand(() => ExportDirectly = !ExportDirectly);
        ToggleStreamExportCommand = new RelayCommand(() => StreamExport = !StreamExport);
        ToggleMergeToOneFileCommand = new RelayCommand(() => MergeToOneFile = !MergeToOneFile);
    }

    #region Properties

    public string FilePath
    {
        get => _filePath;
        set
        {
            if (SetField(ref _filePath, value))
                RaiseCanExecuteChanged();
        }
    }

    public string ResultText
    {
        get => _resultText;
        set => SetField(ref _resultText, value);
    }

    public string StatusMessage
    {
        get => _statusMessage;
        set => SetField(ref _statusMessage, value);
    }

    public double Progress
    {
        get => _progress;
        set => SetField(ref _progress, value);
    }

    public bool IsConverting
    {
        get => _isConverting;
        set
        {
            if (SetField(ref _isConverting, value))
                RaiseCanExecuteChanged();
        }
    }

    public bool ShowLess
    {
        get => _showLess;
        set => SetField(ref _showLess, value);
    }

    public bool ExportDirectly
    {
        get => _exportDirectly;
        set => SetField(ref _exportDirectly, value);
    }

    public bool StreamExport
    {
        get => _streamExport;
        set => SetField(ref _streamExport, value);
    }

    public bool MergeToOneFile
    {
        get => _mergeToOneFile;
        set => SetField(ref _mergeToOneFile, value);
    }

    /// <summary>目标格式是否为目录型（微信输入法），用于显示写入选项。</summary>
    public bool IsWeTypeOutput => _selectedExporter?.Metadata.IsDirectory == true;

    private bool _weTypeReplaceMode;
    /// <summary>微信输入法写入模式：false=合并（默认），true=覆盖个人词条。</summary>
    public bool WeTypeReplaceMode
    {
        get => _weTypeReplaceMode;
        set => SetField(ref _weTypeReplaceMode, value);
    }

    public ObservableCollection<string> ImportTypes { get; } = new();
    public ObservableCollection<string> ExportTypes { get; } = new();

    /// <summary>双拼方案（与 Shuangpin.txt 表头一致）；「全拼」表示不转换。</summary>
    public ObservableCollection<string> ShuangpinSchemes { get; } = new()
    {
        "全拼", "小鹤双拼", "自然码", "微软双拼", "智能ABC", "紫光拼音",
        "拼音加加", "星空键道", "大牛双拼", "小浪双拼"
    };

    private string _selectedShuangpinScheme = "全拼";
    public string SelectedShuangpinScheme
    {
        get => _selectedShuangpinScheme;
        set => SetField(ref _selectedShuangpinScheme, value);
    }

    private string? ShuangpinScheme =>
        SelectedShuangpinScheme is "全拼" or "" ? null : SelectedShuangpinScheme;

    private string? _selectedImportType;
    public string? SelectedImportType
    {
        get => _selectedImportType;
        set
        {
            if (SetField(ref _selectedImportType, value))
            {
                if (value != null)
                    _selectedImporter = _importers.TryGetValue(value, out var imp) ? imp : null;
                // 目录型格式（微信输入法）带出默认数据目录，避免用户还得手填路径
                if (_selectedImporter?.Metadata.IsDirectory == true && !Directory.Exists(FilePath.Trim()))
                {
                    var defaultRoot = WeTypePathResolver.DefaultRoot();
                    if (Directory.Exists(defaultRoot))
                        FilePath = defaultRoot;
                }
                RaiseCanExecuteChanged();
            }
        }
    }

    private string? _selectedExportType;
    public string? SelectedExportType
    {
        get => _selectedExportType;
        set
        {
            if (SetField(ref _selectedExportType, value))
            {
                if (value != null)
                    _selectedExporter = _exporters.TryGetValue(value, out var exp) ? exp : null;
                OnPropertyChanged(nameof(IsWeTypeOutput));
                RaiseCanExecuteChanged();
            }
        }
    }

    #endregion

    #region Commands

    public ICommand OpenFileCommand { get; }
    public ICommand ConvertCommand { get; }
    public ICommand CancelCommand { get; }
    public ICommand FilterConfigCommand { get; }
    public ICommand RankGenerateCommand { get; }
    public ICommand ChineseTransConfigCommand { get; }
    public ICommand DonateCommand { get; }
    public ICommand HelpCommand { get; }
    public ICommand AboutCommand { get; }
    public ICommand AccessWebSiteCommand { get; }
    public ICommand SplitFileCommand { get; }
    public ICommand MergeWLCommand { get; }

    // 切换命令
    public ICommand ToggleShowLessCommand { get; }
    public ICommand ToggleExportDirectlyCommand { get; }
    public ICommand ToggleStreamExportCommand { get; }
    public ICommand ToggleMergeToOneFileCommand { get; }

    #endregion

    #region Methods

    private void LoadImeList()
    {
        var importers = _serviceProvider.GetServices<IFormatImporter>()
            .OrderBy(i => i.Metadata.SortOrder).ToList();
        var exporters = _serviceProvider.GetServices<IFormatExporter>()
            .OrderBy(e => e.Metadata.SortOrder).ToList();

        foreach (var imp in importers)
            _importers[imp.Metadata.DisplayName] = imp;
        foreach (var exp in exporters)
            _exporters[exp.Metadata.DisplayName] = exp;

        ImportTypes.Clear();
        foreach (var imp in importers)
            ImportTypes.Add(imp.Metadata.DisplayName);
        ExportTypes.Clear();
        foreach (var exp in exporters)
            ExportTypes.Add(exp.Metadata.DisplayName);
    }

    private async Task OpenFileAsync()
    {
        try
        {
            var topLevel = GetTopLevel();
            if (topLevel != null)
            {
                var files = await topLevel.StorageProvider.OpenFilePickerAsync(new FilePickerOpenOptions
                {
                    Title = "选择词库文件",
                    AllowMultiple = true,
                    FileTypeFilter = new[]
                    {
                        FilePickerFileTypes.All,
                        FilePickerFileTypes.TextPlain
                    }
                });

                if (files.Count > 0)
                {
                    var filePaths = files.Select(f => f.Path.LocalPath).ToArray();
                    FilePath = string.Join(" | ", filePaths);

                    if (filePaths.Length == 1)
                    {
                        var autoType = AutoMatchImportType(filePaths[0]);
                        if (autoType != null && ImportTypes.Contains(autoType))
                            SelectedImportType = autoType;
                    }
                }
            }
        }
        catch (Exception ex)
        {
            StatusMessage = $"打开文件失败: {ex.Message}";
        }
    }

    public void HandleFileDrop(string[] filePaths)
    {
        FilePath = string.Join(" | ", filePaths);

        if (filePaths.Length == 1)
        {
            var autoType = AutoMatchImportType(filePaths[0]);
            if (autoType != null && ImportTypes.Contains(autoType))
                SelectedImportType = autoType;
        }
    }

    /// <summary>自动识别导入格式：扩展名 → 内容嗅探，返回显示名（识别失败返回 null）。
    /// 识别逻辑统一在 Application.FormatDetectionService（此前私有映射表曾因复制漂移导致 6 处 ID 失配）。</summary>
    private string? AutoMatchImportType(string filePath)
    {
        var formatId = _formatDetection.DetectByExtension(filePath)
                       ?? _formatDetection.DetectByContent(filePath);
        if (formatId == null) return null;

        var match = _importers.Values.FirstOrDefault(i => i.Metadata.Id == formatId);
        return match?.Metadata.DisplayName;
    }

    private bool CanConvert()
    {
        return _selectedImporter != null && _selectedExporter != null
            && !string.IsNullOrEmpty(FilePath) && !IsConverting;
    }

    private async Task ConvertAsync()
    {
        if (!CanConvert()) return;

        IsConverting = true;
        Progress = 0;
        ResultText = "";
        _lastExportContent = null;
        _lastExportData = null;
        _lastExportEncoding = null;
        _cts = new CancellationTokenSource();

        try
        {
            var inputFiles = FilePath.Split([" | "], StringSplitOptions.RemoveEmptyEntries).ToList();
            var isDirectoryOutput = _selectedExporter!.Metadata.IsDirectory;
            var isDirectoryInput = _selectedImporter!.Metadata.IsDirectory;
            var outputStream = isDirectoryOutput || !MergeToOneFile ? null : new MemoryStream();

            // 目录型词库在输入法运行时独占 WAL/MANIFEST/LOCK，读取前需要进程互斥
            if (isDirectoryInput && GetMainWindow() is { } importOwner)
            {
                var allow = await ShowWeTypeDialogAsync(importOwner,
                    "读取微信输入法词库前可能需要退出其进程。是否允许自动结束其进程？", withCancel: true);
                try
                {
                    foreach (var path in inputFiles)
                        WeTypeProcessGuard.EnsureStopped(path, allow);
                }
                catch (InvalidOperationException ex)
                {
                    StatusMessage = ex.Message;
                    return;
                }
            }

            // 导出到微信输入法时由软件定位默认数据根，不让用户再选目录
            string? directoryOutputPath = null;
            if (isDirectoryOutput && !isDirectoryInput)
            {
                directoryOutputPath = WeTypePathResolver.DefaultRoot();
                if (!Directory.Exists(directoryOutputPath))
                {
                    StatusMessage = "未找到微信输入法数据目录：" + directoryOutputPath;
                    return;
                }
            }

            var targetCodeType = CodeTypeInference.InferFromOutputFormat(_selectedExporter!.Metadata.Id);

            var request = new ConversionRequest
            {
                InputFormatId = _selectedImporter!.Metadata.Id,
                OutputFormatId = _selectedExporter!.Metadata.Id,
                InputPaths = inputFiles,
                OutputPath = isDirectoryOutput
                    ? directoryOutputPath ?? inputFiles.FirstOrDefault()
                    : null,
                OutputStream = outputStream,
                MergeToOneFile = isDirectoryOutput || MergeToOneFile,
                FilterConfig = _filterConfig,
                Options = new ConversionOptions
                {
                    ChineseConversion = _chineseConversion,
                    ShuangpinScheme = ShuangpinScheme,
                    Export = new ExportOptions
                    {
                        ExistingDataMode = WeTypeReplaceMode
                            ? ExistingDataMode.Replace
                            : ExistingDataMode.Merge,
                        ResolveWriteLockContention = isDirectoryOutput ? ResolveWeTypeLockContention : null
                    },
                    CodeGeneration = new CodeGenerationOptions
                    {
                        TargetCodeType = targetCodeType,
                        KeepEnglishInCode = _codeGenOptions.KeepEnglishInCode,
                        KeepNumberInCode = _codeGenOptions.KeepNumberInCode,
                        KeepPunctuationInCode = _codeGenOptions.KeepPunctuationInCode,
                        PrefixEnglishWithUnderscore = _codeGenOptions.PrefixEnglishWithUnderscore,
                        TranslateNumbersToChinese = _codeGenOptions.TranslateNumbersToChinese,
                        ConvertFullWidth = _codeGenOptions.ConvertFullWidth
                    }
                }
            };

            var progress = new Progress<ProgressInfo>(info =>
            {
                if (info.Total > 0)
                    Progress = info.Percentage;
                if (info.Message is not null)
                    StatusMessage = info.Message;
            });

            var result = await Task.Run(() => _pipeline.ExecuteAsync(request, progress, _cts.Token));

            if (result.IsSuccess)
            {
                _lastExportContent = result.Value.ExportContent;
                _lastExportData = result.Value.ExportData;
                _lastExportEncoding = _lastExportContent is not null && _selectedExporter is not null
                    ? _selectedExporter.OutputEncoding
                    : null;
                StatusMessage = $"转换完成，导入 {result.Value.ImportedCount} 条，导出 {result.Value.ExportedCount} 条";

                if (_lastExportContent != null)
                {
                    if (ShowLess && _lastExportContent.Length > 200000)
                    {
                        ResultText = "为避免输出时卡死，本文本框中不显示转换后的全部结果。\n\n" +
                                     _lastExportContent[..100000] + "\n\n\n...\n\n\n" +
                                     _lastExportContent[^100000..];
                    }
                    else
                    {
                        ResultText = _lastExportContent;
                    }
                }

                if (!string.IsNullOrEmpty(result.Value.ErrorMessages))
                    StatusMessage += " (部分文件有错误)";

                if (_lastExportContent is null && _lastExportData is { Length: > 0 })
                    ResultText = BuildBinarySummary(result.Value.ExportedCount, _lastExportData.Length);

                if (isDirectoryOutput)
                {
                    StatusMessage += "，已写入微信输入法（原词库已备份到同级目录）";
                    if (GetMainWindow() is { } completedOwner)
                        await ShowWeTypeDialogAsync(completedOwner, "转换完成!", withCancel: false);
                }
                else
                {
                    await ShowSaveDialog();
                }
            }
            else
            {
                StatusMessage = $"转换失败: {result.Error}";
                ResultText = result.Error ?? "未知错误";
            }

            outputStream?.Dispose();
        }
        catch (OperationCanceledException)
        {
            StatusMessage = "转换已取消";
        }
        catch (Exception ex)
        {
            StatusMessage = $"转换失败: {ex.Message}";
            ResultText = $"错误: {ex.Message}\n{ex.StackTrace}";
        }
        finally
        {
            IsConverting = false;
            Progress = 100;
            _cts?.Dispose();
            _cts = null;
        }
    }

    #endregion

    #region Command Implementations

    private async void ShowFilterConfig()
    {
        try
        {
            var window = new Views.FilterConfigWindow(_filterConfig);
            var mainWindow = GetMainWindow();
            if (mainWindow != null)
            {
                var result = await window.ShowDialog<bool?>(mainWindow);
                if (result == true)
                {
                    _filterConfig = window.FilterConfig;
                    _codeGenOptions = window.CodeGenerationOptions;
                    StatusMessage = "过滤配置已更新";
                }
            }
        }
        catch (Exception ex)
        {
            StatusMessage = $"打开过滤配置失败: {ex.Message}";
        }
    }

    private async void ShowRankGenerate()
    {
        try
        {
            var window = new Views.WordRankGenerateWindow();
            var mainWindow = GetMainWindow();
            if (mainWindow != null)
            {
                var result = await window.ShowDialog<bool?>(mainWindow);
                if (result == true)
                {
                    StatusMessage = $"词频生成模式已设置为: {window.SelectedMode}";
                }
            }
        }
        catch (Exception ex)
        {
            StatusMessage = $"打开词频生成配置失败: {ex.Message}";
        }
    }

    private async void ShowChineseTransConfig()
    {
        try
        {
            var window = new Views.ChineseConverterSelectWindow(_chineseConversion);
            var mainWindow = GetMainWindow();
            if (mainWindow != null)
            {
                var result = await window.ShowDialog<bool?>(mainWindow);
                if (result == true)
                {
                    _chineseConversion = window.SelectedConversionMode;
                    StatusMessage = "简繁体转换配置已更新";
                }
            }
        }
        catch (Exception ex)
        {
            StatusMessage = $"打开简繁体转换配置失败: {ex.Message}";
        }
    }

    private async void ShowDonate()
    {
        try
        {
            var window = new Views.DonateWindow();
            var mainWindow = GetMainWindow();
            if (mainWindow != null)
                await window.ShowDialog(mainWindow);
        }
        catch (Exception ex)
        {
            StatusMessage = $"打开捐赠窗口失败: {ex.Message}";
        }
    }

    private async void ShowHelp()
    {
        try
        {
            var window = new Views.HelpWindow();
            var mainWindow = GetMainWindow();
            if (mainWindow != null)
                await window.ShowDialog(mainWindow);
        }
        catch (Exception ex)
        {
            StatusMessage = $"打开帮助窗口失败: {ex.Message}";
        }
    }

    private async void ShowAbout()
    {
        try
        {
            var window = new Views.AboutWindow();
            var mainWindow = GetMainWindow();
            if (mainWindow != null)
                await window.ShowDialog(mainWindow);
        }
        catch (Exception ex)
        {
            StatusMessage = $"打开关于窗口失败: {ex.Message}";
        }
    }

    private void AccessWebSite()
    {
        try
        {
            Process.Start(new ProcessStartInfo
            {
                FileName = "https://github.com/studyzy/imewlconverter/releases",
                UseShellExecute = true
            });
        }
        catch (Exception ex)
        {
            StatusMessage = $"无法打开网站: {ex.Message}";
        }
    }

    private async void ShowSplitFile()
    {
        try
        {
            var window = new Views.SplitFileWindow();
            var mainWindow = GetMainWindow();
            if (mainWindow != null)
                await window.ShowDialog(mainWindow);
        }
        catch (Exception ex)
        {
            StatusMessage = $"打开文件分割窗口失败: {ex.Message}";
        }
    }

    private async void ShowMergeWL()
    {
        try
        {
            var window = new Views.MergeWLWindow();
            var mainWindow = GetMainWindow();
            if (mainWindow != null)
                await window.ShowDialog(mainWindow);
        }
        catch (Exception ex)
        {
            StatusMessage = $"打开词库合并窗口失败: {ex.Message}";
        }
    }

    /// <summary>写回微信输入法时 LOCK 获取失败才提示，确认后结束进程继续写入。</summary>
    private bool ResolveWeTypeLockContention(string databaseDirectory)
    {
        var owner = GetMainWindow();
        if (owner is null) return false;

        // 管道在 Task.Run 的后台线程上执行，弹窗需切回 UI 线程
        var confirmed = Dispatcher.UIThread.InvokeAsync(() =>
            ShowWeTypeDialogAsync(owner,
                "微信输入法正在运行，无法获取词库的写入锁。\n是否结束微信输入法进程后继续写入？",
                withCancel: true)).GetAwaiter().GetResult();
        if (!confirmed) return false;

        WeTypeProcessGuard.EnsureStopped(databaseDirectory, allowTermination: true);
        return true;
    }

    private static Task<bool> ShowWeTypeDialogAsync(Window owner, string message, bool withCancel)
    {
        var result = new TaskCompletionSource<bool>();
        var ok = new Button
        {
            Content = withCancel ? "确定" : "好",
            Width = 90,
            HorizontalContentAlignment = HorizontalAlignment.Center
        };
        var buttons = new StackPanel
        {
            Orientation = Orientation.Horizontal,
            HorizontalAlignment = HorizontalAlignment.Right,
            Spacing = 10,
            Children = { ok }
        };
        var dialog = new Window
        {
            Title = "微信输入法词库",
            Width = 460,
            Height = 170,
            WindowStartupLocation = WindowStartupLocation.CenterOwner,
            Content = new StackPanel
            {
                Margin = new Thickness(20),
                Spacing = 18,
                Children =
                {
                    new TextBlock { Text = message, TextWrapping = TextWrapping.Wrap },
                    buttons
                }
            }
        };

        ok.Click += (_, _) => { result.TrySetResult(true); dialog.Close(); };
        if (withCancel)
        {
            var cancel = new Button
            {
                Content = "取消",
                Width = 90,
                HorizontalContentAlignment = HorizontalAlignment.Center
            };
            cancel.Click += (_, _) => { result.TrySetResult(false); dialog.Close(); };
            buttons.Children.Insert(0, cancel);
        }
        dialog.Closing += (_, _) => result.TrySetResult(!withCancel);
        _ = dialog.ShowDialog(owner);
        return result.Task;
    }

    private TopLevel? GetTopLevel()
    {
        var mainWindow = GetMainWindow();
        return mainWindow != null ? TopLevel.GetTopLevel(mainWindow) : null;
    }

    private Window? GetMainWindow()
    {
        if (App.Current?.ApplicationLifetime is Avalonia.Controls.ApplicationLifetimes.IClassicDesktopStyleApplicationLifetime desktop)
            return desktop.MainWindow;
        return null;
    }

    private async Task ShowSaveDialog()
    {
        if (string.IsNullOrEmpty(_lastExportContent) && _lastExportData is null) return;

        try
        {
            var topLevel = GetTopLevel();
            if (topLevel != null)
            {
                var ext = _selectedExporter?.Metadata.FileExtension ?? ".txt";
                var defaultName = _selectedExporter?.Metadata.DefaultFileName;

                List<FilePickerFileType> fileTypes;
                if (string.IsNullOrEmpty(defaultName))
                {
                    fileTypes = new List<FilePickerFileType>
                    {
                        new(ext == ".txt" ? "文本文件" : _selectedExporter!.Metadata.DisplayName)
                        {
                            Patterns = new[] { $"*{ext}" }
                        }
                    };
                    if (ext != ".txt")
                        fileTypes.Add(new("文本文件") { Patterns = new[] { "*.txt" } });
                    fileTypes.Add(FilePickerFileTypes.All);
                }
                else
                {
                    // 固定文件名的格式(如 Gboard 的 user_dict_3_3 没有扩展名):
                    // 不限定文件类型, 否则 macOS 保存面板会按类型自动补上 .dict
                    fileTypes = new List<FilePickerFileType> { FilePickerFileTypes.All };
                }

                var file = await topLevel.StorageProvider.SaveFilePickerAsync(new FilePickerSaveOptions
                {
                    Title = "保存转换结果",
                    FileTypeChoices = fileTypes,
                    // 有默认文件名时原样使用, 不追加扩展名
                    DefaultExtension = string.IsNullOrEmpty(defaultName) ? ext : null,
                    SuggestedFileName = string.IsNullOrEmpty(defaultName)
                        ? $"转换结果{ext}"
                        : defaultName
                });

                if (file != null)
                {
                    var filePath = file.Path.LocalPath;

                    // 固定文件名的格式(如 Gboard 的 user_dict_3_3): macOS 保存面板可能
                    // 按文件类型自动补上扩展名, 这里去掉, 保证与设备上的文件名一致。
                    if (!string.IsNullOrEmpty(defaultName))
                    {
                        var fileName = Path.GetFileName(filePath);
                        var dir = Path.GetDirectoryName(filePath);
                        if (!string.IsNullOrEmpty(dir) && fileName == defaultName + ext)
                            filePath = Path.Combine(dir, defaultName);
                    }

                    if (_lastExportData is not null)
                        await File.WriteAllBytesAsync(filePath, _lastExportData);
                    else
                        await File.WriteAllTextAsync(filePath, _lastExportContent!,
                            _lastExportEncoding ?? Encoding.UTF8);
                    StatusMessage = $"保存成功，词库路径：{filePath}";
                }
                else
                {
                    StatusMessage = "用户取消了保存操作";
                }
            }
        }
        catch (Exception ex)
        {
            StatusMessage = $"保存失败: {ex.Message}";
        }
    }

    private void RaiseCanExecuteChanged()
    {
        if (ConvertCommand is RelayCommand convertCmd)
            convertCmd.RaiseCanExecuteChanged();
    }

    #endregion

    /// <summary>
    /// 二进制格式(如 Gboard 词典)没有文本内容可预览, 用摘要代替,
    /// 便于用户确认转换结果。
    /// </summary>
    private string BuildBinarySummary(int entryCount, int byteCount)
    {
        var meta = _selectedExporter?.Metadata;
        var sb = new System.Text.StringBuilder();
        sb.AppendLine($"{meta?.DisplayName ?? "二进制词库"}已生成。");
        sb.AppendLine();
        sb.AppendLine($"  词条数    {entryCount:N0}");
        sb.AppendLine($"  文件大小  {byteCount:N0} 字节 ({byteCount / 1024.0 / 1024.0:F2} MB)");
        if (meta is not null && !string.IsNullOrEmpty(meta.DefaultFileName))
            sb.AppendLine($"  文件名    {meta.DefaultFileName}");
        sb.AppendLine();
        sb.Append("保存后即可写入磁盘。");
        return sb.ToString();
    }
}
