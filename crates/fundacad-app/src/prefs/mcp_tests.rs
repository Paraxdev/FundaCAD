use super::*;

#[test]
fn paths_are_quoted_for_their_shell() {
    assert_eq!(
        quoted(r"C:\Program Files\FundaCAD\fundacad-mcp.exe"),
        r#""C:\Program Files\FundaCAD\fundacad-mcp.exe""#
    );
    assert_eq!(quoted("/opt/funda cad/fundacad-mcp"), "'/opt/funda cad/fundacad-mcp'");
    assert_eq!(quoted("/home/o'neil/mcp"), r"'/home/o'\''neil/mcp'");
}

#[test]
fn each_host_gets_its_own_snippet() {
    let server = "/opt/fc/fundacad-mcp";
    assert_eq!(setup(Host::ClaudeCode, server, &[]), "claude mcp add --scope user fundacad -- '/opt/fc/fundacad-mcp'");
    assert_eq!(setup(Host::Other, server, &[]), "'/opt/fc/fundacad-mcp'");
    let block: serde_json::Value = serde_json::from_str(&setup(Host::ClaudeDesktop, server, &[])).unwrap();
    assert_eq!(block["mcpServers"]["fundacad"]["command"], server);
    assert_eq!(block["mcpServers"]["fundacad"]["args"], serde_json::json!([]));
}

#[test]
fn a_portable_build_is_its_own_server_with_mcp() {
    let server = r"D:\FundaCAD 2\fundacad.exe";
    assert_eq!(
        setup(Host::ClaudeCode, server, &["--mcp"]),
        r#"claude mcp add --scope user fundacad -- "D:\FundaCAD 2\fundacad.exe" --mcp"#
    );
    assert_eq!(setup(Host::Other, server, &["--mcp"]), r#""D:\FundaCAD 2\fundacad.exe" --mcp"#);
    let block: serde_json::Value = serde_json::from_str(&setup(Host::ClaudeDesktop, server, &["--mcp"])).unwrap();
    assert_eq!(block["mcpServers"]["fundacad"]["args"], serde_json::json!(["--mcp"]));
}
