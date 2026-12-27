<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../marka/solis-logo-koyu.svg">
  <img src="../../marka/solis-logo-acik.svg" alt="Solis" width="340">
</picture>

<h3>由你安排的 Windows 11 任务栏。</h3>

<p><b>任务栏、开始与搜索、Alt+Tab、快速设置和剪贴板历史，一个应用全搞定。</b></p>

<p>挑选小组件，拖到想要的位置，选一个主题。关闭后，Windows 任务栏立即恢复。</p>

<p>
<a href="https://github.com/canraenn9/solis/releases/latest"><img src="https://img.shields.io/github/v/release/canraenn9/solis?style=flat-square&color=F95F41&label=solis" alt="Release"></a>
<img src="https://img.shields.io/badge/Windows-11-4A201E?style=flat-square" alt="Windows 11">
<img src="https://img.shields.io/badge/Rust-2024-4A201E?style=flat-square" alt="Rust">
<a href="../../LICENSE"><img src="https://img.shields.io/badge/GPL-3.0-F95F41?style=flat-square" alt="GPL-3.0"></a>
</p>

<h3><a href="https://github.com/canraenn9/solis/releases/latest">⬇ 下载 Windows 版</a></h3>

<sub><a href="../../README.md">English</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <a href="README.pt.md">Português</a> · <a href="README.ru.md">Русский</a> · <a href="README.ar.md">العربية</a> · <a href="README.fa.md">فارسی</a> · <b>中文</b></sub>

<br><br>

<img src="../../docs/img/solis-en.png" alt="Solis 任务栏、动态岛和快速面板" width="100%">

</div>

## 为什么选择 Solis

<table>
<tr>
<td width="50%" valign="top"><b>🧩 布局由你决定</b><br>100 多个小组件：时钟、天气、日历、待办、系统、市场、新闻、笔记等。拖到任务栏上即可添加，拖出即可移除。</td>
<td width="50%" valign="top"><b>🏝️ 动态岛</b><br>任务栏中央的时钟、音乐和计时器，还会显示音量和新通知。点击即可打开面板，太阳或月亮随你的一天移动。</td>
</tr>
<tr>
<td width="50%" valign="top"><b>🔎 一处查找</b><br>应用、文件、Windows 设置、计算和汇率都在一个搜索框里。也可以用 Win 键打开。</td>
<td width="50%" valign="top"><b>🎛️ 快速面板</b><br>声音、网络、蓝牙、亮度、电源模式和各应用音量。</td>
</tr>
<tr>
<td width="50%" valign="top"><b>📋 剪贴板历史记录</b><br>用 Win+V 查看文字、图片和文件，旁边还有表情和符号。只保存在内存中；固定的内容会加密保存。</td>
<td width="50%" valign="top"><b>🪟 窗口工具</b><br>实时预览、已保存的布局、窗口切换器，以及工作、游戏、学习各用一套任务栏。</td>
</tr>
<tr>
<td width="50%" valign="top"><b>🎨 你的外观</b><br>18 个主题（含玻璃）、强调色、圆角和经典全宽样式。可放在底部、顶部、左侧或右侧，支持每个显示器。</td>
<td width="50%" valign="top"><b>🌍 10 种语言</b><br>应用跟随 Windows 语言，也可自行选择。</td>
</tr>
</table>

<img src="../../docs/img/duzen-en.png" alt="你的外观" width="100%">

## 安装

