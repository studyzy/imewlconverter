//! 全部文本格式的导入/导出实现与 `self` 自定义格式。
//!
//! 格式集合以 `registry::FORMATS` 中 `is_binary=false` 且 `is_directory=false` 的条目为准，
//! 另含 `self`（其导入方向元数据标记为 binary，实为 `-F` 自定义规范的文本格式）。
//! 每个格式显式声明默认输出编码、BOM、换行与首/尾部内容；文本内容与
//! `tests/golden/exports/` 及 `tests/integration/test-cases/2-exports/expected/` 逐字节对齐。
//!
//! 编码检测与编解码统一走 [`crate::text_encoding`]；导出编码可由 `ExportOptions::encoding_name`
//! 覆盖，导入编码可由 `ImportOptions::encoding_name` 指定，未指定时自动检测。

use std::collections::HashMap;

use imewl_core::error::{CliError, CoreError, ErrorCode, Result};
use imewl_core::model::{CodeType, WordCode, WordEntry};
use imewl_core::options::{ExportOptions, ImportOptions};

use crate::text_encoding::{self, TextEncoding};
use crate::traits::{ExportOutcome, FormatExporter, FormatImporter, ImportOutcome};

// ---------------------------------------------------------------------------
// `self` 自定义格式规范
// ---------------------------------------------------------------------------

/// `-F "213',nyyy"` 规范：3 位字段顺序 + 拼音分隔符 + 字段分隔符 + 位置指示 + 显示开关。
///
/// 字段顺序：'1' 拼音编码、'2' 词条、'3' 词频；`spec[6]/[7]/[8]` 为 'y' 时分别显示。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelfDefiningSpec {
    pub raw: String,
    pub order_spec: String,
    pub pinyin_separator: char,
    pub field_separator: char,
    /// 分隔符位置指示（l/r/b/n），由导入/导出实现各自解释。
    pub position: char,
    pub show_pinyin: bool,
    pub show_word: bool,
    pub show_rank: bool,
}

impl Default for SelfDefiningSpec {
    fn default() -> Self {
        Self::parse("213',nyyy").expect("默认自定义格式规范必须合法")
    }
}

impl SelfDefiningSpec {
    /// 解析并校验 `-F` 规范；长度不足 7 或字段顺序非法时返回 invalid-spec 错误。
    pub fn parse(spec: &str) -> Result<Self> {
        let chars: Vec<char> = spec.chars().collect();
        let invalid = || {
            CoreError::Cli(CliError::new(
                ErrorCode::InvalidSpec,
                format!("无效的自定义格式: \"{spec}\"（至少需要 7 个字符，如 \"213 ,nyyy\"）"),
            ))
        };
        if chars.len() < 7 {
            return Err(invalid());
        }
        let order_spec: String = chars[..3].iter().collect();
        if !is_field_order(&order_spec) {
            return Err(invalid());
        }
        Ok(Self {
            raw: spec.to_string(),
            order_spec,
            pinyin_separator: chars[3],
            field_separator: chars[4],
            position: chars[5],
            show_pinyin: chars[6] == 'y',
            show_word: chars.get(7) == Some(&'y'),
            show_rank: chars.get(8) == Some(&'y'),
        })
    }

    /// 由已拆分的部件构造（供应用层从其 DTO 转换）。
    #[allow(clippy::too_many_arguments)]
    pub fn from_parts(
        order_spec: &str,
        pinyin_separator: char,
        field_separator: char,
        position: char,
        show_pinyin: bool,
        show_word: bool,
        show_rank: bool,
    ) -> Result<Self> {
        let mut raw = String::with_capacity(9);
        raw.push_str(order_spec);
        raw.push(pinyin_separator);
        raw.push(field_separator);
        raw.push(position);
        raw.push(if show_pinyin { 'y' } else { 'n' });
        raw.push(if show_word { 'y' } else { 'n' });
        raw.push(if show_rank { 'y' } else { 'n' });
        Self::parse(&raw)
    }

    /// 数据中实际出现的字段顺序（按显示开关过滤）。
    pub fn visible_fields(&self) -> Vec<char> {
        self.order_spec
            .chars()
            .filter(|c| match c {
                '1' => self.show_pinyin,
                '2' => self.show_word,
                '3' => self.show_rank,
                _ => false,
            })
            .collect()
    }
}

fn is_field_order(order: &str) -> bool {
    let mut seen = [false; 3];
    for c in order.chars() {
        let index = match c {
            '1' => 0,
            '2' => 1,
            '3' => 2,
            _ => return false,
        };
        if seen[index] {
            return false;
        }
        seen[index] = true;
    }
    seen == [true; 3]
}

