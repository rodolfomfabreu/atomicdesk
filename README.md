<p align="center">
  <img src="res/icon.png" alt="AtomicDesk" height="96"><br>
  <b>AtomicDesk</b> — Acesso remoto corporativo do ecossistema atomicbio
</p>

AtomicDesk e a ferramenta de acesso remoto propria usada para suporte as
maquinas da organizacao. E um fork personalizado do
[RustDesk](https://github.com/rustdesk/rustdesk) (AGPL-3.0), rebatizado e
ajustado para o atomicbio: servidor proprio embutido, senha de suporte
pre-definida, video por software por padrao e integracao (em evolucao) com os
modulos de chamados e patrimonio.

> Uso restrito: ferramenta de suporte para equipamentos da propria organizacao.

## O que tem de proprio (vs. RustDesk)

- **Marca AtomicDesk**: nome, janela, icones, link `atomicdesk://`, textos dos idiomas.
- **Servidor embutido**: servidor proprio + chave publica ja embutidos (em
  `libs/hbb_common/src/config.rs`) — o cliente nasce apontado pro servidor, sem
  configuracao. Endereco/chave nao ficam documentados aqui.
- **Senha de suporte pre-definida e travada** (telas de servidor/seguranca
  ocultas; usuario da maquina nao ve nem troca). Definida em
  `libs/hbb_common/src/config.rs` (`apply_atomicdesk_policy`).
- **Video por software por padrao** (`enable-hwcodec=N` + render por software)
  para evitar tela preta por codec de hardware.
- **Audio desativado por padrao**.
- **Sem telemetria do RustDesk**: checagem de atualizacao e login de conta do
  rustdesk.com desativados.
- **Toggle de renderizacao de textura** no acesso rapido da barra de sessao.

A logica nova fica concentrada em `apply_atomicdesk_policy` para facilitar
trazer atualizacoes do upstream. Ver `claude/AtomicDesk-arquitetura.md` e
`claude/AtomicDesk-rebranding-checklist.md`.

## Compilar (Windows)

Mesmas versoes do CI: **Rust 1.75**, **Flutter 3.24.5**.
Pre-requisitos: Visual Studio 2022 (Desktop C++), Rust (rustup), LLVM
(`LIBCLANG_PATH`), Python 3, Flutter 3.24.5, vcpkg.

```sh
# vcpkg (libs nativas)
git clone https://github.com/microsoft/vcpkg
cd vcpkg && .\bootstrap-vcpkg.bat
setx VCPKG_ROOT "C:\caminho\vcpkg"
.\vcpkg install libvpx:x64-windows-static libyuv:x64-windows-static opus:x64-windows-static aom:x64-windows-static

# bridge (arquivos gerados, nao ficam no repo)
cargo install cargo-expand --locked
cargo install flutter_rust_bridge_codegen --version 1.80.1 --features "uuid" --locked
flutter_rust_bridge_codegen --rust-input ./src/flutter_ffi.rs --dart-output ./flutter/lib/generated_bridge.dart --c-output ./flutter/macos/Runner/bridge_generated.h

# build
flutter pub get
python build.py --flutter
```

Build automatizado: workflow `.github/workflows/atomicdesk-windows.yml`
(Actions -> "AtomicDesk - Windows" -> Run workflow), ou um self-hosted runner
para nao gastar minutos do GitHub.

## Estrutura

- `src/` — app Rust (captura/audio/entrada, codigo de plataforma)
- `flutter/` — interface (Flutter)
- `libs/hbb_common/` — config/rendezvous compartilhado com o servidor
- `libs/scrap/` — captura de tela; `libs/enigo/` — entrada; `libs/clipboard/`
- `build.py` — empacotamento

## Licenca e creditos

AtomicDesk e um trabalho derivado do **RustDesk**
(https://github.com/rustdesk/rustdesk), licenciado sob **AGPL-3.0**. As
modificacoes do motor/cliente seguem a mesma licenca; quem recebe o binario tem
direito ao codigo-fonte dessas modificacoes mediante pedido. O atomicbio
(chamados, patrimonio, paineis) e software proprio e separado.
