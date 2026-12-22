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
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Windows.Forms;
using ImeWlConverter.Abstractions.Enums;
using ImeWlConverter.Core.Helpers;

namespace Studyzy.IMEWLConverter;

/// <summary>
/// Local ParsePattern DTO for self-defining format configuration.
/// </summary>
public class ParsePattern
{
    public bool ContainRank { get; set; }
    public bool ContainCode { get; set; }
    public string CodeSplitString { get; set; } = ",";
    public BuildType CodeSplitType { get; set; } = BuildType.None;
    public List<int> Sort { get; set; } = new() { 1, 2, 3 };
    public string SplitString { get; set; } = " ";
    public string LineSplitString { get; set; } = "\r\n";
    public CodeType CodeType { get; set; } = CodeType.Pinyin;
    public System.Text.Encoding? TextEncoding { get; set; }
    public string? MappingTablePath { get; set; }
    public bool IsPinyinFormat { get; set; }
    public string? MutiWordCodeFormat { get; set; }
}

public partial class SelfDefiningConfigForm : Form
{
    private readonly List<string> fromWords = new();

    public SelfDefiningConfigForm()
    {
        InitializeComponent();
        InitParsePattern();
    }

    /// <summary>
    ///     用户自定义的匹配模式
    /// </summary>
    [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
    public ParsePattern SelectedParsePattern { get; set; } = new();

    private void InitParsePattern()
    {
        SelectedParsePattern = new ParsePattern();
        SelectedParsePattern.ContainRank = true;
        SelectedParsePattern.ContainCode = true;
        SelectedParsePattern.CodeSplitString = ",";
        SelectedParsePattern.CodeSplitType = BuildType.None;
        SelectedParsePattern.Sort = new List<int> { 1, 2, 3 };
        SelectedParsePattern.SplitString = " ";

        ShowSample();
    }

    private bool ReBuildUserPattern()
    {
        SelectedParsePattern.ContainCode = cbxIncludePinyin.Checked;
        SelectedParsePattern.ContainRank = cbxIncludeCipin.Checked;
        SelectedParsePattern.Sort = GetSort();

        SelectedParsePattern.CodeSplitString = GetSplitString(cbbxPinyinSplitString.Text);
        SelectedParsePattern.CodeSplitType = GetBuildType();

        SelectedParsePattern.LineSplitString = GetLineSplitString();
        SelectedParsePattern.SplitString = GetSplitString(cbbxSplitString.Text);

        SelectedParsePattern.CodeType =
            cbxCodeType.Text == "拼音编码" ? CodeType.Pinyin : CodeType.UserDefine;
        if (cbxCodeType.Text != "拼音编码")
        {
            if (string.IsNullOrEmpty(txbFilePath.Text) || !File.Exists(txbFilePath.Text))
            {
                MessageBox.Show(
                    "未指定字符编码映射文件，无法对词库进行自定义编码的生成",
                    "自定义编码",
                    MessageBoxButtons.OK,
                    MessageBoxIcon.Warning
                );
                return false;
            }

            SelectedParsePattern.TextEncoding = cbxTextEncoding.SelectedEncoding;
            SelectedParsePattern.MappingTablePath = txbFilePath.Text;
        }

        SelectedParsePattern.IsPinyinFormat = cbxCodeFormat.Text == "拼音规则";
        SelectedParsePattern.MutiWordCodeFormat = rtbCodeFormat.Text;
        return true;
    }

    private string GetLineSplitString()
    {
        switch (cbxLineSplitString.Text)
        {
            case "\\r\\n":
                return "\r\n";
            case "\\r":
                return "\r";
            case "\\n":
                return "\n";
            default:
                return cbxLineSplitString.Text;
        }
    }

    private void btnOK_Click(object sender, EventArgs e)
    {
        if (ReBuildUserPattern()) DialogResult = DialogResult.OK;
    }

    private void btnCancel_Click(object sender, EventArgs e)
    {
        DialogResult = DialogResult.Cancel;
    }

    private void SelfDefiningConverterForm_FormClosing(object sender, FormClosingEventArgs e)
    {
        if (DialogResult != DialogResult.OK) DialogResult = DialogResult.Cancel;
    }

    private void btnFileSelect_Click(object sender, EventArgs e)
    {
        if (openFileDialog1.ShowDialog() == DialogResult.OK)
        {
            txbFilePath.Text = openFileDialog1.FileName;
            SelectedParsePattern.MappingTablePath = openFileDialog1.FileName;
            ShowSample();
        }
    }

    private void cbxIncludePinyin_CheckedChanged(object sender, EventArgs e)
    {
        SelectedParsePattern.ContainCode = cbxIncludePinyin.Checked;
        numOrderPinyin.Visible = cbxIncludePinyin.Checked;
        ShowSample();
    }

    private void ShowSample()
    {
        // Basic format preview
        if (ReBuildUserPattern())
        {
            var sample = "示例: ";
            if (SelectedParsePattern.ContainCode)
                sample += "编码" + SelectedParsePattern.SplitString;
            sample += "汉字";
            if (SelectedParsePattern.ContainRank)
                sample += SelectedParsePattern.SplitString + "词频";
            rtbTo.Text = sample;
        }
    }

    private void cbxIncludeCipin_CheckedChanged(object sender, EventArgs e)
    {
        SelectedParsePattern.ContainRank = cbxIncludeCipin.Checked;
        numOrderCipin.Visible = cbxIncludeCipin.Checked;
        ShowSample();
    }

    private string GetSplitString(string selectText)
    {
        var str = "";
        if (selectText == "空格")
            str = " ";
        else if (selectText.ToLower() == "tab")
            str = "\t";
        else if (selectText == "无")
            str = "";
        else
            str = selectText;
        return str;
    }

    private BuildType GetBuildType()
    {
        if (cbxPinyinSplitBefore.Checked && cbxPinyinSplitBehind.Checked) return BuildType.FullContain;
        if (cbxPinyinSplitBefore.Checked) return BuildType.LeftContain;
        if (cbxPinyinSplitBehind.Checked) return BuildType.RightContain;
        return BuildType.None;
    }

    private void cbbxPinyinSplitString_SelectedIndexChanged(object sender, EventArgs e)
    {
        SelectedParsePattern.CodeSplitString = GetSplitString(cbbxPinyinSplitString.Text);
        ShowSample();
    }

    private void cbbxSplitString_SelectedIndexChanged(object sender, EventArgs e)
    {
        SelectedParsePattern.SplitString = GetSplitString(cbbxSplitString.Text);
        ShowSample();
    }

    private void cbxPinyinSplit_CheckedChanged(object sender, EventArgs e)
    {
        SelectedParsePattern.CodeSplitType = GetBuildType();
        ShowSample();
    }

    private List<int> GetSort()
    {
        var sort = new List<int>();
        var a = (int)numOrderPinyin.Value * 10;
        var b = (int)numOrderHanzi.Value * 10 + 1;
        var c = (int)numOrderCipin.Value * 10 + 2;
        sort.Add(a);
        sort.Add(b);
        sort.Add(c);
        return sort;
    }

    private void numOrderPinyin_ValueChanged(object sender, EventArgs e)
    {
        SelectedParsePattern.Sort = GetSort();
        ShowSample();
    }

    private void cbxCodeFormat_SelectedIndexChanged(object sender, EventArgs e)
    {
        if (cbxCodeFormat.Text == "五笔规则")
            rtbCodeFormat.Text =
                @"code_e2=p11+p12+p21+p22
code_e3=p11+p21+p31+p32
code_a4=p11+p21+p31+n11";
        if (cbxCodeFormat.Text == "拼音规则")
        {
            SelectedParsePattern.IsPinyinFormat = true;
            rtbCodeFormat.Visible = false;
        }
        else
        {
            SelectedParsePattern.IsPinyinFormat = false;
            rtbCodeFormat.Visible = true;
        }

        SelectedParsePattern.MutiWordCodeFormat = rtbCodeFormat.Text;
        ShowSample();
    }

    private void rtbCodeFormat_TextChanged(object sender, EventArgs e)
    {
        try
        {
            SelectedParsePattern.MutiWordCodeFormat = rtbCodeFormat.Text;
            ShowSample();
        }
        catch
        {
            Debug.WriteLine("输入格式不正确");
        }
    }

    private void btnTest_Click(object sender, EventArgs e)
    {
        ShowSample();
    }

    private void cbxCodeType_SelectedIndexChanged(object sender, EventArgs e)
    {
        if (cbxCodeType.Text == "拼音编码")
        {
            lbFileSelect.Visible = false;
            txbFilePath.Visible = false;
            btnFileSelect.Visible = false;
            cbxTextEncoding.Visible = false;
            SelectedParsePattern.CodeType = CodeType.Pinyin;
        }
        else
        {
            lbFileSelect.Visible = true;
            txbFilePath.Visible = true;
            btnFileSelect.Visible = true;
            cbxTextEncoding.Visible = true;
            SelectedParsePattern.CodeType = CodeType.UserDefine;
        }
    }
}
