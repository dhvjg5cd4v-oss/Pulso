# Pulso 0.22

Monitor de desempenho para jogos no Windows 10 e 11 e no Linux x86_64. O painel e a coleta de CPU e RAM são em Rust.

No **CachyOS ou em outra distribuição Linux**, use o pacote Linux da release. Consulte a instalação e a configuração do MangoHud. [Guia do Pulso no Linux](README-Linux.md)

As instruções abaixo são da edição Windows.

## Instalar

Execute o instalador `Pulso-*-Windows-x64-Setup.exe` da página de Releases e confirme a elevação do Windows. A pasta padrão é `C:\Program Files\Pulso`, com um atalho no menu Iniciar e a opção de criar outro na área de trabalho. Para migrar uma edição instalada anteriormente em `%LOCALAPPDATA%`, encerre o Pulso e execute o novo instalador. As preferências ficam na conta do usuário. Para remover o programa, procure **Pulso** em **Aplicativos instalados** nas configurações do Windows.

O instalador e o ZIP portátil já incluem o PresentMon e a biblioteca do LibreHardwareMonitor. Os atalhos de demonstração e preparação e a cópia do código-fonte ficam no ZIP portátil. Para usá-lo, extraia a pasta inteira e abra `Pulso.exe`. As licenças e os links para os códigos-fonte dos componentes estão em [licencas/Fontes.md](licencas/Fontes.md).

## Usar

1. Abra **Pulso** pelo menu Iniciar ou execute `Pulso.exe`. O painel abre maximizado. Você pode restaurar e redimensionar a janela pela barra de título.
2. Abra o jogo em **tela cheia sem bordas** ou em **janela**.
3. Em **Visão geral**, clique em **Escolher janela**, selecione a janela do jogo e volte para ela. Você também pode pressionar **Ctrl + Shift + F8** com o jogo em foco.

No League of Legends, **Escolher janela** identifica as opções **Partida** e **Cliente**. Se você selecionar o cliente no lobby, o Pulso aguarda e passa a capturar o executável da partida quando ele entra em foco. Para exibir o overlay, use **Esc → Vídeo → Modo de janela → Sem bordas** dentro do jogo.

**Ctrl + Shift + F10** mostra ou oculta o overlay. **Ctrl + Shift + F11** encerra o Pulso. Esses são os atalhos padrão. Para mudar um deles, abra **Atalhos**, clique na combinação correspondente e pressione o novo atalho. Use Ctrl, Alt ou Shift junto com uma letra, um número ou uma tecla de função (exceto F12, reservada pelo Windows). **Restaurar padrões** reaplica as combinações originais. **Ctrl + Shift + F9** inicia ou para um benchmark, com atalho editável na mesma página.

Para jogar em uma tela e ver as métricas na outra, configure **Estender** em **Configurações → Sistema → Tela** no Windows e escolha a tela no botão **Monitor** do Pulso. O overlay fica visível durante a captura mesmo quando o jogo perde o foco. **Monitor → Janela do jogo** faz o overlay acompanhar o jogo enquanto ele está em foco. O Pulso salva a tela escolhida e usa a janela do jogo se ela estiver desconectada.

Minimizar a janela, clicar em **Recolher** ou fechar pelo **X** mantém o Pulso em execução na área de notificação. Clique no ícone do Pulso para reabrir a janela. Procure na seta de ícones ocultos se o Windows agrupar o ícone. O menu do botão direito oferece opções para abrir o painel, alternar o overlay ou encerrar. `Demonstracao.cmd` abre o painel com dados simulados para ver o visual sem um jogo e sem baixar dependências.

Se o painel indicar que a captura parou, selecione novamente o jogo com **Ctrl + Shift + F8**. Se a captura não iniciar, encerre o Pulso e abra `Pulso.exe` com **Executar como administrador**. Use janela ou tela cheia sem bordas para exibir o overlay.

## Personalizar o overlay

