use super::ApiClient;

/// Some remote servers refuse a history with calls when the request names no tools.
#[test]
fn only_a_local_final_answer_request_leaves_the_tools_out() {
    let mut config = crate::config::Config::default_for_tui();
    for (url, local) in [
        ("http://127.0.0.1:8080/v1/messages", true),
        ("https://models.example/v1/messages", false),
    ] {
        config.model_url = url.to_string();
        let client = ApiClient::new(&config).expect("client should build");
        assert!(client.offers_tools(false), "{url}");
        assert_eq!(client.offers_tools(true), !local, "{url}");
        let [usual, last] = [false, true].map(|last| client.fixed_prompt_tokens(last));
        assert_eq!(last < usual, local, "{url}");
    }
}
