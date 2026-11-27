# craft.config.psd1 - per-repo settings for start.ps1 and scripts\release.ps1.
# Standard: mcp-central-docs\standards\rust-artcraft\CRAFT_START_AND_RELEASE.md
# Smoke arguments: {db} becomes a throwaway database path. Empty list = no such smoke.
@{
    Name        = 'auditcraft'
    Display     = 'AuditCraft'
    AppPackage  = 'auditcraft-app'
    AppBin      = 'auditcraft'
    AppSmoke    = @('--smoke')
    CliPackage  = 'auditcraft-mcp'
    CliBin      = 'auditcraft-mcp'
    CliSmoke    = @('--db', '{db}', 'demo', '--json')
    McpPackage  = 'auditcraft-mcp'
    McpBin      = 'auditcraft-mcp'
    McpArgs     = @('mcp')
    McpSmoke    = @('mcp')
    Installer   = $true
    Mcpb        = $true
}
