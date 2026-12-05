//! Localization table ported from `LanguageManager`.

/// (key, pt-BR, en-US, es-ES)
const TABLE: &[(&str, &str, &str, &str)] = &[
    ("Minimize", "Minimizar", "Minimize", "Minimizar"),
    (
        "MaximizeRestore",
        "Maximizar ou restaurar",
        "Maximize or restore",
        "Maximizar o restaurar",
    ),
    ("Close", "Fechar", "Close", "Cerrar"),
    ("OpenSettings", "Abrir configurações", "Open settings", "Abrir ajustes"),
    (
        "ConnectController",
        "Nenhum controle conectado. Conecte um controle e pressione qualquer botão para começar.",
        "No controller connected. Connect a controller and press any button to get started.",
        "No hay ningún mando conectado. Conecta un mando y pulsa cualquier botón para empezar.",
    ),
    ("PrecisionTest", "Teste de Precisão", "Precision Test", "Prueba de precisión"),
    (
        "CircularityTest",
        "Teste de Circularidade",
        "Circularity Test",
        "Prueba de circularidad",
    ),
    ("StopTest", "Parar Teste", "Stop Test", "Detener prueba"),
    ("Vibration", "Vibração", "Vibration", "Vibración"),
    ("OneSecond", "1 segundo", "1 second", "1 segundo"),
    (
        "VibrationIntensityA11y",
        "Intensidade de vibração",
        "Vibration intensity",
        "Intensidad de vibración",
    ),
    ("Left", "Esquerdo", "Left", "Izquierdo"),
    ("Right", "Direito", "Right", "Derecho"),
    ("Both", "Ambos", "Both", "Ambos"),
    ("Continuous", "Contínua", "Continuous", "Continua"),
    ("Stop", "Parar", "Stop", "Detener"),
    ("Connection", "Conexão:", "Connection:", "Conexión:"),
    ("ConnectionTypeA11y", "Tipo de conexão", "Connection type", "Tipo de conexión"),
    ("Battery", "Bateria:", "Battery:", "Batería:"),
    (
        "ButtonCombinations",
        "Combinações de botões",
        "Button combinations",
        "Combinaciones de botones",
    ),
    (
        "VibrationIntensity",
        "Intensidade da Vibração",
        "Vibration Intensity",
        "Intensidad de la vibración",
    ),
    (
        "VibrationIntensityHelp",
        "Aumenta ou reduz o nível.",
        "Increases or decreases the level.",
        "Aumenta o reduce el nivel.",
    ),
    ("ConnectionMode", "Modo de Conexão", "Connection Mode", "Modo de conexión"),
    ("HoldTwoSeconds", "segure por 2 s", "hold for 2 s", "mantén 2 s"),
    (
        "ConnectionModeHelp",
        "Alterna o modo do controle.",
        "Switches the controller mode.",
        "Cambia el modo del mando.",
    ),
    ("StickDeadzone", "Zona Morta dos Sticks", "Stick Deadzone", "Zona muerta de los sticks"),
    (
        "StickDeadzoneHelp",
        "Alterna a zona morta zero.",
        "Toggles zero deadzone.",
        "Activa o desactiva la zona muerta cero.",
    ),
    ("SwapLayout", "Alternar Layout ABXY", "Switch ABXY Layout", "Cambiar distribución ABXY"),
    ("SwapLayoutHelp", "Troca A↔B e X↔Y.", "Swaps A↔B and X↔Y.", "Intercambia A↔B y X↔Y."),
    ("TurboHelp", "Liga ou desliga a repetição.", "Turns button repeat on or off.", "Activa o desactiva la repetición."),
    ("Back", "←  Voltar", "←  Back", "←  Volver"),
    ("Settings", "Configurações", "Settings", "Ajustes"),
    ("Appearance", "Aparência", "Appearance", "Apariencia"),
    ("ApplicationTheme", "Tema da aplicação", "Application theme", "Tema de la aplicación"),
    (
        "ApplicationThemeHelp",
        "Escolha as cores usadas na interface e no controle.",
        "Choose the colors used by the interface and controller.",
        "Elige los colores de la interfaz y del mando.",
    ),
    ("Language", "Idioma", "Language", "Idioma"),
    (
        "LanguageHelp",
        "Escolha o idioma usado no Nova Linux.",
        "Choose the language used by Nova Linux.",
        "Elige el idioma de Nova Linux.",
    ),
    ("LanguageA11y", "Idioma da aplicação", "Application language", "Idioma de la aplicación"),
    ("Controller", "Controle", "Controller", "Mando"),
    ("Consulting", "consultando", "checking", "consultando"),
    ("Active", "ativo", "active", "activo"),
    ("NoController", "sem controle", "no controller", "sin mando"),
    ("ApiError", "erro de API", "API error", "error de API"),
    ("NoControllersConnected", "Nenhum controle conectado", "No controllers connected", "Ningún mando conectado"),
    ("OneControllerConnected", "1 controle conectado", "1 controller connected", "1 mando conectado"),
    ("ManyControllersConnected", "{0} controles conectados", "{0} controllers connected", "{0} mandos conectados"),
    ("OpenNovaHub", "Abrir Nova Linux", "Open Nova Linux", "Abrir Nova Linux"),
    ("Exit", "Sair", "Exit", "Salir"),
    ("UsbCable", "Cabo USB", "USB cable", "Cable USB"),
    ("ConnectionIdentification", "Identificação da conexão", "Connection identification", "Identificación de la conexión"),
    (
        "NoActiveSession",
        "O controle não está em uma sessão ativa.",
        "The controller does not have an active session.",
        "El mando no tiene una sesión activa.",
    ),
    (
        "UnableOpenBrowser",
        "Não foi possível abrir o navegador: {0}",
        "Could not open the browser: {0}",
        "No se pudo abrir el navegador: {0}",
    ),
    ("LinuxOnly", "Versão Linux do NovaHub.", "Linux build of NovaHub.", "Versión Linux de NovaHub."),
    (
        "ReadOnly",
        "Somente leitura: nada é escrito no controle.",
        "Read-only: nothing is written to the controller.",
        "Solo lectura: no se escribe nada en el mando.",
    ),
    (
        "ProbeHint",
        "Conecte o controle por USB ou 2,4 GHz e pressione qualquer botão.",
        "Connect the controller over USB or 2.4 GHz and press a button.",
        "Conecta el mando por USB o 2,4 GHz y pulsa cualquier botón.",
    ),
    (
        "VibrationUnavailable",
        "Vibração não disponível neste dispositivo.",
        "Vibration not available on this device.",
        "Vibración no disponible en este dispositivo.",
    ),
];

pub fn t<'a>(language: &str, key: &'a str) -> &'a str {
    for (name, portuguese, english, spanish) in TABLE {
        if *name == key {
            return match language {
                "en-US" => english,
                "es-ES" => spanish,
                _ => portuguese,
            };
        }
    }
    key
}

pub fn language_name(language: &str) -> &'static str {
    match language {
        "en-US" => "English",
        "es-ES" => "Español",
        _ => "Português (Brasil)",
    }
}

pub fn languages() -> [(&'static str, &'static str); 3] {
    [
        ("pt-BR", "Português (Brasil)"),
        ("en-US", "English"),
        ("es-ES", "Español"),
    ]
}
