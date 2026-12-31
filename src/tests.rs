use super::*;
use serde_json::{from_value, json};
use tower_lsp::lsp_types::Position as LspPosition;

async fn check_positions(capabilities: Value, encoding: PositionEncodingKind, start: u32) {
    let (service, _socket) = LspService::new(Backend::new);
    let server = service.inner();
    let params = from_value(json!({"capabilities": capabilities})).unwrap();
    let init = server.initialize(params).await.unwrap();
    let uri = Url::parse("file:///example.ic10").unwrap();
    // The same identifier follows a three-byte character and a surrogate pair.
    let source = "define sample 42\nadd r0 HASH(\"中🦀\") sample 7";
    server.update_content(uri.clone(), source.into()).await;
    let mut diagnostics = Vec::new();
    server.update_definitions(&uri, &mut diagnostics).await;
    server.check_types(&uri, &mut diagnostics).await;

    let params = from_value(json!({
        "textDocument": {"uri": uri},
        "position": {"line": 1, "character": start + 1},
    }))
    .unwrap();
    let hover = server
        .hover(params)
        .await
        .unwrap()
        .expect("hover over sample");
    let span = |a, b| LspRange::new(LspPosition::new(1, a), LspPosition::new(1, b));
    assert_eq!(hover.range, Some(span(start, start + 6)));
    let extra = diagnostics
        .iter()
        .find(|d| d.message.starts_with("Superfluous"))
        .unwrap();
    assert_eq!(extra.range, span(start + 7, start + 8));

    let params = from_value(json!({"textDocument": {"uri": uri}})).unwrap();
    let Some(SemanticTokensResult::Tokens(tokens)) =
        server.semantic_tokens_full(params).await.unwrap()
    else {
        panic!("expected semantic tokens");
    };
    // HASH starts at column 7 and is separated from sample by one space.
    let hash = &tokens.data[tokens.data.len() - 3];
    let sample = &tokens.data[tokens.data.len() - 2];
    assert_eq!(hash.length, start - 8);
    assert_eq!(sample.delta_start, start - 7);
    assert_eq!(init.capabilities.position_encoding, Some(encoding));
}

#[tokio::test]
async fn defaults_to_utf16() {
    check_positions(json!({}), PositionEncodingKind::UTF16, 19).await;
}

#[tokio::test]
async fn supports_utf16_clients() {
    check_positions(
        json!({"general": {"positionEncodings": ["utf-16"]}}),
        PositionEncodingKind::UTF16,
        19,
    )
    .await;
}

#[tokio::test]
async fn keeps_utf8_when_offered() {
    check_positions(
        json!({"general": {"positionEncodings": ["utf-16", "utf-8"]}}),
        PositionEncodingKind::UTF8,
        23,
    )
    .await;
}
