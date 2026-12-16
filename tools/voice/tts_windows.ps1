# Doc chu thanh giong (WAV) bang giong co san cua Windows (OneCore, vd "Microsoft An" tieng Viet). Khong mo cua so nao.
param([Parameter(Mandatory)][string]$TextFile, [Parameter(Mandatory)][string]$Out, [string]$Voice = '', [string]$Lang = 'vi-VN')
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$asTask = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0]
function Await($op, [Type]$t) { $task = $asTask.MakeGenericMethod($t).Invoke($null, @($op)); $task.Wait(-1) | Out-Null; $task.Result }
[Windows.Media.SpeechSynthesis.SpeechSynthesizer, Windows.Media.SpeechSynthesis, ContentType = WindowsRuntime] | Out-Null
$all = [Windows.Media.SpeechSynthesis.SpeechSynthesizer]::AllVoices
$v = $null
if ($Voice) { $v = $all | Where-Object { $_.DisplayName -like "*$Voice*" } | Select-Object -First 1 }
if (-not $v) { $v = $all | Where-Object { $_.Language -eq $Lang } | Select-Object -First 1 }
if (-not $v) { throw "Máy chưa có giọng đọc $Lang (có: $(($all | ForEach-Object { $_.DisplayName }) -join ', '))" }
$s = New-Object Windows.Media.SpeechSynthesis.SpeechSynthesizer
$s.Voice = $v
$text = [IO.File]::ReadAllText($TextFile, [Text.Encoding]::UTF8)
$stream = Await ($s.SynthesizeTextToStreamAsync($text)) ([Windows.Media.SpeechSynthesis.SpeechSynthesisStream])
$src = [System.IO.WindowsRuntimeStreamExtensions]::AsStreamForRead($stream)
$dst = [IO.File]::Create($Out)
try { $src.CopyTo($dst) } finally { $dst.Dispose(); $src.Dispose() }
Write-Output $v.DisplayName
