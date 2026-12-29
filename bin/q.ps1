# q for PowerShell, which runs this file before q.cmd: it gives a .cmd an argument such as (a)|b without quotes, and cmd.exe
# then reads the pipe (KIT-T2583). Which program runs is decided as in q.cmd.
#
# PowerShell changes some words before a script or a program gets them. Each is put back: a list a,b is one word again, a lone
# -- is kept, and quotes and empty words reach the program.

$called = $MyInvocation
$words = @(foreach ($word in $args) { if ($word -is [array]) { $word -join ',' } else { , $word } })

if ($called.Line -match '(^|\s)--(\s|$)') {
  $typed = [Management.Automation.Language.Parser]::ParseInput($called.Line, [ref]$null, [ref]$null)
  $call = $typed.Find({ param($node) $node -is [Management.Automation.Language.CommandAst] -and $node.Extent.StartOffset -eq $called.OffsetInLine - 1 }, $true)
  if ($call) {
    $at = @($call.CommandElements | ForEach-Object { $_.Extent.Text }).IndexOf('--') - 1
    if ($at -ge 0) { $words = @($words | Select-Object -First $at) + '--' + @($words | Select-Object -Skip $at) }
  }
}

$legacy = -not (Get-Variable PSNativeCommandArgumentPassing -ErrorAction Ignore) -or $PSNativeCommandArgumentPassing -eq 'Legacy'
if ($legacy) {
  $words = @(foreach ($word in $words) {
    if ($word -isnot [string]) { $word; continue }
    if ($word -eq '') { '""'; continue }
    $word = $word -replace '(\\*)"', '$1$1\"'
    if ($word -match '\s') { $word -replace '(\\+)$', '$1$1' } else { $word }
  })
}

$script = 'scripts/q.mjs'
$target = Join-Path (Split-Path $PSScriptRoot) $script
$claude = if ($env:CLAUDE_HOME) { $env:CLAUDE_HOME } else { Join-Path $env:USERPROFILE '.claude' }
$runtime = if ($env:CLAUDE_KIT_RUNTIME) { $env:CLAUDE_KIT_RUNTIME } else { Join-Path $claude 'claude-kit-runtime' }
$current = Join-Path $runtime 'current'
$program = Join-Path $current 'bin/kit-q.exe'

if ($env:CLAUDE_KIT_LIVE -ne '1') {
  if (Test-Path -LiteralPath $program) {
    & $program @words
    exit $LASTEXITCODE
  }
  $published = Join-Path $current $script
  if (Test-Path -LiteralPath $published) { $target = $published }
}
& node $target @words
exit $LASTEXITCODE
