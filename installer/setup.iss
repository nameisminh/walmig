; Bộ cài walmig (Inno Setup 6)
; Build: cargo build --release, rồi: iscc installer\setup.iss  (scripts\release.ps1 làm cả hai)
; Kết quả: installer\Output\walmig-Setup.exe

#define AppName "walmig"
#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#define AppExe "walmig.exe"

[Setup]
AppId={{6F1C2B7E-9A43-4D5E-8C21-3B7A9E0D4F62}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=nameisminh
AppPublisherURL=https://github.com/nameisminh/walmig
AppUpdatesURL=https://github.com/nameisminh/walmig/releases
DefaultDirName={localappdata}\Programs\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
DisableDirPage=auto
; Cài cho tài khoản hiện tại: không hỏi quyền admin
PrivilegesRequired=lowest
OutputDir=Output
OutputBaseFilename=walmig-Setup
SetupIconFile=..\assets\walmig.ico
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
CloseApplications=force
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
english.StartupTask=Chạy walmig khi mở máy
english.DesktopTask=Tạo lối tắt ngoài màn hình
english.Options=Tuỳ chọn:
english.LaunchApp=Mở walmig ngay

[Tasks]
Name: "startup"; Description: "{cm:StartupTask}"; GroupDescription: "{cm:Options}"
Name: "desktopicon"; Description: "{cm:DesktopTask}"; GroupDescription: "{cm:Options}"; Flags: unchecked

[Files]
Source: "..\target\release\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{group}\Gỡ {#AppName}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Registry]
; "Chạy khi mở máy" dùng khoá Run (menu khay của walmig cũng bật/tắt được)
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "{#AppName}"; ValueData: """{app}\{#AppExe}"""; Tasks: startup; Flags: uninsdeletevalue
; bản thử nghiệm cũ tên vibewall: bỏ dòng khởi động của nó để không chạy hai app
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "vibewall"; Flags: deletevalue

[Run]
; cài bình thường: hỏi có mở luôn không
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchApp}"; Flags: nowait postinstall skipifsilent
; tự cập nhật (cài im lặng): mở lại walmig ngay
Filename: "{app}\{#AppExe}"; Flags: nowait; Check: WizardSilent

[UninstallRun]
Filename: "{cmd}"; Parameters: "/C taskkill /IM {#AppExe} /F"; Flags: runhidden; RunOnceId: "KillWalmig"

[UninstallDelete]
; tuỳ chọn và ảnh nền đã chọn
Type: filesandordirs; Name: "{userappdata}\{#AppName}"