// ---------------------------------------------------------------------------
// 格式描述表
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum Field {
    /// 编码（参数为音节间分隔符）；编码为空时整行跳过。
    Code(&'static str),
    /// 编码（青简规范：lue/nue → lve/nve）。
    CodeCanonical(&'static str),
    Word,
    Rank,
    RankFixed(i32),
    RankOffset(i32),
    Lit(&'static str),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SortRule {
    None,
    RankDesc,
}

#[derive(Clone, Copy)]
enum NumberedKind {
    /// `{code},{position}={word}`（dy）
    SougouPhrase,
    /// `{code}={position},{word}`（qqdy）
    QqPhrase,
}

#[derive(Clone, Copy)]
enum Style {
    Fields {
        fields: &'static [Field],
        sort: SortRule,
        skip_single_char: bool,
    },
    /// dy / qqdy：按编码回填候选排位。
    NumberedPhrase(NumberedKind),
    /// 按编码分组，一行一个编码：`code word1 word2`。
    GroupByCode {
        first_segment: bool,
    },
    /// pyjj：汉字与拼音交错。
    Interleaved,
    SelfDefining,
    Qqsj,
    Cjpt,
    Sspy,
    LibimeText,
    Plist,
    MsPinyin,
    Ifly,
    Bdpy,
    WordOnly,
    ImportOnly,
}

#[derive(Clone, Copy)]
struct TextFormat {
    id: &'static str,
    encoding: TextEncoding,
    crlf: bool,
    header: Option<&'static str>,
    footer: Option<&'static str>,
    /// 行间连接串；plist 为 ""。
    separator: &'static str,
    trailing_separator: bool,
    style: Style,
    code_type: CodeType,
    import_rank: i32,
    comment_prefix: Option<char>,
    importable: bool,
    exportable: bool,
}

impl TextFormat {
    const fn new(id: &'static str, encoding: TextEncoding, style: Style) -> Self {
        Self {
            id,
            encoding,
            crlf: false,
            header: None,
            footer: None,
            separator: "\n",
            trailing_separator: true,
            style,
            code_type: CodeType::Pinyin,
            import_rank: 0,
            comment_prefix: None,
            importable: true,
            exportable: true,
        }
    }

    const fn crlf(mut self) -> Self {
        self.crlf = true;
        self
    }

    const fn header(mut self, header: &'static str) -> Self {
        self.header = Some(header);
        self
    }

    const fn footer(mut self, footer: &'static str) -> Self {
        self.footer = Some(footer);
        self
    }

    const fn joined(mut self, separator: &'static str, trailing: bool) -> Self {
        self.separator = separator;
        self.trailing_separator = trailing;
        self
    }

    const fn code_type(mut self, code_type: CodeType) -> Self {
        self.code_type = code_type;
        self
    }

    const fn import_rank(mut self, rank: i32) -> Self {
        self.import_rank = rank;
        self
    }

    const fn comment(mut self, prefix: char) -> Self {
        self.comment_prefix = Some(prefix);
        self
    }

    const fn import_only(mut self) -> Self {
        self.exportable = false;
        self
    }

    const fn export_only(mut self) -> Self {
        self.importable = false;
        self
    }
}

const fn fields(list: &'static [Field], sort: SortRule, skip_single_char: bool) -> Style {
    Style::Fields {
        fields: list,
        sort,
        skip_single_char,
    }
}

const fn simple(list: &'static [Field]) -> Style {
    fields(list, SortRule::None, false)
}

const SGPY: &[Field] = &[
    Field::Lit("'"),
    Field::Code("'"),
    Field::Lit(" "),
    Field::Word,
];
const QQPY: &[Field] = &[
    Field::Code("'"),
    Field::Lit(" "),
    Field::Word,
    Field::Lit(" "),
    Field::Rank,
];
const QQP_YE: &[Field] = &[Field::Word, Field::Lit(","), Field::Rank];
const GGPY: &[Field] = &[
    Field::Word,
    Field::Lit("\t"),
    Field::Rank,
    Field::Lit("\t"),
    Field::Code(" "),
];
const GBOARD: &[Field] = &[
    Field::Code(""),
    Field::Lit("\t"),
    Field::Word,
    Field::Lit("\tzh-CN"),
];
const BING: &[Field] = &[Field::Word, Field::Lit(" "), Field::Code(" ")];
const FIT: &[Field] = &[Field::Code("'"), Field::Lit(","), Field::Word];
const RIME: &[Field] = &[
    Field::Word,
    Field::Lit("\t"),
    Field::Code(" "),
    Field::Lit("\t"),
    Field::Rank,
];
const QINGJIAN: &[Field] = &[
    Field::Word,
    Field::Lit("\t"),
    Field::CodeCanonical(" "),
    Field::Lit("\t"),
    Field::Rank,
];
const ZGPY: &[Field] = &[
    Field::Word,
    Field::Lit("\t"),
    Field::Code("'"),
    Field::Lit("\t"),
    Field::RankFixed(100000),
];
const LIBPY: &[Field] = &[Field::Word, Field::Lit(" "), Field::Code("'")];
const PYIM: &[Field] = &[Field::Code("-"), Field::Lit(" "), Field::Word];
const SXPY: &[Field] = &[
    Field::Word,
    Field::Lit("\t"),
    Field::Code("'"),
    Field::Lit("\t"),
    Field::Rank,
];
const XLPY: &[Field] = &[Field::Code("'"), Field::Lit(" "), Field::Word];
const CYSL: &[Field] = &[
    Field::Code(""),
    Field::Lit(" = "),
    Field::Rank,
    Field::Lit(","),
    Field::Word,
];
const YAHOO: &[Field] = &[
    Field::Word,
    Field::Lit("\t"),
    Field::Code(","),
    Field::Lit("\t-1.0\t0.0"),
];
const WUBI: &[Field] = &[Field::Code(""), Field::Lit(" "), Field::Word];
const BDSJ: &[Field] = &[
    Field::Word,
    Field::Lit("("),
    Field::Code("|"),
    Field::Lit(") 20000"),
];
const BDSJE: &[Field] = &[Field::Word, Field::Lit("\t"), Field::RankOffset(54999)];

const ZGPY_HEADER: &str = "名称=用户词库\n作者=深蓝词库转换\n编辑=1\n\n";
const GBOARD_HEADER: &str = "# Gboard Dictionary version:1\n";
const PYIM_HEADER: &str = ";; -*- coding: utf-8 -*--\n";
const WANXIANG_HEADER: &str = "# Rime dictionary\n# encoding: utf-8\n\n---\nname: wanxiang\nversion: \"LTS\"\nsort: by_weight\n...\n";
const PLIST_HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\"><plist version=\"1.0\"><array>";
const PLIST_FOOTER: &str = "</array></plist>";
const YAHOO_HEADER: &str = "MJSR version 1.0.0\n";
const YAHOO_FOOTER: &str = "
# What follows is the Automatic Learning database, do not remove this
<database>
7c7b5c2bfd227076f056b3ea475ff6470400010120402020f69be92ab0f5
ef5e8a1af5e96b4da6aaf43f40b04ffaef24f67573c7e9f4f299ca612199
ea3a0861e36411133495c29dec03092f63a2187e69d7bd3483e16e9c8cc4
5edf67044dd4e8df319c63be0330279f1b80dfe0343226322267fced66d3
cd853e81bdbef322614d111cad3b4d31c2dde1f96cfe032695e0ccea6e7e
ffe4ac911eb4de113fa6dacb6dfba71dcdd2f38f748add967b501b5513d0
7f6c627f7ff32c3c456fbd2d76736a2cc78a908de8b7083040edfc868b94
29cde0bf15955987ff6039b80e2e2ab46e2ca7ae94cbc88878cecc5958ef
d09c06b1dd66267f2fda20240581ad6bd86784e5226c38a617180b2a2dd0
038738753123bb27d146acb2671cff1dc29503322a66d9cbf86ec7694d29
3f2ef3fafd11e2acae9fa29834501a62b2b930479051945d92dca1fd7660
87b74ed32162a17e10d1462ed7c017573523ced9267eaec0b445afe18e6a
3c6eb51778266113071cbb2a430d4f4c33e57e1d9bac5e39115eba114814
acad3b5e575c5f40d51459e5de51af6c6f394f05b93f90e2560ecfd56158
ce0a95c8c8ec0cdd2dcaacf2f9ba099e32c07f8fe9dba6678139fcca2a47
1108dabf0458f077137d2208b9b8e6e5dd666d69ba847633a66c84d2964c
565474c9eaf6d40df8b12533a63a60234622faffb22acf3d50a25aa42475
f4f95b00c7269ad49d28c8e17f4a3a5ab14a2bebd739fded047cd3643a05
f62a01bede74bc54ba30e5bef389c1b63f91a0825f07f0dc8676c798bbf8
768b89f32b8dae773c38879faba9f9670297353b1cdb4bd0b143d749cb96
972247dc25bc1f7dd54a2c8b130189848d9ced852022943a503b96431dde
3bfd8e52fd73167fa8ebebb8bf4d52c93d4edf44ec9e59268af375a8a576
60f07918967b2138f0f78a2f0f600cca123d978aad0cf0b02d414e1c46da
62048305d8c218fd3836f18adcf6ebd0bcf915318aad5d42c409cfd8ed6e
cf97b77c7db643f6ec988648ad7195c9b5eb2ac94faf2e47c2a1f7855667
7466baa76d578012a9dd365bbf0429fa8f0a978934bb5e9743fa751980c7
95d93942025092120a8d2a76ca5c7e1399e97d1a590f332c98d6bb512b81
93482cc4b6ad7c230a0c8dff4556574c0b80479753327df0e073bf311f2b
b954c341979636368f2a9a28dfafae6d98bd92c4ee8596c68321d696521b
5824d7548d40cc33d8ec87cde4f7a5d06fd51bfe724f5883cc60595bd82b
ba030eb80731637a17a9fc2829d8f45a485890af18f3318e7038c5ad6ad1
91f2955e07b9841ce98d318fc715aa8c80f643c299ae1932731a9d2ee725
bdb1b4c398bf723d03579b1d4fe78cd6d99e74ffed144269fda981124290
e4331f765565f6ab42a49686645bf879a1cce6b4c8c0ba5d2095d2ec3497
7736b89827b9d9d7669ddfa3def472782673fe132560ea1cfc4cb0df2a0c
0e16d63adbe2820a3580e30560b0448b1b1f0feae32ee2e27a102bcd71e1
a6d0efb1bbb4ceb030268cd73fb5f9a737f5d80c52b00c5bd89720202e1a
1c1a3a1464fbe2405a0e2ad5a1abcb7bf55c74e0d01f605af778755fd103
54dc05190f42e6c2d7b042b64a9e14af0603185a976d369f183c61fc2edb
b5d7fcbd0a1ab528979bb028e1b6a1add1ad460d4037a54ece00c4181221
c3ff42c148f846a37a36ee875fafc12458d95c52ac05bc8ed09992afac68
c24e7bae56be6c022c0dafc9e435a101bd200b3fb86f086c1288e879f0f1
e50aa292ea603c50a9f2443c20b94868c031d85ee48e9c49b5930dfcffea
cc9c77122a6469af05b62d6bdd8f7533ffda2a1847aec60d2cf563e44233
7b1a6305e44c0ff8e497e1b4b9e481ee9292c311f483c6100012360e32a6
09bde8339d4925da995f8b441bd9f788d04927638b88a040368eba83b3de
10fc84253011ce8fba5f3a52198c349be3c45761bf3b3555fcc089e732cf
93e257f3055c3200fc3511913583bc08dc0dd4bc52863e08a5d148c68f7a
39a2994c632ec931b90e70123a859c8d35efdc562795ba8d1e343c4916a6
2fea08a9296f9e5930c07e4a162b396c134b62cc24415524fe6f34feb555
43a02e900f978e2b9190c8f8e807973ecf1e9d23894d1f45a172e7f4a838
3dd5912c65e00cb73142ee0f574a2af8eed0e21b2aacf2df1ce06f8764e0
c1b72c18ff83709a007237a0e57daa4cd888342c6a2d5ac223a2b432626b
3a40e67231cd4d14b241dc900f8192409a7919bf0e3119e92c051a34dd84
ede9b3df1593617d3ed08c27e9cd5ffcd3c86a7cb46d4f995d8dc528457e
03bd448b4ccd2104cfe93b61aa22ab489d0d4b5b8f5b17d9b6ace996eb54
4bf0949f55de945a118c437302e3654918f7e12872807234e0510c3e5569
ccb4353cfdb4ecf50b32d35c9590e70b635a52f7741c150829de673ecfe7
a89dcfc838394d0611fa123700c3dccaba6be0c85f9edbd60d13fc8afd86
3e355b184223ba56edfcf08a905643ae24aabea23c601c5dcd175b698d2f
eb27b765dc9187968273129cb133cf611ef7594c388c0ae4cb7f8c37bc1e
15de5ac3cb54c61133dbe0648e9db1867e692d46229b6e4dad81a9cd5647
cb4c4b9ec18e081c65994604cf3a82c310efd8622c07b26d14e5ea5c5d19
206f78fe3a836d2edbd3ab25c9a34059c7eafa523f94213cbd60de7bbe4c
b378fa811e414ac20d26976f03c4bc31746b39e1acf6bf3de00b88514801
a5b559b38f621be00a2d54aebdbd840589963093bdc95f0ae4e6aa88d830
1de5a21c1d9970c5260ab4e084bff05b762e951f1b3406e55ff0f624e39e
b6b828e4bccb60fe2ea48f469acd30cf35fe38d5d16d53667d3fd20ffc18
43fb9e6755b8fd16219312c98ed0e18ab2daeef24cf2711b404511eb4318
f13008112a549706988d64482ab5b35a714f6bfaee5771042417fe463579
f558c414527243db8c3b2b0f38fd11a8913edacb869746f0a026325ffdf5
b3343786f91b1ce1336b52f3982282fc31bffdb6f25999134488833538e4
ab979a125f63a7e5a2287bee1944cc85d74c04959ceefbf97493e50d630c
dc1df6c167002abb513c0f75253dfd73835689898a900c07e2ebe1b31889
ccc8d94d80f36e48f26c652fcc2c2fb069d914edb7b603e27e2c573e5c6b
ef2ceab1a16246834d66b9ed18513ac1d77ece3edbef64d87c5bcbd64ca8
ac4d9777766a1d78e33ca23fbe02c796c9f88a4f1df77ab79f4cf495baab
08da38b110f22417dad94b7ecf1c3a375b57b370ee9dd0b1e30147e08755
3c984e1bdeb731adacf385e841004bc08be3cc665c2845da1089880aac59
def3b84687837c747bce51bb8e0eaaf814cfb949f698f852592f9e22ff85
593512a3c9d19d87df6b64f380f44401e157e442645eb4cd3ff33a171c3e
dcc9bb168308628cd2b0819f94e130833b84c4b0f14386e5725aac137474
c407ebe18709b78b3d4c5af00c15b8f6026b97e8cedf613700ea2159b3b8
dc5b3c0c45391d8e9baf0ec87125abe6dbe545ea4234c2b7f8fcb701c21d
2d17597cf73c205754f47e99f978138078d73fd8449cddd62efcf7fd3a74
8e7317072ce87d3809d8a0e7daf4f6090e6000d2f1f8bdc7fa583fb86111
45b65afa1b16ebfbd98825142fa26e9a10e14cc29ea3ec2b5496ff895b2c
b45ec3933ff0fc02fde629ea1b8d013944e7f45f457c27629dd38e108b20
34ad8443439a164f907e689b309001a1b92415abba639dd6ef66021aa1d6
b60c10e7e0c54b4c4d2515fe5ad7cec9b113dfaa22b0aaf3f453b89cdf25
7d83f6e70fcb0005300acd00e56146bda6ad618da9a3571e27b169cb41b1
92e3b330500a7807c181980311e0fb41e6eb6786a11db3734afcf9313f86
d64234d2489e89756e782506647efaf83761bf7d7b39147857747d1c92f3
0c54752377dab88dc905aad62442ef1b28a70070dcb4e28b625db0b0834f
4eee7f6a10d87d714e9fe7ebef0e1864168411eff852c3196ee186a096aa
2d7a1a965bdfdf8739c8a4c8d6ba1c52b49c2297e277c4b51997cfa51d9b
4a88a61ffd9626eb1d82d667ff16724c5624e13087b30a0a98712c81ddce
6643bb91d907b17b056507174c327a1e414a8f90081f08a055776295bb73
5eb57ad7ddd3ea7e8995f9180d17aca2da6a3037ed226a3d036bbc90f1b6
902abddcb072f1964753b305bbc3298343c6f5f345443a363853abbc7a1c
8b31a4bf589ec331d714a00ed0f885b7beee001932ae4a9e16f2178bbed0
b348405ef9a3aebf9328958712e2d0048e97e51bd7e2ab633571cbc51f86
4ec63bf0b064eaff58fc9805
</database>
";

const IFLY_HEADER_TEMPLATE: &str = "###注释部分，请勿修改###\n#此文本文件为讯飞输入法用户词库导出所生成\n#版本信息:30000008\n#词库容量:16384\n#词条个数:{count}\n#讯飞输入法下载地址:\n#http://ime.voicecloud.cn\n\n###格式说明###\n#文本编码方式:UTF-8\n#词条 类型\n#词条部分：限纯中文或纯英文词条，不含空格。中文词条长度上限为16，英文词条长度上限为32\n#类型取值：1－联系人，0－其它，若无此项或取值非法，则默认做0处理\n\n###以下为正文内容###\n";

const MSPY_HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<ns1:Dictionary xmlns:ns1=\"http://www.microsoft.com/ime/dctx\"><ns1:DictionaryHeader>\n    <ns1:DictionaryGUID>{00000000-0000-0000-0000-000000000000}</ns1:DictionaryGUID>\n    <ns1:DictionaryLanguage>zh-cn</ns1:DictionaryLanguage>\n    <ns1:FormatVersion>0</ns1:FormatVersion>\n    <ns1:DictionaryVersion>1</ns1:DictionaryVersion>\n    <ns1:DictionaryInfo Language=\"zh-cn\">\n      <ns1:ShortName>深蓝词库</ns1:ShortName>\n      <ns1:LongName>深蓝词库转换而成</ns1:LongName>\n      <ns1:Description>Dictionary for IME</ns1:Description>\n      <ns1:Copyright>深蓝词库转换</ns1:Copyright>\n      <ns1:CommentHeader1>CommentTitle1</ns1:CommentHeader1>\n      <ns1:CommentHeader2>CommentTitle1</ns1:CommentHeader2>\n      <ns1:CommentHeader3>CommentTitle1</ns1:CommentHeader3>\n    </ns1:DictionaryInfo>\n    <ns1:DictionaryInfo Language=\"en-us\">\n      <ns1:ShortName>Shenlan</ns1:ShortName>\n      <ns1:LongName>Shenlan</ns1:LongName>\n      <ns1:Description>Shenlan</ns1:Description>\n      <ns1:Copyright>Shenlan</ns1:Copyright>\n      <ns1:CommentHeader1>CommentTitle1</ns1:CommentHeader1>\n      <ns1:CommentHeader2>CommentTitle1</ns1:CommentHeader2>\n      <ns1:CommentHeader3>CommentTitle1</ns1:CommentHeader3>\n    </ns1:DictionaryInfo>\n    <ns1:ContentCategory>Genral</ns1:ContentCategory>\n    <ns1:DictionaryType>Conversion</ns1:DictionaryType>\n    <ns1:SourceURL>\n    </ns1:SourceURL>\n    <ns1:CommentInsertion>true</ns1:CommentInsertion>\n    <ns1:IconID>25</ns1:IconID>\n  </ns1:DictionaryHeader>\n";

const fn grouped() -> Style {
    Style::GroupByCode {
        first_segment: false,
    }
}

static TEXT_FORMATS: &[TextFormat] = &[
    TextFormat::new("sgpy", TextEncoding::Gbk, simple(SGPY))
        .crlf()
        .import_rank(1),
    TextFormat::new(
        "dy",
        TextEncoding::Utf8,
        Style::NumberedPhrase(NumberedKind::SougouPhrase),
    )
    .crlf()
    .export_only(),
    TextFormat::new("qqpy", TextEncoding::Utf16LeBom, simple(QQPY)).crlf(),
    TextFormat::new(
        "qqdy",
        TextEncoding::Utf16LeBom,
        Style::NumberedPhrase(NumberedKind::QqPhrase),
    )
    .crlf()
    .code_type(CodeType::UserDefinePhrase),
    TextFormat::new("qqwb", TextEncoding::Utf16LeBom, grouped())
        .crlf()
        .code_type(CodeType::Wubi86),
    TextFormat::new("qqpye", TextEncoding::Utf16LeBom, simple(QQP_YE))
        .crlf()
        .code_type(CodeType::English),
    TextFormat::new("bdpy", TextEncoding::Utf16LeBom, Style::Bdpy).crlf(),
    TextFormat::new(
        "erbi",
        TextEncoding::Gb18030,
        Style::GroupByCode {
            first_segment: true,
        },
    )
    .export_only(),
    TextFormat::new("xiaoxiao", TextEncoding::Gb18030, grouped()),
    TextFormat::new("ggpy", TextEncoding::Gbk, simple(GGPY)).crlf(),
    TextFormat::new("gboard", TextEncoding::Utf8, simple(GBOARD))
        .header(GBOARD_HEADER)
        .comment('#')
        .code_type(CodeType::UserDefine),
    TextFormat::new("pyjj", TextEncoding::Utf16LeBom, Style::Interleaved).crlf(),
    TextFormat::new("bing", TextEncoding::Utf16LeBom, simple(BING))
        .crlf()
        .comment(';')
        .import_rank(1),
    TextFormat::new("mspy", TextEncoding::Utf8Bom, Style::MsPinyin)
        .header(MSPY_HEADER)
        .footer("</ns1:Dictionary>")
        .import_rank(1),
    TextFormat::new("fit", TextEncoding::Utf8, simple(FIT)).import_rank(1),
    TextFormat::new("plist", TextEncoding::Utf8Bom, Style::Plist)
        .header(PLIST_HEADER)
        .footer(PLIST_FOOTER)
        .joined("", false)
        .import_rank(1),
    TextFormat::new(
        "rime",
        TextEncoding::Utf8,
        fields(RIME, SortRule::RankDesc, false),
    ),
    TextFormat::new("rimedb", TextEncoding::Utf8, Style::ImportOnly).import_only(),
    TextFormat::new(
        "wanxiang",
        TextEncoding::Utf8,
        fields(RIME, SortRule::RankDesc, false),
    )
    .header(WANXIANG_HEADER)
    .code_type(CodeType::WanxiangPinyin)
    .comment('#'),
    TextFormat::new("qingjiantsv", TextEncoding::Utf8, simple(QINGJIAN)).import_rank(0),
    TextFormat::new("zgpy", TextEncoding::Utf16LeBom, simple(ZGPY))
        .crlf()
        .header(ZGPY_HEADER)
        .import_rank(1),
    TextFormat::new(
        "libpy",
        TextEncoding::Utf8,
        fields(LIBPY, SortRule::None, true),
    )
    .import_rank(0),
    TextFormat::new("pyim", TextEncoding::Utf8Bom, simple(PYIM))
        .header(PYIM_HEADER)
        .comment(';')
        .import_rank(1),
    TextFormat::new("sxpy", TextEncoding::Utf16LeBom, simple(SXPY)).crlf(),
    TextFormat::new("xlpy", TextEncoding::Gbk, simple(XLPY)).import_rank(1),
    TextFormat::new("cysl", TextEncoding::Utf16LeBom, simple(CYSL))
        .crlf()
        .code_type(CodeType::Chaoyin)
        .import_rank(1),
    TextFormat::new("jd", TextEncoding::Utf16LeBom, grouped())
        .crlf()
        .code_type(CodeType::Wubi86),
    TextFormat::new("jdzm", TextEncoding::Utf16LeBom, grouped())
        .crlf()
        .code_type(CodeType::Zhengma),
    TextFormat::new("xywb", TextEncoding::Utf16LeBom, grouped())
        .crlf()
        .code_type(CodeType::Wubi86),
    TextFormat::new("yahoo", TextEncoding::Utf8Bom, simple(YAHOO))
        .crlf()
        .header(YAHOO_HEADER)
        .footer(YAHOO_FOOTER)
        .code_type(CodeType::Zhuyin),
    TextFormat::new("wb86", TextEncoding::Utf16LeBom, simple(WUBI))
        .crlf()
        .comment('#')
        .code_type(CodeType::Wubi86),
    TextFormat::new("wb98", TextEncoding::Utf16LeBom, simple(WUBI))
        .crlf()
        .comment('#')
        .code_type(CodeType::Wubi98),
    TextFormat::new("wbnewage", TextEncoding::Utf16LeBom, simple(WUBI))
        .crlf()
        .comment('#')
        .code_type(CodeType::WubiNewAge),
    TextFormat::new("cjpt", TextEncoding::Gbk, Style::Cjpt)
        .crlf()
        .code_type(CodeType::Cangjie5),
    TextFormat::new("libimetxt", TextEncoding::Utf8, Style::LibimeText).import_rank(0),
    TextFormat::new("sspy", TextEncoding::Utf8Bom, Style::Sspy).comment('#'),
    TextFormat::new("emoji", TextEncoding::Utf8, Style::ImportOnly).import_only(),
    TextFormat::new("bdsj", TextEncoding::Utf16LeBom, simple(BDSJ))
        .crlf()
        .import_rank(1),
    TextFormat::new("bdsje", TextEncoding::Ascii, simple(BDSJE))
        .crlf()
        .code_type(CodeType::English),
    TextFormat::new("qqsj", TextEncoding::Utf16LeBom, Style::Qqsj)
        .crlf()
        .import_rank(1),
    TextFormat::new("ifly", TextEncoding::Utf8Bom, Style::Ifly).comment('#'),
    TextFormat::new("word", TextEncoding::Utf8, Style::WordOnly)
        .crlf()
        .import_rank(0),
    TextFormat::new("self", TextEncoding::Utf8, Style::SelfDefining),
];

fn find_format(id: &str) -> Option<&'static TextFormat> {
    TEXT_FORMATS.iter().find(|spec| spec.id == id)
}

// ---------------------------------------------------------------------------
// 导入器 / 导出器与接线入口
// ---------------------------------------------------------------------------

/// 单个文本格式的导入器。
pub struct TextImporter {
    spec: &'static TextFormat,
    self_spec: Option<SelfDefiningSpec>,
}

/// 单个文本格式的导出器。
pub struct TextExporter {
    spec: &'static TextFormat,
    self_spec: Option<SelfDefiningSpec>,
}

/// 全部文本格式导入器（供 `lib.rs` 接线）。
pub fn importers() -> Vec<Box<dyn FormatImporter>> {
    build_importers(None)
}

/// 全部文本格式导入器，并把 `-F` 规范应用到 `self` 导入器。
pub fn importers_with_spec(spec: &SelfDefiningSpec) -> Vec<Box<dyn FormatImporter>> {
    build_importers(Some(spec))
}

/// 全部文本格式导出器（供 `lib.rs` 接线）。
pub fn exporters() -> Vec<Box<dyn FormatExporter>> {
    build_exporters(None)
}

/// 全部文本格式导出器，并把 `-F` 规范应用到 `self` 导出器。
pub fn exporters_with_spec(spec: &SelfDefiningSpec) -> Vec<Box<dyn FormatExporter>> {
    build_exporters(Some(spec))
}

fn build_importers(self_spec: Option<&SelfDefiningSpec>) -> Vec<Box<dyn FormatImporter>> {
    TEXT_FORMATS
        .iter()
        .filter(|spec| spec.importable)
        .map(|spec| {
            let custom = if spec.id == "self" {
                Some(self_spec.cloned().unwrap_or_default())
            } else {
                None
            };
            Box::new(TextImporter {
                spec,
                self_spec: custom,
            }) as Box<dyn FormatImporter>
        })
        .collect()
}

fn build_exporters(self_spec: Option<&SelfDefiningSpec>) -> Vec<Box<dyn FormatExporter>> {
    TEXT_FORMATS
        .iter()
        .filter(|spec| spec.exportable)
        .map(|spec| {
            let custom = if spec.id == "self" {
                Some(self_spec.cloned().unwrap_or_default())
            } else {
                None
            };
            Box::new(TextExporter {
                spec,
                self_spec: custom,
            }) as Box<dyn FormatExporter>
        })
        .collect()
}

/// 按 ID 取单个导入器（默认 `self` 规范）。
pub fn importer(id: &str) -> Option<Box<dyn FormatImporter>> {
    let spec = find_format(id)?;
    spec.importable.then(|| {
        Box::new(TextImporter {
            spec,
            self_spec: (spec.id == "self").then(SelfDefiningSpec::default),
        }) as Box<dyn FormatImporter>
    })
}

/// 按 ID 取单个导出器（默认 `self` 规范）。
pub fn exporter(id: &str) -> Option<Box<dyn FormatExporter>> {
    let spec = find_format(id)?;
    spec.exportable.then(|| {
        Box::new(TextExporter {
            spec,
            self_spec: (spec.id == "self").then(SelfDefiningSpec::default),
        }) as Box<dyn FormatExporter>
    })
}

impl FormatImporter for TextImporter {
    fn id(&self) -> &'static str {
        self.spec.id
    }

    fn import(&self, input: &[u8], options: &ImportOptions) -> Result<ImportOutcome> {
        let text = text_encoding::decode(input, options.encoding_name.as_deref())?;
        // XML 格式的词条块跨多行，需按整份文本解析一次。
        if matches!(self.spec.style, Style::MsPinyin | Style::Plist) {
            return Ok(ImportOutcome {
                entries: parse_line(self.spec, &text, self.self_spec.as_ref()),
            });
        }
        let mut entries = Vec::new();
        for line in text.lines() {
            if !is_content_line(self.spec, line) {
                continue;
            }
            entries.extend(parse_line(self.spec, line, self.self_spec.as_ref()));
        }
        Ok(ImportOutcome { entries })
    }
}

impl FormatExporter for TextExporter {
    fn id(&self) -> &'static str {
        self.spec.id
    }

    fn export(&self, entries: &[WordEntry], options: &ExportOptions) -> Result<ExportOutcome> {
        let lines = export_lines(self.spec, entries, self.self_spec.as_ref());
        // 分组格式一行可承载多个词条，导出数按实际写出的词条数计，而非行数。
        let entry_count = if let Style::GroupByCode { first_segment } = self.spec.style {
            entries
                .iter()
                .filter(|entry| group_key(entry, first_segment).is_some())
                .count()
        } else {
            lines.len()
        };
        let mut text = String::new();
        if matches!(self.spec.style, Style::Ifly) {
            text.push_str(&IFLY_HEADER_TEMPLATE.replace("{count}", &lines.len().to_string()));
        } else if let Some(header) = self.spec.header {
            text.push_str(header);
        }
        text.push_str(&lines.join(self.spec.separator));
        if self.spec.trailing_separator && !lines.is_empty() {
            text.push_str(self.spec.separator);
        }
        if self.spec.crlf {
            text = text.replace('\n', "\r\n");
        }
        // 尾部内容（yahoo 的自动学习库段）参考实现固定用 LF，不随正文换行策略转换。
        if let Some(footer) = self.spec.footer {
            text.push_str(footer);
        }
        // ASCII 输出对不可映射字符参考实现用 '?' 替换；encoding_rs 会写数字字符引用。
        let encoding = options
            .encoding_name
            .as_deref()
            .filter(|name| !name.trim().is_empty())
            .map_or(self.spec.encoding, |name| {
                text_encoding::resolve(name).unwrap_or(self.spec.encoding)
            });
        if encoding == TextEncoding::Ascii {
            text = text
                .chars()
                .map(|ch| if ch.is_ascii() { ch } else { '?' })
                .collect();
        }
        let bytes = text_encoding::encode_with_name(
            &text,
            options.encoding_name.as_deref(),
            self.spec.encoding,
        )?;
        Ok(ExportOutcome { entry_count, bytes })
    }
}

