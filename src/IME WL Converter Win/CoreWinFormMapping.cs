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

using System.Collections.Generic;
using System.Windows.Forms;

namespace Studyzy.IMEWLConverter;

/// <summary>
/// Maps format IDs to their configuration forms.
/// Some formats (e.g., Rime, SelfDefining) need user configuration before import/export.
/// </summary>
internal class CoreWinFormMapping
{
    // Format IDs that require configuration dialogs
    private static readonly Dictionary<string, System.Func<Form>> FormatFormFactory = new()
    {
        { "rime", () => new RimeConfigForm() },
        { "ld2", () => new Ld2EncodingConfigForm() },
        { "xiaoxiao", () => new XiaoxiaoConfigForm() },
        { "self", () => new SelfDefiningConfigForm() },
        { "phrase", () => new PhraseFormatConfigForm() },
        { "xiaoxiao_erbi", () => new ErbiTypeForm() },
        { "win10mspy", () => new PinyinConfigForm() },
        { "gboard", () => new PinyinConfigForm() },
    };

    public Form? GetConfigForm(string formatId)
    {
        if (FormatFormFactory.TryGetValue(formatId, out var factory))
            return factory();
        return null;
    }
}
