# Run the pruning functions on synthetic directories without installing Herdr,
# writing PATH, creating junctions or deleting any release via the installer.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$tokens = $errors = $null
$ast = [System.Management.Automation.Language.Parser]::ParseFile(
    (Resolve-Path -LiteralPath "$PSScriptRoot\..\distribution\install.ps1").Path,
    [ref]$tokens, [ref]$errors
)
if ($errors.Count) { throw ($errors | Out-String) }
foreach ($definition in $ast.FindAll({
    param($node)
    $node -is [System.Management.Automation.Language.FunctionDefinitionAst] -and
        $node.Name -in @('Remove-OldReleases', 'Test-PrunableHerdrRelease', 'Test-RegularDirectory', 'Test-RegularFile')
}, $true)) {
    . ([scriptblock]::Create($definition.Extent.Text))
}

$root = Join-Path ([IO.Path]::GetTempPath()) ("herdr-retain-" + [guid]::NewGuid().ToString('N'))
$fixture = New-Item -ItemType Directory -Path $root
$triple = 'x86_64-pc-windows-msvc'
function Add-TestRelease([string]$Identity, [int]$Age, [string]$Extra = '') {
    $dir = New-Item -ItemType Directory -Path (Join-Path $root "$Identity-$triple")
    New-Item -ItemType File -Path (Join-Path $dir.FullName 'herdr.exe') | Out-Null
    if ($Extra) {
        New-Item -ItemType File -Path (Join-Path $dir.FullName $Extra) -Force | Out-Null
    }
    $dir.LastWriteTimeUtc = [datetime]::UtcNow.AddDays(-$Age)
    return $dir.FullName
}

function Assert-Pruned([string]$Active, [int]$Keep, [string[]]$Expected) {
    $removed = [Collections.Generic.List[string]]::new()
    function Remove-Item {
        [CmdletBinding()]
        param([string]$LiteralPath, [switch]$Recurse, [switch]$Force)
        $removed.Add($LiteralPath)
    }
    Remove-OldReleases -ReleasesDir $root -CurrentReleaseDir $Active -Keep $Keep
    if ((@($removed | Sort-Object) -join '|') -ne (@($Expected | Sort-Object) -join '|')) {
        throw "Retain $Keep with $Active expected [$Expected], got [$removed]"
    }
}

try {
    $old = Add-TestRelease '0.0.1' 3
    $mid = Add-TestRelease '0.0.2-preview.test' 2
    $new = Add-TestRelease '0.0.3' 1
    New-Item -ItemType File -Path (Join-Path $mid 'conpty\x64\OpenConsole.exe') -Force | Out-Null
    New-Item -ItemType File -Path (Join-Path $mid 'THIRD-PARTY-NOTICES\Microsoft.Windows.Console.ConPTY-NOTICE.md') -Force | Out-Null
    (Get-Item -LiteralPath $mid).LastWriteTimeUtc = [datetime]::UtcNow.AddDays(-2)
    Assert-Pruned (Join-Path $root 'missing') 1 @()
    Assert-Pruned $fixture.Parent.FullName 1 @()
    Assert-Pruned $old 1 @($mid, $new)
    Assert-Pruned $mid 2 @($old)
    Assert-Pruned $new 2 @($old)
    Assert-Pruned $new 0 @()
    Assert-Pruned $old 3 @()

    New-Item -ItemType Directory -Path (Join-Path $root 'my-notes') | Out-Null
    New-Item -ItemType Directory -Path (Join-Path $root "empty-$triple") | Out-Null
    Add-TestRelease '.backup.test' 6 | Out-Null
    Add-TestRelease '.staging.test' 6 | Out-Null
    Add-TestRelease '0.0.4' 0 'herdr.portable' | Out-Null
    Add-TestRelease '0.0.5' 5 'data\config.toml' | Out-Null
    Add-TestRelease '0.0.6' 5 'conpty\x64\notes.txt' | Out-Null
    Assert-Pruned $new 1 @($old, $mid)
    Assert-Pruned $old 2 @($mid)
    Write-Output 'Windows installer retention checks passed.'
} finally {
    $actual = Get-Item -LiteralPath $root -Force
    if ($actual.FullName -eq $fixture.FullName -and $actual.Parent.FullName -eq [IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\') -and
        $actual.Name -match '^herdr-retain-[0-9a-f]{32}$' -and -not ($actual.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        Remove-Item -LiteralPath $actual.FullName -Force -Recurse
    }
}
