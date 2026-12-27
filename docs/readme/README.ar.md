<div dir="rtl">

<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../marka/solis-logo-koyu.svg">
  <img src="../../marka/solis-logo-acik.svg" alt="Solis" width="340">
</picture>

<h3>شريط مهام Windows 11 كما تريده أنت.</h3>

<p><b>شريط المهام وقائمة ابدأ والبحث وAlt+Tab والإعدادات السريعة وسجل الحافظة في تطبيق واحد.</b></p>

<p>اختر أدواتك واسحبها إلى حيث تشاء وحدد السمة. عند إغلاقه يعود شريط Windows فورًا.</p>

<p>
<a href="https://github.com/canraenn9/solis/releases/latest"><img src="https://img.shields.io/github/v/release/canraenn9/solis?style=flat-square&color=F95F41&label=solis" alt="Release"></a>
<img src="https://img.shields.io/badge/Windows-11-4A201E?style=flat-square" alt="Windows 11">
<img src="https://img.shields.io/badge/Rust-2024-4A201E?style=flat-square" alt="Rust">
<a href="../../LICENSE"><img src="https://img.shields.io/badge/GPL-3.0-F95F41?style=flat-square" alt="GPL-3.0"></a>
</p>

<h3><a href="https://github.com/canraenn9/solis/releases/latest">⬇ تنزيل لنظام Windows</a></h3>

<sub><a href="../../README.md">English</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <a href="README.pt.md">Português</a> · <a href="README.ru.md">Русский</a> · <b>العربية</b> · <a href="README.fa.md">فارسی</a> · <a href="README.zh.md">中文</a></sub>

<br><br>

<img src="../../docs/img/solis-en.png" alt="شريط Solis والجزيرة الديناميكية واللوحة السريعة" width="100%">

</div>

## لماذا Solis

<table>
<tr>
<td width="50%" valign="top"><b>🧩 أنت من يرتبه</b><br>أكثر من 100 أداة: الساعة والطقس والتقويم والمهام والنظام والأسواق والأخبار والملاحظات وغيرها. اسحبها إلى الشريط، أو خارجه لإزالتها.</td>
<td width="50%" valign="top"><b>🏝️ الجزيرة الديناميكية</b><br>الساعة والموسيقى والمؤقت في وسط الشريط، مع مستوى الصوت والإشعارات الجديدة. انقر عليها لتفتح لوحة تسير فيها الشمس أو القمر مع يومك.</td>
</tr>
<tr>
<td width="50%" valign="top"><b>🔎 اعثر على كل شيء</b><br>التطبيقات والملفات وإعدادات Windows والحساب والعملات في مربع واحد، وبمفتاح Win إن أردت.</td>
<td width="50%" valign="top"><b>🎛️ اللوحة السريعة</b><br>الصوت والشبكة وBluetooth والسطوع ووضع الطاقة وصوت كل تطبيق.</td>
</tr>
<tr>
<td width="50%" valign="top"><b>📋 سجل الحافظة</b><br>نصوص وصور وملفات بـ Win+V، وإلى جانبها الرموز التعبيرية والرموز. تبقى في الذاكرة فقط، ويُحفظ المثبت منها مشفرًا.</td>
<td width="50%" valign="top"><b>🪟 أدوات النوافذ</b><br>معاينة حية وتخطيطات محفوظة ومبدل نوافذ وشريط مستقل للعمل أو اللعب أو الدراسة.</td>
</tr>
<tr>
<td width="50%" valign="top"><b>🎨 مظهرك</b><br>18 سمة منها الزجاج، وألوان تمييز وزوايا ونمط كلاسيكي بعرض الشاشة. أسفل أو أعلى أو يسارًا أو يمينًا، وعلى كل شاشة.</td>
<td width="50%" valign="top"><b>🌍 10 لغات</b><br>يتبع التطبيق لغة Windows، أو اختر لغتك بنفسك.</td>
</tr>
</table>

<img src="../../docs/img/duzen-en.png" alt="مظهرك" width="100%">

## التثبيت