Os menus de Aparência, GPU, Monitor e da área de notificação têm tema escuro. As opções ativas ficam marcadas, e os temas e as cores têm amostras no menu.

- Em **Aparência**, escolha entre sete temas de fundo do overlay, 14 cores de destaque, oito paletas para CPU e GPU e cinco fontes. Você também pode ajustar o tamanho e a opacidade.
- Em **Aparência → Layout**, escolha **Cartão vertical**, **Faixa horizontal**, **Painel amplo**, **Compacto** ou **Colunas CPU e GPU**. O Compacto usa cartões menores, rótulos curtos e preserva a potência ao lado do uso, os totais de RAM e VRAM e a API gráfica. O Painel amplo dá mais espaço aos números e exibe um gráfico com a métrica **Tempo do frame** ativa.
- **Colunas CPU e GPU** coloca a CPU e a RAM à esquerda, e a GPU e a VRAM à direita. FPS e tempo do frame ficam abaixo. Em **Aparência → Cores CPU/GPU**, escolha a combinação de cores. A primeira cor é da CPU e a segunda é da GPU. As cores também identificam os cartões nos outros layouts.
- Em **Métricas**, use **Mostrar**, **Ocultar**, **Subir** e **Descer** para montar o overlay. A ordem padrão da segunda página inclui **Frequência da CPU** e **Ventoinha do radiador**. **Agrupar CPU e GPU** ativa o layout de colunas e reúne os cartões relacionados. A ordem pode ser ajustada depois com **Subir** e **Descer**.
- Em **Métricas → Gráficos**, exiba barras de valor atual e máximos observados desde o início da captura. Uso e potência de CPU e GPU têm barras próprias. Os máximos também ficam disponíveis para clocks, temperaturas, memória, FPS, tempo do frame e rotação. As barras de RAM e VRAM usam a capacidade total quando disponível. As leituras de ventoinha incluem um ícone animado enquanto há rotação.
- Em **Aparência**, a prévia usa dados simulados e atualiza com as escolhas de layout, cor, fonte, escala e opacidade. **Ampliar prévia** mostra a mesma composição em uma área maior.
- Com um jogo selecionado e a captura ativa, mudanças no monitor, layout, posição, tema, escala, opacidade e métricas são salvas no perfil do executável. Jogos ainda sem perfil usam o padrão. **Aparência → Usar padrão neste jogo** restaura os ajustes globais para o jogo ativo. Edite os ajustes sem um jogo ativo para definir o padrão.
- **Sistema → Captura automática** acompanha, ao receber foco, os jogos que você já selecionou e cujo caminho completo o Windows conseguiu identificar. A opção vem desativada e só alterna a captura fora de benchmarks. Se um jogo mudar de pasta, selecione-o manualmente uma vez. O Pulso recupera as personalizações quando encontra um único perfil com o mesmo nome de executável e o caminho anterior já não existe.
- A escolha de monitor acompanha o identificador do dispositivo fornecido pelo Windows, inclusive se o número da tela mudar. Preferências antigas são convertidas para a tela conectada que corresponde ao número salvo. Se o dispositivo salvo ficar indisponível, o overlay volta para a janela do jogo.
- Em **Aparência → Posição**, escolha um canto ou centralize o overlay no topo ou no rodapé. O Pulso salva a posição pelo caminho do executável selecionado. Antes de selecionar um jogo, o menu define a posição padrão.
- O cartão de **FPS** reúne a leitura atual, a média móvel dos últimos 30 segundos e o **1% low**. O 1% low usa os tempos dos 1% de frames mais lentos da mesma janela e pode ser ocultado em **Aparência → 1% low**. A leitura começa após pelo menos 5 segundos e 500 amostras, ou quando praticamente toda a janela está preenchida e há pelo menos 120 amostras.

## Benchmark