// ---------------------------------------------------------------------------
// 通用工具
// ---------------------------------------------------------------------------

fn primary_code(entry: &WordEntry, separator: &str) -> String {
    entry
        .code
        .as_ref()
        .map(|code| code.get_primary_code_with(separator))
        .unwrap_or_default()
}

fn make_code(text: &str, separator: char) -> WordCode {
    WordCode::from_single(text.split(separator).filter(|part| !part.is_empty()))
}

fn make_entry(
    spec: &TextFormat,
    word: impl Into<String>,
    code: Option<WordCode>,
    rank: Option<i32>,
    is_english: bool,
) -> WordEntry {
    WordEntry {
        word: word.into(),
        code,
        rank: rank.unwrap_or(spec.import_rank),
        code_type: spec.code_type,
        is_english,
    }
}

fn parse_rank(text: &str) -> Option<i32> {
    text.trim().parse::<i32>().ok()
}

fn canonical_syllable(syllable: &str) -> String {
    match syllable {
        "lue" => "lve".to_string(),
        "nue" => "nve".to_string(),
        other => other.to_string(),
    }
}

fn canonical_pinyin(text: &str) -> String {
    text.split(' ')
        .filter(|part| !part.is_empty())
        .map(canonical_syllable)
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_cjk(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(c as u32,
            0x3400..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x323AF | 0x3007)
    })
}

