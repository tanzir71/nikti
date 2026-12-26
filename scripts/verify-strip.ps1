# Prints every leftover trace of login, Lameh servers, brand, the retired working name or secrets.
# Expected output: nothing, and exit code 0. Run from anywhere:  pwsh scripts/verify-strip.ps1
# The handoff docs (docs/handoff, research, design) describe what was removed, so they are skipped.
$ErrorActionPreference = 'SilentlyContinue'
Set-Location (Join-Path $PSScriptRoot '..')

$skipDirs  = '[\\/](\.git|node_modules|target|dist|gen|handoff|research|design)[\\/]'
$skipFiles = @('verify-strip.sh','verify-strip.ps1','HANDOFF.md','PROGRESS.md')
$binary    = '\.(png|jpg|jpeg|gif|ico|icns|pdf|zip|ttf|otf|woff2?|sqlite|exe|dll|wasm|xlsx|docx|pptx)$'

$files = Get-ChildItem -Recurse -File -Force |
  Where-Object { $_.FullName -notmatch $skipDirs -and $skipFiles -notcontains $_.Name -and $_.Name -notmatch $binary }

$fail = $false
function Check([string]$name, [string]$pattern, [switch]$CaseSensitive) {
  $hits = $script:files | Select-String -Pattern $pattern -CaseSensitive:$CaseSensitive
  if ($hits) {
    "== $name"
    $hits | ForEach-Object { "{0}:{1}: {2}" -f (Resolve-Path -Relative $_.Path), $_.LineNumber, $_.Line.Trim() }
    $script:fail = $true
  }
}

Check 'brand'            'lameh'
Check 'retired working name' 'fin[ _-]?desk'
Check 'clerk and keys'   'clerk|pk_(live|test)_|sk_(live|test)_|custom-token|email_code|CLERK_SECRET_KEY|X_API_KEY'
Check 'private servers'  'vercel\.app|/api/desktop|desktop-bridge|BffClient|DesktopEndpoint|bff_|_bff|BFF|storage\.googleapis\.com' -CaseSensitive
Check 'sign-in plumbing' 'AuthManager|AuthStatus|AuthState|AuthIdentity|auth_status|\bsign_out\b|\bsignOut\b|\bsigned_in\b|\bsignedIn\b|SignedIn|NextAction::SignIn|\bsign_in\b|auth-dialog|auth-strip|rail-account|organization_session|organizationId|organization_selected|organizationSelected' -CaseSensitive
Check 'account features' 'account_documents|AccountDocument|accountSync|accountData|account_tadawul|view_analysis|ViewAnalysis|View Analysis|view-analysis' -CaseSensitive
Check 'deleted paths'    'apps/web|apps/desktop-bridge|JannaLT|standard_fonts' -CaseSensitive
Check 'web app services' '\b[Vv]endo\b|vendoai|VENDO_|[Ss]entry|[Pp]ost[Hh]og|SENDGRID|GOOGLE_(PRIVATE_KEY|CLIENT_EMAIL|APPLICATION)|ANTHROPIC_API_KEY|NEXT_PUBLIC_' -CaseSensitive
Check 'email addresses'  '[A-Za-z0-9._%+-]+@(lameh\.ai|gmail\.com)'
Check 'secret shapes'    'BEGIN [A-Z ]*PRIVATE KEY|eyJ[A-Za-z0-9_-]{15,}\.[A-Za-z0-9_-]{15,}\.|AKIA[0-9A-Z]{16}|AIza[0-9A-Za-z_-]{30,}|gh[pousr]_[A-Za-z0-9]{30,}' -CaseSensitive

if (Test-Path .git) {
  $tracked = git ls-files | Where-Object {
    $_ -match '(^|/)\.env($|\.)|\.pem$|\.p12$|\.pfx$|debug\.log$|(^|/)\.(cursor|commandcode|agents|vercel|clerk|vendo|vscode)/' -and $_ -ne '.env.example'
  }
  if ($tracked) { '== tracked files that must not be tracked'; $tracked; $fail = $true }
  $ids = git log --format='%ae%n%ce' | Sort-Object -Unique | Where-Object { $_ -match 'lameh' }
  if ($ids) { '== commit identities'; $ids; $fail = $true }
  $old = git log --format=%H --diff-filter=A -- apps | Select-Object -First 1
  if ($old) { '== history contains the old apps folder (history was carried over)'; $fail = $true }
}

$dirs = 'apps','lameh-design-system','knowledge-graph','dev','.agents','.cursor','.commandcode','.vscode' | Where-Object { Test-Path $_ }
if ($dirs) { '== folders that must not exist'; $dirs; $fail = $true }
$rootPatterns = 'CODEX_*.md','APPROVED_*.md','VENDO_*.md','BACKEND_*.md','INTEGRITY_*.md','KNOWLEDGE_*.md','CHART_*.md','RECHARTS3_*.md','TANZIR_*.md','UI_REWORK_*.md'
$roots = Get-ChildItem -File -Name | Where-Object { $n = $_; $rootPatterns | Where-Object { $n -like $_ } }
if ($roots) { '== root files that must not exist'; $roots; $fail = $true }

if ($fail) { exit 1 } else { exit 0 }
