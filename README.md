<p align="center">
  <img src="app-icon.png" width="120" alt="Escriba" />
</p>

<h1 align="center">Escriba</h1>

<p align="center"><b>Atas de reunião automáticas com IA, para Windows e macOS.</b><br/>
Você participa da reunião. O Escriba escuta, transcreve e entrega a ata pronta.</p>

---

## O que ele faz

O Escriba fica quietinho na bandeja do Windows (perto do relógio). Quando você entra numa reunião no **Google Meet, Microsoft Teams, Zoom, WhatsApp, Slack ou Discord**, no navegador ou no aplicativo, ele percebe e mostra uma pílula flutuante no topo da tela. Ela começa a gravar sozinha ou pergunta antes, como você preferir.

Quando a chamada termina, você dá um título (ex.: "Daily") e recebe:

- **A transcrição** separada por pessoa, com a sua voz identificada como "você".
- **A ata**: resumo, pontos discutidos, decisões, tarefas (com responsável, prazo e a frase exata que gerou cada uma) e o que ficou em aberto.

Tudo fica salvo no seu PC, pronto para copiar, editar ou exportar em Markdown.

### Destaques

- **Grava você e os outros:** o microfone (a sua voz) e o som do PC (as outras pessoas) são gravados em faixas separadas. Assim o Escriba sabe qual voz é a sua e evita eco.
- **Precisão em primeiro lugar:** um glossário de nomes e termos (ex.: "Supabase", "React Native") ajuda a IA a escrever certo, e uma revisão automática corrige só o que foi mal ouvido, sem reescrever o que foi dito. Você pode comparar com o texto original.
- **Você escolhe a IA:** quatro motores de transcrição e várias IAs para a ata. Dá para usar a **sua conta** do Claude, do Gemini ou do ChatGPT, sem chave de API.
- **Respostas ao vivo:** quando perguntam algo a você na reunião, uma janelinha mostra uma resposta curta, com base no seu perfil.
- **Integra com o resto:** salva cada ata como `.md` numa pasta (ótimo para o Obsidian), envia para webhooks e tem uma API local para outros programas (como o Jarvis) controlarem a gravação.
- **Tema claro, escuro ou do sistema.**
- **Privado:** as chaves de API ficam no cofre do Windows (Gerenciador de Credenciais). O áudio só sai do PC para o serviço de transcrição que você escolher, e você decide se ele fica guardado depois.

---

## Instalação