Selecione o jogo e abra **Benchmark → Iniciar gravação** ou pressione **Ctrl + Shift + F9**. Use o mesmo atalho para parar. Escolha a duração máxima no botão **Limite** antes de iniciar a sessão. O Pulso salva e informa o motivo quando a captura termina, a duração é atingida ou chega ao limite de amostras por cadeia ou de memória.

A última sessão mostra FPS médio, 1% low e o maior tempo de frame. O 1% low usa a média dos tempos dos 1% de frames mais lentos da sessão. **Abrir pasta dos CSVs** abre `%LOCALAPPDATA%\Pulso\Benchmarks`, onde cada gravação guarda os tempos de frame da cadeia de apresentação com mais amostras, o tempo relativo e o FPS instantâneo calculado por intervalo.

Em **Benchmark → Comparar FrameGen**, selecione os CSVs de duas gravações da mesma cena, uma com FrameGen desligado e outra com ele ligado. Use a mesma duração e as mesmas configurações nas duas sessões. O Pulso compara o FPS médio de apresentação. A captura padrão do PresentMon fornece uma leitura por sessão, sem identificar individualmente os quadros gerados.

## Sistema e atualizações

- No instalador, marque **Iniciar o Pulso como administrador ao entrar no Windows** para criar uma tarefa de login para a conta administradora usada na instalação. A tarefa abre o Pulso recolhido. Para removê-la, desmarque a opção ao executar novamente o instalador ou desinstale o Pulso.
- **Sistema → Iniciar no Windows** configura o início recolhido com as permissões normais da conta. Quando o instalador já configurou uma tarefa, o botão indica **Iniciar no Windows · tarefa**.
- **Sistema → Abrir recolhido** faz o Pulso abrir na bandeja também quando iniciado manualmente. Clique no ícone perto do relógio para abrir o painel.
- O Pulso consulta novas versões ao iniciar e a cada seis horas enquanto estiver aberto. Se houver uma versão disponível, **Visão geral** mostra o número da versão e o botão **Atualizar Pulso**, e **Sistema** recebe um indicador. A consulta automática baixa somente as informações da versão.
- Em **Sistema → Buscar atualizações**, o Pulso verifica a versão mais recente no GitHub. Se houver uma atualização, ele baixa e verifica o pacote antes de pedir sua confirmação. Ao confirmar, ele atualiza a própria pasta e reabre. A edição instalada usa o instalador em segundo plano, e a edição portátil usa o ZIP. Os componentes incluídos recebem as versões do pacote, e as preferências são preservadas.
- A consulta de versões e o download usam o GitHub público. Para migrar da edição portátil para a instalada, encerre a antiga e execute o instalador uma vez.

## O que as métricas mostram

