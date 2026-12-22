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
using System.ComponentModel;
using System.Text;
using System.Windows.Forms;

namespace Studyzy.IMEWLConverter;

public class EncodingComboBox : ComboBox
{
    private readonly bool isInit;

    public EncodingComboBox()
    {
        if (!isInit)
        {
            Encoding.RegisterProvider(
                CodePagesEncodingProvider.Instance
            );

            Items.Clear();
            Items.AddRange(
                new object[]
                {
                    "Unicode",
                    "UTF-8",
                    "GB18030",
                    "GBK",
                    "Big5",
                    "UnicodeFFFE",
                    "ASCII"
                }
            );
            Text = "UTF-8";
            isInit = true;
        }
    }

    [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
    public Encoding SelectedEncoding
    {
        get
        {
            if (string.IsNullOrEmpty(Text)) return Encoding.Default;
            try
            {
                return Encoding.GetEncoding(Text);
            }
            catch (Exception ex)
            {
                MessageBox.Show(ex.Message, "出错", MessageBoxButtons.OK, MessageBoxIcon.Error);
                return Encoding.Default;
            }
        }
        set
        {
            if (value.HeaderName == Encoding.UTF8.HeaderName)
                Text = "UTF-8";
            else if (value == Encoding.BigEndianUnicode)
                Text = "UnicodeFFFE";
            else if (value == Encoding.Unicode)
                Text = "Unicode";
            else if (value == Encoding.ASCII)
                Text = "ASCII";
            else if (value == Encoding.GetEncoding("GB18030"))
                Text = "GB18030";
            else if (value == Encoding.GetEncoding("GBK"))
                Text = "GBK";
            else if (value == Encoding.GetEncoding("Big5"))
                Text = "Big5";
            else
                Text = value.HeaderName.ToUpper();
        }
    }
}