fn is_yaml_key_line(trimmed: &str) -> bool {
    let Some(colon) = trimmed.find(':') else {
        return false;
    };
    if colon == 0 {
        return false;
    }
    let mut chars = trimmed.chars();
    let first = chars.next().unwrap_or(' ');
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    trimmed[..colon]
        .chars()
        .skip(1)
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ' ' | '\t'))
}

fn render_fields(list: &[Field], entry: &WordEntry) -> Option<String> {
    let mut out = String::new();
    for field in list {
        match field {
            Field::Code(sep) | Field::CodeCanonical(sep) => {
                let code = primary_code(entry, sep);
                if code.is_empty() {
                    return None;
                }
                if matches!(field, Field::CodeCanonical(_)) {
                    out.push_str(&canonical_pinyin(&code));
                } else {
                    out.push_str(&code);
                }
            }
            Field::Word => out.push_str(&entry.word),
            Field::Rank => out.push_str(&entry.rank.to_string()),
            Field::RankFixed(value) => out.push_str(&value.to_string()),
            Field::RankOffset(value) => {
                out.push_str(&(entry.rank.saturating_add(*value)).to_string())
            }
            Field::Lit(value) => out.push_str(value),
        }
    }
    Some(out)
}

fn required_code(entry: &WordEntry, separator: &str) -> Option<String> {
    let code = primary_code(entry, separator);
    (!code.is_empty()).then_some(code)
}

