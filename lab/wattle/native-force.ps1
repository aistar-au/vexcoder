$ErrorActionPreference='Stop'
$r=$PSScriptRoot
$env:Path="$HOME\.cargo\bin;$HOME\AppData\Local\Programs\Python\Python314;"+$env:Path
Set-Location $r
$env:Path+=';C:\Program Files\Git\usr\bin'
$env:PYTHONUTF8='1'
$env:GIT_CONFIG_COUNT='2'
$env:GIT_CONFIG_KEY_0='core.autocrlf'
$env:GIT_CONFIG_VALUE_0='false'
$env:GIT_CONFIG_KEY_1='core.longpaths'
$env:GIT_CONFIG_VALUE_1='true'
$env:CARGO_BUILD_JOBS='2'
$env:CARGO_PROFILE_TEST_DEBUG='0'
$env:CARGO_PROFILE_DEV_DEBUG='0'
$env:RUSTUP_HOME="$HOME\.rustup"
$env:CARGO_HOME="$HOME\.cargo"
$env:NO_PROXY='127.0.0.1,localhost'
$env:TEMP="$r\tmp"
$env:TMP=$env:TEMP
if(!(Test-Path tmp)){[void](mkdir tmp)}

$env:PYTHONIOENCODING='utf-8'

$env:VEX_FORCE_MUTATING_TURN = "1"
Write-Output "Waiting for native queue to finish"
do {
 try {$lock=[IO.File]::Open("$r\native.lock","OpenOrCreate","ReadWrite","None")}
 catch [IO.IOException] {Start-Sleep -Seconds 4}
} until ($lock)
try {
 if (!(Test-Path 'gpu-handoff.ok')) {throw 'Review CUDA handoff'}
 $ErrorActionPreference='Continue'
 python.exe -IB -X utf8 -u native_force_jobs.py *>> force-queue.log
 if($LASTEXITCODE){throw 'Review force-queue.log'}
} finally {$lock.Dispose()}
