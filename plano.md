# Especificação e Roteiro de Desenvolvimento: JoyCon2Windows

Este documento serve como especificação técnica e roteiro de implementação para o desenvolvimento do **JoyCon2Windows**, um aplicativo nativo para Windows focado em conectar controles Nintendo Switch 2 (Joy-Con 2 L e R) e emulá-los como um único controle padrão Xbox 360 (XInput) com visual moderno, minimalista e baixa latência.

---

## 1. Escopo do Projeto

### O que o aplicativo DEVE fazer

* Conectar simultaneamente um **Joy-Con 2 (L)** e um **Joy-Con 2 (R)** e fundir seus inputs em **1 único controle virtual Xbox 360 (XInput)** via `ViGEmBus`.
* Suportar dois modos de transporte de forma modular:
1. **BLE Nativo (Windows WinRT):** Conexão direta sem pareamento no sistema, utilizando `ThroughputOptimized` para menor latência nativa (~70 Hz no Windows 11).
2. **WinUSB Direto (Bluetooth Passthrough / HCI):** Acesso exclusivo a um dongle Bluetooth USB via `WinUSB`, contornando as travas do Windows para atingir a taxa nativa de **133 Hz**.


* Oferecer interface limpa e moderna (estilo Windows 11 / Acessórios Xbox), com modo escuro, status visual dos controles, nível de bateria, guia rápido de pareamento e alternância entre **Layout Xbox (A↔B, X↔Y)** e **Layout Nintendo**.
* Rodar minimizado na bandeja do sistema (*System Tray*), suportar **Iniciar com o Windows** e oferecer desligamento rápido (*Sleep*) dos controles.

### O que está FORA de escopo (NÃO implementar)

* Modo Mouse (sensor óptico).
* Giroscópio, acelerômetro e magnetômetro (IMU).
* Ponte de hardware externa via ESP32-S3.
* Emulação de DualShock 4 / DualSense (foco exclusivo em XInput / Xbox 360).

---

## 2. Stack Tecnológica

* **Framework Desktop:** Tauri v2 (Rust no backend + HTML/CSS/TypeScript ou React/Vite no frontend).
* **Plugins Tauri Oficiais:**
* `tauri-plugin-autostart` (iniciar com o Windows).
* `tauri-plugin-store` (salvar preferências do usuário localmente: layout, deadzone, tempo de inatividade).
* Tray Icon nativo do Tauri v2 (`tray-icon`).


* **Crates Rust (Backend):**
* `tokio` (runtime assíncrono para gerenciar conexões L e R em paralelo).
* `windows` (APIs WinRT `Windows::Devices::Bluetooth` para BLE Nativo + `ThroughputOptimized`).
* `vigem-client` (emulação do controle virtual Xbox 360 via driver `ViGEmBus`).
* `nusb` + `bt-hci` / `trouble-host` (para a Fase 3: comunicação direta via WinUSB HCI).
* `serde` / `serde_json` (comunicação de estado e eventos entre Rust e Frontend).



---

## 3. Referência do Protocolo Joy-Con 2 (BLE GATT)

O Joy-Con 2 não utiliza Bluetooth Classic HID. Ele opera exclusivamente via **Bluetooth Low Energy (BLE)** com serviço GATT proprietário:

### UUIDs GATT

* **Serviço Primário:** `ab7de9be-89fe-49ad-828f-118f09df7fd0`
* **Input Report (`Read`, `Notify`):** `ab7de9be-89fe-49ad-828f-118f09df7fd2`
* **Output / Subcomandos (`Write Without Response`):** `ab7de9be-89fe-49ad-828f-118f09df7fd1`

### Pacote Raw de Input (63 bytes via BLE)

O Report ID (`0x05`) é omitido no BLE. Os offsets principais são:

* `[0]`: Rolling Counter (1 byte).
* `[4..7]`: Bitmask de botões (4 bytes, Little-Endian):
* Byte `[4]`: `0x01` Y, `0x02` X, `0x04` B, `0x08` A, `0x40` R, `0x80` ZR
* Byte `[5]`: `0x01` Minus, `0x02` Plus, `0x04` R-Stick, `0x08` L-Stick, `0x10` Home, `0x20` Capture, `0x40` Botão C
* Byte `[6]`: `0x01` Down, `0x02` Up, `0x04` Right, `0x08` Left, `0x40` L, `0x80` ZL


* `[10..15]`: Analógicos (3 bytes para Stick Esquerdo + 3 bytes para Stick Direito, 12 bits por eixo, intervalo `0..4095`, eixo Y invertido):
* `x = b0 | ((b1 & 0x0F) << 8)`
* `y = (b1 >> 4) | (b2 << 4)`


* Demais bytes: Ignorar sensor óptico e IMU; extrair apenas o indicador de bateria.

### Subcomandos e Feature Bits

* Cabeçalho padrão de 8 bytes: `[command] [0x91] [transport] [subcommand] [0x00] [data_length] [0x00] [0x00] [data...]`
* **Feature Bits a ativar na inicialização:** Apenas `0x01` (Botões) e `0x02` (Analógicos) — opcionalmente `0x20` (Rumble). **Manter `0x04` (IMU) e `0x10` (Mouse) desativados** para economizar bateria e banda BLE.

---

## 4. Arquitetura de Pastas (Backend Rust)

O backend deve isolar o transporte físico da lógica de decodificação e emulação usando uma `trait` (`JoyConTransport`), garantindo que os modos BLE Nativo e WinUSB entreguem o mesmo fluxo de pacotes de 63 bytes para o núcleo:

