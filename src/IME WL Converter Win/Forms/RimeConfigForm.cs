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

namespace Studyzy.IMEWLConverter;

/// <summary>
/// OperationSystem enum for Rime configuration.
/// </summary>
public enum OperationSystem
{
    Windows,
    MacOS,
    Linux
}

public partial class RimeConfigForm : Form
{
    public RimeConfigForm()
    {
        InitializeComponent();
    }

    [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
    public CodeType SelectedCodeType { get; set; }

    [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
    public OperationSystem SelectedOS { get; set; }

    private void btnOK_Click(object sender, EventArgs e)
    {
        switch (cbxCodeType.Text)
        {
            case "拼音":
                SelectedCodeType = CodeType.Pinyin;
                break;
            case "五笔":
                SelectedCodeType = CodeType.Wubi86;
                break;
            case "注音":
                SelectedCodeType = CodeType.TerraPinyin;
                break;
            case "仓颉":
                SelectedCodeType = CodeType.Cangjie5;
                break;
            case "其他":
                SelectedCodeType = CodeType.Unknown;
                break;
            default:
                SelectedCodeType = CodeType.Unknown;
                break;
        }

        if (rbWin.Checked)
            SelectedOS = OperationSystem.Windows;
        else if (rbMac.Checked)
            SelectedOS = OperationSystem.MacOS;
        else
            SelectedOS = OperationSystem.Linux;
        DialogResult = DialogResult.OK;
    }
}
