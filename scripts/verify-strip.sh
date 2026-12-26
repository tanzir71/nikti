#!/usr/bin/env bash
# Prints every leftover trace of login, Lameh servers, brand, the retired working name or secrets.
# Expected output: nothing, and exit code 0. Run from the repo root before every push.
# The handoff docs (docs/handoff, research, design) describe what was removed, so they are skipped.
set -u
cd "$(dirname "$0")/.." || exit 2

X=(--exclude-dir=.git --exclude-dir=node_modules --exclude-dir=target --exclude-dir=dist
   --exclude-dir=gen --exclude-dir=handoff --exclude-dir=research --exclude-dir=design
   --exclude=verify-strip.sh --exclude=verify-strip.ps1
   --exclude=HANDOFF.md --exclude=PROGRESS.md)
fail=0
check() { # name, then grep args
  local name="$1"; shift
  local out
  out="$(grep "$@" "${X[@]}" . 2>/dev/null)"
  if [ -n "$out" ]; then echo "== $name"; echo "$out"; fail=1; fi
}

check "brand"            -rIil 'lameh'
check "retired working name" -rnIiE 'fin[ _-]?desk'
check "clerk and keys"   -rnIiE 'clerk|pk_(live|test)_|sk_(live|test)_|custom-token|email_code|CLERK_SECRET_KEY|X_API_KEY'
check "private servers"  -rnIE 'vercel\.app|/api/desktop|desktop-bridge|BffClient|DesktopEndpoint|bff_|_bff|BFF|storage\.googleapis\.com'
check "sign-in plumbing" -rnIE 'AuthManager|AuthStatus|AuthState|AuthIdentity|auth_status|\bsign_out\b|\bsignOut\b|\bsigned_in\b|\bsignedIn\b|SignedIn|NextAction::SignIn|\bsign_in\b|auth-dialog|auth-strip|rail-account|organization_session|organizationId|organization_selected|organizationSelected'
check "account features" -rnIE 'account_documents|AccountDocument|accountSync|accountData|account_tadawul|view_analysis|ViewAnalysis|View Analysis|view-analysis'
check "deleted paths"    -rnIE 'apps/web|apps/desktop-bridge|JannaLT|standard_fonts'
check "web app services" -rnIE '\b[Vv]endo\b|vendoai|VENDO_|[Ss]entry|[Pp]ost[Hh]og|SENDGRID|GOOGLE_(PRIVATE_KEY|CLIENT_EMAIL|APPLICATION)|ANTHROPIC_API_KEY|NEXT_PUBLIC_'
check "email addresses"  -rnIE '[A-Za-z0-9._%+-]+@(lameh\.ai|gmail\.com)'
check "secret shapes"    -rnIE 'BEGIN [A-Z ]*PRIVATE KEY|eyJ[A-Za-z0-9_-]{15,}\.[A-Za-z0-9_-]{15,}\.|AKIA[0-9A-Z]{16}|AIza[0-9A-Za-z_-]{30,}|gh[pousr]_[A-Za-z0-9]{30,}'

if [ -d .git ]; then
  t="$(git ls-files | grep -iE '(^|/)\.env($|\.)|\.pem$|\.p12$|\.pfx$|debug\.log$|(^|/)\.(cursor|commandcode|agents|vercel|clerk|vendo|vscode)/' | grep -vE '^\.env\.example$')"
  [ -n "$t" ] && { echo "== tracked files that must not be tracked"; echo "$t"; fail=1; }
  a="$(git log --format='%ae%n%ce' 2>/dev/null | sort -u | grep -i 'lameh')"
  [ -n "$a" ] && { echo "== commit identities"; echo "$a"; fail=1; }
  r="$(git log --format=%H --diff-filter=A -- apps 2>/dev/null | head -1)"
  [ -n "$r" ] && { echo "== history contains the old apps folder (history was carried over)"; fail=1; }
fi

d="$(ls -d apps lameh-design-system knowledge-graph dev .agents .cursor .commandcode .vscode 2>/dev/null)"
[ -n "$d" ] && { echo "== folders that must not exist"; echo "$d"; fail=1; }
m="$(ls CODEX_*.md APPROVED_*.md VENDO_*.md BACKEND_*.md INTEGRITY_*.md KNOWLEDGE_*.md CHART_*.md RECHARTS3_*.md TANZIR_*.md UI_REWORK_*.md 2>/dev/null)"
[ -n "$m" ] && { echo "== root files that must not exist"; echo "$m"; fail=1; }

exit $fail
