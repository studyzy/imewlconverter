/*
 *   Copyright © 2009-2020 studyzy(深蓝,曾毅)
 *
 *   This program "IME WL Converter(深蓝词库转换)" is licensed under
 *   GPLNC-1.0 (GPLv3-Derived Copyleft + NO CLAUDE License, PerryLink edition,
 *   revised 2026-12-21; LicenseRef-PerryLink-GPLNC-1.0).
 *   See LICENSE and NOTICE for the full terms.
 *   No license is granted to Anthropic, PBC or any other Excluded Party.
 *   There is NO WARRANTY.
 */

using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Windows.Forms;
using ImeWlConverter.Application.Bootstrap;
using ImeWlConverter.Application.Cli;
using ImeWlConverter.Application.FormatDetection;
using ImeWlConverter.Abstractions.Contracts;
using ImeWlConverter.Core.WordRank;
using Microsoft.Extensions.DependencyInjection;

namespace Studyzy.IMEWLConverter;

internal static class Program
{
    [DllImport("kernel32.dll")]
    private static extern bool AttachConsole(int dwProcessId);

    private const int ATTACH_PARENT_PROCESS = -1;

    [STAThread]
    private static int Main(string[] args)
    {
        Encoding.RegisterProvider(CodePagesEncodingProvider.Instance);

        if (args.Length > 0 && AttachConsole(ATTACH_PARENT_PROCESS))
        {
            // CLI 模式：已附着到父进程控制台，使输出在命令行中可见
            try
            {
                // 使用控制台当前代码页的编码，避免中文乱码
                var encoding = Console.OutputEncoding;
                Console.SetOut(new StreamWriter(Console.OpenStandardOutput(), encoding) { AutoFlush = true });
                Console.SetError(new StreamWriter(Console.OpenStandardError(), encoding) { AutoFlush = true });

                if (args.Length > 0)
                {
                    // CLI 逻辑统一在 Application 层（与独立 CLI exe 完全一致）
                    return CliApp.Run(args);
                }
            }
            catch (Exception ex)
            {
                try
                {
                    Console.Error.WriteLine("错误: " + ex.Message);
                }
                catch
                {
                    // 控制台输出流不可用时忽略，避免二次异常
                }

                return 1;
            }
        }

        // GUI 模式。
        // 注意：带参数但 AttachConsole 失败时（无可用控制台，如从资源管理器拖放文件到 exe），
        // 也会落到这里回退为 GUI，避免无提示崩溃。
        Application.EnableVisualStyles();
        Application.SetHighDpiMode(HighDpiMode.SystemAware);
        Application.SetCompatibleTextRenderingDefault(false);

        var services = new ServiceCollection();
        services.AddImeWlConverter();
        var serviceProvider = services.BuildServiceProvider();

        // 组合根：显式解析依赖注入 MainForm（不向 UI 层暴露 IServiceProvider）
        Application.Run(new MainForm(
            serviceProvider.GetRequiredService<IConversionPipeline>(),
            serviceProvider.GetRequiredService<IWordRankGenerator>(),
            serviceProvider.GetServices<IFormatImporter>(),
            serviceProvider.GetServices<IFormatExporter>(),
            new FormatDetectionService(serviceProvider.GetServices<IFormatImporter>())));
        return 0;
    }
}
