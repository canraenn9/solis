<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../marka/solis-logo-koyu.svg">
  <img src="../../marka/solis-logo-acik.svg" alt="Solis" width="340">
</picture>

<h3>A barra de tarefas do Windows 11, do seu jeito.</h3>

<p><b>Barra de tarefas, Iniciar e busca, Alt+Tab, configurações rápidas e área de transferência em um só app.</b></p>

<p>Escolha os widgets, arraste para onde quiser e defina um tema. Ao fechar, a barra do Windows volta na hora.</p>

<p>
<a href="https://github.com/canraenn9/solis/releases/latest"><img src="https://img.shields.io/github/v/release/canraenn9/solis?style=flat-square&color=F95F41&label=solis" alt="Release"></a>
<img src="https://img.shields.io/badge/Windows-11-4A201E?style=flat-square" alt="Windows 11">
<img src="https://img.shields.io/badge/Rust-2024-4A201E?style=flat-square" alt="Rust">
<a href="../../LICENSE"><img src="https://img.shields.io/badge/GPL-3.0-F95F41?style=flat-square" alt="GPL-3.0"></a>
</p>

<h3><a href="https://github.com/canraenn9/solis/releases/latest">⬇ Baixar para Windows</a></h3>

<sub><a href="../../README.md">English</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <b>Português</b> · <a href="README.ru.md">Русский</a> · <a href="README.ar.md">العربية</a> · <a href="README.fa.md">فارسی</a> · <a href="README.zh.md">中文</a></sub>

<br><br>

<img src="../../docs/img/solis-en.png" alt="Barra do Solis, ilha dinâmica e painel rápido" width="100%">

</div>

## Por que Solis

<table>
<tr>
<td width="50%" valign="top"><b>🧩 Você organiza</b><br>Mais de 100 widgets: relógio, tempo, calendário, tarefas, sistema, mercados, notícias, notas e mais. Arraste para a barra ou para fora para remover.</td>
<td width="50%" valign="top"><b>🏝️ Ilha dinâmica</b><br>Relógio, música e temporizador no meio da barra, além do volume e das novas notificações. Clique e abre um painel onde o sol ou a lua acompanha o seu dia.</td>
</tr>
<tr>
<td width="50%" valign="top"><b>🔎 Encontre tudo</b><br>Aplicativos, arquivos, configurações do Windows, contas e moedas em uma só caixa. Com a tecla Win, se quiser.</td>
<td width="50%" valign="top"><b>🎛️ Painel rápido</b><br>Som, rede, Bluetooth, brilho, modo de energia e volume por aplicativo.</td>
</tr>
<tr>
<td width="50%" valign="top"><b>📋 Histórico da área de transferência</b><br>Textos, imagens e arquivos com Win+V, ao lado de emojis e símbolos. Só na memória; os itens fixados são guardados com criptografia.</td>
<td width="50%" valign="top"><b>🪟 Ferramentas de janelas</b><br>Prévias ao vivo, layouts salvos, alternador de janelas e uma barra para trabalho, jogos ou estudos.</td>
</tr>
<tr>
<td width="50%" valign="top"><b>🎨 Seu visual</b><br>18 temas, incluindo vidro, cores de destaque, cantos e um estilo clássico de largura total. Embaixo, em cima, à esquerda ou à direita, em cada tela.</td>
<td width="50%" valign="top"><b>🌍 10 idiomas</b><br>O aplicativo segue o idioma do Windows, ou você escolhe.</td>
</tr>
</table>

<img src="../../docs/img/duzen-en.png" alt="Seu visual" width="100%">

## Instalação

