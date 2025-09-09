# PowerShell script to rename Xiletrade to Agora across the codebase

$rootPath = Get-Location

# Define file patterns to process
$filePatterns = @(
    "*.cs",
    "*.xaml",
    "*.xaml.cs",
    "*.json",
    "*.xml",
    "*.resx",
    "*.md"
)

# Replacements to make
$replacements = @(
    @{Pattern = "Xiletrade"; Replacement = "Agora"},
    @{Pattern = "xiletrade"; Replacement = "agora"},
    @{Pattern = "XileTrade"; Replacement = "Agora"},
    @{Pattern = "XILETRADE"; Replacement = "AGORA"}
)

# Exclude patterns for URLs and specific references that should not change
$excludePatterns = @(
    "github.com/Sweigh/Agora",  # Already updated
    "raw.githubusercontent.com/Sweigh/Agora"  # Already updated
)

# Counter for changes
$totalChanges = 0

# Process each file pattern
foreach ($pattern in $filePatterns) {
    Write-Host "Processing $pattern files..." -ForegroundColor Cyan
    
    $files = Get-ChildItem -Path $rootPath -Filter $pattern -Recurse -File | 
             Where-Object { 
                 $_.FullName -notmatch "\\bin\\" -and 
                 $_.FullName -notmatch "\\obj\\" -and
                 $_.FullName -notmatch "\\publish\\" -and
                 $_.FullName -notmatch "\\.git\\" -and
                 $_.FullName -notmatch "rename_to_agora.ps1"
             }
    
    foreach ($file in $files) {
        $content = Get-Content $file.FullName -Raw -ErrorAction SilentlyContinue
        
        if ($null -eq $content) {
            continue
        }
        
        $originalContent = $content
        $fileChanged = $false
        
        # Apply each replacement
        foreach ($replacement in $replacements) {
            if ($content -match $replacement.Pattern) {
                # Check if this is an excluded pattern
                $shouldReplace = $true
                foreach ($exclude in $excludePatterns) {
                    if ($content -match $exclude) {
                        $shouldReplace = $false
                        break
                    }
                }
                
                if ($shouldReplace) {
                    $content = $content -replace $replacement.Pattern, $replacement.Replacement
                    $fileChanged = $true
                }
            }
        }
        
        # Save the file if it was changed
        if ($fileChanged) {
            Set-Content -Path $file.FullName -Value $content -NoNewline
            Write-Host "  Updated: $($file.FullName)" -ForegroundColor Green
            $totalChanges++
        }
    }
}

Write-Host "`nTotal files updated: $totalChanges" -ForegroundColor Yellow
Write-Host "Renaming complete!" -ForegroundColor Green