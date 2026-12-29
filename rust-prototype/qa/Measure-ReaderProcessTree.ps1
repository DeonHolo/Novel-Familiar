[CmdletBinding()]
param(
 [Parameter(Mandatory)][int[]]$RootProcessIds,
 [ValidateRange(2,300)][int]$Seconds=30,
 [ValidateRange(1,10)][int]$IntervalSeconds=2,
 [string]$Label='reader'
)
$ErrorActionPreference='Stop'
# Supply only known private QA browser / reader host / native shell process IDs.
# No titles, command lines, file paths, book IDs, reading history or text collected.
$roots=@($RootProcessIds|Sort-Object -Unique)
if(!$roots.Count -or @($roots|Where-Object {$_ -le 0}).Count){throw 'Specify known positive root PIDs.'}
$birth=@{};foreach($id in $roots){$proc=Get-Process -Id $id -ErrorAction Stop;$birth[$id]=$proc.StartTime.ToUniversalTime().Ticks}
$clock=[Diagnostics.Stopwatch]::StartNew()
$cpuInit=@{};$cpuLast=@{};$cpuNames=@{};$workers=[Collections.Generic.HashSet[string]]::new()
$sampleCount=0;$peakPrivate=0L;$peakCommit=0L;$peakWorking=0L;$firstPrivate=0L;$lastPrivate=0L;$peakN=0;$modelSamples=0;$pythonSamples=0;$firstClock=0.0;$currentClock=0.0
do{
 $all=@(Get-CimInstance -ClassName Win32_Process -Property ProcessId,ParentProcessId)
 $ids=[Collections.Generic.HashSet[int]]::new()
 foreach($id in $roots){$pr=Get-Process -Id $id -ErrorAction SilentlyContinue;if($pr -and $pr.StartTime.ToUniversalTime().Ticks -eq $birth[$id]){[void]$ids.Add($id)}}
 if(!$ids.Count){throw 'All original root processes closed.'}
 do{$count=$ids.Count;foreach($row in $all){if($ids.Contains([int]$row.ParentProcessId)){[void]$ids.Add([int]$row.ProcessId)}}}while($count -ne $ids.Count)
 $counters=@(Get-CimInstance -ClassName Win32_PerfFormattedData_PerfProc_Process -Property IDProcess,WorkingSetPrivate)
 $private=0L;$found=0
 foreach($row in $counters){if($ids.Contains([int]$row.IDProcess)){$private+=[long]$row.WorkingSetPrivate;$found++}}
 if(!$found){throw 'No private-working-set counters on this host.'}
 $commit=0L;$working=0L;$n=0;$hasModel=$false;$hasPython=$false
 foreach($id in $ids){$pr=Get-Process -Id $id -ErrorAction SilentlyContinue;if(!$pr){continue}
  try{$token="$id/$($pr.StartTime.ToUniversalTime().Ticks)";$cpu=$pr.TotalProcessorTime.TotalSeconds;$commit+=$pr.PrivateMemorySize64;$working+=$pr.WorkingSet64;$n++;[void]$workers.Add($pr.ProcessName);
  if(!$cpuInit.ContainsKey($token)){$cpuInit[$token]=if($sampleCount -eq 0){$cpu}else{0.0}};$cpuLast[$token]=$cpu;$cpuNames[$token]=$pr.ProcessName
  if($pr.ProcessName -match '^llama(-server)?$'){$hasModel=$true};if($pr.ProcessName -match '^python(w)?$'){$hasPython=$true}
  }catch{continue}
 }
 if($hasModel){$modelSamples++};if($hasPython){$pythonSamples++}
 $currentClock=$clock.Elapsed.TotalSeconds
 if(!$sampleCount){$firstPrivate=$private;$firstClock=$currentClock}
 $sampleCount++;$lastPrivate=$private;$peakPrivate=[Math]::Max([long]$peakPrivate,[long]$private);$peakWorking=[Math]::Max([long]$peakWorking,[long]$working);$peakCommit=[Math]::Max([long]$peakCommit,[long]$commit);$peakN=[Math]::Max($peakN,$n)
 if($currentClock-$firstClock -ge $Seconds){break}
 Start-Sleep -Seconds $IntervalSeconds
}while($true)
$cpuDelta=0.0;$byName=@{};foreach($key in $cpuLast.Keys){$delta=[Math]::Max(0.0,[double]$cpuLast[$key]-[double]$cpuInit[$key]);$cpuDelta+=$delta;$name=$cpuNames[$key];$byName[$name]=[double]$byName[$name]+$delta}
$elapsed=$currentClock-$firstClock
$cpuRoles=[ordered]@{};foreach($name in ($byName.Keys|Sort-Object)){$cpuRoles[$name]=[Math]::Round(100*$byName[$name]/$elapsed,2)}
[ordered]@{phase=$Label;elapsed_s=[Math]::Round($elapsed,2);samples=$sampleCount;peak_processes=$peakN;process_names=@($workers|Sort-Object);
private_working_set_start_MiB=[Math]::Round($firstPrivate/1MB,2);private_working_set_end_MiB=[Math]::Round($lastPrivate/1MB,2);sampled_peak_private_working_set_MiB=[Math]::Round($peakPrivate/1MB,2);
sampled_peak_private_commit_MiB=[Math]::Round($peakCommit/1MB,2);sampled_peak_working_set_sum_MiB=[Math]::Round($peakWorking/1MB,2);cpu_seconds=[Math]::Round($cpuDelta,4);mean_percent_of_one_core=[Math]::Round(100*$cpuDelta/$elapsed,2);mean_percent_one_core_by_executable=$cpuRoles;model_present_samples=$modelSamples;python_present_samples=$pythonSamples}|ConvertTo-Json -Depth 3