/// 分组格式的分组键；无键的词条不写出，也不计入导出数。
fn group_key(entry: &WordEntry, first_segment: bool) -> Option<String> {
    let key = if first_segment {
        entry
            .code
            .as_ref()
            .and_then(|code| code.segments().first())
            .and_then(|segment| segment.first())
            .cloned()
    } else {
        required_code(entry, "")
    };
    key.filter(|key| !key.is_empty())
}

// ---------------------------------------------------------------------------
// 导出
// ---------------------------------------------------------------------------

fn export_lines(
    spec: &TextFormat,
    entries: &[WordEntry],
    self_spec: Option<&SelfDefiningSpec>,
) -> Vec<String> {
    match spec.style {
        Style::Fields {
            fields: list,
            sort,
            skip_single_char,
        } => {
            let mut ordered: Vec<&WordEntry> = entries.iter().collect();
            if sort == SortRule::RankDesc {
                ordered.sort_by_key(|entry| std::cmp::Reverse(entry.rank));
            }
            ordered
                .into_iter()
                .filter(|entry| !skip_single_char || entry.word.chars().count() >= 2)
                .filter_map(|entry| render_fields(list, entry))
                .collect()
        }
        Style::NumberedPhrase(kind) => {
            let mut positions: HashMap<String, i32> = HashMap::new();
            let mut lines = Vec::new();
            for entry in entries {
                let Some(code) = required_code(entry, "") else {
                    continue;
                };
                let position = positions.entry(code.clone()).or_insert(0);
                *position += 1;
                lines.push(match kind {
                    NumberedKind::SougouPhrase => format!("{code},{position}={}", entry.word),
                    NumberedKind::QqPhrase => format!("{code}={position},{}", entry.word),
                });
            }
            lines
        }
        Style::GroupByCode { first_segment } => {
            let mut groups: Vec<(String, Vec<String>)> = Vec::new();
            for entry in entries {
                let Some(key) = group_key(entry, first_segment) else {
                    continue;
                };
                if let Some((_, words)) = groups.iter_mut().find(|(existing, _)| existing == &key) {
                    words.push(entry.word.clone());
                } else {
                    groups.push((key, vec![entry.word.clone()]));
                }
            }
            groups
                .into_iter()
                .map(|(key, words)| format!("{key} {}", words.join(" ")))
                .collect()
        }
        Style::Interleaved => entries
            .iter()
            .filter_map(|entry| {
                let code = entry.code.as_ref()?;
                let chars: Vec<char> = entry.word.chars().collect();
                if code.segments().len() != chars.len() {
                    return None;
                }
                let mut out = String::new();
                for (ch, segment) in chars.iter().zip(code.segments()) {
                    out.push(*ch);
                    out.push_str(segment.first().map(String::as_str).unwrap_or(""));
                }
                Some(out)
            })
            .collect(),
        Style::SelfDefining => {
            let spec = self_spec.cloned().unwrap_or_default();
            entries
                .iter()
                .filter_map(|entry| export_self_line(entry, &spec))
                .collect()
        }
        Style::Qqsj => {
            let total = entries.len();
            let mut lines = Vec::new();
            for (index, entry) in entries.iter().enumerate() {
                let Some(code) = required_code(entry, "'") else {
                    continue;
                };
                if total == 0 {
                    continue;
                }
                let number = ((total - index) * 100).div_ceil(total);
                lines.push(format!(
                    "{code} {} {number} Z, {code} {number}",
                    entry.word
                ));
            }
            lines
        }
        Style::Cjpt => {
            let mut lines = Vec::new();
            for entry in entries {
                if let Some(segment) = entry.code.as_ref().and_then(|code| code.segments().first()) {
                    for candidate in segment {
                        lines.push(format!("{candidate} {}", entry.word));
                    }
                }
            }
            lines
        }
        Style::Sspy => entries.iter().filter_map(export_sspy_line).collect(),
        Style::LibimeText => entries.iter().filter_map(export_libime_line).collect(),
        Style::Plist => entries
            .iter()
            .filter_map(|entry| {
                let code = required_code(entry, "")?;
                Some(format!(
                    "<dict><key>phrase</key><string>{}</string><key>shortcut</key><string>{code}</string></dict>",
                    entry.word
                ))
            })
            .collect(),
        Style::MsPinyin => entries
            .iter()
            .map(|entry| {
                let code = entry
                    .code
                    .as_ref()
                    .map(|c| toned_pinyin(&entry.word, c.segments()))
                    .unwrap_or_default();
                format!(
                    "<ns1:DictionaryEntry>\n<ns1:InputString>{code}</ns1:InputString>\n<ns1:OutputString>{}</ns1:OutputString>\n<ns1:Exist>1</ns1:Exist>\n</ns1:DictionaryEntry>",
                    entry.word
                )
            })
            .collect(),
        Style::Ifly => entries
            .iter()
            .filter(|entry| {
                let len = entry.word.chars().count();
                len > 1 && len < 17
            })
            .map(|entry| entry.word.clone())
            .collect(),
        Style::Bdpy => entries
            .iter()
            .filter_map(|entry| {
                if entry.is_english {
                    return Some(format!("{}\t{}", entry.word, entry.rank));
                }
                let code = required_code(entry, "'")?;
                Some(format!("{}\t{code}'\t{}", entry.word, entry.rank))
            })
            .collect(),
        Style::WordOnly => entries.iter().map(|entry| entry.word.clone()).collect(),
        Style::ImportOnly => Vec::new(),
    }
}