1. 从[最新版本](https://github.com/canraenn9/solis/releases/latest)下载 **solis.exe**。没有安装程序，也不需要账户。
2. 打开文件。它尚未进行代码签名，Windows 可能显示蓝色的 SmartScreen 警告：请选择**更多信息 > 仍要运行**。如果不想信任下载的文件，可以自行构建（见下文）。
3. 在欢迎界面选择要让 Solis 接管的功能，然后点击**开始**。还没决定？**先试试看**会让 Solis 与 Windows 任务栏并排运行，不接管任何按键。
4. 右键点击任务栏，选择**编辑任务栏**。

适用于 Windows 11（64 位）。

### 它会更改电脑上的哪些内容

- `%USERPROFILE%\.solis`：你的设置、待办事项和固定的剪贴板内容（已加密）。如果 Solis 随电脑启动，其中的 `bin` 文件夹还会有一份程序副本，因此可以删除下载的文件。
- Windows 凭据管理器，仅在你使用邮件时：你的应用专用密码，名称以 `Solis/` 开头。在邮件卡片上退出登录后会删除。
- `%TEMP%\Solis`：用 Solis 截图时产生的临时副本。
- 如果开启了**随电脑启动**：一个计划任务和一个注册表启动项，名称都是 Solis。
- Solis 运行时会隐藏 Windows 任务栏。Solis 关闭后任务栏会恢复，即使是崩溃也一样。

不需要管理员权限，也不会安装驱动程序或服务。声音、Wi-Fi、深色模式等 Windows 设置只有在你通过 Solis 更改时才会改变。

## 卸载

1. 右键点击任务栏，选择**编辑任务栏**，打开**行为**，关闭**随电脑启动**。这会删除计划任务和启动项。
2. 右键点击任务栏，选择**退出 Solis**。Windows 任务栏会恢复。
3. 删除 `%USERPROFILE%\.solis` 文件夹（可将路径粘贴到文件资源管理器）。Solis 的设置也会一并删除。
4. 删除下载的 **solis.exe**，如果存在 `%TEMP%\Solis` 文件夹也一并删除。

请先完成第 1 步再删除文件夹，否则启动项会残留。

## 隐私

Solis 没有服务器、没有账户、没有遥测，不收集任何信息。小组件直接连接各自的来源，并且只在你使用时连接：

| 小组件 | 连接到 | 发送内容 |
| --- | --- | --- |
| 天气 | open-meteo.com | 你输入的城市及其坐标 |
| 新闻 | rss.dw.com, trthaber.com | 不含任何个人信息 |
| 价格 | Yahoo Finance | 你查看的代码 |
| 游戏优惠 | epicgames.com, steampowered.com | 你的国家和语言 |
| 延迟 | 1.1.1.1 | 一次 ping |
| 邮件 | 你自己的邮件服务商 | 你的地址和应用专用密码，通过加密连接 |
| Win+V 中的 GIF | api.klipy.com，仅在你打开 GIF 标签时 | 你搜索的词和你的语言 |
| 更新 | github.com | 仅在点击“检查”时 |

## 自行构建

需要 [Rust](https://rustup.rs) 和 [w64devkit](https://github.com/skeeto/w64devkit/releases)（把它的 `bin` 文件夹加入 PATH）。`rust-toolchain.toml` 会选择正确的版本。

```powershell
# once, after installing w64devkit
Get-ChildItem "$(Split-Path (Split-Path (Get-Command gcc).Source))\lib\gcc\*\*\libgcc.a" | Copy-Item -Destination { "$($_.DirectoryName)\libgcc_eh.a" }

git clone https://github.com/canraenn9/solis.git
cd solis
cargo test
cargo build --release
```

生成的文件是 `target\release\solis.exe`。设置以纯文本文件保存在 `%USERPROFILE%\.solis`。

## 参与贡献

欢迎在 [Issues](https://github.com/canraenn9/solis/issues) 提交错误报告、想法和翻译修正。每种语言对应一个文件：`lang/<代码>/LC_MESSAGES/solis.po`。

## 许可证

Solis 是采用 [GNU GPL v3.0](../../LICENSE) 的自由软件。你可以使用、研究、修改和分享它；你分发的版本必须以相同许可证保持开源。所用库的声明见 [THIRD-PARTY.txt](../../THIRD-PARTY.txt)。

界面使用 [Slint](https://slint.dev) 制作。
