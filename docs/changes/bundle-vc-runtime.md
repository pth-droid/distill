# Change: ship the Visual C++ runtime with the app (bundle-vc-runtime)

- Opened: 2026-12-23. Lane: SMALL. Risk: low.
- Worktree: `D:\Working\distill\.claude\worktrees\quirky-bhaskara-49c4e1`, branch `claude/bundle-vc-runtime`, base 5584ebd.
- Approval: the owner chose to include the files, not to download them (2026-12-23). Not approved: push, PR, merge.

## Problem
`distill-engine.exe` needs `vcruntime140.dll`; the speech engine also needs `msvcp140.dll` and `vcruntime140_1.dll`. Neither the app folder nor the installer had them, so the app did not start on a computer without the Visual C++ runtime.

## Behaviour
| ID | Criterion |
| --- | --- |
| AC-01 | `package.ps1` puts Microsoft's signed files beside the programs that load them (app folder and `tools`), and stops when they are missing or not signed by Microsoft. |
| AC-02 | The installer installs and removes them. The installed engine loads the copy of its own folder. |
| AC-03 | A downloaded speech engine gets a copy too: the author's package has none. |

## Limits
- Not checked on a computer that has no Visual C++ runtime.
- A program uses the copy in its own folder even when Windows has a newer one. Package with current build tools. A downloaded speech engine that needs a newer runtime fails its self-check and is not used.
