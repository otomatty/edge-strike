# 検査用のクライアント自身のウィンドウだけを対象にする。
param([Parameter(Mandatory)][string]$Program)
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

function Measure-GameColors([IntPtr] $Window) {
    $bitmap = [System.Drawing.Bitmap]::new(960, 540)
    try {
        $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
        try {
            $dc = $graphics.GetHdc()
            try {
                # クライアント領域の内容を指定のウィンドウから直接取得する。
                $flags = 1 -bor 2  # PW_CLIENTONLY と PW_RENDERFULLCONTENT
                if (-not [GameWindow]::PrintWindow($Window, $dc, $flags)) { return 0 }
            } finally { $graphics.ReleaseHdc($dc) }
        } finally { $graphics.Dispose() }
        $colors = [System.Collections.Generic.HashSet[int]]::new()
        for ($y = 5; $y -lt 540; $y += 10) {
            for ($x = 5; $x -lt 960; $x += 10) {
                [void]$colors.Add($bitmap.GetPixel($x, $y).ToArgb())
            }
        }
        return $colors.Count
    } finally { $bitmap.Dispose() }
}

# GPU のない検査環境では Windows のソフトウェア描画を使う。
$env:WGPU_BACKEND = 'dx12'
$env:WGPU_FORCE_FALLBACK_ADAPTER = '1'
$game = Start-Process -FilePath $Program -ArgumentList @(
    '--preset', 'low', '--width', '960', '--height', '540', '--fps-limit', '30'
) -NoNewWindow -PassThru
try {
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    $colors = 0
    while ($clock.Elapsed.TotalSeconds -lt 90) {
        $game.Refresh()
        if ($game.HasExited) { throw "描画前に終了しました。終了コード $($game.ExitCode)" }
        if ($game.MainWindowTitle -eq 'edge-strike') {
            $colors = Measure-GameColors $game.MainWindowHandle
            if ($colors -gt 1200) { break }
        }
        Start-Sleep -Milliseconds 500
    }
    if ($colors -le 1200) { throw "タイトル背景を確認できませんでした。検出色数 $colors" }
    if (-not $game.CloseMainWindow()) {
        throw 'ゲームに終了を要求できませんでした'
    }
    # GPU のない Windows ランナーで同時描画した際に、終了処理に31秒かかった。
    if (-not $game.WaitForExit(45000)) {
        throw 'ゲームが終了要求から45秒以内に終了しませんでした'
    }
    if ($game.ExitCode -ne 0) { throw "ゲームの終了コードが不正です。$($game.ExitCode)" }
    Write-Output "タイトル画面の検出色数 $colors。ウィンドウを閉じて正常終了しました。"
} finally {
    if (-not $game.HasExited) {
        $game.Kill()
        $game.WaitForExit()
    }
    $game.Dispose()
}
