<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../marka/solis-logo-koyu.svg">
  <img src="../../marka/solis-logo-acik.svg" alt="Solis" width="340">
</picture>

<h3>Панель задач Windows 11, устроенная по-вашему.</h3>

<p><b>Панель задач, Пуск и поиск, Alt+Tab, быстрые настройки и буфер обмена в одном приложении.</b></p>

<p>Выберите виджеты, расставьте их, подберите тему. Закроете Solis, и панель задач Windows сразу вернётся.</p>

<p>
<a href="https://github.com/canraenn9/solis/releases/latest"><img src="https://img.shields.io/github/v/release/canraenn9/solis?style=flat-square&color=F95F41&label=solis" alt="Release"></a>
<img src="https://img.shields.io/badge/Windows-11-4A201E?style=flat-square" alt="Windows 11">
<img src="https://img.shields.io/badge/Rust-2024-4A201E?style=flat-square" alt="Rust">
<a href="../../LICENSE"><img src="https://img.shields.io/badge/GPL-3.0-F95F41?style=flat-square" alt="GPL-3.0"></a>
</p>

<h3><a href="https://github.com/canraenn9/solis/releases/latest">⬇ Скачать для Windows</a></h3>

<sub><a href="../../README.md">English</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <a href="README.pt.md">Português</a> · <b>Русский</b> · <a href="README.ar.md">العربية</a> · <a href="README.fa.md">فارسی</a> · <a href="README.zh.md">中文</a></sub>

<br><br>

<img src="../../docs/img/solis-en.png" alt="Панель Solis, динамический остров и быстрая панель" width="100%">

</div>

## Почему Solis

<table>
<tr>
<td width="50%" valign="top"><b>🧩 Порядок задаёте вы</b><br>Более 100 виджетов: часы, погода, календарь, дела, система, рынки, новости, заметки и другое. Перетащите на панель, а чтобы убрать, стяните с неё.</td>
<td width="50%" valign="top"><b>🏝️ Динамический остров</b><br>Часы, музыка и таймер в центре панели. По клику открывается панель, где солнце или луна проходят путь вместе с вашим днём.</td>
</tr>
<tr>
<td width="50%" valign="top"><b>🔎 Найдётся всё</b><br>Приложения, файлы, параметры Windows, расчёты и валюты в одном поле. При желании по клавише Win.</td>
<td width="50%" valign="top"><b>🎛️ Быстрая панель</b><br>Звук, сеть, Bluetooth, яркость, режим питания и громкость приложений.</td>
</tr>
<tr>
<td width="50%" valign="top"><b>📋 Журнал буфера обмена</b><br>Тексты, изображения и файлы по Win+V. Только в памяти; закреплённое хранится в зашифрованном виде.</td>
<td width="50%" valign="top"><b>🪟 Работа с окнами</b><br>Живой просмотр, сохранённые раскладки, переключатель окон и отдельные панели для работы, игр и учёбы.</td>
</tr>
<tr>
<td width="50%" valign="top"><b>🎨 Ваш стиль</b><br>18 тем, включая стекло, цвета акцента, углы и классический вид во всю ширину. Снизу, сверху, слева или справа, на каждом экране.</td>
<td width="50%" valign="top"><b>🌍 10 языков</b><br>Приложение следует языку Windows, или выберите свой.</td>
</tr>
</table>

<img src="../../docs/img/duzen-en.png" alt="Ваш стиль" width="100%">

## Установка

1. Скачайте **solis.exe** из [последнего выпуска](https://github.com/canraenn9/solis/releases/latest). Нет ни установщика, ни учётной записи.
2. Откройте файл. Он пока не подписан, поэтому Windows может показать синее предупреждение SmartScreen: выберите **Подробнее > Выполнить в любом случае**. Если не хотите доверять скачанному файлу, соберите Solis сами (см. ниже).
3. На экране приветствия выберите, что Solis возьмёт на себя, и нажмите **Начать**. Не уверены? **Сначала попробовать** откроет Solis рядом с панелью задач Windows, не перехватывая клавиши.
4. Щёлкните панель правой кнопкой и выберите **Изменить панель**.

Для Windows 11 (64-разрядная).

### Что меняется на компьютере

- `%USERPROFILE%\.solis`: ваши настройки, задачи и закреплённые элементы буфера обмена (зашифрованы). Если Solis запускается вместе с компьютером, в папке `bin` лежит и копия программы, так что скачанный файл можно удалить.
- `%TEMP%\Solis`: временные копии снимков экрана, сделанных в Solis.
- Если включено **Запускать вместе с компьютером**: одно задание планировщика и одна запись автозапуска в реестре, обе с именем Solis.
- Пока Solis работает, панель задач Windows скрыта. Она возвращается после закрытия Solis, даже после сбоя.

Права администратора не нужны, драйверы и службы не устанавливаются. Настройки Windows, такие как звук, Wi-Fi или тёмный режим, меняются только тогда, когда вы меняете их в Solis.

## Удаление

1. Щёлкните панель правой кнопкой, выберите **Изменить панель**, откройте **Поведение** и отключите **Запускать вместе с компьютером**. Это удалит задание и запись автозапуска.
2. Щёлкните панель правой кнопкой и выберите **Закрыть Solis**. Панель задач Windows вернётся.
3. Удалите папку `%USERPROFILE%\.solis` (вставьте путь в Проводник). Вместе с ней удалятся и настройки Solis.
4. Удалите скачанный **solis.exe** и папку `%TEMP%\Solis`, если она есть.

Выполните шаг 1 до удаления папки, иначе записи автозапуска останутся.

## Конфиденциальность

У Solis нет сервера, учётных записей и телеметрии, он ничего не собирает. Виджеты обращаются прямо к своему источнику и только когда вы ими пользуетесь:

| Виджет | Куда обращается | Что отправляется |
| --- | --- | --- |
| Погода | open-meteo.com | введённый город и его координаты |
| Новости | rss.dw.com, trthaber.com | ничего о вас |
| Цены | Yahoo Finance | просматриваемый символ |
| Скидки на игры | epicgames.com, steampowered.com | ваша страна и язык |
| Задержка | 1.1.1.1 | ping |
| Обновления | github.com | только по кнопке «Проверить» |

## Собрать самостоятельно

Нужны [Rust](https://rustup.rs) и [w64devkit](https://github.com/skeeto/w64devkit/releases) (добавьте его папку `bin` в PATH). Нужную версию выберет `rust-toolchain.toml`.

```powershell
# once, after installing w64devkit
Get-ChildItem "$(Split-Path (Split-Path (Get-Command gcc).Source))\lib\gcc\*\*\libgcc.a" | Copy-Item -Destination { "$($_.DirectoryName)\libgcc_eh.a" }

git clone https://github.com/canraenn9/solis.git
cd solis
cargo test
cargo build --release
```

Результат: `target\release\solis.exe`. Настройки лежат обычными текстовыми файлами в `%USERPROFILE%\.solis`.

## Участие

Сообщения об ошибках, идеи и правки перевода ждём в [Issues](https://github.com/canraenn9/solis/issues). Каждый язык это один файл: `lang/<код>/LC_MESSAGES/solis.po`.

## Лицензия

Solis — свободная программа под [GNU GPL v3.0](../../LICENSE). Её можно использовать, изучать, менять и распространять; распространяемые версии должны оставаться открытыми под той же лицензией. Уведомления библиотек собраны в [THIRD-PARTY.txt](../../THIRD-PARTY.txt).

Интерфейс сделан на [Slint](https://slint.dev).
