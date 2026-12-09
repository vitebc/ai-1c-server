<#
.SYNOPSIS
    Генерирует JWT в формате формы 1С — тот же, что выдаёт OpenCode Gateway
    на POST /api/auth/login (src/opencode/gateway.rs, gateway_auth_login).

.DESCRIPTION
    Claims:
      iss = "1c-ai-chat"
      aud = ["mcp"]
      sub = <login>            (логин пользователя 1С)
      iat = now - 60           (нюанс платформы 8.3.27: iat обязателен,
                                значение «сейчас» даёт HTTP 402 — ставим запас)
      exp = now + ttl          (по умолчанию 8 часов, как у формы 1С)
      base    = <имя базы>     (опционально)
      base_url = <адрес публикации> (опционально)

    Подпись: HS256, секрет — server_settings.jwt_secret (или -Secret / $env:JWT_SECRET).

.PARAMETER Login
    Логин пользователя 1С (попадёт в claim sub). Обязателен.

.PARAMETER Base
    Имя базы из реестра серверов OpenCode (claim base). Опционально.

.PARAMETER BaseUrl
    Адрес публикации базы, как в мапе backend/bases.conf / ONEC_BASES (claim base_url).
    Опционально.

.PARAMETER Secret
    Секрет подписи HS256. По умолчанию берётся из переменной окружения JWT_SECRET.
    Значение по умолчанию — server_settings.jwt_secret из БД админки.

.PARAMETER TtlSecs
    Время жизни токена в секундах (по умолчанию 28800 = 8 часов).

.PARAMETER Quiet
    Выводить только сам токен (удобно для подстановки в curl/Invoke-RestMethod).

.EXAMPLE
    # Токен для входа в базу «glavnaya» от пользователя «Иванов»
    .\generate-onec-jwt.ps1 -Login "Иванов" -Base "glavnaya" `
        -BaseUrl "http://srv:8680/base" -Secret "<jwt_secret>"

.EXAMPLE
    # Только токен в stdout, чтобы сразу подставить в запрос
    $t = .\generate-onec-jwt.ps1 -Login "Иванов" -Quiet
    Invoke-RestMethod -Uri "http://localhost:9020/api/auth/me" `
        -Headers @{ Authorization = "Bearer $t" }

.NOTES
    Проверить выпущенный токен можно через GET /api/auth/me шлюза OpenCode
    (:9020 prod / :9025 dev) или пробой {base_url}/hs/mcp/health с Bearer-токеном.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$Login,

    [string]$Base = "",

    [string]$BaseUrl = "",

    [string]$Secret = $env:JWT_SECRET,

    [int]$TtlSecs = 28800,

    [switch]$Quiet
)

$ErrorActionPreference = 'Stop'

if ([string]::IsNullOrWhiteSpace($Secret)) {
    throw "Не задан секрет подписи. Укажите -Secret или экспортируйте переменную окружения JWT_SECRET."
}

# ─── Base64Url: без padding, + -> -, / -> _ ───────────────────────────────
function ConvertTo-Base64Url {
    param([byte[]]$Bytes)
    [Convert]::ToBase64String($Bytes).TrimEnd('=').Replace('+', '-').Replace('/', '_')
}

# ─── HMAC-SHA256 → base64url ──────────────────────────────────────────────
function Get-HmacSha256Base64Url {
    param([string]$Data, [string]$Key)
    $hmac = [System.Security.Cryptography.HMACSHA256]::new(
        [System.Text.Encoding]::UTF8.GetBytes($Key))
    try {
        $sig = $hmac.ComputeHash([System.Text.Encoding]::UTF8.GetBytes($Data))
    } finally {
        $hmac.Dispose()
    }
    ConvertTo-Base64Url -Bytes $sig
}

# ─── Claims (порядок и формат как в gateway_auth_login) ───────────────────
$now = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()

$claims = [ordered]@{
    iss = "1c-ai-chat"
    aud = @("mcp")
    sub = $Login.Trim()
    iat = $now - 60
    exp = $now + $TtlSecs
}
if (-not [string]::IsNullOrWhiteSpace($Base))    { $claims['base']     = $Base }
if (-not [string]::IsNullOrWhiteSpace($BaseUrl)) { $claims['base_url'] = $BaseUrl }

# ─── Ручная сборка JSON (детерминированный формат, PS 5.1 и 7+) ──────────
function ConvertTo-JsonString {
    param([string]$Value)
    '"' + $Value.Replace('\', '\\').Replace('"', '\"') + '"'
}

$parts = [System.Collections.Generic.List[string]]::new()
foreach ($key in $claims.Keys) {
    $value = $claims[$key]
    if ($value -is [array]) {
        $items = ($value | ForEach-Object { ConvertTo-JsonString ([string]$_) }) -join ','
        $parts.Add((ConvertTo-JsonString $key) + ':[' + $items + ']')
    }
    elseif ($value -is [int] -or $value -is [long]) {
        $parts.Add((ConvertTo-JsonString $key) + ':' + $value)
    }
    else {
        $parts.Add((ConvertTo-JsonString $key) + ':' + (ConvertTo-JsonString ([string]$value)))
    }
}
$payloadJson = '{' + ($parts -join ',') + '}'

$headerJson = '{"alg":"HS256","typ":"JWT"}'

# ─── Сборка и подпись токена ──────────────────────────────────────────────
$headerB64   = ConvertTo-Base64Url ([System.Text.Encoding]::UTF8.GetBytes($headerJson))
$payloadB64  = ConvertTo-Base64Url ([System.Text.Encoding]::UTF8.GetBytes($payloadJson))
$signingInput = "$headerB64.$payloadB64"
$signature   = Get-HmacSha256Base64Url -Data $signingInput -Key $Secret
$token       = "$signingInput.$signature"

if ($Quiet) {
    Write-Output $token
    return
}

Write-Host "JWT (HS256, iss=1c-ai-chat, aud=mcp):" -ForegroundColor Cyan
Write-Host $token
Write-Host ""
Write-Host "sub      : $($claims.sub)"
Write-Host "iat      : $($claims.iat)  (now - 60)"
Write-Host "exp      : $($claims.exp)  (+$TtlSecs сек = $(Get-Date -Date ([DateTimeOffset]::FromUnixTimeSeconds($claims.exp)).LocalDateTime -Format 'yyyy-MM-dd HH:mm:ss'))"
if ($Base)    { Write-Host "base     : $Base" }
if ($BaseUrl) { Write-Host "base_url : $BaseUrl" }
Write-Host ""
Write-Host "Проверка: GET /api/auth/me шлюза OpenCode (:9020 prod / :9025 dev)" -ForegroundColor DarkGray