```text
src-tauri/
├── src/
│   ├── main.rs                  # Ponto de entrada Tauri, Tray Icon e Autostart
│   ├── commands.rs              # Comandos Tauri expostos ao Frontend (IPC)
│   ├── core/
│   │   ├── mod.rs
│   │   ├── protocol.rs          # UUIDs, parser dos 63 bytes, unpack 12-bit, subcomandos
│   │   ├── calibration.rs       # Calibração de centro/bordas e aplicação de deadzone
│   │   ├── merger.rs            # Estado unificado L + R e mapeamento Xbox/Nintendo
│   │   └── vigem.rs             # Wrapper para vigem-client (Xbox 360 virtual)
│   └── transport/
│       ├── mod.rs               # Trait JoyConTransport (scan, connect, send_cmd, rx_channel)
│       ├── winrt_ble.rs         # Implementação Fase 1: Windows BLE + ThroughputOptimized
│       └── winusb_hci.rs        # Implementação Fase 3: Dongle exclusivo WinUSB + HCI

```

---

## 5. Design de Interface e UX (Frontend)

A interface deve ser enxuta, responsiva, sem aparência de ferramenta de debug e com tema escuro nativo:

1. **Tela Principal (Visão Única):**
* **Cabeçalho:** Nome do app (`JoyCon2Windows`), pílula discreta de status de transporte (ex: `BLE Nativo • ~70 Hz` ou `WinUSB Direto • 133 Hz`) e ícone de engrenagem (Configurações).
* **Área Central (Cartões dos Controles):** Ilustração limpa (SVG) dos dois Joy-Cons (L e R).
* *Desconectado:* Visual apagado com instrução curta ("Segure o botão SYNC no trilho para parear") e botão "Buscar Controles".
* *Conectado:* Destaque colorido, status "Conectado" e barra/porcentagem de bateria.


* **Barra de Ações Rápidas (Rodapé):**
* Interruptor (*Toggle*): **Layout Xbox (A/B invertidos)** vs **Layout Nintendo**.
* Botão discreto: **Desligar Controles (Sleep)**.




2. **Modal/Gaveta de Configurações:**
* **Iniciar com o Windows** (Toggle via `tauri-plugin-autostart`).
* **Minimizar para a bandeja ao fechar** (Toggle).
* **Modo de Conexão:** Seletor entre *BLE Nativo* e *WinUSB Direto* (com detector automático de dongle WinUSB e guia visual de 3 passos para configuração).
* **Deadzone dos Analógicos:** Slider simples (0% a 20%).
* **Desligamento por inatividade:** Seletor (Desativado, 5 min, 15 min, 30 min).


3. **System Tray (Bandeja do Windows):**
* Tooltip exibindo status rápido (ex: `Joy-Con L: 85% | R: 90%`).
* Menu de contexto: *Abrir JoyCon2Windows*, *Desligar Controles*, *Sair*.



---

## 6. Fases de Implementação

Execute o desenvolvimento estritamente nesta ordem, validando cada fase antes de avançar para a próxima:

### Fase 1: Fundação, Protocolo e BLE Nativo (MVP Funcional)

1. Inicializar o projeto Tauri v2 (`JoyCon2Windows`) com frontend limpo (Vite + TypeScript + Tailwind CSS).
2. Implementar `core/protocol.rs` (constantes GATT, parser dos 63 bytes, desempacotamento 12-bit, construtor de subcomandos de inicialização e sleep).
3. Implementar `core/vigem.rs` e `core/merger.rs` (unificação L+R em 1 controle Xbox 360 + troca de layout Xbox/Nintendo).
4. Implementar `transport/winrt_ble.rs` usando a crate `windows` (scan de anúncios BLE sem pareamento do SO, conexão por endereço aleatório, `ThroughputOptimized`, assinatura de `Notify`).
5. Validar a conexão simultânea de L + R e o funcionamento em jogos/testador de gamepad no Windows.

### Fase 2: Interface Polida, System Tray e Automação

1. Construir a UI minimalista (SVGs dos Joy-Cons, status de conexão, bateria em tempo real, toggle de layout, botão de sleep).
2. Configurar eventos Tauri (Backend → Frontend) para atualizar bateria e status de conexão sem polling excessivo.
3. Implementar `tauri-plugin-autostart`, `tauri-plugin-store` e o ícone na bandeja do sistema (*System Tray*) com tooltip dinâmico.
4. Adicionar o timer de desconexão por inatividade e o slider de deadzone na tela de configurações.

### Fase 3: Modo Avançado WinUSB (133 Hz)

1. Implementar detecção de dispositivos USB Bluetooth configurados com driver `WinUSB` via `nusb`.
2. Implementar `transport/winusb_hci.rs` utilizando a mesma `trait JoyConTransport`, estabelecendo a pilha BLE (HCI → L2CAP → ATT/GATT) diretamente pelo dongle dedicado com intervalo mínimo de conexão (7.5 ms / 133 Hz).
3. Adicionar o seletor de modo e o assistente visual de configuração WinUSB nas configurações do app.

---

## 7. Diretrizes para o Assistente da IDE

* **Código completo:** Nunca abrevie trechos de código com comentários como `// ... resto da implementação`. Forneça sempre arquivos ou funções completos.
* **Resiliência:** Trate desconexões inesperadas de apenas um dos Joy-Cons sem derrubar o controle virtual nem travar a aplicação (zerando apenas os inputs do lado desconectado e tentando reconectar).
* **Verificação de dependências:** Ao iniciar o app, verifique se o driver `ViGEmBus` está instalado no Windows; caso contrário, exiba um aviso amigável na interface com o link oficial para instalação.