1. نزّل **solis.exe** من [أحدث إصدار](https://github.com/canraenn9/solis/releases/latest). لا يوجد برنامج تثبيت ولا حساب.
2. افتح الملف. هو غير موقّع رقميًا بعد، لذلك قد يعرض Windows تحذير SmartScreen الأزرق: اختر **More info > Run anyway**. إن كنت لا تريد الوثوق بملف منزّل فابنه بنفسك (في الأسفل).
3. في شاشة الترحيب اختر ما يتولاه Solis ثم اضغط **ابدأ**. لست متأكدًا؟ يفتح **جرّبه أولًا** تطبيق Solis بجانب شريط Windows دون أن يأخذ أي مفتاح.
4. انقر الشريط بالزر الأيمن واختر **تحرير الشريط**.

مصنوع لنظام Windows 11 (64 بت).

### ما الذي يتغير في حاسوبك

- <code dir="ltr">%USERPROFILE%&#92;.solis</code>: إعداداتك ومهامك وعناصر الحافظة المثبّتة (مشفّرة). إذا كان Solis يبدأ مع الحاسوب فستوجد نسخة من البرنامج في المجلد <code dir="ltr">bin</code> أيضًا، ويمكنك حذف الملف المنزّل.
- مدير بيانات الاعتماد في Windows، فقط إذا استخدمت البريد: كلمة مرور التطبيق باسم يبدأ بـ <code dir="ltr">Solis/</code>. تُحذف عند تسجيل الخروج من بطاقة البريد.
- <code dir="ltr">%TEMP%&#92;Solis</code>: نسخ مؤقتة من لقطات الشاشة التي تلتقطها باستخدام Solis.
- إذا كان **البدء مع الحاسوب** مفعّلًا: مهمة مجدولة واحدة وإدخال بدء تشغيل واحد في السجل، وكلاهما باسم Solis.
- أثناء عمل Solis يكون شريط مهام Windows مخفيًا، ويعود عند إغلاق Solis حتى بعد حدوث عطل.

لا يحتاج إلى صلاحيات المسؤول ولا يثبّت برامج تشغيل أو خدمات. إعدادات Windows مثل الصوت وWi-Fi والوضع الداكن لا تتغير إلا عندما تغيّرها أنت من Solis.

## إزالة البرنامج

1. انقر الشريط بالزر الأيمن واختر **تحرير الشريط**، ثم افتح **السلوك** وأوقف **البدء مع الحاسوب**. هذا يحذف المهمة وإدخال بدء التشغيل.
2. انقر الشريط بالزر الأيمن واختر **إغلاق Solis**. يعود شريط مهام Windows.
3. احذف المجلد <code dir="ltr">%USERPROFILE%&#92;.solis</code> (الصق المسار في مستكشف الملفات). تُحذف معه إعدادات Solis.
4. احذف ملف **solis.exe** المنزّل والمجلد <code dir="ltr">%TEMP%&#92;Solis</code> إن وُجد.

نفّذ الخطوة 1 قبل حذف المجلد، وإلا بقيت إدخالات بدء التشغيل.

## الخصوصية

ليس لدى Solis خادم ولا حسابات ولا تتبع، ولا يجمع شيئًا. تتصل الأدوات بمصدرها مباشرة، وفقط عند استخدامها:

| الأداة | تتصل بـ | ما يُرسل |
| --- | --- | --- |
| الطقس | open-meteo.com | المدينة التي تكتبها وإحداثياتها |
| الأخبار | rss.dw.com, trthaber.com | لا شيء عنك |
| الأسعار | Yahoo Finance | الرمز الذي تعرضه |
| عروض الألعاب | epicgames.com, steampowered.com | بلدك ولغتك |
| زمن الاستجابة | 1.1.1.1 | ping |
| البريد | مزوّد بريدك | عنوانك وكلمة مرور التطبيق، عبر اتصال مشفّر |
| صور GIF في Win+V | api.klipy.com، فقط عند فتح تبويب GIF | الكلمات التي تبحث عنها ولغتك |
| التحديثات | github.com | فقط عند الضغط على تحقق |

## ابنه بنفسك

تحتاج إلى [Rust](https://rustup.rs) و[w64devkit](https://github.com/skeeto/w64devkit/releases) (أضف مجلد <code dir="ltr">bin</code> الخاص به إلى PATH). يختار <code dir="ltr">rust-toolchain.toml</code> الإصدار المناسب.

<div dir="ltr">

```powershell
# once, after installing w64devkit
Get-ChildItem "$(Split-Path (Split-Path (Get-Command gcc).Source))\lib\gcc\*\*\libgcc.a" | Copy-Item -Destination { "$($_.DirectoryName)\libgcc_eh.a" }

git clone https://github.com/canraenn9/solis.git
cd solis
cargo test
cargo build --release
```

</div>

الناتج هو <code dir="ltr">target&#92;release&#92;solis.exe</code>. الإعدادات ملفات نصية في <code dir="ltr">%USERPROFILE%&#92;.solis</code>.

## المساهمة

نرحب ببلاغات الأخطاء والأفكار وتصحيح الترجمة في [Issues](https://github.com/canraenn9/solis/issues). كل لغة ملف واحد: <code dir="ltr">lang/&lt;code&gt;/LC&#95;MESSAGES/solis.po</code>.

## الترخيص

Solis برنامج حر بترخيص [GNU GPL v3.0](../../LICENSE). يمكنك استخدامه ودراسته وتعديله ومشاركته، ويجب أن تبقى النسخ التي توزعها مفتوحة بالترخيص نفسه. إشعارات المكتبات في [THIRD-PARTY.txt](../../THIRD-PARTY.txt).

صُنعت الواجهة باستخدام [Slint](https://slint.dev).

</div>
