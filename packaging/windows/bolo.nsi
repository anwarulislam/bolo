Unicode true
RequestExecutionLevel user
ManifestDPIAware true
Name "Bolo"
Icon "bolo.ico"
UninstallIcon "bolo.ico"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\Programs\Bolo"
SetCompressor /SOLID lzma
ShowInstDetails show
!include "LogicLib.nsh"
!include "x64.nsh"
!include "nsDialogs.nsh"

Var PowerShell
Var Missing

Page custom Summary
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "Bolo requires 64-bit Windows." /SD IDOK
    Abort
  ${EndIf}
  StrCpy $PowerShell "$WINDIR\Sysnative\WindowsPowerShell\v1.0\powershell.exe"
  InitPluginsDir
  SetOutPath "$PLUGINSDIR"
  File "prerequisites.ps1"
  nsExec::ExecToStack '"$PowerShell" -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$PLUGINSDIR\prerequisites.ps1"'
  Pop $0
  Pop $Missing
  ${If} $0 != 0
    MessageBox MB_OK|MB_ICONSTOP "Setup could not check the Windows runtimes. $Missing" /SD IDOK
    Abort
  ${EndIf}
FunctionEnd

Function Summary
  nsDialogs::Create 1018
  Pop $0
  StrCpy $1 "Bolo will be installed for your account."
  ${If} $Missing != ""
    StrCpy $1 "$1$\r$\n$\r$\nClick Install to download these missing components from Microsoft:$\r$\n$\r$\n$Missing$\r$\nWindows may ask for administrator approval."
  ${EndIf}
  ${NSD_CreateLabel} 0 0 100% 90% $1
  Pop $0
  nsDialogs::Show
FunctionEnd

Section "Bolo"
  ${If} $Missing != ""
    DetailPrint "Installing required Microsoft runtimes..."
    nsExec::ExecToStack '"$PowerShell" -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$PLUGINSDIR\prerequisites.ps1" -Install'
    Pop $0
    Pop $1
    ${If} $0 == 10
      SetRebootFlag true
      MessageBox MB_OK "Windows needs a restart before you open Bolo." /SD IDOK
    ${ElseIf} $0 != 0
      MessageBox MB_OK|MB_ICONSTOP "Setup could not install a required runtime. $1$\r$\nRun setup again to retry." /SD IDOK
      SetErrorLevel 1
      Abort
    ${EndIf}
  ${EndIf}
  SetOutPath "$INSTDIR"
  File "${BOLO_EXE}"
  File "${NOTICES}"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortCut "$SMPROGRAMS\Bolo.lnk" "$INSTDIR\Bolo.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Bolo" "DisplayIcon" "$INSTDIR\Bolo.exe,0"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Bolo" "DisplayName" "Bolo"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Bolo" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Bolo" "UninstallString" '"$INSTDIR\Uninstall.exe"'
SectionEnd

Section "Uninstall"
  Delete "$SMPROGRAMS\Bolo.lnk"
  Delete "$INSTDIR\Bolo.exe"
  Delete "$INSTDIR\Notices.zip"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Bolo"
SectionEnd