1. Baixe **solis.exe** na [versão mais recente](https://github.com/canraenn9/solis/releases/latest). Não há instalador nem conta.
2. Abra o arquivo. Ele ainda não é assinado, então o Windows pode mostrar um aviso azul do SmartScreen: escolha **Mais informações > Executar assim mesmo**. Se preferir não confiar em um download, compile você mesmo (abaixo).
3. Na tela de boas-vindas, escolha o que o Solis deve assumir e clique em **Começar**. Em dúvida? **Testar primeiro** abre o Solis ao lado da barra do Windows sem assumir nenhuma tecla.
4. Clique com o botão direito na barra e escolha **Editar a barra**.

Feito para Windows 11 (64 bits).

### O que muda no seu PC

- `%USERPROFILE%\.solis`: suas configurações, tarefas e itens fixados da área de transferência (criptografados). Se o Solis iniciar com o computador, a pasta `bin` também terá uma cópia do programa, e você pode apagar o arquivo baixado.
- Gerenciador de Credenciais do Windows, só se você usar o e-mail: sua senha de aplicativo, com um nome que começa com `Solis/`. Ela é apagada quando você sai da conta no cartão de e-mail.
- `%TEMP%\Solis`: cópias temporárias das capturas de tela feitas com o Solis.
- Se **Iniciar com o computador** estiver ativado: uma tarefa agendada e uma entrada de inicialização no registro, ambas com o nome Solis.
- Enquanto o Solis está aberto, a barra de tarefas do Windows fica oculta. Ela volta quando o Solis fecha, mesmo depois de uma falha.

Não precisa de permissão de administrador e não instala drivers nem serviços. Configurações do Windows como som, Wi-Fi ou modo escuro só mudam quando você as muda no Solis.

## Desinstalação

1. Clique com o botão direito na barra, escolha **Editar a barra**, abra **Comportamento** e desative **Iniciar com o computador**. Isso remove a tarefa e a entrada de inicialização.
2. Clique com o botão direito na barra e escolha **Encerrar o Solis**. A barra de tarefas do Windows volta.
3. Apague a pasta `%USERPROFILE%\.solis` (cole o caminho no Explorador de Arquivos). Suas configurações do Solis vão junto.
4. Apague o **solis.exe** baixado e, se existir, a pasta `%TEMP%\Solis`.

Faça o passo 1 antes de apagar a pasta; caso contrário, as entradas de inicialização ficam para trás.

## Privacidade

O Solis não tem servidor, conta nem telemetria, e não coleta nada. Os widgets falam direto com a fonte, e só quando você usa:

| Widget | Conecta a | O que é enviado |
| --- | --- | --- |
| Tempo | open-meteo.com | a cidade digitada e suas coordenadas |
| Notícias | rss.dw.com, trthaber.com | nada sobre você |
| Preços | Yahoo Finance | o símbolo que você vê |
| Ofertas de jogos | epicgames.com, steampowered.com | seu país e idioma |
| Latência | 1.1.1.1 | um ping |
| E-mail | seu próprio provedor de e-mail | seu endereço e sua senha de aplicativo, por conexão criptografada |
| GIFs no Win+V | api.klipy.com, só ao abrir a aba GIF | as palavras que você busca e seu idioma |
| Atualizações | github.com | só ao clicar em Verificar |

## Compile você mesmo

Você precisa do [Rust](https://rustup.rs) e do [w64devkit](https://github.com/skeeto/w64devkit/releases) (adicione a pasta `bin` dele ao PATH). O `rust-toolchain.toml` escolhe a versão certa.

```powershell
# once, after installing w64devkit
Get-ChildItem "$(Split-Path (Split-Path (Get-Command gcc).Source))\lib\gcc\*\*\libgcc.a" | Copy-Item -Destination { "$($_.DirectoryName)\libgcc_eh.a" }

git clone https://github.com/canraenn9/solis.git
cd solis
cargo test
cargo build --release
```

O resultado é `target\release\solis.exe`. As configurações são arquivos de texto em `%USERPROFILE%\.solis`.

## Contribuir

Relatos de erros, ideias e correções de tradução são bem-vindos nas [Issues](https://github.com/canraenn9/solis/issues). Cada idioma é um arquivo: `lang/<código>/LC_MESSAGES/solis.po`.

## Licença

O Solis é software livre sob a [GNU GPL v3.0](../../LICENSE). Você pode usar, estudar, alterar e compartilhar; as versões distribuídas devem continuar abertas com a mesma licença. Os avisos das bibliotecas estão em [THIRD-PARTY.txt](../../THIRD-PARTY.txt).

A interface foi feita com [Slint](https://slint.dev).
