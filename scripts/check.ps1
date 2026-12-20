# ==============================================================================
# SnifferEngine Local CI Pre-flight Quality Verification Script (PowerShell)
# ==============================================================================
# Run this script before pushing to guarantee that CI will pass on all platforms.
# ==============================================================================

$ErrorActionPreference = "Stop"

function Print-Header {
    param([string]$Title)
    Write-Host "`n========================================================" -ForegroundColor Cyan
    Write-Host " $Title" -ForegroundColor Cyan
    Write-Host "========================================================" -ForegroundColor Cyan
}

$startTime = Get-Date

try {
    # 1. Engine Architecture Purity (shared rule set with scripts/purity_gate.sh)
    Print-Header -Title "1/8: Checking Engine Architecture Purity (no launcher leaks)"

    function Find-EnginePurityViolations {
        param(
            [string[]]$Tokens,
            [string[]]$Layers
        )
        $violations = @()
        foreach ($token in $Tokens) {
            foreach ($layer in $Layers) {
                $files = Get-ChildItem -Path $layer -Recurse -File -ErrorAction SilentlyContinue
                $hits = $files | Select-String -Pattern $token -ErrorAction SilentlyContinue
                foreach ($hit in $hits) {
                    $violations += "$($hit.Path):$($hit.LineNumber): [$token] $($hit.Line.Trim())"
                }
            }
        }
        return $violations
    }

    # Group A: launcher identities and launcher plugin IPC channel names —
    # banned everywhere in engine code, platform crates included.
    $groupA = Find-EnginePurityViolations -Tokens @("app_drawer", "dock\.", "dock_app", "app_item_") -Layers @("crates", "framework")
    # Group B: host-owned concepts (e.g. the app-icon scheme) banned in the
    # generic engine layers; tests may reference retired names on purpose.
    $groupB = Find-EnginePurityViolations -Tokens @("page_indicator_container", "app-icon") -Layers @(
        "crates\sniffer_core\src",
        "crates\sniffer_render\src",
        "crates\sniffer_plugin\src",
        "crates\sniffer_pkg\src",
        "crates\sniffer_engine\src",
        "packages",
        "framework"
    )
    if ($groupA -or $groupB) {
        if ($groupA) { $groupA | ForEach-Object { Write-Host $_ -ForegroundColor Red } }
        if ($groupB) { $groupB | ForEach-Object { Write-Host $_ -ForegroundColor Red } }
        throw "Engine architecture purity gate failed (see violations above)!"
    }
    Write-Host "[OK] Engine purity verified: no launcher-specific references in engine layers." -ForegroundColor Green

    # 2. Code Formatting
    Print-Header -Title "2/8: Checking Code Formatting (cargo fmt)"
    cargo fmt --all --check
    Write-Host "[OK] Code formatting is clean." -ForegroundColor Green

    # 3. Framework JavaScript Syntax & Bundle Drift
    Print-Header -Title "3/8: Checking Framework JavaScript Syntax & Bundle Drift"
    if (Get-Command node -ErrorAction SilentlyContinue) {
        Get-ChildItem framework/*.js | ForEach-Object {
            node --check $_.FullName
            if ($LASTEXITCODE -ne 0) {
                throw "node --check failed for $($_.Name)"
            }
        }
        node scripts/build_framework.mjs --check
        if ($LASTEXITCODE -ne 0) {
            throw "framework/sniffer_ui.js is out of date; run node scripts/build_framework.mjs"
        }
        node scripts/check_framework_types.mjs
        if ($LASTEXITCODE -ne 0) {
            throw "framework/types.d.ts is out of sync with framework/*.js exports"
        }
        Write-Host "[OK] Framework JavaScript syntax, bundle and types.d.ts are clean." -ForegroundColor Green
    }

    # 4. Workspace Cargo Check
    Print-Header -Title "4/8: Checking Workspace Compilation (cargo check)"
    cargo check --locked --workspace --all-targets --all-features
    cargo check --locked --workspace --no-default-features
    Write-Host "[OK] Workspace compilation checks (all-features & no-default-features) passed." -ForegroundColor Green

    # 5. Linter & Static Analysis
    Print-Header -Title "5/8: Running Strict Linter (cargo clippy)"
    cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
    Write-Host "[OK] Clippy reported 0 errors and 0 warnings." -ForegroundColor Green

    # 6. Unit & Integration Tests
    Print-Header -Title "6/8: Running Unit and Integration Tests (cargo test)"
    cargo test --locked --workspace --all-features
    Write-Host "[OK] All unit and integration tests passed." -ForegroundColor Green

    # 7. Unused Dependencies Check (cargo-machete if installed)
    Print-Header -Title "7/8: Checking for Unused Dependencies (cargo machete)"
    if (Get-Command cargo-machete -ErrorAction SilentlyContinue) {
        cargo machete
        Write-Host "[OK] No unused dependencies found." -ForegroundColor Green
    } else {
        Write-Host "[INFO] cargo-machete not installed. Skipping (install with: cargo install cargo-machete)" -ForegroundColor Yellow
    }

    # 8. Patched Crate Upstream Freshness (freshness only; network problems
    # degrade to warnings, only misconfiguration fails the gate)
    Print-Header -Title "8/8: Checking Patched Crate Upstream Freshness"
    $pythonCmd = Get-Command python3 -ErrorAction SilentlyContinue
    if (-not $pythonCmd) {
        $pythonCmd = Get-Command python -ErrorAction SilentlyContinue
    }
    if ($pythonCmd) {
        & $pythonCmd.Source .github/scripts/check_patched_crates.py
        if ($LASTEXITCODE -ne 0) {
            throw "Patched crate tracker reported a configuration error."
        }
        Write-Host "[OK] Patched crates track the latest upstream release (or drift was reported as warnings)." -ForegroundColor Green
    } else {
        Write-Host "[INFO] python not found. Skipping patched crate freshness check." -ForegroundColor Yellow
    }

    $elapsed = (Get-Date) - $startTime
    Write-Host "`nALL SNIFFERENGINE PRE-FLIGHT QUALITY CHECKS PASSED in $([math]::Round($elapsed.TotalSeconds, 1))s. Ready to push safely.`n" -ForegroundColor Green

} catch {
    Write-Host "`n[FAIL] PRE-FLIGHT CHECK FAILED: $_" -ForegroundColor Red
    Write-Host "Please fix the issue above before pushing to remote.`n" -ForegroundColor Red
    exit 1
}
