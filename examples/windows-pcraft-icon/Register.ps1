param([switch]$Uninstall)
$ErrorActionPreference='Stop'
if (![Environment]::Is64BitProcess) {throw 'Use 64-bit PowerShell'}
$id='{014A1ACC-B8B8-4CE8-BF96-7625BC517155}'
$base='Software\Classes'
$cls="CLSID\$id\InprocServer32"
$handlers=@("Photocraft.Document\ShellEx\IconHandler")
$folder=Join-Path $env:LOCALAPPDATA 'PhotoCraftIconDemo'
$dll=Join-Path $folder 'pcraft_icon_demo.dll'
$cu=[Microsoft.Win32.Registry]::CurrentUser
function Read-CraftValue($root,$key) {
 $k=$root.OpenSubKey($key)
 if ($k) {try {return $k.GetValue('')} finally {$k.Dispose()}}
}
function Set-CraftValue($key,$value) {
 $k=$cu.CreateSubKey("$base\$key")
 try {$k.SetValue('',$value)
 if ($key -eq $cls) {$k.SetValue('ThreadingModel','Apartment')}
 } finally {$k.Dispose()}
}
function Remove-CraftValue($key,$expected) {
 if ((Read-CraftValue $cu "$base\$key") -ne $expected) {return}
 $k=$cu.OpenSubKey("$base\$key",$true)
 try {
 $k.DeleteValue('')
 if ($key -eq $cls) {$k.DeleteValue('ThreadingModel',$false)}
 $empty=($k.ValueCount -eq 0 -and $k.SubKeyCount -eq 0)
 } finally {$k.Dispose()}
 if ($empty) {$cu.DeleteSubKey("$base\$key",$false)}
}
if ($Uninstall) {
 foreach ($key in $handlers) {Remove-CraftValue $key $id}
 Remove-CraftValue $cls $dll
 if ((Test-Path -LiteralPath $dll) -and ((Get-FileHash $dll).Hash -eq (Get-FileHash "$PSScriptRoot\target\release\pcraft_icon_demo.dll").Hash)) {
 try {Remove-Item -LiteralPath $dll} catch {Write-Warning 'DLL in use. Run uninstall again after signing out and back in.'}
 }
} else {
 foreach ($key in $handlers + @($cls)) {
 $old=Read-CraftValue ([Microsoft.Win32.Registry]::ClassesRoot) $key
 $expected=if ($key -eq $cls) {$dll} else {$id}
 if ($old -and $old -ne $expected) {throw "Existing registration at $key left unchanged."}
 }
 New-Item -ItemType Directory -Force -Path $folder | Out-Null
 $source=Join-Path $PSScriptRoot 'target\release\pcraft_icon_demo.dll'
 if (!(Test-Path -LiteralPath $dll)) {Copy-Item -LiteralPath $source -Destination $dll}
 if ((Get-FileHash $dll).Hash -ne (Get-FileHash $source).Hash) {throw "Different DLL already present at $dll"}
 Set-CraftValue $cls $dll
 foreach ($key in $handlers) {Set-CraftValue $key $id}
}
Add-Type -Namespace PhotoCraftIconDemo -Name Refresh -MemberDefinition '[System.Runtime.InteropServices.DllImport("shell32.dll")] public static extern void SHChangeNotify(int e,uint f,System.IntPtr a,System.IntPtr b);'
[PhotoCraftIconDemo.Refresh]::SHChangeNotify(0x8000000,0,[IntPtr]::Zero,[IntPtr]::Zero)