fn export_self_line(entry: &WordEntry, spec: &SelfDefiningSpec) -> Option<String> {
    let mut parts = Vec::new();
    for field in spec.visible_fields() {
        match field {
            '1' => parts.push(primary_code(entry, &spec.pinyin_separator.to_string())),
            '2' => parts.push(entry.word.clone()),
            '3' => parts.push(entry.rank.to_string()),
            _ => {}
        }
    }
    (!parts.is_empty()).then(|| parts.join(&spec.field_separator.to_string()))
}

fn export_sspy_line(entry: &WordEntry) -> Option<String> {
    let word = &entry.word;
    if word.trim().is_empty() || word.contains(['\t', '\r', '\n']) {
        return None;
    }
    let segments = entry.code.as_ref()?.segments();
    if segments.is_empty() || segments.len() != word.chars().count() {
        return None;
    }
    let mut syllables = Vec::with_capacity(segments.len());
    for segment in segments {
        let normalized = canonical_syllable(
            &segment
                .first()
                .map(String::as_str)
                .unwrap_or("")
                .trim()
                .to_lowercase()
                .replace('ü', "v"),
        );
        if normalized.is_empty() || !normalized.chars().all(|c| c.is_ascii_lowercase()) {
            return None;
        }
        syllables.push(normalized);
    }
    let weight = if entry.rank > 1 { entry.rank } else { 100 };
    Some(format!("{word}\t{}\t{weight}", syllables.join("'")))
}

fn libime_weight_from_rank(rank: i32) -> f32 {
    let weight = (rank.max(1) as f32).log10() - 10f32.log10();
    if weight.is_finite() {
        weight.clamp(-6.0, 6.0)
    } else {
        0.0
    }
}

fn libime_rank_from_weight(weight: f32) -> i32 {
    if !weight.is_finite() {
        return 0;
    }
    let rank = 10f32.powf(weight + 10f32.log10()).round();
    rank.clamp(1.0, i32::MAX as f32) as i32
}

fn escape_libime_value(value: &str) -> String {
    const NEED_ESCAPE: &[char] = &['\u{000C}', '\r', '\t', '\u{000B}', ' ', '"', '\\', '\n'];
    let need_quotes = value.contains(NEED_ESCAPE);
    let mut out = String::with_capacity(value.len() + 2);
    if need_quotes {
        out.push('"');
    }
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\u{000C}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{000B}' => out.push_str("\\v"),
            other => out.push(other),
        }
    }
    if need_quotes {
        out.push('"');
    }
    out
}

fn export_libime_line(entry: &WordEntry) -> Option<String> {
    let mut code = required_code(entry, "'")?;
    code = code.replace("lue", "lve").replace("nue", "nve");
    let weight = libime_weight_from_rank(entry.rank);
    Some(format!(
        "{} {code} {weight}",
        escape_libime_value(&entry.word)
    ))
}

fn toned_pinyin(word: &str, segments: &[Vec<String>]) -> String {
    let chars: Vec<char> = word.chars().collect();
    let table = imewl_codedata::chinese_code();
    let mut result = Vec::with_capacity(segments.len());
    for (index, segment) in segments.iter().enumerate() {
        let bare = segment.first().map(String::as_str).unwrap_or("");
        let toned = chars
            .get(index)
            .and_then(|c| table.get(*c))
            .and_then(|row| {
                row.pinyins.split(',').find(|pinyin| {
                    pinyin.len() == bare.len() + 1
                        && pinyin.starts_with(bare)
                        && pinyin.as_bytes().last().is_some_and(u8::is_ascii_digit)
                })
            })
            .map(str::to_string)
            .unwrap_or_else(|| format!("{bare}1"));
        result.push(toned);
    }
    result.join(" ")
}

// ---------------------------------------------------------------------------
// 导入
// ---------------------------------------------------------------------------

fn is_content_line(spec: &TextFormat, line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return false;
    }
    if spec
        .comment_prefix
        .is_some_and(|prefix| trimmed.starts_with(prefix))
    {
        return false;
    }
    match spec.id {
        "rime" | "wanxiang" => {
            if matches!(trimmed, "---" | "...")
                || trimmed.starts_with("- ")
                || is_yaml_key_line(trimmed)
            {
                return false;
            }
            true
        }
        "yahoo" => line.split('\t').count() == 4,
        "xiaoxiao" => {
            let parts: Vec<&str> = line.split(' ').collect();
            parts.len() >= 2
                && !parts[0].trim().is_empty()
                && parts[1..].iter().any(|part| {
                    !part.trim().is_empty()
                        && part.chars().all(|c| matches!(c as u32, 0x4E00..=0x9FA5))
                })
        }
        _ => true,
    }
}

