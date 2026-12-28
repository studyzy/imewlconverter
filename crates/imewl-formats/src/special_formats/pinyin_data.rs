// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2026 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! libime 拼音音节 → (声母索引, 韵母索引) 兼容数据表（数据资产，非源码移植）。

/// `syllable:initial_index:final_index` 逗号分隔；索引为 libime 枚举值 (65 起)。
pub const PINYIN_DATA: &str = concat!(
    "zuo:83:90,zun:83:94,zui:83:92,zuan:83:93,zu:83:88,zou:83:77,zong:83:76,zi:83:78,zhuo:79:90,zhun:79:94,",
    "zhui:79:92,zhuang:79:95,zhuan:79:93,zhuai:79:91,zhua:79:89,zhu:79:88,zhou:79:77,zhong:79:76,zhi:79:78,",
    "zheng:79:73,zhen:79:72,zhei:79:71,zhe:79:70,zhao:79:69,zhang:79:68,zhan:79:67,zhai:79:66,zha:79:65,zeng:83:73,",
    "zen:83:72,zei:83:71,ze:83:70,zao:83:69,zang:83:68,zan:83:67,zai:83:66,za:83:65,yun:86:94,yue:86:98,yuan:86:93,",
    "yu:86:88,you:86:77,yong:86:76,yo:86:75,ying:86:86,yin:86:84,yi:86:78,ye:86:70,yao:86:69,yang:86:68,yan:86:67,",
    "ya:86:65,xun:78:94,xue:78:98,xuan:78:93,xu:78:88,xiu:78:82,xiong:78:87,xing:78:86,xin:78:84,xie:78:80,",
    "xiao:78:81,xiang:78:85,xian:78:83,xia:78:79,xi:78:78,wu:87:88,wo:87:75,wong:87:76,weng:87:73,wen:87:72,",
    "wei:87:71,wang:87:68,wan:87:67,wai:87:66,wa:87:65,tuo:70:90,tun:70:94,tui:70:92,tuan:70:93,tu:70:88,tou:70:77,",
    "tong:70:76,ting:70:86,tie:70:80,tiao:70:81,tian:70:83,ti:70:78,teng:70:73,tei:70:71,te:70:70,tao:70:69,",
    "tang:70:68,tan:70:67,tai:70:66,ta:70:65,suo:85:90,sun:85:94,sui:85:92,suan:85:93,su:85:88,sou:85:77,",
    "song:85:76,si:85:78,shuo:81:90,shun:81:94,shui:81:92,shuang:81:95,shuan:81:93,shuai:81:91,shua:81:89,",
    "shu:81:88,shou:81:77,shi:81:78,sheng:81:73,shen:81:72,shei:81:71,she:81:70,shao:81:69,shang:81:68,shan:81:67,",
    "shai:81:66,sha:81:65,seng:85:73,sen:85:72,se:85:70,sao:85:69,sang:85:68,san:85:67,sai:85:66,sa:85:65,",
    "rua:82:89,r:82:100,ruo:82:90,run:82:94,rui:82:92,ruan:82:93,ru:82:88,rou:82:77,rong:82:76,ri:82:78,reng:82:73,",
    "ren:82:72,re:82:70,rao:82:69,rang:82:68,ran:82:67,qun:77:94,que:77:98,quan:77:93,qu:77:88,qiu:77:82,",
    "qiong:77:87,qing:77:86,qin:77:84,qie:77:80,qiao:77:81,qiang:77:85,qian:77:83,qia:77:79,qi:77:78,pu:66:88,",
    "pou:66:77,po:66:75,ping:66:86,pin:66:84,pie:66:80,piao:66:81,pian:66:83,pi:66:78,peng:66:73,pen:66:72,",
    "pei:66:71,pao:66:69,pang:66:68,pan:66:67,pai:66:66,pa:66:65,ou:88:77,o:88:75,nve:71:97,nv:71:96,nuo:71:90,",
    "nun:71:94,nuan:71:93,nu:71:88,nou:71:77,nong:71:76,niu:71:82,ning:71:86,nia:71:79,nin:71:84,nie:71:80,",
    "niao:71:81,niang:71:85,nian:71:83,ni:71:78,ng:88:99,neng:71:73,nen:71:72,nei:71:71,ne:71:70,nao:71:69,",
    "nang:71:68,nan:71:67,nai:71:66,na:71:65,n:71:100,mu:67:88,mou:67:77,mo:67:75,miu:67:82,ming:67:86,min:67:84,",
    "mie:67:80,miao:67:81,mian:67:83,mi:67:78,meng:67:73,men:67:72,mei:67:71,me:67:70,mao:67:69,mang:67:68,",
    "man:67:67,mai:67:66,ma:67:65,m:67:100,lve:72:97,lv:72:96,luo:72:90,lun:72:94,luan:72:93,lu:72:88,lou:72:77,",
    "long:72:76,lo:72:75,liu:72:82,ling:72:86,lin:72:84,lie:72:80,liao:72:81,liang:72:85,lian:72:83,lia:72:79,",
    "li:72:78,leng:72:73,lei:72:71,le:72:70,lao:72:69,lang:72:68,lan:72:67,lai:72:66,la:72:65,kuo:74:90,kun:74:94,",
    "kui:74:92,kuang:74:95,kuan:74:93,kuai:74:91,kua:74:89,ku:74:88,kou:74:77,kong:74:76,keng:74:73,ken:74:72,",
    "kei:74:71,ke:74:70,kao:74:69,kang:74:68,kan:74:67,kai:74:66,ka:74:65,jun:76:94,jue:76:98,juan:76:93,ju:76:88,",
    "jiu:76:82,jiong:76:87,jing:76:86,jin:76:84,jie:76:80,jiao:76:81,jiang:76:85,jian:76:83,jia:76:79,ji:76:78,",
    "huo:75:90,hun:75:94,hui:75:92,huang:75:95,huan:75:93,huai:75:91,hua:75:89,hu:75:88,hou:75:77,hong:75:76,",
    "heng:75:73,hen:75:72,hei:75:71,he:75:70,hao:75:69,hang:75:68,han:75:67,hai:75:66,ha:75:65,guo:73:90,gun:73:94,",
    "gui:73:92,guang:73:95,guan:73:93,guai:73:91,gua:73:89,gu:73:88,gou:73:77,gong:73:76,geng:73:73,gen:73:72,",
    "gei:73:71,ge:73:70,gao:73:69,gang:73:68,gan:73:67,gai:73:66,ga:73:65,fu:68:88,fou:68:77,fo:68:75,fiao:68:81,",
    "feng:68:73,fen:68:72,fei:68:71,fang:68:68,fan:68:67,fa:68:65,er:88:74,eng:88:73,en:88:72,ei:88:71,e:88:70,",
    "duo:69:90,dun:69:94,dui:69:92,duan:69:93,du:69:88,dou:69:77,dong:69:76,diu:69:82,ding:69:86,din:69:84,",
    "die:69:80,diao:69:81,dian:69:83,dia:69:79,di:69:78,deng:69:73,den:69:72,dei:69:71,de:69:70,dao:69:69,",
    "dang:69:68,dan:69:67,dai:69:66,da:69:65,cuo:84:90,cun:84:94,cui:84:92,cuan:84:93,cu:84:88,cou:84:77,",
    "cong:84:76,ci:84:78,chuo:80:90,chun:80:94,chui:80:92,chuang:80:95,chuan:80:93,chuai:80:91,chua:80:89,",
    "chu:80:88,chou:80:77,chong:80:76,chi:80:78,cheng:80:73,chen:80:72,che:80:70,chao:80:69,chang:80:68,chan:80:67,",
    "chai:80:66,cha:80:65,ceng:84:73,cen:84:72,ce:84:70,cao:84:69,cang:84:68,can:84:67,cai:84:66,ca:84:65,bu:65:88,",
    "bong:65:76,bo:65:75,bing:65:86,bin:65:84,bie:65:80,biao:65:81,biang:65:85,bian:65:83,bi:65:78,beng:65:73,",
    "ben:65:72,bei:65:71,bao:65:69,bang:65:68,ban:65:67,bai:65:66,ba:65:65,ao:88:69,ang:88:68,an:88:67,ai:88:66,",
    "a:88:65,A:88:101,B:88:102,C:88:103,D:88:104,E:88:105,F:88:106,G:88:107,H:88:108,I:88:109,J:88:110,K:88:111,",
    "L:88:112,M:88:113,N:88:114,O:88:115,P:88:116,Q:88:117,R:88:118,S:88:119,T:88:120,U:88:121,V:88:122,W:88:123,",
    "X:88:124,Y:88:125,Z:88:126,lue:72:97,nue:71:97,",
);

/// 声母索引 65..88 对应的拼写（Zero 为空串）。
pub const INITIAL_NAMES: &[&str] = &[
    "b", "p", "m", "f", "d", "t", "n", "l", "g", "k", "h", "j", "q", "x", "zh", "ch", "sh", "r",
    "z", "c", "s", "y", "w", "",
];
/// 韵母索引 65.. 对应的拼写（Zero 为空串，Letter_* 为大写字母）。
pub const FINAL_NAMES: &[&str] = &[
    "a", "ai", "an", "ang", "ao", "e", "ei", "en", "eng", "er", "o", "ong", "ou", "i", "ia", "ie",
    "iao", "iu", "ian", "in", "iang", "ing", "iong", "u", "ua", "uo", "uai", "ui", "uan", "un",
    "uang", "v", "ve", "ue", "ng", "", "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L",
    "M", "N", "O", "P", "Q", "R", "S", "T", "U", "V", "W", "X", "Y", "Z",
];
