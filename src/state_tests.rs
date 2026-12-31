use crate::config::Config;
use crate::state::{AppState, RebuildPlan};
use crate::store::Store;

#[test]
fn for_tests_builds_state_on_the_memory_store() {
    crate::testkit::install_crypto();
    let state = AppState::for_tests().unwrap();
    assert_eq!(state.store.describe(), "memory");
    assert!(state.config().limits.max_events > 0);
}

#[test]
fn rebuild_plan_follows_the_table() {
    let previous = Config::default();

    let mut domains = previous.clone();
    domains.dns.blocked_domains.push("ads.example".into());
    let plan = RebuildPlan::from_diff(&previous, &domains);
    assert!(plan.domains && !plan.filter && !plan.bypass);

    let mut lists = previous.clone();
    lists.dns.blocklists[0].enabled = false;
    let plan = RebuildPlan::from_diff(&previous, &lists);
    assert!(plan.domains && !plan.filter && !plan.bypass);

    let mut filter = previous.clone();
    filter.filtering.custom_rules.push("||ads.example^".into());
    let plan = RebuildPlan::from_diff(&previous, &filter);
    assert!(!plan.domains && plan.filter && !plan.bypass);

    let mut library = previous.clone();
    library.filtering.resources_url = None;
    let plan = RebuildPlan::from_diff(&previous, &library);
    assert!(!plan.domains && plan.filter && !plan.bypass);

    let mut trust = previous.clone();
    trust.filtering.lists[0].trusted = Some(false);
    let plan = RebuildPlan::from_diff(&previous, &trust);
    assert!(!plan.domains && plan.filter && !plan.bypass);

    let mut bypass = previous.clone();
    bypass.proxy.mitm_bypass.push("pinned.test".into());
    let plan = RebuildPlan::from_diff(&previous, &bypass);
    assert!(!plan.domains && !plan.filter && plan.bypass);

    let mut auth = previous.clone();
    auth.admin.auth_required = false;
    let plan = RebuildPlan::from_diff(&previous, &auth);
    assert!(!plan.any());
}

#[tokio::test]
async fn a_bad_library_is_reported_and_the_engine_still_builds() {
    crate::testkit::install_crypto();
    let store = std::sync::Arc::new(crate::store::MemStore::new());
    let mut config = Config::default();
    config.filtering.lists.clear();
    config.dns.blocklists.clear();
    config.filtering.resources_url = Some("https://example.test/resources.json".into());
    store.save_config(&config).unwrap();
    store
        .write_list("https://example.test/resources.json", b"not json")
        .unwrap();
    let state = AppState::create_for_tests(store).unwrap();
    state.reload().await;
    let status = state.list_status();
    let library = status.resource_library.expect("library status");
    assert!(library.error.unwrap_or_default().contains("not JSON"));
    assert!(state.filter().sources.is_empty());
}