fn parse_line(
    spec: &TextFormat,
    line: &str,
    self_spec: Option<&SelfDefiningSpec>,
) -> Vec<WordEntry> {
    match spec.id {
        "sgpy" => {
            // 嗅探样式 `ni'hao 你好` 与导出形态 `'ni'hao 你好` 都接受。
            let parts: Vec<&str> = line.split(' ').collect();
            if parts.len() < 2 {
                return Vec::new();
            }
            vec![make_entry(
                spec,
                parts[1],
                Some(make_code(parts[0], '\'')),
                None,
                false,
            )]
        }
        "qqpy" => {
            let head = line.split(',').next().unwrap_or(line);
            let parts: Vec<&str> = head.split(' ').collect();
            if parts.len() < 3 {
                return Vec::new();
            }
            vec![make_entry(
                spec,
                parts[1],
                Some(make_code(parts[0], '\'')),
                parse_rank(parts[2]),
                false,
            )]
        }
        "qqdy" => {
            let Some(eq) = line.find('=') else {
                return Vec::new();
            };
            if eq == 0 {
                return Vec::new();
            }
            let code = line[..eq].trim();
            let rest = &line[eq + 1..];
            if rest.starts_with("$[") {
                return Vec::new();
            }
            let Some(comma) = rest.find(',') else {
                return Vec::new();
            };
            if comma == 0 {
                return Vec::new();
            }
            let Some(position) = parse_rank(&rest[..comma]).filter(|p| *p >= 0) else {
                return Vec::new();
            };
            let word = &rest[comma + 1..];
            if word.is_empty() {
                return Vec::new();
            }
            vec![make_entry(
                spec,
                word,
                Some(WordCode::from_single([code.to_string()])),
                Some(position),
                false,
            )]
        }
        "qqwb" | "jd" | "jdzm" | "xywb" | "xiaoxiao" => {
            let parts: Vec<&str> = line.split(' ').collect();
            if parts.len() < 2 {
                return Vec::new();
            }
            let code = WordCode::from_single([parts[0].to_string()]);
            parts[1..]
                .iter()
                .filter(|word| !word.trim().is_empty())
                .map(|word| make_entry(spec, *word, Some(code.clone()), None, false))
                .collect()
        }
        "qqpye" | "bdsje" => {
            let sep = if spec.id == "qqpye" { ',' } else { '\t' };
            let parts: Vec<&str> = line.split(sep).collect();
            if parts.len() < 2 {
                return Vec::new();
            }
            vec![make_entry(spec, parts[0], None, parse_rank(parts[1]), true)]
        }
        "bdpy" => {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() < 2 {
                return Vec::new();
            }
            if parts.len() == 2 {
                return vec![make_entry(spec, parts[0], None, parse_rank(parts[1]), true)];
            }
            let py = parts[1].trim_end_matches('\'');
            vec![make_entry(
                spec,
                parts[0],
                Some(make_code(py, '\'')),
                parts.get(2).and_then(|value| parse_rank(value)),
                false,
            )]
        }
        "ggpy" => {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() >= 3 {
                return vec![make_entry(
                    spec,
                    parts[0],
                    Some(make_code(parts[2], ' ')),
                    parse_rank(parts[1]),
                    false,
                )];
            }
            // 嗅探样式 `你好\t100ni hao`：词频与拼音连写在同一列。
            if parts.len() == 2 {
                let digits = parts[1].chars().take_while(|c| c.is_ascii_digit()).count();
                if digits > 0 {
                    return vec![make_entry(
                        spec,
                        parts[0],
                        Some(make_code(&parts[1][digits..], ' ')),
                        parse_rank(&parts[1][..digits]),
                        false,
                    )];
                }
            }
            Vec::new()
        }
        "gboard" => {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() < 2 {
                return Vec::new();
            }
            vec![make_entry(
                spec,
                parts[1],
                Some(WordCode::from_single([parts[0].to_string()])),
                None,
                false,
            )]
        }
        "pyjj" => parse_interleaved(spec, line),
        "bing" => {
            let parts: Vec<&str> = line.split(' ').collect();
            if parts.len() < 2 {
                return Vec::new();
            }
            let count = parts[0].chars().count();
            let code =
                WordCode::from_single(parts[1..].iter().take(count).map(|value| value.to_string()));
            vec![make_entry(spec, parts[0], Some(code), None, false)]
        }
        "mspy" => parse_mspy(spec, line),
        "fit" => {
            let parts: Vec<&str> = line.split(',').collect();
            if parts.len() < 2 {
                return Vec::new();
            }
            vec![make_entry(
                spec,
                parts[1],
                Some(make_code(parts[0], '\'')),
                None,
                false,
            )]
        }
        "plist" => parse_plist(spec, line),
        "rime" | "wanxiang" => {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.is_empty() || parts[0].trim().is_empty() {
                return Vec::new();
            }
            if parts.len() == 1 && !is_cjk(parts[0]) {
                return Vec::new();
            }
            let code = parts.get(1).map(|value| make_code(value, ' '));
            let rank = parts.get(2).and_then(|value| parse_rank(value));
            vec![make_entry(spec, parts[0], code, rank, false)]
        }
        "rimedb" => {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() < 2 {
                return Vec::new();
            }
            vec![make_entry(
                spec,
                parts[1],
                Some(make_code(parts[0], ' ')),
                None,
                false,
            )]
        }
        "qingjiantsv" => {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() < 2 {
                return Vec::new();
            }
            let syllables: Vec<String> = parts[1]
                .split(' ')
                .filter(|part| !part.is_empty())
                .map(canonical_syllable)
                .collect();
            if syllables.is_empty() {
                return Vec::new();
            }
            vec![make_entry(
                spec,
                parts[0],
                Some(WordCode::from_single(syllables)),
                parts.get(2).and_then(|value| parse_rank(value)),
                false,
            )]
        }
        "zgpy" => {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() < 2 {
                return Vec::new();
            }
            vec![make_entry(
                spec,
                parts[0],
                Some(make_code(parts[1], '\'')),
                None,
                false,
            )]
        }
        "libpy" => {
            let parts: Vec<&str> = line.split(' ').collect();
            if parts.len() < 2 {
                return Vec::new();
            }
            vec![make_entry(
                spec,
                parts[0],
                Some(make_code(parts[1], '\'')),
                None,
                false,
            )]
        }
        "pyim" => {
            let parts: Vec<&str> = line.split(' ').collect();
            if parts.len() < 2 {
                return Vec::new();
            }
            let code = make_code(parts[0], '-');
            parts[1..]
                .iter()
                .filter(|word| !word.trim().is_empty())
                .map(|word| make_entry(spec, *word, Some(code.clone()), None, false))
                .collect()
        }
        "sxpy" => {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() < 3 {
                return Vec::new();
            }
            vec![make_entry(
                spec,
                parts[0],
                Some(make_code(parts[1], '\'')),
                parse_rank(parts[2]),
                false,
            )]
        }
        "xlpy" => {
            let parts: Vec<&str> = line.split(' ').collect();
            if parts.len() < 2 {
                return Vec::new();
            }
            vec![make_entry(
                spec,
                parts[1],
                Some(make_code(parts[0], '\'')),
                None,
                false,
            )]
        }
        "cysl" => {
            let Some(eq) = line.find(" = ") else {
                return Vec::new();
            };
            let code = &line[..eq];
            let rest = &line[eq + 3..];
            let Some(comma) = rest.find(',') else {
                return Vec::new();
            };
            let word = &rest[comma + 1..];
            if word.is_empty() {
                return Vec::new();
            }
            vec![make_entry(
                spec,
                word,
                Some(WordCode::from_single([code.to_string()])),
                parse_rank(&rest[..comma]),
                false,
            )]
        }
        "yahoo" => {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() < 4 {
                return Vec::new();
            }
            vec![make_entry(
                spec,
                parts[0],
                Some(make_code(parts[1], ',')),
                None,
                false,
            )]
        }
        "wb86" | "wb98" | "wbnewage" => {
            let parts: Vec<&str> = if line.contains('\t') {
                line.split('\t').collect()
            } else {
                line.split(' ').filter(|part| !part.is_empty()).collect()
            };
            if parts.len() < 2 {
                return Vec::new();
            }
            let (word, code) = if is_wubi_code(parts[0].trim()) {
                (parts[1].trim(), parts[0].trim())
            } else if is_wubi_code(parts[1].trim()) {
                (parts[0].trim(), parts[1].trim())
            } else {
                return Vec::new();
            };
            if word.is_empty() || code.is_empty() {
                return Vec::new();
            }
            vec![make_entry(
                spec,
                word,
                Some(WordCode::from_single([code.to_string()])),
                None,
                false,
            )]
        }
        "cjpt" => {
            let parts: Vec<&str> = line.split(' ').collect();
            if parts.len() < 2 {
                return Vec::new();
            }
            vec![make_entry(
                spec,
                parts[1],
                Some(WordCode::from_single([parts[0].to_string()])),
                None,
                false,
            )]
        }
        "libimetxt" => {
            let parts = tokenize_libime_line(line);
            if !(parts.len() == 2 || parts.len() == 3) {
                return Vec::new();
            }
            let code = make_code(&parts[1], '\'');
            if code.is_empty() {
                return Vec::new();
            }
            let rank = if parts.len() == 3 {
                match parts[2].parse::<f32>() {
                    Ok(weight) if weight.is_finite() => Some(libime_rank_from_weight(weight)),
                    _ => return Vec::new(),
                }
            } else {
                None
            };
            vec![make_entry(spec, parts[0].clone(), Some(code), rank, false)]
        }
        "sspy" => {
            let parts: Vec<&str> = line.split('\t').collect();
            if !(parts.len() == 2 || parts.len() == 3) {
                return Vec::new();
            }
            let word = parts[0].trim();
            let syllables: Vec<String> = parts[1]
                .trim()
                .to_lowercase()
                .split('\'')
                .filter(|part| !part.trim().is_empty())
                .map(|part| part.trim().to_string())
                .collect();
            if word.is_empty() || syllables.is_empty() {
                return Vec::new();
            }
            let rank = if parts.len() == 3 {
                parse_rank(parts[2].trim()).filter(|rank| *rank >= 0)
            } else {
                None
            };
            vec![make_entry(
                spec,
                word,
                Some(WordCode::from_single(syllables)),
                rank,
                false,
            )]
        }
        "emoji" => {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() < 2 {
                return Vec::new();
            }
            let word = parts[1];
            let is_english = !word.is_empty() && word.chars().all(|c| c.is_ascii_alphabetic());
            let code = is_english.then(|| WordCode::from_single([word.to_string()]));
            let mut entry = make_entry(spec, word, code, None, is_english);
            entry.code_type = if is_english {
                CodeType::English
            } else {
                CodeType::NoCode
            };
            vec![entry]
        }
        "bdsj" => {
            let Some(open) = line.find('(') else {
                // 嗅探样式 `你好 ni|hao 100`：`词 拼音|拼音 词频`。
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() < 2 || !parts[1].contains('|') {
                    return Vec::new();
                }
                return vec![make_entry(
                    spec,
                    parts[0],
                    Some(make_code(parts[1], '|')),
                    parts.get(2).and_then(|value| parse_rank(value)),
                    false,
                )];
            };
            let Some(close) = line[open..].find(')').map(|index| open + index) else {
                return Vec::new();
            };
            vec![make_entry(
                spec,
                &line[..open],
                Some(make_code(&line[open + 1..close], '|')),
                None,
                false,
            )]
        }
        "qqsj" => {
            if !line.contains("Z,") {
                return Vec::new();
            }
            let parts: Vec<&str> = line.split(' ').collect();
            if parts.len() < 2 {
                return Vec::new();
            }
            vec![make_entry(
                spec,
                parts[1],
                Some(make_code(parts[0], '\'')),
                None,
                false,
            )]
        }
        "ifly" => {
            let word = line.split(' ').next().unwrap_or("");
            if word.is_empty() {
                return Vec::new();
            }
            let mut entry = make_entry(spec, word, None, None, false);
            entry.code_type = CodeType::NoCode;
            vec![entry]
        }
        "word" => {
            let word = line.trim_matches(['\r', ' ', '\t']);
            if word.is_empty() {
                return Vec::new();
            }
            vec![make_entry(spec, word, None, None, false)]
        }
        "self" => {
            let spec_def = self_spec.cloned().unwrap_or_default();
            import_self_line(line, &spec_def)
                .map(|entry| vec![entry])
                .unwrap_or_default()
        }
        _ => Vec::new(),
    }
}

