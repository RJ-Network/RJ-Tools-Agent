# Who may use a named pipe? Prints the access rules of the running server's pipe and the current user.
param([string]$name)
$client = [IO.Pipes.NamedPipeClientStream]::new('.', $name, [IO.Pipes.PipeDirection]::InOut)
$client.Connect(3000)
try {
  $acl = [IO.Pipes.PipesAclExtensions]::GetAccessControl($client)
  [pscustomobject]@{
    me = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
    protected = $acl.AreAccessRulesProtected
    rules = @($acl.GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier]) | ForEach-Object { "$($_.AccessControlType) $($_.IdentityReference.Value)" })
  } | ConvertTo-Json -Compress
} finally { $client.Dispose() }
