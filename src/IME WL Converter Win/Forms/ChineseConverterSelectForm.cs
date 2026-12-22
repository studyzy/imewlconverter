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
using System.ComponentModel;
using System.Windows.Forms;
using ImeWlConverter.Abstractions.Enums;
using ImeWlConverter.Abstractions.Options;

namespace Studyzy.IMEWLConverter;

public partial class ChineseConverterSelectForm : Form
{
    private static int selectedTranslateIndex;

    public ChineseConverterSelectForm()
    {
        InitializeComponent();
        SelectedConversionMode = ChineseConversionMode.None;

        if (selectedTranslateIndex == 1)
        {
            rbtnNotTrans.Checked = false;
            rbtnTransToChs.Checked = true;
            rbtnTransToCht.Checked = false;
        }
        else if (selectedTranslateIndex == 2)
        {
            rbtnNotTrans.Checked = false;
            rbtnTransToChs.Checked = false;
            rbtnTransToCht.Checked = true;
        }
    }

    [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
    public ChineseConversionMode SelectedConversionMode { get; set; }

    private void btnOK_Click(object sender, EventArgs e)
    {
        if (rbtnNotTrans.Checked)
        {
            selectedTranslateIndex = 0;
            SelectedConversionMode = ChineseConversionMode.None;
        }
        else if (rbtnTransToChs.Checked)
        {
            selectedTranslateIndex = 1;
            SelectedConversionMode = ChineseConversionMode.TraditionalToSimplified;
        }
        else if (rbtnTransToCht.Checked)
        {
            selectedTranslateIndex = 2;
            SelectedConversionMode = ChineseConversionMode.SimplifiedToTraditional;
        }

        DialogResult = DialogResult.OK;
    }
}
