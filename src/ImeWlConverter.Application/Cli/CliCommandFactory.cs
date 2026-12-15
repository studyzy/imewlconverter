using System.CommandLine;
using System.CommandLine.Invocation;
using ImeWlConverter.Abstractions.Contracts;
using ImeWlConverter.Application.Cli.Output;
using ImeWlConverter.Application.Requests;
using ImeWlConverter.Application.Bootstrap;
using ImeWlConverter.Formats;
using Microsoft.Extensions.DependencyInjection;

namespace ImeWlConverter.Application.Cli;

/// <summary>
/// CLI 根命令装配与转换执行（System.CommandLine 前端，唯一入口 CliApp.Run）。
/// 职责链：CliOptions 定义 → CliValidator 校验 → ConversionRequestFactory 组装 → 管道执行 → Writer 输出。
/// </summary>
public static class CliCommandFactory
{
    public static RootCommand Build()
    {
        var rootCommand = new RootCommand("IME WL Converter - 深蓝词库转换\n" +
                                          "跨平台的输入法词库转换工具，支持 50+ 种输入法格式");
        CliOptions.AddTo(rootCommand);

        rootCommand.SetHandler(async (context) =>
        {
            var json = context.ParseResult.GetValueForOption(CliOptions.Json);
            var verbose = context.ParseResult.GetValueForOption(CliOptions.Verbose);
            context.ExitCode = await RunAsync(context, json, verbose);
        });

        return rootCommand;
    }

