; VoucherFlow per-user installer (no admin rights). Build: makensis -DVER=0.3.0 installer/voucherflow.nsi
!ifndef VER
  !define VER "0.3.0"
!endif
Unicode true
Name "VoucherFlow ${VER}"
OutFile "..\dist\VoucherFlow-${VER}-setup.exe"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\VoucherFlow"
SetCompressor /SOLID lzma
VIProductVersion "${VER}.0"
VIAddVersionKey "ProductName" "VoucherFlow"
VIAddVersionKey "FileVersion" "${VER}"
VIAddVersionKey "LegalCopyright" "MIT licence"
VIAddVersionKey "FileDescription" "VoucherFlow installer"
Page license
Page directory
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles
LicenseData "..\LICENSE"

Section "VoucherFlow"
  SetOutPath "$INSTDIR"
  File "..\dist\VoucherFlow.exe"
  File "..\LICENSE"
  File "..\THIRD_PARTY_NOTICES.md"
  File /nonfatal "..\dist\sbom.cdx.json"
  File /nonfatal "..\..\docs\VoucherFlow_Guide.html"
  SetOutPath "$INSTDIR\licenses"
  File "..\licenses\*.txt"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateDirectory "$SMPROGRAMS\VoucherFlow"
  CreateShortcut "$SMPROGRAMS\VoucherFlow\VoucherFlow.lnk" "$INSTDIR\VoucherFlow.exe"
  CreateShortcut "$SMPROGRAMS\VoucherFlow\Uninstall VoucherFlow.lnk" "$INSTDIR\Uninstall.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\VoucherFlow" "DisplayName" "VoucherFlow ${VER}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\VoucherFlow" "DisplayVersion" "${VER}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\VoucherFlow" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\VoucherFlow" "NoModify" 1
SectionEnd

; The uninstaller removes the program only. Client workspaces in %LOCALAPPDATA%\VoucherFlow are kept.
Section "Uninstall"
  Delete "$INSTDIR\VoucherFlow.exe"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\THIRD_PARTY_NOTICES.md"
  Delete "$INSTDIR\sbom.cdx.json"
  Delete "$INSTDIR\VoucherFlow_Guide.html"
  RMDir /r "$INSTDIR\licenses"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  RMDir /r "$SMPROGRAMS\VoucherFlow"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\VoucherFlow"
SectionEnd