- **FPS e tempo de frame** vêm das apresentações do processo selecionado via PresentMon (ETW). O FPS usa a média dos intervalos recentes e o número em ms mostra o último intervalo. O gráfico mostra até 90 amostras. O FPS acompanha as apresentações da aplicação. Ao lado dele, o Pulso exibe a interface de apresentação reportada pelo PresentMon. DXGI pode corresponder a Direct3D 11 ou 12, e interfaces que o PresentMon não discrimina aparecem como `API —`. Algumas apresentações podem não ter chegado ao monitor.
- **CPU e RAM do sistema** indicam uso global. O overlay mostra o nome do processador e a RAM em uso ao lado do total físico instalado, com o total utilizável como alternativa se o Windows não informar o instalado. **RAM do jogo** mostra a memória residente do processo selecionado, incluindo páginas compartilhadas. Os dois cartões podem ser ativados separadamente em **Métricas**. Em perfis de versões anteriores, abra a segunda página de métricas para ativar a RAM do jogo.
- **Frequência da CPU** mostra, em GHz, a maior frequência de núcleo na última leitura. **Ventoinha do radiador** mostra a rotação em RPM e consulta a placa-mãe e controladores compatíveis enquanto o cartão estiver ativo. O modo automático usa um sensor identificado como ventoinha do radiador. Se as ventoinhas estiverem ligadas a um conector da placa-mãe, abra **Sistema → Cooler** durante a captura e selecione o conector correspondente, como **CPU Fan**. A leitura depende da telemetria do hardware.
- **GPU e VRAM** indicam uso global do adaptador selecionado pelos sensores. Em PCs com várias GPUs, o modo automático tenta cruzar os contadores de renderização do jogo selecionado com o identificador do adaptador. Se não houver correspondência, ele usa a GPU com maior atividade. Após selecionar um jogo, o botão **GPU** oferece a escolha manual e indica qual critério está em uso. O overlay mostra o nome da GPU monitorada e a memória dedicada em uso ao lado da sua capacidade total, quando disponível. Memória compartilhada com o sistema fica fora desse total.
- **Hotspot da GPU** é a leitura do ponto mais quente do chip, separada da temperatura do núcleo e da VRAM. Os clocks são exibidos em MHz e a rotação em RPM. Se houver várias ventoinhas monitoradas, o Pulso mostra a maior rotação. As leituras vêm da GPU selecionada e dependem dos sensores expostos pelo driver e pelo LibreHardwareMonitor.
- As temperaturas mudam de verde para amarelo, laranja e vermelho quando se aproximam do limite do sensor. **Sistema → Limites térmicos** permite informar o valor da ficha técnica para a CPU, o núcleo da GPU, o hotspot e a VRAM. O Pulso usa o limite automático quando o campo está vazio e mantém a cor neutra quando a informação está indisponível. Esses limites são independentes dos máximos registrados nas barras.
- O FPS fica verde após um segundo a 60 FPS ou mais. A leitura fica amarela a partir de 30 FPS, laranja a partir de 20 FPS e vermelha abaixo de 20 FPS.
- **Potência da CPU e da GPU** é exibida em watts, conforme os sensores disponíveis. O valor da GPU pode representar a placa ou o chip, dependendo do sensor. Métricas indisponíveis aparecem como `—`. Para a CPU, o painel informa se falta o driver [PawnIO](https://pawnio.eu/) usado pelo LibreHardwareMonitor. Se o driver estiver instalado e a leitura continuar indisponível, reabra o Pulso como administrador. Alguns processadores não expõem essa leitura.
- O FPS e o tempo de frame são apresentados até dez vezes por segundo. O FPS usa uma janela de 250 ms. O uso da CPU é recalculado uma vez por segundo e suavizado entre leituras. O auxiliar de sensores consulta o hardware aproximadamente uma vez por segundo. O Pulso usa uma janela Win32 sobreposta e coleta os frames fora do processo do jogo.

## Compilar o código-fonte

No Windows x64, instale Rust pelo rustup e o compilador C++ para Desktop do Visual Studio Build Tools. No PowerShell, abra a raiz do repositório ou a pasta `codigo-fonte` do ZIP e rode:

```powershell
cargo test --locked
cargo build --release --locked
```

O binário compilado fica em `target/release/pulso.exe`. Para executá-lo a partir do código-fonte, copie-o para a mesma pasta de `Preparar.cmd` e rode o script para obter as dependências. Feche o Pulso antes de substituir o executável. Os programas externos usados na captura e sensores têm suas próprias licenças e podem ser consultados nos projetos originais. [PresentMon](https://github.com/GameTechDev/PresentMon) · [LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor)

## Versões no GitHub

O GitHub Actions compila e testa o programa no Windows a cada push em `main`, em pull requests e nas tags de versão. O ZIP fica disponível como artefato da execução. Ao enviar uma tag `vX.Y.Z` que corresponda à versão em `Cargo.toml`, o fluxo publica o ZIP e o instalador em **Releases**.

O instalador e o ZIP publicados recebem uma atestação de procedência do GitHub. Para conferir um arquivo baixado, use `gh attestation verify <arquivo> --repo dhvjg5cd4v-oss/Pulso`.
