# Incremental host-MySQL deployment. -BuildOnly prepares the image for isolated verification.
param(
    [Parameter(Mandatory=$true)][string]$Server,
    [string]$TargetDir='/opt/license-server',
    [switch]$BuildOnly
)
$ErrorActionPreference='Stop'
if ($TargetDir -notmatch '^/opt/[a-zA-Z0-9_-]+$') { throw 'TargetDir must be an explicit /opt/<project> path' }
$archiveName='license-server-release-'+(Get-Date -Format 'yyyyMMdd-HHmmss')+'.tar'
$tarPath=Join-Path $env:TEMP $archiveName
$releaseFiles=@('src','tests','scripts','docs','Cargo.toml','Cargo.lock','Dockerfile','.dockerignore','docker-compose.host-mysql.yml','docker-compose.yml','README.md','.env.example','deploy-incremental.ps1','deploy-full.ps1')
Push-Location $PSScriptRoot
try {
    & tar -cf $tarPath @releaseFiles
    if ($LASTEXITCODE -ne 0) { throw 'Packaging failed' }
} finally { Pop-Location }
& scp $tarPath "${Server}:/tmp/$archiveName"
if ($LASTEXITCODE -ne 0) { throw 'Upload failed' }
$action=if($BuildOnly){'build'}else{'up -d --build'}
$remote=@"
set -eu
target='$TargetDir'
stage=`$(mktemp -d /tmp/license-server-release.XXXXXX)
trap 'rm -rf "`$stage"' EXIT
tar -xf /tmp/$archiveName -C "`$stage"
test -f "`$target/.env.host-mysql"
for dir in src tests scripts docs; do
  mkdir -p "`$target/`$dir"
  rsync -a --delete "`$stage/`$dir/" "`$target/`$dir/"
done
find "`$stage" -maxdepth 1 -type f -exec cp -t "`$target" {} +
cd "`$target"
docker compose -f docker-compose.host-mysql.yml --env-file .env.host-mysql $action
rm -f /tmp/$archiveName
"@
$remote=$remote.Replace("`r`n","`n")
& ssh $Server $remote
if ($LASTEXITCODE -ne 0) { throw 'Remote build/deployment failed; completion is not confirmed' }
Write-Host $(if($BuildOnly){'Image build completed; production container has not been replaced.'}else{'Deployment completed; verify /health and business endpoints.'})
Write-Host "Local packaging file: $tarPath"