1. Baixe o instalador **`Escriba_1.0.0_x64-setup.exe`** na página de [Releases](https://github.com/daniellanunes/escriba/releases).
2. Abra o arquivo. Ele instala só para o seu usuário, sem precisar de administrador.
3. Se o Windows mostrar "O Windows protegeu o computador" (o instalador ainda não é assinado digitalmente), clique em **Mais informações → Executar assim mesmo**.
4. Pronto: o Escriba abre e passa a iniciar junto com o Windows.

**Requisitos:** Windows 10 ou 11 (64 bits) e internet para a transcrição e a ata.

### No Mac

1. Baixe o **`Escriba_<versão>_aarch64.dmg`** (Apple Silicon) ou **`_x64.dmg`** (Intel) em [Releases](https://github.com/daniellanunes/escriba/releases).
2. Abra o `.dmg` e arraste o Escriba para **Aplicativos**.
3. Na primeira vez, se o macOS disser que não pode verificar o desenvolvedor, clique com o botão direito no app → **Abrir**.
4. O macOS vai pedir algumas permissões. Aceite:
   - **Microfone**: para gravar a sua voz.
   - **Gravação de Áudio do Sistema**: para gravar as outras pessoas da chamada (o som do Mac).
   - **Gravação de Tela** *(opcional)*: só para ler o título da aba (ex.: o nome da reunião no Meet). O Escriba não grava a tela. Sem ela, apps como Zoom e Teams continuam sendo detectados; reuniões no navegador precisam dela (ou da permissão de **Acessibilidade**) para saber que a aba é de uma reunião.

O Escriba fica na **barra de menus** (perto do relógio). Fechar a janela só esconde; para sair, use o ícone na barra de menus → **Sair**.

**Requisitos:** macOS 14.2 (Sonoma) ou mais novo. As chaves de API ficam nas **Chaves (Keychain)** do Mac.

---

## Primeiros passos (5 minutos)

O Escriba precisa de duas coisas: **uma IA que transcreve o áudio** e **uma IA que escreve a ata**. Tudo se configura em **Configurações**.

### 1. Escolha quem transcreve o áudio

Em **Configurações → Transcrição**, escolha um motor e cole a chave dele em **Chaves de API**:

| Motor | Para quem | Separa as pessoas? | Onde pegar a chave |
| --- | --- | --- | --- |
| **ElevenLabs Scribe** (recomendado) | O mais preciso em português | Sim | [elevenlabs.io](https://elevenlabs.io/app/settings/api-keys) |
| **Gemini** | Bom e barato, tem plano grátis | Sim | [aistudio.google.com](https://aistudio.google.com/apikey) |
| **OpenAI** | Equilibrado | Sim | [platform.openai.com](https://platform.openai.com/api-keys) |
| **Groq Whisper** | **Grátis** (com limites) | Só separa você dos outros | [console.groq.com](https://console.groq.com/keys) |

> A transcrição sempre precisa de uma chave: nenhuma assinatura (Claude Pro, ChatGPT Plus…) transcreve áudio por programas de terceiros.

### 2. Escolha quem escreve a ata

Em **Configurações → IA da ata** há dois jeitos:

**Com a sua conta (sem chave, usa a sua assinatura):**

| Conta | O que precisa | Como entrar |
| --- | --- | --- |
| **Claude** (Pro/Max) | [Claude Code](https://claude.com/claude-code) instalado | Clique em **Entrar** no card do Claude |
| **Gemini** (conta Google) | [Antigravity](https://antigravity.google) instalado | Clique em **Entrar** no card do Gemini |
| **ChatGPT** (Plus/Pro) | [Codex](https://github.com/openai/codex) instalado | Clique em **Instalar e entrar** |

O botão abre uma janela do PowerShell (no Mac, do Terminal) com o login oficial. Entre pelo navegador e volte ao Escriba: o card fica verde ("Conectado").

**Com chave de API:** Gemini, Claude, OpenAI ou Groq. Cole a chave em **Chaves de API** e clique em **Testar**.

> Se a IA escolhida falhar, o Escriba tenta sozinho as outras que estiverem configuradas.

### 3. Diga quem é você

Em **Configurações → Precisão**, preencha **Seu nome**. É assim que você aparece na transcrição e nas tarefas da ata.

### 4. Pronto

Entre numa reunião. A pílula aparece no topo da tela. Ao terminar, dê o título e aguarde a ata (normalmente menos de um minuto).

Sem reunião? Clique em **Gravar agora** ou use o atalho **Ctrl+Alt+R** para gravar qualquer conversa.

---

## Todas as configurações

### Gravação

| Opção | O que faz |
| --- | --- |
| **Quando uma reunião começar** | *Gravar sozinho*, *Perguntar antes* (padrão) ou *Não detectar*. |
| **Onde procurar** | Quais apps observar: Meet, Teams, Zoom, WhatsApp, Slack, Discord. |
| **Quando a chamada terminar** | *Parar sozinho* ou *Perguntar*. |
| **Atalho global** | Grava ou para de qualquer lugar. Padrão: `Ctrl+Alt+R`. |
| **Microfone** | Qual microfone usar. Padrão: o do Windows. |
| **Guardar o áudio** | Se marcado, o áudio fica salvo: dá para ouvir a reunião e transcrever de novo com outro motor. Ocupa cerca de 115 MB por hora. Dá para mudar em cada gravação. |
| **Posição da pílula** | Topo, canto superior ou canto inferior. |

### Transcrição e precisão

| Opção | O que faz |
| --- | --- |
| **Motor** e **Modelo** | Quem transcreve. Deixe o modelo vazio para usar o padrão. |
| **Usar o glossário (keyterms)** | Envia o glossário para a ElevenLabs reconhecer esses termos. |
| **Glossário** | Um nome ou termo por linha (pessoas, empresas, siglas, ferramentas). Quanto mais completo, menos erros. |
| **Revisar a transcrição** | A IA corrige só palavras mal ouvidas, sem reescrever. Se a revisão mudar demais um trecho, ela é descartada. |
| **Seu nome** | Como você aparece na transcrição e na ata. |

### IA da ata

| Opção | O que faz |
| --- | --- |
| **Com a sua conta** | Claude, Gemini (Antigravity) ou ChatGPT, pelo seu login. |
| **Com chave de API** | Gemini, Claude, OpenAI ou Groq. |
| **Modelo** | Opcional. Exemplos: `gemini-flash-latest` (chave grátis do Gemini), `gemini-4-neon-medium` (conta Google). O `gemini-4-neon` pela chave de API só funciona no plano pago. |

### Respostas ao vivo

No menu **Respostas**: preencha **Como chamam você** e **Seu perfil**, clique em **Começar agora** e arraste a janelinha para perto da webcam. Ligue **Abrir sozinha** para ela aparecer quando uma reunião começar.

Em **Configurações → Respostas ao vivo** você escolhe quem transcreve e qual IA responde. A escuta pega tudo o que toca no PC, então pause vídeos e músicas.

### Integrações

| Opção | O que faz |
| --- | --- |
| **Pasta das atas (.md)** | Cada ata pronta vira um arquivo Markdown nessa pasta. Aponte para o seu cofre do Obsidian, por exemplo. |
| **Webhooks** | Uma URL por linha. Cada uma recebe um `POST` com a ata em JSON e Markdown quando ela fica pronta. |
| **API local** | Liga a API em `http://127.0.0.1:47821` (só neste PC) para outros programas. Veja abaixo. |

### Sistema

| Opção | O que faz |
| --- | --- |
| **Tema** | Sistema (segue o Windows), Claro ou Escuro. |
| **Iniciar com o Windows** | Necessário para perceber reuniões sozinho. |
| **Dados** | Abre a pasta com as reuniões, os áudios e o log. |
| **Diagnóstico de participantes** | *Experimental.* Veja [Diagnóstico](#diagnóstico-de-participantes-experimental). |

---

## Usando no dia a dia

- **Fechar a janela não fecha o Escriba**: ele continua na bandeja, de olho nas reuniões. Para sair de verdade: ícone da bandeja → **Sair**.
- **Renomear quem falou:** na aba **Transcrição**, clique em "Participante 1" e digite o nome. Quando a IA percebe o nome na conversa, ela sugere.
- **Corrigir uma fala:** dê dois cliques no trecho.
- **Editar a ata:** botão **Editar**. Marque tarefas como feitas direto na ata.
- **Refazer a ata** depois de corrigir nomes: botão **Refazer ata**.
- **Transcrever de novo** com outro motor: só se o áudio foi guardado.
- **Exportar:** **Copiar ata** (Markdown na área de transferência) ou **Salvar .md**.
- **Ouvir:** com o áudio guardado, clique no horário de uma fala para ir até ela.

---

## API local (para o Jarvis e outros programas)

Ative em **Configurações → Integrações → API local**. Toda chamada precisa do cabeçalho `Authorization: Bearer <token>`. O token aparece na mesma tela, com o botão **Copiar**.

| Método | Rota | O quê |
| --- | --- | --- |
| GET | `/status` | Estado da gravação |
| POST | `/record/start` | Começa a gravar (`{"title": "Daily"}` opcional) |
| POST | `/record/pause` · `/record/resume` | Pausa / continua |
| POST | `/record/stop` | Para; com `{"title": "...", "keepAudio": false}` já gera a ata |
| GET | `/meetings` | Lista as reuniões |
| GET | `/meetings/<id>` | Reunião completa (JSON) |
| GET | `/meetings/<id>/markdown` | A ata em Markdown |

```powershell
curl -X POST http://127.0.0.1:47821/record/start -H "Authorization: Bearer SEU_TOKEN"
curl -X POST http://127.0.0.1:47821/record/stop -H "Authorization: Bearer SEU_TOKEN" -d "{\"title\":\"Daily\"}"
```

**Webhooks:** quando a ata fica pronta, cada URL recebe `{"event": "meeting.done", "meeting": {...}, "markdown": "..."}` com o cabeçalho `X-Escriba-Token`.

---

## Diagnóstico de participantes (experimental)

O objetivo é o Escriba descobrir o **nome** de cada participante lendo a tela da reunião, em vez de mostrar "Participante 1". Para isso, primeiro precisamos saber o que o Meet e o Teams mostram.

1. Entre numa reunião de verdade, com pelo menos mais uma pessoa.
2. **Configurações → Sistema → Diagnóstico de participantes → Capturar 2 minutos.**
3. Converse normalmente, revezando quem fala.
4. No fim, a pasta com o resultado abre sozinha.

Durante a captura, o Escriba liga o aviso do Windows "há um leitor de tela ativo" (é assim que o Chrome libera o conteúdo das páginas para a acessibilidade) e o **desliga no fim**. Os arquivos podem conter nomes e mensagens do chat da reunião e ficam **só no seu PC**.

---

## Privacidade e segurança

- **Chaves de API:** guardadas no Gerenciador de Credenciais do Windows, criptografadas e presas à sua conta. Nunca vão para arquivos de configuração nem para a tela.
- **Áudio:** vai só para o serviço de transcrição escolhido. Se "Guardar o áudio" estiver desligado, ele é apagado depois da transcrição.
- **Texto:** a transcrição vai só para a IA da ata escolhida.
- **Respostas ao vivo:** enquanto estão ligadas, o som do PC vai para o serviço de transcrição escolhido, e o texto e o seu perfil vão para a IA das respostas. Se a escolhida falhar, o Escriba tenta as outras que você configurou. O áudio não é gravado.
- **Detecção:** nenhum áudio é ouvido para detectar reuniões. O Windows registra quais programas estão usando o microfone, e o Escriba cruza isso com os títulos das janelas.
- **API local:** escuta só em `127.0.0.1` (este PC) e exige o token.

Como qualquer programa, o Escriba depende da segurança do seu Windows: use senha e mantenha o antivírus em dia.

---

## Problemas comuns

| Problema | Solução |
| --- | --- |
| A voz das outras pessoas não aparece | O som da reunião precisa sair pelo **dispositivo de áudio padrão** do Windows. Confira em Configurações de Som. |
| "Falta configurar a IA da ata" | Entre com uma conta ou cole uma chave em **IA da ata** e clique em **Tentar de novo** na reunião. |
| "Não ouvi fala nenhuma" | O microfone escolhido estava mudo ou errado. Confira em **Gravação → Microfone**. |
| A reunião não foi detectada | Confira se o app está marcado em **Onde procurar** e se **Iniciar com o Windows** está ligado. Você sempre pode usar `Ctrl+Alt+R`. |
| O login da conta expirou | Em **IA da ata**, clique de novo em **Entrar**. |
| O ícone da bandeja ficou antigo depois de atualizar | Saia pelo ícone da bandeja e abra o Escriba de novo (cache de ícones do Windows). |

---

## Para desenvolvedores

Feito com [Tauri 2](https://tauri.app) (Rust) + Vite + TypeScript.

```powershell
npm install
npm run app     # roda em modo de desenvolvimento
npm run pack    # gera o instalador (src-tauri/target/release/bundle/nsis)
cd src-tauri; cargo test
```

**No macOS** (precisa do Rust e das Command Line Tools do Xcode: `xcode-select --install`):

```bash
npm install
npm run app     # modo de desenvolvimento
npm run pack    # gera o .app e o .dmg (src-tauri/target/release/bundle/dmg)
```

O som do Mac e a detecção usam um ajudante em Swift (`src-tauri/macos/escriba-mac.swift`) que o `build.rs` compila sozinho e o Tauri põe dentro do `.app` (`externalBin`). As diferenças do Mac na configuração ficam em `src-tauri/tauri.macos.conf.json`, `src-tauri/Info.plist` (textos das permissões) e `src-tauri/macos/Entitlements.plist`.

| Pasta | O quê |
| --- | --- |
| `src-tauri/src/detect.rs` | Detecção de reuniões (registro do microfone + janelas; no Mac, pelo ajudante) |
| `src-tauri/src/audio.rs` | Captura do microfone e do som do PC (WASAPI; no Mac, process tap do Core Audio) |
| `src-tauri/src/macos.rs` · `macos/escriba-mac.swift` | O que é só do macOS: ajudante nativo, som do sistema, PATH das CLIs, Terminal |
| `src-tauri/src/transcribe.rs` | Os quatro motores de transcrição |
| `src-tauri/src/ai.rs` · `cli.rs` | IA da ata por chave de API ou pela conta (CLIs) |
| `src-tauri/src/pipeline.rs` | Transcrição → revisão → ata → entrega |
| `src-tauri/src/live.rs` · `live_stt.rs` · `live_ai.rs` | Respostas ao vivo: escuta, transcrição em tempo real e resposta |
| `src-tauri/src/server.rs` | API local |
| `src-tauri/src/diag.rs` | Diagnóstico por acessibilidade (UI Automation; só Windows) |
| `src/` | Interface (janela principal e pílula) |

**Publicar uma versão:** suba a versão em `package.json`, `src-tauri/Cargo.toml` e `src-tauri/tauri.conf.json`, faça o commit na `main` e publique a tag (`git tag v1.0.4 && git push origin v1.0.4`). O workflow [`release.yml`](.github/workflows/release.yml) gera o `.exe` do Windows e os `.dmg` do Mac (Apple Silicon e Intel) e cria a release como rascunho; confira e clique em **Publish release**.

Histórico de versões: [CHANGELOG.md](CHANGELOG.md).
