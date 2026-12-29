; Clash Rekt Bot 3: installer for Windows (Inno Setup 6), without admin rights.
;   tools\package.py folder <programs> <folder> windows-x86_64     with CRB_WINDOWS_TOOLS set
;   ISCC /DSrc=<folder> /DOut=<where the installer goes> v3\package\ClashRektBot.iss
; The same AppId as version 2: it is installed over it, and settings, logs and accounts stay.
#define AppName "Clash Rekt Bot"
#ifndef Src
  #error Src is missing: the folder made by tools\package.py
#endif
#ifndef Out
  #define Out "."
#endif
#define VersionFile FileOpen(Src + "\VERSION")
#define AppVersion Trim(FileRead(VersionFile))
#expr FileClose(VersionFile)
#define Numbers Pos("-", AppVersion) > 0 ? Copy(AppVersion, 1, Pos("-", AppVersion) - 1) : AppVersion
#define Program "launcher\bin\windows-x86_64\ClashRektBot.exe"
; 2.1.34 once went out without these
#if !FileExists(Src + "\" + Program) || !FileExists(Src + "\launcher\bin\windows-x86_64\WebView2Loader.dll")
  #error the program or WebView2Loader.dll is missing
#endif
#if !FileExists(Src + "\runtime\Tools\adb\adb.exe") || !FileExists(Src + "\runtime\Tools\tesseract\tesseract.exe")
  #error adb or tesseract is missing: set CRB_WINDOWS_TOOLS for tools\package.py
#endif
#if !FileExists(Src + "\app_manifest.json")
  #error app_manifest.json is missing: updates need it
#endif

[Setup]
AppId={{609983BA-D322-4D3D-965A-25888F80AD99}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=PriyanshuGeTRekT
DefaultDirName={localappdata}\Programs\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir={#Out}
OutputBaseFilename=ClashRektBot-Setup-{#AppVersion}
SetupIconFile=..\..\runtime\assets\crb_icon.ico
UninstallDisplayIcon={app}\{#Program}
UninstallDisplayName={#AppName}
WizardStyle=modern
WizardImageFile=..\..\installer\wizard_100.bmp,..\..\installer\wizard_200.bmp
WizardSmallImageFile=..\..\installer\wizard_small_100.bmp,..\..\installer\wizard_small_200.bmp
Compression=lzma2/ultra64
SolidCompression=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
CloseApplications=yes
RestartApplications=no
VersionInfoVersion={#Numbers}
VersionInfoProductName={#AppName}
VersionInfoDescription={#AppName} installer

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Messages]
WelcomeLabel2=This will install [name/ver] on your computer.%n%nEverything it needs is included. If you have version 2, your settings and accounts stay.

[Tasks]
Name: "desktopicon"; Description: "Create a &desktop shortcut"; GroupDescription: "Shortcuts:"

[InstallDelete]
; what only version 2 used: its code and the Python it downloaded
Type: filesandordirs; Name: "{app}\source"
Type: filesandordirs; Name: "{app}\.crb\venv"
Type: filesandordirs; Name: "{app}\.crb\python"
Type: filesandordirs; Name: "{app}\.crb\uv"
Type: filesandordirs; Name: "{app}\.crb\cache"
Type: filesandordirs; Name: "{app}\runtime\Tools\tesseract"
Type: filesandordirs; Name: "{app}\runtime\Tools\uiautomator2_data"
Type: files; Name: "{app}\requirements.txt"

[Files]
Source: "{#Src}\*"; DestDir: "{app}"; Flags: recursesubdirs createallsubdirs ignoreversion

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#Program}"; WorkingDir: "{app}"; Comment: "Start Clash Rekt Bot"
Name: "{group}\Uninstall {#AppName}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#Program}"; WorkingDir: "{app}"; Tasks: desktopicon

[Registry]
; "Open when the computer starts" is written by the program
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "Clash Rekt Bot"; Flags: uninsdeletevalue dontcreatekey

[Run]
Filename: "{app}\{#Program}"; WorkingDir: "{app}"; Description: "Start {#AppName} now"; Flags: postinstall nowait skipifsilent
Filename: "https://discord.gg/AA4f52nqcj"; Description: "Join our Discord server (help, news, giveaways)"; Flags: postinstall nowait shellexec skipifsilent unchecked

[UninstallDelete]
; what updates and the program itself added; settings (runtime\profiles) and logs stay
Type: filesandordirs; Name: "{app}\.crb"
Type: filesandordirs; Name: "{app}\launcher"
Type: filesandordirs; Name: "{app}\runtime\templates"
Type: filesandordirs; Name: "{app}\runtime\assets"
Type: filesandordirs; Name: "{app}\runtime\webview"
Type: files; Name: "{app}\app_manifest.json"
Type: files; Name: "{app}\VERSION"
