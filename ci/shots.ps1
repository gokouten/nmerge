# 用几组参数启动程序，各截一张图。程序自己退出就算失败。
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Namespace Native -Name Mouse -MemberDefinition '[DllImport("user32.dll")] public static extern void mouse_event(uint flags, int x, int y, uint data, System.UIntPtr extra);'
$exe = "target/release/nsh-app-nmerge.exe"
$s = "ci/samples"
$cases = [ordered]@{
    empty  = @()
    two    = @("$s/左/a.rs", "$s/右/a.rs")
    three  = @("$s/左/a.rs", "$s/base.rs", "$s/右/a.rs")
    folder = @("$s/左", "$s/右")
    system = @("$s/左", "$s/右")
    chinese = @("-cfg", "language=zh-CN", "$s/左/a.rs", "$s/右/a.rs")
    german = @("-cfg", "language=de", "$s/左/a.rs", "$s/右/a.rs")
    options = @("-cfg", "language=de", "$s/左/a.rs", "$s/右/a.rs")
    svg    = @("-cfg", "language=system", "-t", "image", "$s/左/图.svg", "$s/右/图.svg")
    image  = @("$s/左/图.png", "$s/右/图.png")
    binary = @("$s/左/数据.bin", "$s/右/数据.bin")
    web    = @("-t", "webpage", "$s/左/页.html", "$s/右/页.html")
}
New-Item -ItemType Directory -Force shots | Out-Null
$failed = $false
foreach ($name in $cases.Keys) {
    $start = @{ FilePath = $exe; PassThru = $true; RedirectStandardError = "shots/$name.log" }
    if ($cases[$name].Count) { $start.ArgumentList = $cases[$name] }
    $env:RUST_BACKTRACE = "1"
    $app = Start-Process @start
    # 新机器上第一次用网页组件要准备好一阵。
    Start-Sleep $(if ($name -eq "web") { 45 } else { 8 })
    if ($name -eq "system") {
        # 右键点 a.rs，从菜单底下往上数到“左侧的系统右键菜单”。
        [System.Windows.Forms.Cursor]::Position = New-Object System.Drawing.Point 90, 178
        [Native.Mouse]::mouse_event(8, 0, 0, 0, [UIntPtr]::Zero)
        [Native.Mouse]::mouse_event(16, 0, 0, 0, [UIntPtr]::Zero)
        Start-Sleep 2
        [System.Windows.Forms.SendKeys]::SendWait("{UP 6}{ENTER}")
        Start-Sleep 5
    }
    if ($name -eq "options") {
        [System.Windows.Forms.SendKeys]::SendWait("^,")
        Start-Sleep 3
    }
    $b = [System.Windows.Forms.SystemInformation]::VirtualScreen
    $image = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    [System.Drawing.Graphics]::FromImage($image).CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
    $image.Save("$PWD/shots/$name.png")
    $app.Refresh()
    Write-Output "== $name：退出=$($app.HasExited) 窗口=$($app.MainWindowTitle) 有响应=$($app.Responding)"
    if ($app.HasExited) { Write-Output "退出码 $($app.ExitCode)"; $failed = $true } else { Stop-Process $app }
    Get-Content "shots/$name.log" -Tail 40
}
if ($failed) { exit 1 }
