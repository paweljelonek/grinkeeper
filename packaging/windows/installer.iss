; Inno Setup script. Defines: Version, NumericVersion, Arch (x64compatible or
; arm64), Target (rust target), Output (file name without extension).
[Setup]
AppId={{7E0B6C2F-4C0E-4B7B-9A53-6B7B1D0C5E21}
AppName=Grinkeeper
AppVersion={#Version}
AppVerName=Grinkeeper {#Version}
AppPublisher=Paweł Jelonek
AppPublisherURL=https://github.com/paweljelonek/grinkeeper
VersionInfoVersion={#NumericVersion}
DefaultDirName={autopf}\Grinkeeper
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed={#Arch}
ArchitecturesInstallIn64BitMode={#Arch}
MinVersion=10.0
LicenseFile=..\..\LICENSE
SetupIconFile=..\..\assets\icon.ico
UninstallDisplayIcon={app}\grinkeeper.exe
WizardStyle=modern
SolidCompression=yes
OutputDir=..\..\dist
OutputBaseFilename={#Output}

[Files]
Source: "..\..\target\{#Target}\release\grinkeeper.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Grinkeeper"; Filename: "{app}\grinkeeper.exe"

[Registry]
; Written by the app itself. Listed here only to be removed on uninstall.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueName: "Grinkeeper"; ValueType: none; Flags: uninsdeletevalue

[Run]
Filename: "{app}\grinkeeper.exe"; Description: "{cm:LaunchProgram,Grinkeeper}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM grinkeeper.exe"; Flags: runhidden; RunOnceId: "StopGrinkeeper"
