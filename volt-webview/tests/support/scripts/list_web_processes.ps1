$children = @(
    Get-CimInstance Win32_Process -Filter "ParentProcessId=$parentId" |
        ForEach-Object { $_.ProcessId }
)
Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" |
    Where-Object { $_.CommandLine -match '--type=renderer' -and $children -contains $_.ParentProcessId } |
    ForEach-Object { $_.ProcessId }
