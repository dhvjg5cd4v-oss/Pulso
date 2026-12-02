# Pulso 0.3

Overlay de desempenho para jogos no Windows 10 e 11 x64. O painel fica no canto superior direito da área do jogo e deixa os cliques passarem. O código do overlay e a coleta de CPU e RAM são em Rust.

## Usar

1. Extraia a pasta inteira do ZIP.
2. Abra `Pulso.exe`. Na primeira execução, clique em **Preparar** com internet. O botão executa `Preparar.cmd`, que baixa as versões oficiais do Intel PresentMon e do LibreHardwareMonitor para a pasta do programa e verifica o SHA-256 dos downloads.
3. Clique em **Recolher** e abra o jogo em **tela cheia sem bordas** ou em **janela**.
4. Com o jogo em foco, pressione **Ctrl + Shift + F8**. Repita para selecionar outro jogo ou reiniciar a captura.

**Ctrl + Shift + F10** mostra ou oculta o painel. **Ctrl + Shift + F11** encerra o Pulso. O overlay some enquanto outro programa estiver em foco.

Minimizar a janela, clicar em **Recolher** ou fechar pelo **X** mantém o Pulso em execução na área de notificação. Clique no ícone do Pulso para reabrir a janela. Procure na seta de ícones ocultos se o Windows agrupar o ícone. O menu do botão direito oferece opções para abrir o painel, alternar o overlay ou encerrar. `Demonstracao.cmd` abre o painel com dados simulados para ver o visual sem um jogo e sem baixar dependências.

Se o painel indicar que a captura parou, selecione novamente o jogo com **Ctrl + Shift + F8**. Se a captura não iniciar, encerre o Pulso e abra `Pulso.exe` com **Executar como administrador**. Use janela ou tela cheia sem bordas para exibir o overlay.

## O que as métricas mostram

- **FPS e tempo de frame** vêm das apresentações do processo selecionado via PresentMon (ETW). O FPS usa a média dos intervalos recentes e o número em ms mostra o último intervalo. O gráfico mostra até 90 amostras. O contador acompanha as apresentações observadas na cadeia de apresentação escolhida, incluindo quadros que podem não ter chegado ao monitor.
- **CPU e RAM** indicam uso global do sistema. O uso de RAM considera a memória física em uso.
- **GPU e VRAM** indicam uso global do adaptador selecionado pelos sensores. Em PCs com várias GPUs, o Pulso mostra a GPU com maior uso na amostra. VRAM é memória dedicada em uso.
- **Potência da CPU e da GPU** é exibida em watts, conforme os sensores disponíveis. O valor da GPU pode representar a placa ou o chip, dependendo do sensor. Métricas indisponíveis aparecem como `—`. Para a CPU, o painel informa se falta o driver [PawnIO](https://pawnio.eu/) usado pelo LibreHardwareMonitor. Se o driver estiver instalado e a leitura continuar indisponível, reabra o Pulso como administrador. Alguns processadores não expõem essa leitura.
- O overlay atualiza quatro vezes por segundo e o auxiliar de sensores consulta o hardware aproximadamente uma vez por segundo. O Pulso usa uma janela Win32 sobreposta e coleta os frames fora do processo do jogo.

## Compilar o código-fonte

No Windows x64, instale Rust pelo rustup e o compilador C++ para Desktop do Visual Studio Build Tools. No PowerShell, abra a raiz do repositório ou a pasta `codigo-fonte` do ZIP e rode:

```powershell
cargo test --locked
cargo build --release --locked
```

O binário compilado fica em `target/release/pulso.exe`. Para executá-lo, copie-o para a mesma pasta de `Preparar.cmd`. Feche o Pulso antes de substituir o executável. Os programas externos usados na captura e sensores têm suas próprias licenças e podem ser consultados nos projetos originais. [PresentMon](https://github.com/GameTechDev/PresentMon) · [LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor)

## Versões no GitHub

O GitHub Actions compila e testa o programa no Windows a cada push e pull request. O ZIP fica disponível como artefato da execução. Ao enviar uma tag `vX.Y.Z` que corresponda à versão em `Cargo.toml`, o fluxo também publica o ZIP em **Releases**.
