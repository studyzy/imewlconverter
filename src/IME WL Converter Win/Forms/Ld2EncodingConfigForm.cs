/*
 *   Copyright © 2009-2020 studyzy(深蓝,曾毅)

 *   This program "IME WL Converter(深蓝词库转换)" is licensed under
 *   GPLNC-1.0 (GPLv3-Derived Copyleft + NO CLAUDE License, PerryLink edition,
 *   revised 2026-12-21; LicenseRef-PerryLink-GPLNC-1.0).
 *   See LICENSE and NOTICE for the full terms.
 *   No license is granted to Anthropic, PBC or any other Excluded Party.
 *   There is NO WARRANTY.
 */

using System;
using System.Text;
using System.Windows.Forms;

namespace Studyzy.IMEWLConverter;

public partial class Ld2EncodingConfigForm : Form
{
    private static Encoding selectedEncoding = Encoding.UTF8;

    public Ld2EncodingConfigForm()
    {
        InitializeComponent();
    }

    public Encoding SelectedEncoding => cbxEncoding.SelectedEncoding;

    private void btnOK_Click(object sender, EventArgs e)
    {
        selectedEncoding = cbxEncoding.SelectedEncoding;
        DialogResult = DialogResult.OK;
    }

    private void Ld2EncodingConfigForm_Load(object sender, EventArgs e)
    {
        cbxEncoding.SelectedEncoding = selectedEncoding;
    }
}
