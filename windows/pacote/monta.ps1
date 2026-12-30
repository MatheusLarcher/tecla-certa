# Monta o pacote do Windows em target\tecla-certa_<versão>_x64.msix, sem assinatura: quem assina é a Microsoft Store.
# Precisa do Rust, do Python 3 e do SDK do Windows.
#
# Os três nomes saem do Partner Center, depois de reservar o nome do app: a loja recusa qualquer outro valor.
# Com -Teste sai um pacote só para experimentar: corrige numa janela só, fecha sozinho e nunca vai para a loja.
param(
    [string]$Nome = "LarcherTech.TeclaCerta",
    [string]$Editor = "CN=LarcherTech",
    [string]$EditorVisivel = "LarcherTech",
    [switch]$Teste
)
$ErrorActionPreference = "Stop"
$PSNativeCommandUseErrorActionPreference = $true
Set-Location "$PSScriptRoot\..\.."
$projeto = (Get-Location).Path
$alvo = "x86_64-pc-windows-msvc"

# Sem isto, os programas prontos carregariam o caminho das pastas de quem compilou. O crt-static dispensa instalar
# a biblioteca do Visual C++ junto.
$env:RUSTFLAGS = "-C target-feature=+crt-static --remap-path-prefix=$projeto=/x --remap-path-prefix=$HOME=/x"
$opcoes = if ($Teste) { @("--features", "teste") } else { @() }
cargo build --release --locked --target $alvo -p tecla-certa-windows @opcoes
cargo build --release --locked --target $alvo -p tecla-certa-configuracoes --config 'profile.release.opt-level="s"'
$prontos = "$projeto\target\$alvo\release"
$aceita_outro_endereco = [IO.File]::ReadAllText("$prontos\tecla-certa.exe", [Text.Encoding]::Latin1).Contains("TECLA_CERTA_ENDERECO")
if ($aceita_outro_endereco -and -not $Teste) { throw "O corretor foi compilado para teste. Apague a pasta target e tente de novo." }

$pasta = "$projeto\target\msix"
if (Test-Path $pasta) { Remove-Item $pasta -Recurse }
New-Item -ItemType Directory "$pasta\imagens" | Out-Null
Copy-Item "$prontos\tecla-certa.exe", "$prontos\tecla-certa-configuracoes.exe", LICENSE, CREDITOS.md $pasta
Copy-Item windows\pacote\imagens\*.png "$pasta\imagens"
$env:PYTHONUTF8 = "1"
[Console]::OutputEncoding = [Text.Encoding]::UTF8
python ferramentas\licencas.py $alvo tecla-certa-windows tecla-certa-configuracoes | Out-File "$pasta\bibliotecas.txt" -Encoding utf8

# A loja não aceita versão que começa com 0 nem que termina sem ele: 0.1.0 vai como 1.1.0.0.
$versao = (Select-String Cargo.toml -Pattern '^version = "(.*)"').Matches[0].Groups[1].Value
$partes = $versao.Split(".")
$manifesto = New-Object xml
$manifesto.Load("$projeto\windows\pacote\AppxManifest.xml")
$manifesto.Package.Identity.Name = $Nome
# Este código especial é o que deixa o Windows 11 instalar um pacote sem assinatura.
$manifesto.Package.Identity.Publisher = if ($Teste) { "$Editor, OID.2.25.311729368913984317654407730594956997722=1" } else { $Editor }
$manifesto.Package.Identity.Version = "$([int]$partes[0] + 1).$($partes[1]).$($partes[2]).0"
$manifesto.Package.Properties.PublisherDisplayName = $EditorVisivel
$manifesto.Save("$pasta\AppxManifest.xml")

$sdk = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\makeappx.exe" |
    Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1 -ExpandProperty DirectoryName
# O índice que faz o Windows escolher o ícone do tamanho certo.
$indice = "$projeto\target\priconfig.xml"
& "$sdk\makepri.exe" createconfig /cf $indice /dq pt-BR /o
$config = New-Object xml
$config.Load($indice)
$config.resources.RemoveChild($config.resources.SelectSingleNode("packaging")) | Out-Null # um arquivo só, com todos os tamanhos
$config.Save($indice)
& "$sdk\makepri.exe" new /pr $pasta /cf $indice /of "$pasta\resources.pri" /o

$sufixo = if ($Teste) { "_teste" } else { "" }
$pacote = "$projeto\target\tecla-certa_${versao}_x64$sufixo.msix"
& "$sdk\makeappx.exe" pack /d $pasta /p $pacote /o
Get-FileHash $pacote | Format-List
