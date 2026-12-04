$pattern = '*' + $env:DIRECTORY_NAME + '*'
$found = @(Get-CimInstance Win32_Process | Where-Object { $_.CommandLine -like $pattern })
$found | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
$found.Count
