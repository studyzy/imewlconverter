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

public partial class XiaoxiaoConfigForm : Form
{
    public XiaoxiaoConfigForm()
    {
        InitializeComponent();
    }

    [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
    public CodeType SelectedCodeType { get; set; }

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
            case "二笔":
                SelectedCodeType = CodeType.QingsongErbi;
                break;
            case "英语":
                SelectedCodeType = CodeType.English;
                break;
            case "永码":
                SelectedCodeType = CodeType.Yong;
                break;
            case "郑码":
                SelectedCodeType = CodeType.Zhengma;
                break;
            case "内码":
                SelectedCodeType = CodeType.InnerCode;
                break;
            case "其他":
                SelectedCodeType = CodeType.Unknown;
                break;
            default:
                SelectedCodeType = CodeType.Unknown;
                break;
        }

        DialogResult = DialogResult.OK;
    }
}
