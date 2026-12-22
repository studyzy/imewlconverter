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
using System.Windows.Forms;

namespace Studyzy.IMEWLConverter;

public partial class DonateForm : Form
{
    public DonateForm()
    {
        InitializeComponent();
    }

    private void DonateForm_Load(object sender, EventArgs e)
    {
        richTextBox1.Text =
            @"很高兴深蓝词库转换这个小工具能够帮助你，同时也感谢您的支持。
您可以通过小额捐赠的方式支持这款小工具的开发工作。
通过支付宝捐赠
支付宝收款账户：曾毅 studyzy@163.com
也可通过扫码捐赠:";
    }

    private void btnOK_Click(object sender, EventArgs e)
    {
        Close();
    }
}