fn is_wubi_code(code: &str) -> bool {
    !code.is_empty() && code.chars().count() <= 4 && code.chars().all(|c| c.is_ascii_lowercase())
}

fn parse_interleaved(spec: &TextFormat, line: &str) -> Vec<WordEntry> {
    let chars: Vec<char> = line.chars().collect();
    let mut word = String::new();
    let mut codes: Vec<String> = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        let current = chars[index];
        word.push(current);
        if index + 1 >= chars.len() {
            codes.push(String::new());
            break;
        }
        if chars[index + 1] > 'z' {
            codes.push(String::new());
            index += 1;
            continue;
        }
        let mut syllable = String::new();
        index += 1;
        while index < chars.len() && chars[index] <= 'z' {
            syllable.push(chars[index]);
            index += 1;
        }
        codes.push(syllable);
    }
    vec![make_entry(
        spec,
        word,
        Some(WordCode::from_single(codes)),
        None,
        false,
    )]
}

fn import_self_line(line: &str, spec: &SelfDefiningSpec) -> Option<WordEntry> {
    let parts: Vec<&str> = line.split(spec.field_separator).collect();
    let mut word: Option<String> = None;
    let mut pinyin: Option<String> = None;
    let mut rank = 0;
    for (field, value) in spec.visible_fields().into_iter().zip(parts) {
        let value = value.trim();
        match field {
            '1' => pinyin = Some(value.to_string()),
            '2' => word = Some(value.to_string()),
            '3' => {
                if let Ok(value) = value.parse::<i32>() {
                    rank = value;
                }
            }
            _ => {}
        }
    }
    let word = word.filter(|word| !word.is_empty())?;
    let code = pinyin
        .filter(|pinyin| !pinyin.is_empty())
        .map(|pinyin| make_code(&pinyin, spec.pinyin_separator));
    Some(WordEntry {
        word,
        code,
        rank,
        code_type: CodeType::Pinyin,
        is_english: false,
    })
}

fn tokenize_libime_line(line: &str) -> Vec<String> {
    const WHITESPACE: &[char] = &['\u{000C}', '\n', '\r', '\t', '\u{000B}', ' '];
    let chars: Vec<char> = line.chars().collect();
    let mut tokens = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        while index < chars.len() && WHITESPACE.contains(&chars[index]) {
            index += 1;
        }
        if index >= chars.len() {
            break;
        }
        if chars[index] == '"' {
            let mut value = String::new();
            let mut escaping = false;
            let mut closed = false;
            index += 1;
            while index < chars.len() {
                let c = chars[index];
                index += 1;
                if escaping {
                    value.push(match c {
                        'n' => '\n',
                        'f' => '\u{000C}',
                        'r' => '\r',
                        't' => '\t',
                        'v' => '\u{000B}',
                        other => other,
                    });
                    escaping = false;
                } else if c == '\\' {
                    escaping = true;
                } else if c == '"' {
                    closed = true;
                    break;
                } else {
                    value.push(c);
                }
            }
            if closed {
                tokens.push(value);
                continue;
            }
            // 引号未闭合：退回到普通 token 解析
            index = 0;
            while index < chars.len() && WHITESPACE.contains(&chars[index]) {
                index += 1;
            }
        }
        let start = index;
        while index < chars.len() && !WHITESPACE.contains(&chars[index]) {
            index += 1;
        }
        tokens.push(chars[start..index].iter().collect());
    }
    tokens
}

fn tag_values(text: &str, tag: &str) -> Vec<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let mut values = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(&open) {
        let after = &rest[start + open.len()..];
        if let Some(end) = after.find(&close) {
            values.push(after[..end].to_string());
            rest = &after[end + close.len()..];
        } else {
            break;
        }
    }
    values
}

fn parse_plist(spec: &TextFormat, line: &str) -> Vec<WordEntry> {
    // 整份文本是一次导入；按 `<dict>` 块切分（每块含 phrase 与 shortcut 两个 string）。
    let mut entries = Vec::new();
    let mut rest = line;
    while let Some(start) = rest.find("<dict>") {
        let after = &rest[start + 6..];
        let Some(end) = after.find("</dict>") else {
            break;
        };
        let block = &after[..end];
        let strings = tag_values(block, "string");
        if strings.len() >= 2 {
            entries.push(make_entry(
                spec,
                strings[0].clone(),
                Some(make_code(&strings[1], ' ')),
                Some(1),
                false,
            ));
        }
        rest = &after[end + 7..];
    }
    entries
}

fn parse_mspy(spec: &TextFormat, line: &str) -> Vec<WordEntry> {
    let mut entries = Vec::new();
    let mut rest = line;
    while let Some(start) = rest.find("<ns1:DictionaryEntry>") {
        let after = &rest[start + "<ns1:DictionaryEntry>".len()..];
        let Some(end) = after.find("</ns1:DictionaryEntry>") else {
            break;
        };
        let block = &after[..end];
        let input = tag_values(block, "ns1:InputString");
        let output = tag_values(block, "ns1:OutputString");
        if let (Some(pinyin), Some(word)) = (input.first(), output.first()) {
            // 声调数字被过滤后会连写；按空格切分原始拼音并去尾数字更准确。
            let code =
                WordCode::from_single(pinyin.split(' ').filter(|part| !part.is_empty()).map(
                    |part| {
                        part.trim_end_matches(|c: char| c.is_ascii_digit())
                            .to_string()
                    },
                ));
            entries.push(make_entry(spec, word.clone(), Some(code), Some(1), false));
        }
        rest = &after[end + "</ns1:DictionaryEntry>".len()..];
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn self_spec_validation() {
        assert!(SelfDefiningSpec::parse("abc").is_err());
        assert!(SelfDefiningSpec::parse("112,nyyy").is_err());
        let spec = SelfDefiningSpec::parse("213',nyyy").unwrap();
        assert_eq!(spec.visible_fields(), vec!['2', '1', '3']);
        assert_eq!(spec.pinyin_separator, '\'');
        assert_eq!(spec.field_separator, ',');
        assert_eq!(spec.position, 'n');
    }

    #[test]
    fn table_covers_registry_text_formats() {
        let expected: Vec<&str> = crate::registry::FORMATS
            .iter()
            .filter(|meta| {
                !meta.is_directory
                    && [meta.import, meta.export]
                        .into_iter()
                        .flatten()
                        .any(|info| !info.is_binary)
            })
            .map(|meta| meta.id)
            .chain(std::iter::once("self"))
            .collect();
        for id in expected {
            assert!(find_format(id).is_some(), "缺少文本格式 {id}");
        }
        assert_eq!(TEXT_FORMATS.len(), 43);
    }
}
