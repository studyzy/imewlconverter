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
using System.IO;
using System.Reflection;
using System.Windows.Forms;

namespace Studyzy.IMEWLConverter;

internal partial class AboutBox : Form
{
    public AboutBox()
    {
        InitializeComponent();
        Text = "关于 深蓝词库转换";
        labelProductName.Text = AssemblyProduct;

        var version = AssemblyVersion;
        if (version.Contains("+"))
            version = version.Split('+')[0];
        if (version.Contains("-"))
            version = version.Split('-')[0];
        labelVersion.Text = string.Format("版本 {0}", version);

        labelCopyright.Text = AssemblyCopyright;
        labelCompanyName.Text = AssemblyCompany;
        textBoxDescription.Text = AssemblyDescription;
    }

    private void okButton_Click(object sender, EventArgs e)
    {
        Close();
    }

    #region 程序集属性访问器

    public string AssemblyVersion
    {
        get
        {
            var assembly = Assembly.GetExecutingAssembly();

            // Prefer AssemblyInformationalVersionAttribute (includes full version info)
            var infoVersion = assembly
                .GetCustomAttribute<AssemblyInformationalVersionAttribute>()?
                .InformationalVersion;

            if (!string.IsNullOrWhiteSpace(infoVersion))
                return infoVersion;

            // Then try AssemblyFileVersionAttribute
            var fileVersion = assembly
                .GetCustomAttribute<AssemblyFileVersionAttribute>()?
                .Version;

            if (!string.IsNullOrWhiteSpace(fileVersion))
                return fileVersion;

            // Finally use Assembly.GetName().Version
            var assemblyVersion = assembly.GetName().Version;
            if (assemblyVersion != null && assemblyVersion.ToString() != "0.0.0.0")
                return assemblyVersion.ToString();

            return "1.0.0.0";
        }
    }

    public string AssemblyDescription
    {
        get
        {
            var attributes = Assembly
                .GetExecutingAssembly()
                .GetCustomAttributes(typeof(AssemblyDescriptionAttribute), false);
            if (attributes.Length == 0) return "";
            return ((AssemblyDescriptionAttribute)attributes[0]).Description;
        }
    }

    public string AssemblyProduct
    {
        get
        {
            var attributes = Assembly
                .GetExecutingAssembly()
                .GetCustomAttributes(typeof(AssemblyProductAttribute), false);
            if (attributes.Length == 0) return "";
            return ((AssemblyProductAttribute)attributes[0]).Product;
        }
    }

    public string AssemblyCopyright
    {
        get
        {
            var attributes = Assembly
                .GetExecutingAssembly()
                .GetCustomAttributes(typeof(AssemblyCopyrightAttribute), false);
            if (attributes.Length == 0) return "";
            return ((AssemblyCopyrightAttribute)attributes[0]).Copyright;
        }
    }

    public string AssemblyCompany
    {
        get
        {
            var attributes = Assembly
                .GetExecutingAssembly()
                .GetCustomAttributes(typeof(AssemblyCompanyAttribute), false);
            if (attributes.Length == 0) return "";
            return ((AssemblyCompanyAttribute)attributes[0]).Company;
        }
    }

    #endregion
}
