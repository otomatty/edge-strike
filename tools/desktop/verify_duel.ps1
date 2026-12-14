# 同じ Windows PC で2つの配布物を組み合わせて試合を行う。操作は行わず、制限時間まで待つ。
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class GameWindow {
    [DllImport("user32.dll")]
    public static extern bool PrintWindow(IntPtr hwnd, IntPtr target, uint flags);
}
'@

function Measure-GameView([System.Diagnostics.Process] $Game) {
    $Game.Refresh()
    if ($Game.HasExited) { throw "対戦中に終了しました。終了コード $($Game.ExitCode)" }
    if ($Game.MainWindowTitle -ne 'edge-strike') { return '起動中' }
    $bitmap = [System.Drawing.Bitmap]::new(960,540)
    try {
        $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
        try {
            $dc = $graphics.GetHdc()
            try {
                if (-not [GameWindow]::PrintWindow($Game.MainWindowHandle, $dc, 3)) { return '描画待機中' }
            } finally { $graphics.ReleaseHdc($dc) }
        } finally { $graphics.Dispose() }
        $colors = [System.Collections.Generic.HashSet[int]]::new()
        $sky = 0
        for ($y=5; $y -lt 540; $y+=10) {
            for ($x=5; $x -lt 960; $x+=10) {
                $pixel = $bitmap.GetPixel($x,$y)
                [void]$colors.Add($pixel.ToArgb())
                if ($y -lt 140 -and [Math]::Abs($pixel.R - 165) -lt 18 -and
                    [Math]::Abs($pixel.G - 209) -lt 18 -and [Math]::Abs($pixel.B - 220) -lt 18) {
                    $sky++
                }
            }
        }
        if ($sky -gt 230 -and $colors.Count -gt 45) { return '港' }
        if ($colors.Count -le 1200) { return "読込中 $($colors.Count)" }
        # 試合結果の大見出しの白い文字列が4文字（DRAW）か、途中終了等で長いかを調べる。
        $ink = 0
        $last = 0
        $letters = 0
        for ($x=20; $x -lt 340; $x++) {
            $column = 0
            for ($y=158; $y -lt 203; $y++) {
                $pixel = $bitmap.GetPixel($x,$y)
                if ($pixel.R -gt 205 -and $pixel.G -gt 205 -and $pixel.B -gt 205) { $column++ }
            }
            if ($column) {
                if ($last -lt $x-1) { $letters++ }
                $last = $x
                $ink += $column
            }
        }
        if ($ink -gt 190 -and $last -ge 116 -and $last -le 136 -and $letters -eq 4) { return '引分' }
        return "別画面（見出し $letters 群、右端 $last、画素 $ink、色数 $($colors.Count)）"
    } finally { $bitmap.Dispose() }
}

$env:WGPU_BACKEND = 'dx12'
$env:WGPU_FORCE_FALLBACK_ADAPTER = '1'
$games = @()
$server = [System.Diagnostics.Process]::new()
$server.StartInfo.FileName = (Resolve-Path "server/edge-strike-local/edge-host.exe").Path
$server.StartInfo.UseShellExecute = $false
$server.StartInfo.RedirectStandardInput = $true
$server.StartInfo.RedirectStandardOutput = $true
if (-not $server.Start()) { throw '対戦サーバーの起動に失敗しました' }
try {
    $ready = $server.StandardOutput.ReadLineAsync()
    if (-not $ready.Wait(30000) -or $ready.Result -notlike '*ws://127.0.0.1:8790*') {
        throw '対戦サーバーの準備を確認できません'
    }
    foreach ($seat in @(1,2)) {
        $games += Start-Process -FilePath (Resolve-Path game/edge-strike/edge-client.exe) -ArgumentList @(
            '--realtime-room','port-01','--config',"player-$seat.ron",
            '--preset','low','--width','960','--height','540','--fps-limit','20'
        ) -NoNewWindow -PassThru
    }
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    $match = $null
    $end = $null
    $ticks = 0
    while ($clock.Elapsed.TotalSeconds -lt 240) {
        if ($server.HasExited) { throw '対戦サーバーが停止しました' }
        $seconds = [int]$clock.Elapsed.TotalSeconds
        $left = Measure-GameView $games[0]
        $right = Measure-GameView $games[1]
        Write-Output "開始後 $seconds 秒  左 $left / 右 $right"
        if ($left -eq '港' -and $right -eq '港') {
            if ($null -eq $match) { $match = $seconds }
            $ticks++
        }
        if ($left -eq '引分' -and $right -eq '引分') {
            $end = $seconds
            break
        }
        Start-Sleep -Seconds 3
    }
    if ($null -eq $match -or $null -eq $end -or $end-$match -lt 45 -or $ticks -lt 10) {
        throw "試合を確認できません。港の初回 $match 秒、港 $ticks 回、試合終了 $end 秒"
    }
    $ending = [System.Diagnostics.Stopwatch]::StartNew()
    $times = @()
    foreach ($game in $games) {
        $started = $ending.Elapsed.TotalSeconds
        $game.Refresh()
        if (-not $game.CloseMainWindow()) { throw "ウィンドウを閉じられません。ID $($game.Id)" }
        Write-Output "終了を要求 $($game.Id)"
        if (-not $game.WaitForExit(75000)) { throw "ゲーム終了の時間切れ。ID $($game.Id)" }
        if ($game.ExitCode -ne 0) { throw "終了コード $($game.ExitCode)、ID $($game.Id)" }
        $times += [Math]::Round($ending.Elapsed.TotalSeconds - $started,1)
        Write-Output "終了を確認 $($game.Id)、経過 $($ending.Elapsed.TotalSeconds) 秒"
    }
    $server.StandardInput.WriteLine('')
    if (-not $server.WaitForExit(15000) -or $server.ExitCode -ne 0) { throw '対戦サーバーを正常終了できません' }
    Write-Output "2つのゲームで港の表示を $match 秒後から $ticks 回確認し、$end 秒後に共に引き分け。各クライアントの終了時間は $($times -join ', ') 秒。サーバーまで正常終了しました。"
} finally {
    foreach ($game in $games) {
        if (-not $game.HasExited) { $game.Kill($true) }
        $game.Dispose()
    }
    if (-not $server.HasExited) { $server.Kill($true) }
    $server.Dispose()
}
