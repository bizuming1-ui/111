export const SAMPLES: { name: string; code: string }[] = [
  {
    name: "01 · 基础：变量 / 字符串 / 数学",
    code: `# PowerShell 7.7.0 基础
$PSVersionTable.PSVersion
$name = 'World'
"Hello, $name!  2^10 = $([math]::Pow(2,10))"
'{0,-10}|{1,8:N2}|{2:P0}' -f 'left', 1234.5678, 0.256
$arr = 1..10
"sum=$(($arr | Measure-Object -Sum).Sum)  evens=$(($arr | Where-Object { $_ % 2 -eq 0 }) -join ',')"
$text = 'The quick brown fox'
$text.ToUpper(); $text -replace 'quick','slow'; ($text -split ' ').Count
Get-Date -Format 'yyyy-MM-dd HH:mm:ss'
`,
  },
  {
    name: "02 · 对象与管道：Sort / Group / Select",
    code: `$people = @(
  [pscustomobject]@{ Name='Alice'; Age=30; Dept='IT' },
  [pscustomobject]@{ Name='Bob';   Age=25; Dept='HR' },
  [pscustomobject]@{ Name='Carol'; Age=41; Dept='IT' },
  [pscustomobject]@{ Name='Dave';  Age=35; Dept='Ops' }
)
$people | Sort-Object Age -Descending | Format-Table -AutoSize
$people | Group-Object Dept | Select-Object Name, Count
$people | Where-Object Age -gt 28 | Select-Object -ExpandProperty Name
$people | Measure-Object Age -Average -Maximum -Minimum
$people | ForEach-Object { "{0} ({1}) works in {2}" -f $_.Name, $_.Age, $_.Dept }
$people | Select-Object Name, @{ n='AgeNextYear'; e={ $_.Age + 1 } } | Format-List
`,
  },
  {
    name: "03 · 函数 / 高级参数 / 管道函数",
    code: `function Get-Square {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory, ValueFromPipeline)][int]$Number,
        [switch]$Verbose2
    )
    process { [pscustomobject]@{ Number = $Number; Square = $Number * $Number } }
}
1..5 | Get-Square | Format-Table

function Get-Fib([int]$n) { if ($n -lt 2) { return $n } (Get-Fib ($n-1)) + (Get-Fib ($n-2)) }
"fib(20) = $(Get-Fib 20)"

function Test-Splat { param($Name, $Greeting = 'Hi') "$Greeting, $Name!" }
$p = @{ Name = 'Splat'; Greeting = 'Hello' }
Test-Splat @p
$sb = { param($a, $b) $a * $b }
& $sb 6 7
`,
  },
  {
    name: "04 · 类 / 枚举 / 继承",
    code: `enum Level { Low = 1; Mid = 5; High = 10 }
class Animal {
    [string]$Name
    static [int]$Count = 0
    Animal([string]$name) { $this.Name = $name; [Animal]::Count++ }
    [string] Speak() { return "$($this.Name) makes a sound" }
}
class Dog : Animal {
    Dog([string]$name) : base($name) {}
    [string] Speak() { return "$($this.Name) says Woof!" }
}
$a = [Animal]::new('Generic')
$d = [Dog]::new('Rex')
$a.Speak(); $d.Speak()
"Animals created: $([Animal]::Count)"
[Level]::High
`,
  },
  {
    name: "05 · 错误处理：try / catch / finally / throw",
    code: `function Divide($a, $b) {
    if ($b -eq 0) { throw [System.DivideByZeroException]::new('b must not be zero') }
    $a / $b
}
foreach ($d in 2, 0) {
    try {
        "10 / $d = $(Divide 10 $d)"
    } catch [System.DivideByZeroException] {
        Write-Host "Caught: $($_.Exception.Message)" -ForegroundColor Yellow
    } finally {
        "cleanup for $d"
    }
}
try { Get-Item C:\\does\\not\\exist -ErrorAction Stop } catch { "Error: $($_.Exception.Message)" }
$ErrorActionPreference = 'Continue'
Get-Content C:\\nope.txt
Write-Warning 'this is a warning'
Write-Host 'script continues after non-terminating errors' -ForegroundColor Green
`,
  },
  {
    name: "06 · 文件系统（虚拟 C: 盘）",
    code: `Set-Location C:\\Users\\user
Get-ChildItem
New-Item -ItemType Directory -Path .\\demo -Force | Out-Null
1..3 | ForEach-Object { "line $_" } | Set-Content .\\demo\\log.txt
Add-Content .\\demo\\log.txt 'appended line'
Get-Content .\\demo\\log.txt
Get-ChildItem .\\demo | Select-Object Name, Length
Import-Csv .\\Documents\\data.csv | Where-Object { [int]$_.Age -gt 26 } | Format-Table
Remove-Item .\\demo -Recurse
Test-Path .\\demo
`,
  },
  {
    name: "07 · JSON / CSV / 哈希表 / 正则",
    code: `$cfg = [ordered]@{ name='server01'; ports=@(80,443); tags=@{ env='prod' }; enabled=$true }
$json = $cfg | ConvertTo-Json -Depth 5
$json
$back = $json | ConvertFrom-Json
"ports: $($back.ports -join ', ')  env: $($back.tags.env)"
$cfg.GetEnumerator() | ForEach-Object { "$($_.Key) => $($_.Value)" }
'2024-05-06 error: disk full; 2024-05-07 error: net down' |
  Select-String -Pattern '(\\d{4}-\\d{2}-\\d{2}) error: (\\w+)' -AllMatches |
  ForEach-Object { $_.Matches | ForEach-Object { "$($_.Groups[1].Value) -> $($_.Groups[2].Value)" } }
if ('user@example.com' -match '^(?<user>[^@]+)@(?<host>.+)$') { $Matches.user; $Matches.host }
'a,b;c' -split '[,;]'
`,
  },
  {
    name: "08 · 综合脚本（开关 / switch / 循环 / 标签）",
    code: `param([string]$Who = 'PowerShell 7.7.0')
Write-Host "=== Demo for $Who ===" -ForegroundColor Cyan
$stats = @{ Pass = 0; Fail = 0 }
foreach ($n in 1..12) {
    switch ($true) {
        ($n % 15 -eq 0) { 'FizzBuzz'; break }
        ($n % 5 -eq 0)  { 'Buzz'; break }
        ($n % 3 -eq 0)  { 'Fizz'; break }
        default         { $n }
    }
}
:outer foreach ($i in 1..3) { foreach ($j in 1..3) { if ($j -eq 2) { continue outer }; "i=$i j=$j" } }
$i = 0; do { $i++ } while ($i -lt 5); "do-while ended at $i"
$result = if ($i -gt 3) { 'big' } else { 'small' }; "ternary: $($i -gt 3 ? 'yes' : 'no')  if-expr: $result"
$queue = [System.Collections.Generic.Queue[string]]::new()
'a','b','c' | ForEach-Object { $queue.Enqueue($_) }
while ($queue.Count -gt 0) { 'dequeued ' + $queue.Dequeue() }
Get-Process | Sort-Object CPU -Descending | Select-Object -First 3 Name, Id, CPU
Write-Host 'Done!' -ForegroundColor Green
`,
  },
];
