# Histórico de versões

## 1.0.5 — 29/12/2026

### Novidades
- **Respostas ao vivo**: na reunião ou entrevista, quando alguém faz uma pergunta para você, uma janelinha mostra uma resposta curta para você falar. Fica no item novo **Respostas**, no menu.
  - Escuta só o som do PC (o que os outros falam) e não grava nada.
  - Responde com base no **Seu perfil** (currículo, projetos, objetivos). A IA é orientada a não inventar: quando falta um dado seu, ela marca `[completar: …]`.
  - Reconhece os nomes pelos quais chamam você e ignora perguntas feitas a outras pessoas. Tem os modos **Entrevista** e **Reunião em grupo**.
  - A janelinha vai para qualquer monitor, lembra o lugar e acompanha o tamanho do texto. No Windows, ela fica fora do compartilhamento de tela, das gravações e dos prints.
  - Pode abrir sozinha quando uma reunião começar. Vem desligado: ligue em Respostas → **Abrir sozinha**.
  - A transcrição e a IA das respostas são escolhidas em Configurações → **Respostas ao vivo**. Recomendado: Gemini para ouvir e Claude para responder.
- **"Gravar agora"** foi para dentro de **Reuniões**, junto das atas.

### Correções
- O aviso de versão nova ficava embaixo dos botões da janela.

### Bom saber
- Deixe vídeos e músicas pausados durante a reunião: a escuta pega tudo o que toca no PC.
- No Mac, as Respostas são experimentais: ainda não foram testadas, e a janelinha pode aparecer no compartilhamento de tela.

## 1.0.4 — 18/12/2026

### Novidades
- **Escriba para Mac** (macOS 14.2 ou mais novo, Apple Silicon e Intel): detecta as reuniões, grava a sua voz e o som do Mac (as outras pessoas da chamada) e entrega a transcrição e a ata, como no Windows.
  - Fica na barra de menus; as chaves de API ficam nas Chaves (Keychain) do Mac.
  - Pede as permissões de Microfone e de Gravação de Áudio do Sistema. A de Gravação de Tela (ou Acessibilidade) é opcional e serve só para ler o título da aba do Meet.
  - O login das contas (Claude, Gemini, ChatGPT) abre no Terminal.
  - O app ainda não é assinado pela Apple: na primeira vez, libere em Ajustes do Sistema → Privacidade e Segurança → **Abrir Mesmo Assim**.
- **Releases automáticas**: cada versão sai com o instalador do Windows e os dois do Mac.

## 1.0.3 — 14/12/2026

### Correções
- **Botão de atualização não fazia nada**: agora ele se chama **"Baixar e instalar"**. O Escriba baixa o instalador da versão nova, abre o instalador e fecha sozinho para a atualização acontecer. Não atualiza no meio de uma gravação nem enquanto uma ata está sendo gerada.
- **Links externos não abriam** (como o "obter" das chaves de API): agora abrem no navegador padrão.

> Quem está na 1.0.1 ou na 1.0.2 precisa instalar esta versão manualmente uma vez. Daqui para frente, o botão atualiza sozinho.

## 1.0.2 — 14/12/2026

### Novidades
- **Atas direto na memória do Obsidian**: o Escriba encontra sozinho o cofre do Obsidian e a pasta de memória dele (a que tem um `index.md`, de preferência `cerebro`). Cada ata pronta vira uma nota em `<memória>/reunioes/` e ganha um link na seção **Reuniões** do `index.md`, entrando no grafo.
- Refazer ou editar a ata atualiza a mesma nota, sem duplicar o link.
- Liga e desliga em Configurações → Integrações → **Memória do Obsidian**, que mostra a pasta encontrada.

## 1.0.1 — 14/12/2026

### Correções
- **Login da conta Google (Gemini via Antigravity)**: o Escriba não reconhecia o login feito com `agy` e mostrava a conta como desconectada mesmo após entrar. Agora ele lê o token do Antigravity no lugar certo (`~/.gemini/antigravity-acp/antigravity-oauth-token`) e exibe a conta como conectada.

### Novidades
- **Aviso de atualização**: ao abrir, o Escriba verifica se há uma versão nova no GitHub e mostra uma faixa com o link para baixar.
- **Botão "Verificar atualização"** em Configurações → Sistema, com a versão instalada e a checagem manual.

## 1.0.0 — 13/12/2026

Primeira versão do Escriba: atas de reunião automáticas com IA, para Windows.

### Gravação
- Detecta reuniões no **Google Meet, Microsoft Teams, Zoom, WhatsApp, Slack e Discord**, no navegador ou no app, sem ouvir o áudio: cruza quem está usando o microfone com as janelas abertas.
- Pílula flutuante que **grava sozinha** ou **pergunta antes**, com tempo, nível de áudio, pausar e parar.
- Para sozinha quando a chamada acaba (ou pergunta).
- Grava **o seu microfone e o som do PC em faixas separadas**, para saber qual voz é a sua e evitar eco.
- Título obrigatório no fim, com sugestões de títulos usados antes.
- Opção de **guardar ou não o áudio**, por gravação.
- Atalho global **Ctrl+Alt+R** e botão **Gravar agora**.
- Roda em segundo plano na bandeja; fechar a janela não fecha o app.

### Transcrição
- Quatro motores: **ElevenLabs Scribe**, **Gemini**, **OpenAI** e **Groq Whisper**.
- Separação por pessoa e identificação automática da sua voz.
- **Glossário** de nomes e termos e **revisão automática** que corrige só o que foi mal ouvido (com o original para comparar).
- Proteção contra gravações sem fala (não gasta créditos à toa).

### Ata
- Resumo, pontos discutidos, decisões, tarefas (responsável, prazo e a frase de origem) e pendências.
- Prazos como "quinta à tarde" viram a data certa no calendário.
- Sugestão do nome real de cada participante quando ele é dito na conversa.
- IA da ata por **chave de API** (Gemini, Claude, OpenAI, Groq) ou pela **sua conta** (Claude Code, Gemini via Antigravity, ChatGPT via Codex), com troca automática se uma falhar.
- Editar, refazer, copiar e exportar em Markdown.

### Integrações
- Pasta de atas em `.md` (ex.: Obsidian), webhooks e **API local** com token para outros programas (como o Jarvis).

### Visual e sistema
- Interface sóbria com tema **Sistema / Claro / Escuro**.
- Chaves de API no **Gerenciador de Credenciais do Windows**.
- Inicia com o Windows.

### Experimental
- **Diagnóstico de participantes**: registra o que o Meet/Teams mostra na tela, como base para identificar automaticamente o nome de quem está falando.
