"""Customize Tauri's NSIS template: update in place when an older Agora is installed.

Usage: python -I customize_nsis.py <template_in> <template_out>

Extract <template_in> from the Tauri CLI binary: the text from "Unicode true"
through the FunctionEnd after the last SetLnkAppUserModelId of the desktop
shortcut, in node_modules/@tauri-apps/cli-win32-x64-msvc/cli.win32-x64-msvc.node.
Each replacement asserts it matched exactly once, so a changed template fails loudly.
"""
import sys
from pathlib import Path

src = Path(sys.argv[1]).read_bytes().decode("utf-8")
nl = "\r\n" if "\r\n" in src else "\n"
t = src.replace("\r\n", "\n")

HEADER = """; ============================================================================
; AGORA CUSTOMIZED TEMPLATE - based on the built-in NSIS template of Tauri CLI
; 2.9.6 (extracted from node_modules/@tauri-apps/cli-win32-x64-msvc/*.node).
; Wired up via tauri.conf.json > bundle.windows.nsis.template.
;
; Agora changes (search for "Agora:"):
; - Upgrading from an older Agora skips the "Already Installed - uninstall
;   before installing?" page and updates in place (same as Tauri's updater
;   /UPDATE mode). Same-version reinstall and downgrade still ask.
; - The install-folder page is skipped on upgrade (the previous location is
;   restored from the registry by RestorePreviousInstallLocation).
;
; When upgrading the Tauri CLI: re-extract the new built-in template, re-apply
; these changes with src-tauri/windows/customize_nsis.py (see CLAUDE.md),
; and compare with this file.
; ============================================================================
"""


def replace_once(text, old, new):
    count = text.count(old)
    assert count == 1, f"expected exactly 1 match, found {count}: {old[:60]!r}"
    return text.replace(old, new)


t = HEADER + t

t = replace_once(
    t,
    "Var OldMainBinaryName\n",
    "Var OldMainBinaryName\n"
    "; Agora: 1 when an older Agora is installed -> update in place (see PageReinstall)\n"
    "Var AgoraUpgrade\n",
)

t = replace_once(
    t,
    "  ; Upgrading\n  ${ElseIf} $R0 = 1\n",
    "  ; Upgrading\n  ${ElseIf} $R0 = 1\n"
    "    ; Agora: update in place without asking (like Tauri's updater /UPDATE mode).\n"
    "    ; WiX (MSI) migrations still use the page: they must uninstall first.\n"
    "    ${If} $WixMode <> 1\n"
    "      StrCpy $AgoraUpgrade 1\n"
    "      Abort\n"
    "    ${EndIf}\n",
)

t = replace_once(
    t,
    "; 5. Choose install directory page\n!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive\n",
    "; 5. Choose install directory page\n"
    "; Agora: also skipped on upgrade (previous location already restored)\n"
    "!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassiveOrUpgrade\n",
)

t = replace_once(
    t,
    "Function SkipIfPassive\n  ${IfThen} $PassiveMode = 1  ${|} Abort ${|}\nFunctionEnd\n",
    "Function SkipIfPassive\n  ${IfThen} $PassiveMode = 1  ${|} Abort ${|}\nFunctionEnd\n"
    "; Agora: skip a page in passive mode or when updating an older Agora in place\n"
    "Function SkipIfPassiveOrUpgrade\n"
    "  ${IfThen} $PassiveMode = 1  ${|} Abort ${|}\n"
    "  ${IfThen} $AgoraUpgrade = 1 ${|} Abort ${|}\n"
    "FunctionEnd\n",
)

out = Path(sys.argv[2])
out.parent.mkdir(parents=True, exist_ok=True)
out.write_bytes(t.replace("\n", nl).encode("utf-8"))
print(f"wrote {out} ({len(t.splitlines())} lines)")
