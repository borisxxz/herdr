# Run only the cleanup functions on synthetic directories. Never install Herdr,
# write PATH, create junctions or delete an actual release.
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
        $node.Name -in @('Remove-OldReleases', 'Test-PrunableHerdrRelease', 'Test-HerdrPackageLayout', 'Remove-InstallArtifact', 'Test-RegularDirectory', 'Test-RegularFile')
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
    $warnings = [Collections.Generic.List[string]]::new()
    function Write-WarningStep([string]$Message) { $warnings.Add($Message) }
    function Add-TestArtifact([string]$Kind, [string]$File) {
        $name = ".$Kind.0.0.3-$triple.$([guid]::NewGuid().ToString('N'))"
        $dir = New-Item -ItemType Directory -Path (Join-Path $root $name)
        New-Item -ItemType File -Path (Join-Path $dir.FullName $File) -Force | Out-Null
        return $dir.FullName
    }
    $priorBackup = Add-TestArtifact 'backup' 'herdr.exe'
    $priorStaging = Add-TestArtifact 'staging' 'conpty\conpty.dll'
    $repairedBackup = Add-TestArtifact 'backup' 'herdr.exe'
    $partial = Add-TestArtifact 'staging' 'conpty\x64\OpenConsole.exe'
    $custom = Add-TestArtifact 'backup' 'data\notes.txt'
    $unexpected = Add-TestArtifact 'staging' 'conpty\arm64\custom.ini'
    foreach ($path in @($repairedBackup, $partial, $custom, $unexpected)) {
        Remove-InstallArtifact -ReleasesDir $root -Path $path -TimeoutMilliseconds 100
    }
    foreach ($path in @($repairedBackup, $partial)) {
        if (Test-Path -LiteralPath $path) { throw "Failed to remove owned artifact $path ($warnings)" }
    }
    if ($warnings.Count -ne 2) { throw "Unexpected cleanup warnings: $warnings" }
    foreach ($path in @($priorBackup, $priorStaging, $custom, $unexpected)) {
        if (-not (Get-ChildItem -LiteralPath $path -Force -Recurse -File)) { throw "Lost data at $path" }
    }
    foreach ($path in @($new, $old, (Join-Path $root '.staging.notes'), (Join-Path $new (Split-Path $priorBackup -Leaf)))) {
        try {
            Remove-InstallArtifact -ReleasesDir $root -Path $path -TimeoutMilliseconds 0
            throw "Accepted invalid cleanup path $path"
        } catch {
            if ($_.Exception.Message -notlike 'Invalid temporary release path:*') { throw }
        }
    }
    Write-Output 'Windows installer retention and temporary artifact checks passed.'
} finally {
    $actual = Get-Item -LiteralPath $root -Force
    if ($actual.FullName -eq $fixture.FullName -and $actual.Parent.FullName -eq [IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\') -and
        $actual.Name -match '^herdr-retain-[0-9a-f]{32}$' -and -not ($actual.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        Remove-Item -LiteralPath $actual.FullName -Force -Recurse
    }
}
