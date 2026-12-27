<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../marka/solis-logo-koyu.svg">
  <img src="../../marka/solis-logo-acik.svg" alt="Solis" width="340">
</picture>

<h3>La barra de tareas de Windows 11, a tu manera.</h3>

<p><b>Barra de tareas, Inicio y búsqueda, Alt+Tab, ajustes rápidos e historial del portapapeles en una sola app.</b></p>

<p>Elige tus widgets, arrástralos a su sitio y escoge un tema. Al cerrarlo, la barra de Windows vuelve al instante.</p>

<p>
<a href="https://github.com/canraenn9/solis/releases/latest"><img src="https://img.shields.io/github/v/release/canraenn9/solis?style=flat-square&color=F95F41&label=solis" alt="Release"></a>
<img src="https://img.shields.io/badge/Windows-11-4A201E?style=flat-square" alt="Windows 11">
<img src="https://img.shields.io/badge/Rust-2024-4A201E?style=flat-square" alt="Rust">
<a href="../../LICENSE"><img src="https://img.shields.io/badge/GPL-3.0-F95F41?style=flat-square" alt="GPL-3.0"></a>
</p>

<h3><a href="https://github.com/canraenn9/solis/releases/latest">⬇ Descargar para Windows</a></h3>

<sub><a href="../../README.md">English</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.de.md">Deutsch</a> · <b>Español</b> · <a href="README.fr.md">Français</a> · <a href="README.pt.md">Português</a> · <a href="README.ru.md">Русский</a> · <a href="README.ar.md">العربية</a> · <a href="README.fa.md">فارسی</a> · <a href="README.zh.md">中文</a></sub>

<br><br>

<img src="../../docs/img/solis-en.png" alt="Barra de Solis, isla dinámica y panel rápido" width="100%">

</div>

## Por qué Solis

<table>
<tr>
<td width="50%" valign="top"><b>🧩 Tú la ordenas</b><br>Más de 100 widgets: reloj, tiempo, calendario, tareas, sistema, mercados, noticias, notas y más. Arrástralos a la barra o sácalos para quitarlos.</td>
<td width="50%" valign="top"><b>🏝️ Isla dinámica</b><br>Reloj, música y temporizador en el centro de la barra, además del volumen y las notificaciones nuevas. Haz clic y se abre un panel donde el sol o la luna recorren tu día.</td>
</tr>
<tr>
<td width="50%" valign="top"><b>🔎 Encuéntralo todo</b><br>Aplicaciones, archivos, ajustes de Windows, cálculos y divisas en un solo cuadro. Con la tecla Win, si quieres.</td>
<td width="50%" valign="top"><b>🎛️ Panel rápido</b><br>Sonido, red, Bluetooth, brillo, modo de energía y volumen por aplicación.</td>
</tr>
<tr>
<td width="50%" valign="top"><b>📋 Historial del portapapeles</b><br>Texto, imágenes y archivos con Win+V, junto a emojis y símbolos. Solo en memoria; lo anclado se guarda cifrado.</td>
<td width="50%" valign="top"><b>🪟 Herramientas de ventanas</b><br>Vistas previas en vivo, distribuciones guardadas, selector de ventanas y una barra para trabajo, juegos o estudio.</td>
</tr>
<tr>
<td width="50%" valign="top"><b>🎨 Tu estilo</b><br>18 temas con cristal, colores de énfasis, esquinas y un estilo clásico a todo el ancho. Abajo, arriba, a la izquierda o a la derecha, en cada pantalla.</td>
<td width="50%" valign="top"><b>🌍 10 idiomas</b><br>La aplicación sigue el idioma de Windows, o eliges tú.</td>
</tr>
</table>

<img src="../../docs/img/duzen-en.png" alt="Tu estilo" width="100%">

## Instalación

