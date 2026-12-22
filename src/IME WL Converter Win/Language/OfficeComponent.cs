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
using System.Reflection;
using ImeWlConverter.Abstractions.Contracts;
using Microsoft.Office.Interop.Word;

namespace Studyzy.IMEWLConverter.Language;

internal class OfficeComponent : IChineseConverter, IDisposable
{
    #region IDisposable Members

    public void Dispose()
    {
        GC.Collect();
    }

    #endregion

    #region IChineseConverter Members

    public string ToSimplified(string traditional)
    {
        var doc = new Document();
        doc.Content.Text = traditional;
        doc.Content.TCSCConverter(
            WdTCSCConverterDirection.wdTCSCConverterDirectionTCSC,
            true,
            true
        );
        var des = doc.Content.Text;
        object saveChanges = false;
        object originalFormat = Missing.Value;
        object routeDocument = Missing.Value;
        doc.Close(ref saveChanges, ref originalFormat, ref routeDocument);
        GC.Collect();
        return des;
    }

    public string ToTraditional(string simplified)
    {
        var doc = new Document();
        doc.Content.Text = simplified;
        doc.Content.TCSCConverter(
            WdTCSCConverterDirection.wdTCSCConverterDirectionSCTC,
            true,
            true
        );
        var des = doc.Content.Text;
        object saveChanges = false;
        object originalFormat = Missing.Value;
        object routeDocument = Missing.Value;
        doc.Close(ref saveChanges, ref originalFormat, ref routeDocument);
        GC.Collect();
        return des;
    }

    #endregion
}
