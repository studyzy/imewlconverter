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
using System.Windows.Forms;
using ImeWlConverter.Abstractions.Contracts;
using ImeWlConverter.Core.WordRank;

namespace Studyzy.IMEWLConverter;

public partial class WordRankGenerateForm : Form
{
    private static IWordRankGenerator wordRankGenerator = new DefaultWordRankGenerator();

    public WordRankGenerateForm()
    {
        InitializeComponent();
    }

    public IWordRankGenerator SelectedWordRankGenerator => wordRankGenerator;

    private void btnOK_Click(object sender, EventArgs e)
    {
        if (rbtnDefault.Checked)
        {
            wordRankGenerator = new DefaultWordRankGenerator { DefaultRank = (int)numRank.Value };
        }
        else if (rbtnLlm.Checked)
        {
            wordRankGenerator = new LlmWordRankGenerator(new LlmConfig
            {
                ApiEndpoint = txtLlmEndpoint.Text,
                ApiKey = txtLlmKey.Text,
                Model = txtLlmModel.Text
            });
        }

        DialogResult = DialogResult.OK;
    }

    private void WordRankGenerateForm_Load(object sender, EventArgs e)
    {
        if (wordRankGenerator is DefaultWordRankGenerator defaultGen)
        {
            rbtnDefault.Checked = true;
        }

        UpdateLlmControls();
    }

    private void rbtnLlm_CheckedChanged(object sender, EventArgs e)
    {
        UpdateLlmControls();
    }

    private void UpdateLlmControls()
    {
        var enabled = rbtnLlm.Checked;
        txtLlmEndpoint.Enabled = enabled;
        txtLlmKey.Enabled = enabled;
        txtLlmModel.Enabled = enabled;
    }
}