1. Descarga **solis.exe** de la [última versión](https://github.com/canraenn9/solis/releases/latest). No hay instalador ni cuenta.
2. Abre el archivo. Aún no está firmado, así que Windows puede mostrar un aviso azul de SmartScreen: elige **Más información > Ejecutar de todas formas**. Si prefieres no fiarte de una descarga, compílalo tú (más abajo).
3. En la pantalla de bienvenida elige de qué debe encargarse Solis y pulsa **Empezar**. ¿No lo tienes claro? **Probar primero** abre Solis junto a la barra de Windows sin quedarse con ninguna tecla.
4. Haz clic derecho en la barra y elige **Editar la barra**.

Hecho para Windows 11 (64 bits).

### Qué cambia en tu equipo

- `%USERPROFILE%\.solis`: tus ajustes, tareas y elementos fijados del portapapeles (cifrados). Si Solis se inicia con el equipo, en su carpeta `bin` también hay una copia del programa, así que puedes borrar el archivo descargado.
- Administrador de credenciales de Windows, solo si usas el correo: tu contraseña de aplicación, con un nombre que empieza por `Solis/`. Se borra al cerrar sesión en la tarjeta de correo.
- `%TEMP%\Solis`: copias temporales de las capturas que haces con Solis.
- Si **Iniciar con el equipo** está activado: una tarea programada y una entrada de inicio en el registro, ambas con el nombre Solis.
- Mientras Solis funciona, la barra de tareas de Windows está oculta. Vuelve cuando Solis se cierra, incluso tras un fallo.

No necesita permisos de administrador ni instala controladores o servicios. Los ajustes de Windows, como el sonido, el Wi-Fi o el modo oscuro, solo cambian cuando los cambias tú en Solis.

## Desinstalación

1. Haz clic derecho en la barra, elige **Editar la barra**, abre **Comportamiento** y desactiva **Iniciar con el equipo**. Esto elimina la tarea y la entrada de inicio.
2. Haz clic derecho en la barra y elige **Cerrar Solis**. La barra de tareas de Windows vuelve.
3. Borra la carpeta `%USERPROFILE%\.solis` (pega la ruta en el Explorador de archivos). Tus ajustes de Solis se borran con ella.
4. Borra el **solis.exe** descargado y, si existe, la carpeta `%TEMP%\Solis`.

Haz el paso 1 antes de borrar la carpeta; si no, las entradas de inicio se quedan.

## Privacidad

Solis no tiene servidor, cuenta ni telemetría, y no recopila nada. Los widgets hablan directamente con su fuente, y solo cuando los usas:

| Widget | Se conecta a | Qué se envía |
| --- | --- | --- |
| Tiempo | open-meteo.com | la ciudad que escribes y sus coordenadas |
| Noticias | rss.dw.com, trthaber.com | nada sobre ti |
| Precios | Yahoo Finance | el símbolo que miras |
| Ofertas de juegos | epicgames.com, steampowered.com | tu país e idioma |
| Latencia | 1.1.1.1 | un ping |
| Correo | tu propio proveedor de correo | tu dirección y tu contraseña de aplicación, por conexión cifrada |
| GIF en Win+V | api.klipy.com, solo al abrir la pestaña GIF | las palabras que buscas y tu idioma |
| Actualizaciones | github.com | solo al pulsar Comprobar |

## Compílalo tú

Necesitas [Rust](https://rustup.rs) y [w64devkit](https://github.com/skeeto/w64devkit/releases) (añade su carpeta `bin` al PATH). `rust-toolchain.toml` elige la versión correcta.

```powershell
# once, after installing w64devkit
Get-ChildItem "$(Split-Path (Split-Path (Get-Command gcc).Source))\lib\gcc\*\*\libgcc.a" | Copy-Item -Destination { "$($_.DirectoryName)\libgcc_eh.a" }

git clone https://github.com/canraenn9/solis.git
cd solis
cargo test
cargo build --release
```

El resultado es `target\release\solis.exe`. Los ajustes son archivos de texto en `%USERPROFILE%\.solis`.

## Contribuir

Los informes de errores, ideas y correcciones de traducción son bienvenidos en [Issues](https://github.com/canraenn9/solis/issues). Cada idioma es un archivo: `lang/<código>/LC_MESSAGES/solis.po`.

## Licencia

Solis es software libre bajo la [GNU GPL v3.0](../../LICENSE). Puedes usarlo, estudiarlo, cambiarlo y compartirlo; las versiones que distribuyas deben seguir abiertas con la misma licencia. Los avisos de las bibliotecas están en [THIRD-PARTY.txt](../../THIRD-PARTY.txt).

La interfaz está hecha con [Slint](https://slint.dev).
