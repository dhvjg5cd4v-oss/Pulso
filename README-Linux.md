# Pulso no CachyOS

O painel do Pulso funciona no Linux x86_64 em Wayland ou X11. O MangoHud fornece a captura e o overlay de FPS e tempo de frame para jogos Vulkan e OpenGL compatíveis, incluindo jogos abertos com Proton. O painel também pode ficar em outro monitor.

## Instalar

Instale o MangoHud e a biblioteca de teclado usada pelo painel em X11 pelos repositórios do CachyOS.

```bash
sudo pacman -S --needed mangohud libxkbcommon-x11
```

Para jogos de 32 bits, instale também `lib32-mangohud` se estiver disponível no repositório `multilib`.

Baixe o pacote `Pulso-*-Linux-x86_64.tar.gz` em [Releases](https://github.com/dhvjg5cd4v-oss/Pulso/releases). Extraia e rode o instalador dentro da pasta `Pulso`. O instalador coloca o binário em `~/.local/bin/pulso` e cria um atalho no menu de aplicativos da sua conta.

```bash
tar -xf Pulso-*-Linux-x86_64.tar.gz
cd Pulso
./Instalar-linux.sh
```

Para usar a edição portátil, execute `./pulso` diretamente na pasta extraída. Para atualizar pela release seguinte, rode o novo instalador no mesmo local. As preferências ficam em `${XDG_CONFIG_HOME:-~/.config}/pulso`.

## Ativar o overlay

Na **Steam nativa**, abra as **Propriedades → Geral** do jogo e preencha **Opções de inicialização**. Em **Overlay do jogo**, o Pulso oferece o botão **Copiar comando** com o caminho correto até a edição instalada ou portátil. O comando terá esta forma:

```text
'/home/usuario/.local/bin/pulso' run -- %command%
```

Para iniciar um jogo nativo fora da Steam, passe o executável diretamente.

```bash
~/.local/bin/pulso run -- /caminho/do/jogo
```

**Shift direito + F12** mostra ou oculta o overlay. **Shift esquerdo + F2** inicia ou encerra a gravação do MangoHud. Os CSVs são gravados na pasta `pulso/benchmarks` sob `${XDG_DATA_HOME:-~/.local/share}`. O Pulso gera um perfil próprio para o MangoHud, preservando o arquivo global do usuário.

## Sensores

O painel mostra CPU, RAM, GPU e VRAM conforme os sensores disponíveis. Uso, frequência, temperaturas, potência e ventoinhas usam as leituras do kernel. GPUs NVIDIA com `nvidia-smi` disponível também usam a telemetria do driver. A leitura de potência da CPU depende de acesso aos contadores de energia do kernel. Temperaturas usam o limite crítico do sensor quando ele existe. O painel aceita selecionar manualmente o conector do radiador quando ele aparece na lista de ventoinhas.

A captura de FPS no Linux começa com o comando de lançamento. Bandeja, importação de perfis do Windows e atualização dentro do aplicativo são recursos da edição Windows. Os indicadores do MangoHud seguem as capacidades do backend, incluindo três faixas de cor para FPS e leitura de ventoinha NVIDIA em porcentagem. A Steam Flatpak pode exigir MangoHud no próprio ambiente Flatpak e acesso ao executável do Pulso.

## Compilar do código-fonte

Com o Rust e as bibliotecas de desenvolvimento de X11, Wayland, OpenGL e `libxkbcommon` instaladas:

```bash
cargo test --locked
cargo build --release --locked
./target/release/pulso --version
./target/release/pulso --demo
```
