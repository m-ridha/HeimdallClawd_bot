#[tokio::test(flavor = "current_thread")]
async fn heimdall_secret_overrides_reach_native_config_without_persistence() {
    let temp = tempfile::tempdir().unwrap();
    let template = std::fs::read_to_string(std::env::var("HEIMDALL_TEST_CONFIG").unwrap()).unwrap();
    std::fs::write(temp.path().join("config.toml"), template).unwrap();
    let token = "123456:TEST_token_abcdefghijklmnop";
    let opencode_key = concat!("sk-opencode-", "placeholder_secret_abcdef");
    let openrouter_key = concat!("sk-or-v1-", "placeholder_secret_abcdef");
    let tavily_key = concat!("tvly-test-", "placeholder_secret_abcdef");
    let deepgram_key = "fixture_deepgram_private_value";
    let cohere_key = "fixture_cohere_private_value";
    // This integration test has one current-thread case, in a separate test process.
    unsafe {
        std::env::set_var("ZEROCLAW_CONFIG_DIR", temp.path());
        std::env::set_var(
            "ZEROCLAW_providers__transcription__deepgram__voice__api_key",
            deepgram_key,
        );
        std::env::set_var("ZEROCLAW_memory__embedding_api_key", cohere_key);
        std::env::set_var("ZEROCLAW_web_search__tavily_api_key", tavily_key);
        std::env::set_var(
            "ZEROCLAW_providers__models__anthropic__custom__model",
            "placeholder-model",
        );
        std::env::set_var(
            "ZEROCLAW_providers__models__anthropic__custom__api_key",
            "sk-ant-fixture-private",
        );
        std::env::set_var(
            "ZEROCLAW_providers__models__opencode__default__api_key",
            opencode_key,
        );
        std::env::set_var(
            "ZEROCLAW_providers__models__openrouter__default__api_key",
            openrouter_key,
        );
        std::env::set_var("ZEROCLAW_channels__telegram__home__bot_token", token);
        std::env::set_var(
            "ZEROCLAW_gateway__paired_tokens",
            serde_json::json!([zeroclaw_config::pairing::PairingGuard::token_hash(
                "fixture_adapter_bearer_01234567890123456789"
            )])
            .to_string(),
        );
    }
    let config = zeroclaw_config::schema::Config::load_or_init()
        .await
        .unwrap();
    assert_eq!(config.gateway.host, "0.0.0.0");
    assert_eq!(config.resolve_active_storage().kind(), "sqlite");
    assert_eq!(config.storage.sqlite["default"].open_timeout_secs, Some(30));
    assert!(config.storage.sqlite["default"].path.is_none());
    assert!(!config.skills.open_skills_enabled);
    let pairing = zeroclaw_config::pairing::PairingGuard::new(
        true,
        &config.gateway.paired_tokens,
        Default::default(),
    );
    assert!(pairing.token_is_paired("fixture_adapter_bearer_01234567890123456789"));
    assert!(!pairing.token_is_paired("wrong_fixture_token"));
    assert!(
        zeroclaw_infra::parse_gateway_bind_socket_addr(&config.gateway.host, config.gateway.port)
            .is_ok()
    );
    assert_eq!(config.data_dir, temp.path().join("data"));
    assert_eq!(config.channels.telegram["home"].bot_token, token);
    assert_eq!(config.mcp_servers_for_agent("primary").len(), 4);
    assert!(config.mcp_servers_for_agent("unknown").is_empty());
    assert_eq!(
        config.agents["primary"].model_provider.as_str(),
        "openrouter.default"
    );
    let opencode = config.providers.models.find("opencode", "default").unwrap();
    assert_eq!(opencode.api_key.as_deref(), Some(opencode_key));
    assert_eq!(
        opencode.uri.as_deref(),
        Some("https://opencode.ai/inference/go/v1")
    );
    assert_eq!(opencode.model.as_deref(), Some("deepseek-v4.1-flash"));
    assert_eq!(opencode.context_window, Some(256_000));
    let opencode_route = config
        .model_routes
        .iter()
        .find(|r| r.hint == "opencode")
        .unwrap();
    assert_eq!(opencode_route.model_provider, "opencode.default");
    assert_eq!(opencode_route.model, "deepseek-v4.1-flash");
    assert!(
        config
            .model_routes
            .iter()
            .all(|r| r.hint != "opencode-free")
    );
    let openrouter = config
        .providers
        .models
        .find("openrouter", "default")
        .unwrap();
    assert_eq!(openrouter.api_key.as_deref(), Some(openrouter_key));
    assert_eq!(
        openrouter.model.as_deref(),
        Some("nvidia/nemotron-3-ultra-550b-a55b:free")
    );
    assert_eq!(openrouter.context_window, Some(256_000));
    assert_eq!(openrouter.wire_api, None);
    assert_eq!(
        openrouter.fallback_models,
        vec![
            "particle-ai/particle-1:free",
            "baidu/ernie-5.5-flash-preview:free",
            "nvidia/nemotron-3.5-super-vl:free",
            "openrouter/free",
        ]
    );
    let openrouter_route = config
        .model_routes
        .iter()
        .find(|r| r.hint == "openrouter")
        .unwrap();
    assert_eq!(openrouter_route.model_provider, "openrouter.default");
    assert_eq!(
        openrouter_route.model,
        "nvidia/nemotron-3-ultra-550b-a55b:free"
    );
    let gemini = &config.providers.models.gemini["default"];
    assert_eq!(gemini.base.model.as_deref(), Some("gemini-3.5-flash"));
    assert_eq!(gemini.base.context_window, Some(256_000));
    assert_eq!(gemini.auth_mode, None);
    let gemini_route = config
        .model_routes
        .iter()
        .find(|r| r.hint == "gemini")
        .unwrap();
    assert_eq!(gemini_route.model_provider, "gemini.default");
    assert_eq!(gemini_route.model, "gemini-3.5-flash");
    let custom = config.providers.models.find("anthropic", "custom").unwrap();
    assert_eq!(custom.model.as_deref(), Some("placeholder-model"));
    assert_eq!(custom.api_key.as_deref(), Some("sk-ant-fixture-private"));
    assert!(config.web_search.enabled);
    assert_eq!(config.web_search.search_provider, "tavily");
    assert_eq!(config.web_search.max_results, 3);
    assert_eq!(config.web_search.timeout_secs, 15);
    assert_eq!(
        config.web_search.tavily_api_key.as_deref(),
        Some(tavily_key)
    );
    assert!(config.transcription.enabled);
    assert_eq!(
        config.agents["primary"].transcription_provider.as_str(),
        "deepgram.voice"
    );
    let voice = &config.providers.transcription.deepgram["voice"];
    assert_eq!(voice.base.api_key.as_deref(), Some(deepgram_key));
    assert_eq!(voice.model.as_deref(), Some("nova-3"));
    assert!(config.tts.enabled);
    assert_eq!(config.tts.default_voice, "en-US-ChristopherNeural");
    assert_eq!(
        config.agents["primary"].tts_provider.as_str(),
        "edge.default"
    );
    let edge_tts = &config.providers.tts.edge["default"];
    assert_eq!(
        edge_tts.base.voice.as_deref(),
        Some("en-US-ChristopherNeural")
    );
    assert_eq!(edge_tts.base.binary_path.as_deref(), Some("edge-tts"));
    assert_eq!(config.memory.embedding_api_key.as_deref(), Some(cohere_key));
    assert_eq!(
        config.memory.embedding_provider,
        "custom:https://api.cohere.ai/compatibility/v1"
    );
    assert_eq!(config.memory.embedding_model, "embed-v5.0-fast");
    assert_eq!(config.memory.embedding_dimensions, 2048);
    assert_eq!(config.memory.candidate_multiplier, 4);
    assert!((config.memory.min_relevance_score - 0.3).abs() < 1e-9);
    assert!(!config.memory.dedup_on_write);
    assert!(config.memory.types.enabled);
    let known_paths: Vec<String> = config.prop_fields().into_iter().map(|f| f.name).collect();
    for (property, expected) in [
        ("memory.candidate-multiplier", "4"),
        ("memory.min-relevance-score", "0.3"),
        ("memory.dedup-on-write", "false"),
        ("memory.types.enabled", "true"),
    ] {
        let resolved = zeroclaw_config::helpers::resolve_field_path(&known_paths, property);
        assert_eq!(
            config.get_prop(&resolved).unwrap(),
            expected,
            "get_prop mismatch for {property} (resolved {resolved})"
        );
    }
    assert!(config.knowledge.auto_capture);
    assert!(config.a2a.client.enabled);
    assert!(!config.a2a.client.allow_private_hosts);
    let receipts = &config.runtime_profiles["primary"].tool_receipts;
    assert!(receipts.enabled);
    assert!(!receipts.show_in_response);
    assert!(!receipts.inject_system_prompt);
    let limits = config.resolved_context_limits_for_route("primary", "openai.codex", "gpt-6.1-sol");
    assert_eq!(limits.model_context_window, 475_000);
    assert_eq!(limits.context_token_budget, 192_000);
    assert_eq!(
        limits.model_context_window_source,
        zeroclaw_config::schema::ModelContextWindowSource::Configured,
    );
    assert_eq!(
        config.model_provider_context_window_opt("openai.codex", "fixture-other-model"),
        None,
    );
    let opencode_limits = config.resolved_context_limits_for_route(
        "primary",
        "opencode.default",
        "deepseek-v4.1-flash",
    );
    assert_eq!(opencode_limits.model_context_window, 256_000);
    assert_eq!(opencode_limits.context_token_budget, 192_000);
    assert_eq!(
        opencode_limits.model_context_window_source,
        zeroclaw_config::schema::ModelContextWindowSource::Configured,
    );
    assert_eq!(
        config.model_provider_context_window_opt("opencode.default", "fixture-other-model"),
        None,
        "Non-matching OpenCode models must not inherit the primary configured capacity",
    );
    let openrouter_limits = config.resolved_context_limits_for_route(
        "primary",
        "openrouter.default",
        "nvidia/nemotron-3-ultra-550b-a55b:free",
    );
    assert_eq!(openrouter_limits.model_context_window, 256_000);
    assert_eq!(openrouter_limits.context_token_budget, 192_000);
    assert_eq!(
        openrouter_limits.model_context_window_source,
        zeroclaw_config::schema::ModelContextWindowSource::Configured,
    );
    assert_eq!(
        config.model_provider_context_window_opt("openrouter.default", "openrouter/free"),
        None,
        "Same-alias fallback models must not borrow the primary configured capacity",
    );
    let gemini_limits =
        config.resolved_context_limits_for_route("primary", "gemini.default", "gemini-3.5-flash");
    assert_eq!(gemini_limits.model_context_window, 256_000);
    assert_eq!(gemini_limits.context_token_budget, 192_000);
    assert_eq!(
        gemini_limits.model_context_window_source,
        zeroclaw_config::schema::ModelContextWindowSource::Configured,
    );
    assert_eq!(
        config.model_provider_context_window_opt("gemini.default", "fixture-other-model"),
        None,
        "Non-matching Gemini models must not inherit the primary configured capacity",
    );
    config.save().await.unwrap();
    let saved = std::fs::read_to_string(temp.path().join("config.toml")).unwrap();
    assert!(!saved.contains("sk-ant-fixture-private"));
    assert!(!saved.contains(opencode_key));
    assert!(!saved.contains(openrouter_key));
    assert!(!saved.contains(tavily_key));
    assert!(!saved.contains(deepgram_key));
    assert!(!saved.contains(cohere_key));
    assert!(!saved.contains(token));
    assert!(!saved.contains("fixture_adapter_bearer_01234567890123456789"));
}