    private static async Task<int> RunAsync(InvocationContext context, bool json, bool verbose)
    {
        var parseResult = context.ParseResult;

        // 1. 列出格式（人类 / JSON 双模式）
        if (parseResult.GetValueForOption(CliOptions.ListFormats))
        {
            using var sp = ImeWlConverterBootstrapper.CreateServiceProvider();
            var listImporters = sp.GetServices<IFormatImporter>().ToList();
            var listExporters = sp.GetServices<IFormatExporter>().ToList();
            if (json)
                FormatListWriter.WriteJson(listImporters, listExporters);
            else
                FormatListWriter.WriteHuman(listImporters, listExporters);
            return ExitCodes.Success;
        }

        // 2. 读取参数
        var options = new Requests.CliConversionOptions
        {
            InputFormatId = parseResult.GetValueForOption(CliOptions.InputFormat) ?? "",
            OutputFormatId = parseResult.GetValueForOption(CliOptions.OutputFormat) ?? "",
            OutputPath = parseResult.GetValueForOption(CliOptions.OutputPath) ?? "",
            InputFiles = parseResult.GetValueForArgument(CliOptions.InputFiles) ?? [],
            FilterSpec = parseResult.GetValueForOption(CliOptions.Filter),
            CodeType = parseResult.GetValueForOption(CliOptions.CodeType),
            CustomFormat = parseResult.GetValueForOption(CliOptions.CustomFormat),
            CodeFile = parseResult.GetValueForOption(CliOptions.CodeFile),
            MultiCode = parseResult.GetValueForOption(CliOptions.MultiCode),
            Shuangpin = parseResult.GetValueForOption(CliOptions.Shuangpin),
            DictId = parseResult.GetValueForOption(CliOptions.DictId),
            DictName = parseResult.GetValueForOption(CliOptions.DictName),
            DictCategory = parseResult.GetValueForOption(CliOptions.DictCategory),
            DictDescription = parseResult.GetValueForOption(CliOptions.DictDescription),
            WeTypeMode = parseResult.GetValueForOption(CliOptions.WeTypeMode),
            KillIme = parseResult.GetValueForOption(CliOptions.KillIme),
        };

        // 2.1 双拼方案：把别名规范化为 Shuangpin.txt 表头名，非法值给出结构化错误
        if (!Mapping.ShuangpinSchemeParser.TryParse(options.Shuangpin, out var shuangpinScheme, out var shuangpinError))
            return ReportError(new CliError(CliError.InvalidShuangpin, shuangpinError!, "--shuangpin"), json);
        options = options with { Shuangpin = shuangpinScheme };

        // 2.5 词频选项（-r/--rank-generator）：数字 → 固定词频（覆盖所有词条）；llm → LLM 词频生成
        int? fixedRank = null;
        var useLlmRank = false;
        var rankSpec = parseResult.GetValueForOption(CliOptions.RankGenerator);
        if (rankSpec is not null)
        {
            if (!Mapping.RankSpecParser.TryParse(rankSpec, out var rankMode, out var rank, out var rankError))
                return ReportError(new CliError(CliError.InvalidRank, rankError!, "--rank-generator"), json);
            if (rankMode == Mapping.RankGeneratorMode.Llm)
                useLlmRank = true;
            else
                fixedRank = rank;
        }

        var llmKey = parseResult.GetValueForOption(CliOptions.LlmKey)
                     ?? Environment.GetEnvironmentVariable("IMEWL_LLM_KEY");
        if (useLlmRank && string.IsNullOrWhiteSpace(llmKey))
        {
            // LlmWordRankGenerator 在 ApiKey 为空时会静默跳过词频生成，这里显式拦截避免用户无感知拿到默认词频
            return ReportError(new CliError(
                CliError.InvalidRank,
                "-r llm 需要 LLM API Key：请通过 --llm-key 或环境变量 IMEWL_LLM_KEY 提供",
                "--rank-generator"), json);
        }

        using var serviceProvider = ImeWlConverterBootstrapper.CreateServiceProvider(rankSpec is null
            ? null
            : services =>
            {
                if (useLlmRank)
                {
                    var config = new Core.WordRank.LlmConfig { ApiKey = llmKey ?? "" };
                    var endpoint = parseResult.GetValueForOption(CliOptions.LlmEndpoint);
                    if (!string.IsNullOrWhiteSpace(endpoint))
                        config.ApiEndpoint = endpoint;
                    var model = parseResult.GetValueForOption(CliOptions.LlmModel);
                    if (!string.IsNullOrWhiteSpace(model))
                        config.Model = model;
                    services.AddSingleton<IWordRankGenerator>(new Core.WordRank.LlmWordRankGenerator(config));
                }
                else
                {
                    services.AddSingleton<IWordRankGenerator>(
                        new Core.WordRank.DefaultWordRankGenerator
                        {
                            DefaultRank = fixedRank!.Value,
                            ForceOverride = true
                        });
                }
            });
        var importers = serviceProvider.GetServices<IFormatImporter>().ToList();
        var exporters = serviceProvider.GetServices<IFormatExporter>().ToList();

        // 3. 校验（用法/输入错误）
        var validationError = CliValidator.Validate(
            options.InputFormatId, options.OutputFormatId, options.OutputPath,
            options.InputFiles, importers, exporters);
        if (validationError is not null)
            return ReportError(validationError, json);

        // 4. 组装请求（filter/spec 语法错误 → 用法错误）
        var requestResult = ConversionRequestFactory.Create(options, importers, exporters);
        if (requestResult.IsFailure)
        {
            return ReportError(new CliError(
                options.FilterSpec is not null ? CliError.InvalidFilter : CliError.InvalidSpec,
                requestResult.Error), json);
        }

        // 5. 执行转换
        var pipeline = serviceProvider.GetRequiredService<IConversionPipeline>();
        IProgress<ImeWlConverter.Abstractions.Models.ProgressInfo>? progress = null;
        if (!json || verbose)
            progress = new HumanOutputWriter.ConsoleProgress(explicitVerbose: json && verbose);

        ImeWlConverter.Abstractions.Results.Result<ImeWlConverter.Abstractions.Contracts.ConversionResult> result;
        try
        {
            result = await pipeline.ExecuteAsync(requestResult.Value, progress);
        }
        catch (OperationCanceledException)
        {
            return ReportError(new CliError(CliError.ConversionFailed, "转换已取消"), json);
        }
        catch (Exception ex)
        {
            // 默认只输出错误消息；IMEWL_DEBUG=1 时输出完整堆栈便于诊断
            var message = Environment.GetEnvironmentVariable("IMEWL_DEBUG") == "1"
                ? ex.ToString()
                : ex.Message;
            if (json)
                JsonOutputWriter.WriteInternalError(message);
            else
                HumanOutputWriter.WriteError(message);
            return ExitCodes.InternalError;
        }

        if (result.IsFailure)
        {
            return ReportError(new CliError(CliError.ConversionFailed, result.Error), json);
        }

        // 6. 结果与退出码
        var value = result.Value;
        if (value.Errors.Count > 0)
        {
            // 部分失败：有成功输出但也有文件失败
            if (json)
                JsonOutputWriter.WriteSuccess(value, options.OutputPath);
            else
                HumanOutputWriter.WriteError(value.ErrorMessages!.TrimEnd());
            return ExitCodes.PartialSuccess;
        }

        if (json)
            JsonOutputWriter.WriteSuccess(value, options.OutputPath);
        else
            HumanOutputWriter.WriteSuccess(value);
        return ExitCodes.Success;
    }

    private static int ReportError(CliError error, bool json)
    {
        if (json)
            JsonOutputWriter.WriteError(error);
        else
            HumanOutputWriter.WriteError(error.Message);
        return error.ExitCode;
    }
}
