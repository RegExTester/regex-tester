<#
.SYNOPSIS
  Starts (default) or stops every web app in the regex-tester resource group.

.DESCRIPTION
  Azure Automation runbook (PowerShell 5.1), the budget guard behind the subscription's $1/month
  budget (DEPLOYMENT.md section 11).

  - -Stop: stops all five backends. At 100 % of the budget the budget's action group calls this
    runbook's webhook, which is created with the fixed parameter Stop=true, so nothing keeps
    accruing cost.
  - Default (no parameters): starts them again. Run it by hand once the budget's month has reset
    (or after raising the budget):

      az automation runbook start --automation-account-name regex-tester-guard \
        --resource-group regex-tester --name Manage-RegexTesterApps

  Authenticates with the Automation account's system-assigned managed identity, which holds only
  "Website Contributor" on the resource group. It calls the ARM REST API directly, so it needs no Az
  modules, and it discovers the subscription from the identity's own role assignment.
#>
param(
    [object] $WebhookData,
    [switch] $Stop,
    [string] $ResourceGroup = 'regex-tester'
)

$ErrorActionPreference = 'Stop'
$apiVersion = '2023-12-01'
$action = if ($Stop) { 'stop' } else { 'start' }

$tokenUri = "$($env:IDENTITY_ENDPOINT)?resource=https://management.azure.com/&api-version=2019-08-01"
$token = (Invoke-RestMethod -Uri $tokenUri -Headers @{ 'X-IDENTITY-HEADER' = $env:IDENTITY_HEADER; Metadata = 'True' }).access_token
$headers = @{ Authorization = "Bearer $token" }

$subscriptions = (Invoke-RestMethod -Uri 'https://management.azure.com/subscriptions?api-version=2022-12-01' -Headers $headers).value
foreach ($subscription in $subscriptions) {
    $base = "https://management.azure.com/subscriptions/$($subscription.subscriptionId)/resourceGroups/$ResourceGroup/providers/Microsoft.Web/sites"
    $sites = (Invoke-RestMethod -Uri "${base}?api-version=$apiVersion" -Headers $headers).value
    foreach ($site in $sites) {
        Invoke-RestMethod -Method Post -Uri "$base/$($site.name)/${action}?api-version=$apiVersion" -Headers $headers | Out-Null
        Write-Output "$action $($site.name)"
    }
}
