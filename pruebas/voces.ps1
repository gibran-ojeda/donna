# Genera las voces sintéticas de las pruebas, con las voces que trae Windows.
param([string]$Carpeta)
Add-Type -AssemblyName System.Speech
New-Item -ItemType Directory -Force $Carpeta | Out-Null
$formato = New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo(16000, 'Sixteen', 'Mono')
$es = 'Microsoft Sabina Desktop'
$en = 'Microsoft Zira Desktop'
$dialogo = @(
    @($es, 'Buenos días a todos, hoy revisamos el avance del proyecto.'),
    @($en, 'Thank you. I would like to talk about the budget for next quarter. We need three more people on the team.'),
    @($es, 'De acuerdo, entonces la entrega queda para el viernes a las cuatro de la tarde.'),
    @($en, 'Perfect, I will send the report tomorrow morning.')
)
$voz = New-Object System.Speech.Synthesis.SpeechSynthesizer
$voz.SetOutputToWaveFile((Join-Path $Carpeta 'bilingue.wav'), $formato)
$texto = New-Object System.Speech.Synthesis.PromptBuilder
foreach ($turno in $dialogo) {
    $texto.StartVoice($turno[0])
    $texto.AppendText($turno[1])
    $texto.EndVoice()
    $texto.AppendBreak([TimeSpan]::FromMilliseconds(900))
}
$voz.Speak($texto)
$voz.Dispose()
