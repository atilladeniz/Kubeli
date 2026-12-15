use crate::k8s::AppState;
use k8s_openapi::api::apps::v1::{Deployment, ReplicaSet};
use k8s_openapi::api::core::v1::{Namespace, Pod, Service};
use k8s_openapi::api::networking::v1::{Ingress, NetworkPolicy};
use k8s_openapi::apimachinery::pkg::apis::meta::v1::LabelSelector;
use kube::api::{Api, ListParams, PartialObjectMeta};
use kube::ResourceExt;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{command, State};

/// Node types for the resource diagram
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum NodeType {
    Namespace,
    Ingress,
    Service,
    Deployment,
    Pod,
    External,
}

/// Node status for visual indicators
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum NodeStatus {
    Healthy,
    Warning,
    Error,
    Unknown,
}

/// Edge types for relationship visualization
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum EdgeType {
    Owns,     // OwnerReference / parent-child relationship
    Contains, // Namespace contains resources
    Routes,   // Ingress routes traffic to Service
    Selects,  // Service selects Pods via labels
    #[serde(rename = "cross_namespace")]
    CrossNamespace, // Cross-namespace Service/Pod/NetworkPolicy connection
}

/// A node in the resource graph
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphNode {
    pub id: String,
    pub uid: String,
    pub name: String,
    pub namespace: Option<String>,
    pub node_type: NodeType,
    pub status: NodeStatus,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub labels: HashMap<String, String>,
    pub parent_id: Option<String>, // For sub-flow grouping (React Flow parent node)
    // Additional metadata for display
    pub ready_status: Option<String>, // e.g., "2/3" for pods
    pub replicas: Option<String>,     // e.g., "3/3" for deployments
    #[serde(default)]
    pub subtitle: Option<String>, // e.g., "ClusterIP :80" or ingress host
    // Sub-flow properties
    pub is_group: bool,             // True for group container nodes
    pub child_count: Option<usize>, // Number of direct children for group sizing
}

/// An edge connecting two nodes
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphEdge {
    pub id: String,
    pub source: String, // Node ID
    pub target: String, // Node ID
    pub edge_type: EdgeType,
    pub label: Option<String>,
}

/// Complete graph data structure
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphData {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    #[serde(default)]
    pub errors: Vec<String>,
}

/// Helper function to convert BTreeMap to HashMap
fn btree_to_hashmap(btree: Option<BTreeMap<String, String>>) -> HashMap<String, String> {
    btree.map(|b| b.into_iter().collect()).unwrap_or_default()
}

/// Determine pod status
fn get_pod_status(pod: &Pod) -> NodeStatus {
    let status = pod.status.as_ref();
    let phase = status.and_then(|s| s.phase.as_ref()).map(|s| s.as_str());

    match phase {
        Some("Running") => {
            let container_statuses = status.and_then(|s| s.container_statuses.as_ref());
            if let Some(statuses) = container_statuses {
                if statuses.iter().all(|cs| cs.ready) {
                    NodeStatus::Healthy
                } else {
                    NodeStatus::Warning
                }
            } else {
                NodeStatus::Healthy
            }
        }
        Some("Succeeded") => NodeStatus::Healthy,
        Some("Pending") => NodeStatus::Warning,
        Some("Failed") => NodeStatus::Error,
        _ => NodeStatus::Unknown,
    }
}

/// Determine deployment status
fn get_deployment_status(deployment: &Deployment) -> NodeStatus {
    let status = deployment.status.as_ref();
    let ready = status.and_then(|s| s.ready_replicas).unwrap_or(0);
    let desired = deployment
        .spec
        .as_ref()
        .and_then(|s| s.replicas)
        .unwrap_or(0);

    if ready == desired && desired > 0 {
        NodeStatus::Healthy
    } else if ready > 0 {
        NodeStatus::Warning
    } else if desired > 0 {
        NodeStatus::Error
    } else {
        NodeStatus::Unknown
    }
}

/// Extract backend service names -> list of path labels referenced by an Ingress.
fn extract_ingress_service_refs(ingress: &Ingress) -> BTreeMap<String, Vec<String>> {
    let mut refs: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let Some(spec) = ingress.spec.as_ref() else {
        return refs;
    };

    if let Some(svc) = spec
        .default_backend
        .as_ref()
        .and_then(|b| b.service.as_ref())
    {
        refs.entry(svc.name.clone())
            .or_default()
            .push("*".to_string());
    }

    if let Some(rules) = spec.rules.as_ref() {
        for rule in rules {
            if let Some(http) = rule.http.as_ref() {
                for path in &http.paths {
                    if let Some(svc) = path.backend.service.as_ref() {
                        let path_label = path.path.clone().unwrap_or_else(|| "/".to_string());
                        let entry = refs.entry(svc.name.clone()).or_default();
                        if !entry.contains(&path_label) {
                            entry.push(path_label);
                        }
                    }
                }
            }
        }
    }

    refs
}

/// Format up to 2 unique Ingress hosts as a short subtitle.
fn extract_ingress_hosts(ingress: &Ingress) -> Option<String> {
    let rules = ingress.spec.as_ref()?.rules.as_ref()?;
    let mut hosts: Vec<String> = Vec::new();
    for rule in rules {
        if let Some(host) = rule.host.as_ref().filter(|h| !h.is_empty()) {
            if !hosts.contains(host) {
                hosts.push(host.clone());
            }
        }
    }
    if hosts.is_empty() {
        return None;
    }
    if hosts.len() <= 2 {
        Some(hosts.join(", "))
    } else {
        Some(format!("{}, {} +{}", hosts[0], hosts[1], hosts.len() - 2))
    }
}

/// Format Service type and primary ports as a short subtitle.
fn format_service_subtitle(service: &Service) -> Option<String> {
    let spec = service.spec.as_ref()?;
    let svc_type = spec.type_.as_deref().unwrap_or("ClusterIP");
    let ports: Vec<String> = spec
        .ports
        .as_deref()
        .unwrap_or_default()
        .iter()
        .take(2)
        .map(|p| format!(":{}", p.port))
        .collect();
    if ports.is_empty() {
        Some(svc_type.to_string())
    } else {
        Some(format!("{} {}", svc_type, ports.join(",")))
    }
}

/// Return true when a Service's non-empty selector matches all key-value pairs in pod_labels.
fn service_matches_pod(service: &Service, pod_labels: &HashMap<String, String>) -> bool {
    let Some(selector) = service.spec.as_ref().and_then(|s| s.selector.as_ref()) else {
        return false;
    };
    if selector.is_empty() {
        return false;
    }
    selector
        .iter()
        .all(|(k, v)| pod_labels.get(k).is_some_and(|pv| pv == v))
}

fn get_ingress_status(
    backend_services: &[String],
    existing_services: &HashSet<(String, String)>,
    ns: &str,
) -> NodeStatus {
    if backend_services.is_empty() {
        return NodeStatus::Unknown;
    }
    let all_exist = backend_services
        .iter()
        .all(|svc_name| existing_services.contains(&(ns.to_string(), svc_name.clone())));
    if all_exist {
        NodeStatus::Healthy
    } else {
        NodeStatus::Warning
    }
}

fn get_service_status(service: &Service, matched_pod_statuses: &[&NodeStatus]) -> NodeStatus {
    let spec = service.spec.as_ref();
    if spec.and_then(|s| s.type_.as_deref()) == Some("ExternalName") {
        return NodeStatus::Healthy;
    }
    let has_selector = spec
        .and_then(|s| s.selector.as_ref())
        .is_some_and(|sel| !sel.is_empty());
    if !has_selector {
        return NodeStatus::Unknown;
    }
    if matched_pod_statuses.is_empty() {
        return NodeStatus::Warning;
    }
    if matched_pod_statuses
        .iter()
        .any(|s| matches!(s, NodeStatus::Healthy))
    {
        NodeStatus::Healthy
    } else {
        NodeStatus::Warning
    }
}

fn is_valid_k8s_label(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 63
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !s.starts_with('-')
        && !s.ends_with('-')
}

/// Extract cross-namespace `(service_name, namespace)` pairs from a text string
/// (Service `externalName`, Pod `env[].value`, or container `args`).
fn extract_cross_ns_dns_refs(
    text: &str,
    current_ns: &str,
    allow_two_part: bool,
    known_namespaces: &HashSet<String>,
) -> Vec<(String, String)> {
    let mut results = Vec::new();
    for raw_token in text.split(|c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '"' | '\'' | ',' | ';' | '/' | '?' | '@' | ':' | '(' | ')' | '[' | ']' | '='
            )
    }) {
        let token = raw_token.trim_matches('.').to_ascii_lowercase();
        if token.is_empty() || !token.contains('.') {
            continue;
        }

        let target_pair = if let Some(prefix) = token.strip_suffix(".svc.cluster.local") {
            prefix.split_once('.')
        } else if let Some(prefix) = token.strip_suffix(".svc") {
            prefix.split_once('.')
        } else if allow_two_part {
            token
                .split_once('.')
                .filter(|(_, ns)| known_namespaces.contains(*ns))
        } else {
            None
        };

        if let Some((svc, ns)) = target_pair {
            if !svc.contains('.')
                && !ns.contains('.')
                && ns != current_ns
                && is_valid_k8s_label(svc)
                && is_valid_k8s_label(ns)
            {
                let pair = (svc.to_string(), ns.to_string());
                if !results.contains(&pair) {
                    results.push(pair);
                }
            }
        }
    }
    results
}

fn extract_pod_cross_ns_refs(
    pod: &Pod,
    pod_ns: &str,
    known_namespaces: &HashSet<String>,
) -> Vec<(String, String)> {
    let mut refs = Vec::new();
    let Some(spec) = pod.spec.as_ref() else {
        return refs;
    };

    let containers = spec
        .containers
        .iter()
        .chain(spec.init_containers.iter().flatten());

    for c in containers {
        if let Some(envs) = c.env.as_ref() {
            for env in envs {
                if let Some(val) = env.value.as_deref() {
                    for pair in extract_cross_ns_dns_refs(val, pod_ns, false, known_namespaces) {
                        if !refs.contains(&pair) {
                            refs.push(pair);
                        }
                    }
                }
            }
        }
        if let Some(args) = c.args.as_ref() {
            for arg in args {
                for pair in extract_cross_ns_dns_refs(arg, pod_ns, false, known_namespaces) {
                    if !refs.contains(&pair) {
                        refs.push(pair);
                    }
                }
            }
        }
    }
    refs
}

fn label_selector_matches_labels(
    selector: &LabelSelector,
    labels: &HashMap<String, String>,
) -> bool {
    if let Some(match_labels) = selector.match_labels.as_ref() {
        for (k, v) in match_labels {
            if labels.get(k) != Some(v) {
                return false;
            }
        }
    }
    if let Some(exprs) = selector.match_expressions.as_ref() {
        for expr in exprs {
            let val = labels.get(&expr.key);
            let values = expr.values.as_deref().unwrap_or_default();
            let ok = match expr.operator.as_str() {
                "In" => val.is_some_and(|v| values.contains(v)),
                "NotIn" => val.is_none_or(|v| !values.contains(v)),
                "Exists" => val.is_some(),
                "DoesNotExist" => val.is_none(),
                _ => false,
            };
            if !ok {
                return false;
            }
        }
    }
    true
}

fn extract_netpol_source_namespaces(np: &NetworkPolicy, current_ns: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Some(rules) = np.spec.as_ref().and_then(|s| s.ingress.as_ref()) else {
        return out;
    };
    for rule in rules {
        let Some(peers) = rule.from.as_ref() else {
            continue;
        };
        for peer in peers {
            let Some(ns_sel) = peer.namespace_selector.as_ref() else {
                continue;
            };
            if let Some(ns_name) = ns_sel
                .match_labels
                .as_ref()
                .and_then(|m| m.get("kubernetes.io/metadata.name"))
            {
                if ns_name != current_ns && !out.contains(ns_name) {
                    out.push(ns_name.clone());
                }
            }
            if let Some(exprs) = ns_sel.match_expressions.as_ref() {
                for expr in exprs {
                    if expr.key == "kubernetes.io/metadata.name" && expr.operator == "In" {
                        for val in expr.values.as_deref().unwrap_or_default() {
                            if val != current_ns && !out.contains(val) {
                                out.push(val.clone());
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

const GRAPH_LIST_PAGE_LIMIT: u32 = 500;
const GRAPH_LIST_TIMEOUT: Duration = Duration::from_secs(20);

fn is_expired_continue(e: &kube::Error) -> bool {
    matches!(e, kube::Error::Api(resp) if resp.code == 410)
}

/// ExternalName Services across the cluster, per context. Listing every
/// Service on each diagram fetch is expensive on large clusters, and these
/// only feed the inbound cross-namespace edges, so a minute-old view is fine.
const EXTERNAL_SVC_TTL: Duration = Duration::from_secs(60);
static EXTERNAL_SVC_CACHE: Mutex<Option<(String, Instant, Vec<Service>)>> = Mutex::new(None);

async fn list_paginated<K>(api: &Api<K>, label: &str) -> Result<Vec<K>, String>
where
    K: kube::Resource + Clone + serde::de::DeserializeOwned + std::fmt::Debug,
    <K as kube::Resource>::DynamicType: Default,
{
    let mut out = Vec::new();
    let mut continue_token: Option<String> = None;
    let mut restarted = false;
    loop {
        let mut lp = ListParams::default().limit(GRAPH_LIST_PAGE_LIMIT);
        if let Some(token) = &continue_token {
            lp = lp.continue_token(token);
        }
        let list = match tokio::time::timeout(GRAPH_LIST_TIMEOUT, api.list(&lp))
            .await
            .map_err(|_| format!("{label}: timed out after {}s", GRAPH_LIST_TIMEOUT.as_secs()))?
        {
            Ok(list) => list,
            // The continue token expired between pages (410 Gone): start over once.
            Err(e) if is_expired_continue(&e) && continue_token.is_some() && !restarted => {
                restarted = true;
                continue_token = None;
                out.clear();
                continue;
            }
            Err(e) => return Err(format!("{label}: {e}")),
        };
        continue_token = list.metadata.continue_.clone().filter(|t| !t.is_empty());
        out.extend(list.items);
        if continue_token.is_none() {
            break;
        }
    }
    Ok(out)
}

async fn list_metadata_paginated<K>(
    api: &Api<K>,
    label: &str,
) -> Result<Vec<PartialObjectMeta<K>>, String>
where
    K: kube::Resource + Clone + serde::de::DeserializeOwned + std::fmt::Debug,
    <K as kube::Resource>::DynamicType: Default,
{
    let mut out = Vec::new();
    let mut continue_token: Option<String> = None;
    let mut restarted = false;
    loop {
        let mut lp = ListParams::default().limit(GRAPH_LIST_PAGE_LIMIT);
        if let Some(token) = &continue_token {
            lp = lp.continue_token(token);
        }
        let list = match tokio::time::timeout(GRAPH_LIST_TIMEOUT, api.list_metadata(&lp))
            .await
            .map_err(|_| format!("{label}: timed out after {}s", GRAPH_LIST_TIMEOUT.as_secs()))?
        {
            Ok(list) => list,
            // The continue token expired between pages (410 Gone): start over once.
            Err(e) if is_expired_continue(&e) && continue_token.is_some() && !restarted => {
                restarted = true;
                continue_token = None;
                out.clear();
                continue;
            }
            Err(e) => return Err(format!("{label}: {e}")),
        };
        continue_token = list.metadata.continue_.clone().filter(|t| !t.is_empty());
        out.extend(list.items);
        if continue_token.is_none() {
            break;
        }
    }
    Ok(out)
}

/// List a namespaced resource either cluster-wide or per selected namespace.
/// Returns `(items, errors)` so multiple resource types can be fetched concurrently.
async fn list_scoped<K>(
    client: &kube::Client,
    namespaces: &[String],
    label: &str,
) -> (Vec<K>, Vec<String>)
where
    K: kube::Resource<Scope = k8s_openapi::NamespaceResourceScope>
        + Clone
        + serde::de::DeserializeOwned
        + std::fmt::Debug,
    <K as kube::Resource>::DynamicType: Default,
{
    let mut errors = Vec::new();
    if namespaces.is_empty() {
        let api = Api::<K>::all(client.clone());
        match list_paginated(&api, label).await {
            Ok(items) => (items, errors),
            Err(e) => {
                errors.push(e);
                (Vec::new(), errors)
            }
        }
    } else {
        let mut out = Vec::new();
        for ns in namespaces {
            let api = Api::<K>::namespaced(client.clone(), ns);
            match list_paginated(&api, &format!("{label} ({ns})")).await {
                Ok(items) => out.extend(items),
                Err(e) => errors.push(e),
            }
        }
        (out, errors)
    }
}

/// List only ObjectMeta (`PartialObjectMeta`) for a namespaced resource,
/// avoiding downloading/deserializing large `spec`/`status` payloads.
async fn list_metadata_scoped<K>(
    client: &kube::Client,
    namespaces: &[String],
    label: &str,
) -> (Vec<PartialObjectMeta<K>>, Vec<String>)
where
    K: kube::Resource<Scope = k8s_openapi::NamespaceResourceScope>
        + Clone
        + serde::de::DeserializeOwned
        + std::fmt::Debug,
    <K as kube::Resource>::DynamicType: Default,
{
    let mut errors = Vec::new();
    if namespaces.is_empty() {
        let api = Api::<K>::all(client.clone());
        match list_metadata_paginated(&api, label).await {
            Ok(items) => (items, errors),
            Err(e) => {
                errors.push(e);
                (Vec::new(), errors)
            }
        }
    } else {
        let mut out = Vec::new();
        for ns in namespaces {
            let api = Api::<K>::namespaced(client.clone(), ns);
            match list_metadata_paginated(&api, &format!("{label} ({ns})")).await {
                Ok(items) => out.extend(items),
                Err(e) => errors.push(e),
            }
        }
        (out, errors)
    }
}

/// Pure graph assembly helper for resource diagram & tracing.
#[allow(clippy::too_many_arguments)]
fn build_resource_graph(
    namespaces_list: Vec<PartialObjectMeta<Namespace>>,
    deployments: Vec<Deployment>,
    replicasets: Vec<PartialObjectMeta<ReplicaSet>>,
    pods: Vec<Pod>,
    services: Vec<Service>,
    ingresses: Vec<Ingress>,
    network_policies: Vec<NetworkPolicy>,
    cluster_external_services: Vec<Service>,
    filter_namespaces: &[String],
    errors: Vec<String>,
) -> GraphData {
    let mut nodes: Vec<GraphNode> = Vec::new();
    let mut edges: Vec<GraphEdge> = Vec::new();
    let mut seen_edges: HashSet<String> = HashSet::new();

    // When a single namespace is selected (normal tracing view), omit the outer
    // Namespace wrapper box so Ingress -> Service -> Workload -> Pod flows cleanly.
    let single_namespace_mode = filter_namespaces.len() == 1;
    let filter_ns = !filter_namespaces.is_empty();
    let ns_set: HashSet<&str> = filter_namespaces.iter().map(|s| s.as_str()).collect();
    let known_namespaces: HashSet<String> = namespaces_list
        .iter()
        .map(|n| n.name_any())
        .chain(filter_namespaces.iter().cloned())
        .collect();
    let loaded_namespaces: HashSet<String> = if filter_namespaces.is_empty() {
        known_namespaces.clone()
    } else {
        filter_namespaces.iter().cloned().collect()
    };

    let mut ns_child_count: HashMap<String, usize> = HashMap::new();
    let mut deploy_child_count: HashMap<String, usize> = HashMap::new();

    // 1. Namespace group nodes (only in multi-namespace / cluster-wide mode)
    if !single_namespace_mode {
        let mut created_ns: HashSet<String> = HashSet::new();
        for ns in namespaces_list {
            let name = ns.name_any();
            if filter_ns && !ns_set.contains(name.as_str()) {
                continue;
            }
            if !created_ns.insert(name.clone()) {
                continue;
            }
            let uid = ns.metadata.uid.clone().unwrap_or_default();
            let id = format!("ns-{}", name);
            ns_child_count.insert(id.clone(), 0);

            nodes.push(GraphNode {
                id,
                uid,
                name,
                namespace: None,
                node_type: NodeType::Namespace,
                status: NodeStatus::Healthy,
                labels: HashMap::new(),
                parent_id: None,
                ready_status: None,
                replicas: None,
                subtitle: None,
                is_group: true,
                child_count: None,
            });
        }
        // Guarantee a Namespace group node exists for every requested namespace
        // even when cluster-wide Namespace listing is forbidden (RBAC) or omitted.
        for name in filter_namespaces {
            if !created_ns.insert(name.clone()) {
                continue;
            }
            let id = format!("ns-{}", name);
            ns_child_count.insert(id.clone(), 0);

            nodes.push(GraphNode {
                id: id.clone(),
                uid: id,
                name: name.clone(),
                namespace: None,
                node_type: NodeType::Namespace,
                status: NodeStatus::Healthy,
                labels: HashMap::new(),
                parent_id: None,
                ready_status: None,
                replicas: None,
                subtitle: None,
                is_group: true,
                child_count: None,
            });
        }
    }

    let top_level_parent = |ns: &str, counts: &mut HashMap<String, usize>| -> Option<String> {
        if single_namespace_mode {
            None
        } else {
            let ns_id = format!("ns-{}", ns);
            *counts.entry(ns_id.clone()).or_insert(0) += 1;
            Some(ns_id)
        }
    };

    // 2. Deployments (group nodes containing pods)
    for deployment in deployments {
        let ns = deployment.namespace().unwrap_or_default();
        let name = deployment.name_any();
        let uid = deployment.metadata.uid.clone().unwrap_or_default();
        let id = format!("deploy-{}-{}", ns, name);

        let status = get_deployment_status(&deployment);
        let ready = deployment
            .status
            .as_ref()
            .and_then(|s| s.ready_replicas)
            .unwrap_or(0);
        let desired = deployment
            .spec
            .as_ref()
            .and_then(|s| s.replicas)
            .unwrap_or(0);

        deploy_child_count.insert(id.clone(), 0);
        let parent_id = top_level_parent(&ns, &mut ns_child_count);

        nodes.push(GraphNode {
            id,
            uid,
            name,
            namespace: Some(ns),
            node_type: NodeType::Deployment,
            status,
            labels: HashMap::new(),
            parent_id,
            ready_status: None,
            replicas: Some(format!("{}/{}", ready, desired)),
            subtitle: None,
            is_group: true,
            child_count: None,
        });
    }

    // 3. ReplicaSet -> Deployment mapping via ownerReferences
    let mut rs_to_deploy: HashMap<String, String> = HashMap::new();
    for rs in replicasets {
        let ns = rs.namespace().unwrap_or_default();
        let Some(uid) = rs.metadata.uid.clone() else {
            continue;
        };
        if let Some(owner) = rs
            .metadata
            .owner_references
            .as_deref()
            .unwrap_or_default()
            .iter()
            .find(|o| o.kind == "Deployment")
        {
            rs_to_deploy.insert(uid, format!("deploy-{}-{}", ns, owner.name));
        }
    }

    // 4. Pods (leaf nodes inside deployments or top-level)
    // Keep pod metadata (id, ns, status, labels, cross-ns DNS refs) for tracing.
    struct PodRef {
        id: String,
        ns: String,
        status: NodeStatus,
        labels: HashMap<String, String>,
        cross_ns_refs: Vec<(String, String)>,
    }
    let mut pod_refs: Vec<PodRef> = Vec::with_capacity(pods.len());

    for pod in pods {
        let ns = pod.namespace().unwrap_or_default();
        let name = pod.name_any();
        let uid = pod.metadata.uid.clone().unwrap_or_default();
        let id = format!("pod-{}-{}", ns, name);

        let status = get_pod_status(&pod);
        let labels = btree_to_hashmap(pod.metadata.labels.clone());
        let cross_ns_refs = extract_pod_cross_ns_refs(&pod, &ns, &known_namespaces);

        let container_statuses = pod
            .status
            .as_ref()
            .and_then(|s| s.container_statuses.as_ref());
        let ready_status = container_statuses.map(|statuses| {
            let ready = statuses.iter().filter(|cs| cs.ready).count();
            format!("{}/{}", ready, statuses.len())
        });

        let parent_deployment_id = pod
            .metadata
            .owner_references
            .as_deref()
            .unwrap_or_default()
            .iter()
            .find(|o| o.kind == "ReplicaSet")
            .and_then(|o| rs_to_deploy.get(&o.uid))
            .filter(|deploy_id| deploy_child_count.contains_key(*deploy_id))
            .cloned();

        if let Some(deploy_id) = &parent_deployment_id {
            *deploy_child_count.entry(deploy_id.clone()).or_insert(0) += 1;
        }

        let parent_id = if let Some(deploy_id) = parent_deployment_id {
            Some(deploy_id)
        } else {
            top_level_parent(&ns, &mut ns_child_count)
        };

        pod_refs.push(PodRef {
            id: id.clone(),
            ns: ns.clone(),
            status: status.clone(),
            labels,
            cross_ns_refs,
        });

        nodes.push(GraphNode {
            id,
            uid,
            name,
            namespace: Some(ns),
            node_type: NodeType::Pod,
            status,
            labels: HashMap::new(),
            parent_id,
            ready_status,
            replicas: None,
            subtitle: None,
            is_group: false,
            child_count: None,
        });
    }

    // 5. Services + Service -> Pod edges (via spec.selector matching Pod labels)
    let mut existing_services: HashSet<(String, String)> = HashSet::new();
    let mut service_pods: HashMap<String, HashSet<String>> = HashMap::new();
    let mut service_external_targets: Vec<(String, String, String, String)> = Vec::new();
    for service in services {
        let ns = service.namespace().unwrap_or_default();
        let name = service.name_any();
        let uid = service.metadata.uid.clone().unwrap_or_default();
        let id = format!("svc-{}-{}", ns, name);
        existing_services.insert((ns.clone(), name.clone()));

        let mut matched_statuses: Vec<&NodeStatus> = Vec::new();
        for pod_ref in &pod_refs {
            if pod_ref.ns == ns && service_matches_pod(&service, &pod_ref.labels) {
                matched_statuses.push(&pod_ref.status);
                service_pods
                    .entry(id.clone())
                    .or_default()
                    .insert(pod_ref.id.clone());
                let edge_id = format!("edge-{}-to-{}", id, pod_ref.id);
                if seen_edges.insert(edge_id.clone()) {
                    edges.push(GraphEdge {
                        id: edge_id,
                        source: id.clone(),
                        target: pod_ref.id.clone(),
                        edge_type: EdgeType::Selects,
                        label: Some("selects".to_string()),
                    });
                }
            }
        }

        if let Some(spec) = service.spec.as_ref() {
            if spec.type_.as_deref() == Some("ExternalName") {
                if let Some(ext_name) = spec.external_name.as_deref() {
                    for (target_svc, target_ns) in
                        extract_cross_ns_dns_refs(ext_name, &ns, true, &known_namespaces)
                    {
                        service_external_targets.push((
                            id.clone(),
                            ns.clone(),
                            target_svc,
                            target_ns,
                        ));
                    }
                }
            }
        }

        let status = get_service_status(&service, &matched_statuses);
        let subtitle = format_service_subtitle(&service);
        let ready_status = if matched_statuses.is_empty() {
            None
        } else {
            Some(format!("{} pods", matched_statuses.len()))
        };
        let parent_id = top_level_parent(&ns, &mut ns_child_count);

        nodes.push(GraphNode {
            id,
            uid,
            name,
            namespace: Some(ns),
            node_type: NodeType::Service,
            status,
            labels: HashMap::new(),
            parent_id,
            ready_status,
            replicas: None,
            subtitle,
            is_group: false,
            child_count: None,
        });
    }

    // 6. Ingresses + Ingress -> Service edges (via spec.rules / defaultBackend)
    for ingress in ingresses {
        let ns = ingress.namespace().unwrap_or_default();
        let name = ingress.name_any();
        let uid = ingress.metadata.uid.clone().unwrap_or_default();
        let id = format!("ing-{}-{}", ns, name);

        let service_refs = extract_ingress_service_refs(&ingress);
        let backend_names: Vec<String> = service_refs.keys().cloned().collect();
        let status = get_ingress_status(&backend_names, &existing_services, &ns);
        let subtitle = extract_ingress_hosts(&ingress);
        let ready_status = if backend_names.is_empty() {
            None
        } else {
            Some(format!("{} svc", backend_names.len()))
        };

        for (svc_name, paths) in service_refs {
            if existing_services.contains(&(ns.clone(), svc_name.clone())) {
                let target_id = format!("svc-{}-{}", ns, svc_name);
                let label = if paths.is_empty() {
                    "routes".to_string()
                } else {
                    paths.into_iter().take(2).collect::<Vec<_>>().join(", ")
                };
                edges.push(GraphEdge {
                    id: format!("edge-{}-to-{}", id, target_id),
                    source: id.clone(),
                    target: target_id,
                    edge_type: EdgeType::Routes,
                    label: Some(label),
                });
            }
        }

        let parent_id = top_level_parent(&ns, &mut ns_child_count);

        nodes.push(GraphNode {
            id,
            uid,
            name,
            namespace: Some(ns),
            node_type: NodeType::Ingress,
            status,
            labels: HashMap::new(),
            parent_id,
            ready_status,
            replicas: None,
            subtitle,
            is_group: false,
            child_count: None,
        });
    }

    // 7. Cross-namespace connections (outbound + inbound)
    let mut external_nodes: HashMap<String, GraphNode> = HashMap::new();
    let resolve_cross_ns_target = |target_ns: &str,
                                   target_svc: &str,
                                   external_nodes: &mut HashMap<String, GraphNode>|
     -> Option<String> {
        if loaded_namespaces.contains(target_ns) {
            existing_services
                .contains(&(target_ns.to_string(), target_svc.to_string()))
                .then(|| format!("svc-{}-{}", target_ns, target_svc))
        } else {
            let ext_id = format!("ext-{}-{}", target_ns, target_svc);
            external_nodes
                .entry(ext_id.clone())
                .or_insert_with(|| GraphNode {
                    id: ext_id.clone(),
                    uid: ext_id.clone(),
                    name: target_svc.to_string(),
                    namespace: Some(target_ns.to_string()),
                    node_type: NodeType::External,
                    status: NodeStatus::Unknown,
                    labels: HashMap::new(),
                    parent_id: None,
                    ready_status: None,
                    replicas: None,
                    subtitle: Some(format!("ns: {}", target_ns)),
                    is_group: false,
                    child_count: None,
                });
            Some(ext_id)
        }
    };

    // 7a. Outbound from ExternalName Services
    for (source_id, _src_ns, target_svc, target_ns) in service_external_targets {
        if let Some(target_id) =
            resolve_cross_ns_target(&target_ns, &target_svc, &mut external_nodes)
        {
            let edge_id = format!("edge-{}-to-{}", source_id, target_id);
            if seen_edges.insert(edge_id.clone()) {
                edges.push(GraphEdge {
                    id: edge_id,
                    source: source_id,
                    target: target_id,
                    edge_type: EdgeType::CrossNamespace,
                    label: Some(format!("→ {}", target_ns)),
                });
            }
        }
    }

    // 7b. Outbound from Pod env/args DNS references
    for pod_ref in &pod_refs {
        for (target_svc, target_ns) in &pod_ref.cross_ns_refs {
            if let Some(target_id) =
                resolve_cross_ns_target(target_ns, target_svc, &mut external_nodes)
            {
                let edge_id = format!("edge-{}-to-{}", pod_ref.id, target_id);
                if seen_edges.insert(edge_id.clone()) {
                    edges.push(GraphEdge {
                        id: edge_id,
                        source: pod_ref.id.clone(),
                        target: target_id,
                        edge_type: EdgeType::CrossNamespace,
                        label: Some(format!("→ {}", target_ns)),
                    });
                }
            }
        }
    }

    // 7c. Inbound from external namespaces' ExternalName Services
    for ext_svc in cluster_external_services {
        let src_ns = ext_svc.namespace().unwrap_or_default();
        if loaded_namespaces.contains(&src_ns) {
            continue;
        }
        let Some(spec) = ext_svc.spec.as_ref() else {
            continue;
        };
        if spec.type_.as_deref() != Some("ExternalName") {
            continue;
        }
        let Some(ext_target) = spec.external_name.as_deref() else {
            continue;
        };
        let src_name = ext_svc.name_any();
        for (target_svc, target_ns) in
            extract_cross_ns_dns_refs(ext_target, &src_ns, true, &known_namespaces)
        {
            if loaded_namespaces.contains(&target_ns)
                && existing_services.contains(&(target_ns.clone(), target_svc.clone()))
            {
                let ext_id = format!("ext-{}-{}", src_ns, src_name);
                external_nodes
                    .entry(ext_id.clone())
                    .or_insert_with(|| GraphNode {
                        id: ext_id.clone(),
                        uid: ext_id.clone(),
                        name: src_name.clone(),
                        namespace: Some(src_ns.clone()),
                        node_type: NodeType::External,
                        status: NodeStatus::Unknown,
                        labels: HashMap::new(),
                        parent_id: None,
                        ready_status: None,
                        replicas: None,
                        subtitle: Some(format!("ns: {}", src_ns)),
                        is_group: false,
                        child_count: None,
                    });
                let target_id = format!("svc-{}-{}", target_ns, target_svc);
                let edge_id = format!("edge-{}-to-{}", ext_id, target_id);
                if seen_edges.insert(edge_id.clone()) {
                    edges.push(GraphEdge {
                        id: edge_id,
                        source: ext_id,
                        target: target_id,
                        edge_type: EdgeType::CrossNamespace,
                        label: Some(format!("from {}", src_ns)),
                    });
                }
            }
        }
    }

    // 7d. Inbound from NetworkPolicy namespaceSelector (when source namespace is not loaded)
    for np in network_policies {
        let ns = np.namespace().unwrap_or_default();
        let source_namespaces = extract_netpol_source_namespaces(&np, &ns);
        if source_namespaces.is_empty() {
            continue;
        }
        let pod_selector = np.spec.as_ref().and_then(|s| s.pod_selector.as_ref());
        let matching_pod_ids: HashSet<String> = pod_refs
            .iter()
            .filter(|p| {
                p.ns == ns
                    && pod_selector.is_none_or(|sel| label_selector_matches_labels(sel, &p.labels))
            })
            .map(|p| p.id.clone())
            .collect();
        if matching_pod_ids.is_empty() {
            continue;
        }

        // Prefer connecting to Services covering those pods to keep the diagram tidy
        let matching_svc_ids: Vec<String> = service_pods
            .iter()
            .filter(|(_, pods)| pods.iter().any(|pid| matching_pod_ids.contains(pid)))
            .map(|(svc_id, _)| svc_id.clone())
            .collect();
        let targets: Vec<String> = if matching_svc_ids.is_empty() {
            matching_pod_ids.into_iter().collect()
        } else {
            matching_svc_ids
        };

        for from_ns in source_namespaces {
            if loaded_namespaces.contains(&from_ns) {
                continue;
            }
            let ext_id = format!("ext-ns-{}", from_ns);
            external_nodes
                .entry(ext_id.clone())
                .or_insert_with(|| GraphNode {
                    id: ext_id.clone(),
                    uid: ext_id.clone(),
                    name: from_ns.clone(),
                    namespace: Some(from_ns.clone()),
                    node_type: NodeType::External,
                    status: NodeStatus::Unknown,
                    labels: HashMap::new(),
                    parent_id: None,
                    ready_status: None,
                    replicas: None,
                    subtitle: Some(format!("ns: {}", from_ns)),
                    is_group: false,
                    child_count: None,
                });
            for target_id in &targets {
                let edge_id = format!("edge-{}-to-{}", ext_id, target_id);
                if seen_edges.insert(edge_id.clone()) {
                    edges.push(GraphEdge {
                        id: edge_id,
                        source: ext_id.clone(),
                        target: target_id.clone(),
                        edge_type: EdgeType::CrossNamespace,
                        label: Some(format!("from {}", from_ns)),
                    });
                }
            }
        }
    }

    nodes.extend(external_nodes.into_values());

    // Update child counts for group nodes
    for node in &mut nodes {
        match node.node_type {
            NodeType::Namespace => {
                let ns_id = format!("ns-{}", node.name);
                node.child_count = ns_child_count.get(&ns_id).copied();
            }
            NodeType::Deployment => {
                node.child_count = deploy_child_count.get(&node.id).copied();
            }
            _ => {}
        }
    }

    GraphData {
        nodes,
        edges,
        errors,
    }
}

/// Generate resource graph with Ingress -> Service -> Pod/Deployment tracing
#[command]
pub async fn generate_resource_graph(
    state: State<'_, AppState>,
    namespaces: Vec<String>,
) -> Result<GraphData, String> {
    let client = state.k8s.get_client().await.map_err(|e| e.to_string())?;

    let ns_future = async {
        let ns_api: Api<Namespace> = Api::all(client.clone());
        match list_metadata_paginated(&ns_api, "Namespaces").await {
            Ok(items) => (items, Vec::new()),
            Err(e) => {
                // When specific namespaces are already provided, we synthesize
                // Namespace nodes from `namespaces` so RBAC 403 doesn't fail the view.
                if !namespaces.is_empty() {
                    (Vec::new(), Vec::new())
                } else {
                    (Vec::new(), vec![e])
                }
            }
        }
    };

    // Optional fast check for ExternalName services in other namespaces pointing into ours.
    // Silently ignored if RBAC forbids cluster-wide service listing.
    let context = state.k8s.get_current_context().await.unwrap_or_default();
    let cluster_svc_future = async {
        if namespaces.is_empty() {
            return Vec::new();
        }
        if let Ok(cache) = EXTERNAL_SVC_CACHE.lock() {
            if let Some((ctx, at, svcs)) = cache.as_ref() {
                if *ctx == context && at.elapsed() < EXTERNAL_SVC_TTL {
                    return svcs.clone();
                }
            }
        }
        let svc_api: Api<Service> = Api::all(client.clone());
        match tokio::time::timeout(
            Duration::from_secs(5),
            list_paginated(&svc_api, "ClusterServices"),
        )
        .await
        {
            Ok(Ok(all)) => {
                let external: Vec<Service> = all
                    .into_iter()
                    .filter(|s| {
                        s.spec.as_ref().and_then(|sp| sp.type_.as_deref()) == Some("ExternalName")
                    })
                    .collect();
                if let Ok(mut cache) = EXTERNAL_SVC_CACHE.lock() {
                    *cache = Some((context.clone(), Instant::now(), external.clone()));
                }
                external
            }
            Ok(Err(e)) => {
                tracing::debug!("Skipping cross-namespace ExternalName lookup: {e}");
                Vec::new()
            }
            Err(_) => {
                tracing::warn!("Cross-namespace ExternalName lookup timed out after 5s");
                Vec::new()
            }
        }
    };

    let (
        (ns_list, ns_errors),
        (deployments, deploy_errors),
        (replicasets, rs_errors),
        (pods, pod_errors),
        (services, svc_errors),
        (ingresses, ing_errors),
        (network_policies, _np_errors),
        cluster_external_services,
    ) = tokio::join!(
        ns_future,
        list_scoped::<Deployment>(&client, &namespaces, "Deployments"),
        list_metadata_scoped::<ReplicaSet>(&client, &namespaces, "ReplicaSets"),
        list_scoped::<Pod>(&client, &namespaces, "Pods"),
        list_scoped::<Service>(&client, &namespaces, "Services"),
        list_scoped::<Ingress>(&client, &namespaces, "Ingresses"),
        list_scoped::<NetworkPolicy>(&client, &namespaces, "NetworkPolicies"),
        cluster_svc_future,
    );

    let mut errors = Vec::new();
    errors.extend(ns_errors);
    errors.extend(deploy_errors);
    errors.extend(rs_errors);
    errors.extend(pod_errors);
    errors.extend(svc_errors);
    errors.extend(ing_errors);

    let data = build_resource_graph(
        ns_list,
        deployments,
        replicasets,
        pods,
        services,
        ingresses,
        network_policies,
        cluster_external_services,
        &namespaces,
        errors,
    );

    tracing::info!(
        "Generated resource tracing graph with {} nodes and {} edges",
        data.nodes.len(),
        data.edges.len()
    );

    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use k8s_openapi::api::apps::v1::{DeploymentSpec, DeploymentStatus};
    use k8s_openapi::api::core::v1::{ContainerStatus, PodStatus};
    use k8s_openapi::apimachinery::pkg::apis::meta::v1::ObjectMeta;
    use std::collections::BTreeMap;

    #[test]
    fn expired_continue_token_is_detected_as_410() {
        let gone = kube::Error::Api(Box::new(kube::core::Status {
            code: 410,
            ..Default::default()
        }));
        let forbidden = kube::Error::Api(Box::new(kube::core::Status {
            code: 403,
            ..Default::default()
        }));
        assert!(is_expired_continue(&gone));
        assert!(!is_expired_continue(&forbidden));
    }

    #[test]
    fn test_btree_to_hashmap_with_data() {
        let mut btree = BTreeMap::new();
        btree.insert("app".to_string(), "nginx".to_string());
        btree.insert("env".to_string(), "prod".to_string());

        let result = btree_to_hashmap(Some(btree));

        assert_eq!(result.len(), 2);
        assert_eq!(result.get("app"), Some(&"nginx".to_string()));
        assert_eq!(result.get("env"), Some(&"prod".to_string()));
    }

    #[test]
    fn test_btree_to_hashmap_none() {
        let result = btree_to_hashmap(None);
        assert!(result.is_empty());
    }

    #[test]
    fn test_btree_to_hashmap_empty() {
        let btree: BTreeMap<String, String> = BTreeMap::new();
        let result = btree_to_hashmap(Some(btree));
        assert!(result.is_empty());
    }

    #[test]
    fn test_node_type_serialization() {
        assert_eq!(
            serde_json::to_string(&NodeType::Namespace).unwrap(),
            "\"namespace\""
        );
        assert_eq!(
            serde_json::to_string(&NodeType::Ingress).unwrap(),
            "\"ingress\""
        );
        assert_eq!(
            serde_json::to_string(&NodeType::Service).unwrap(),
            "\"service\""
        );
        assert_eq!(
            serde_json::to_string(&NodeType::Deployment).unwrap(),
            "\"deployment\""
        );
        assert_eq!(serde_json::to_string(&NodeType::Pod).unwrap(), "\"pod\"");
    }

    #[test]
    fn test_node_status_serialization() {
        assert_eq!(
            serde_json::to_string(&NodeStatus::Healthy).unwrap(),
            "\"healthy\""
        );
        assert_eq!(
            serde_json::to_string(&NodeStatus::Warning).unwrap(),
            "\"warning\""
        );
        assert_eq!(
            serde_json::to_string(&NodeStatus::Error).unwrap(),
            "\"error\""
        );
        assert_eq!(
            serde_json::to_string(&NodeStatus::Unknown).unwrap(),
            "\"unknown\""
        );
    }

    #[test]
    fn test_edge_type_serialization() {
        assert_eq!(serde_json::to_string(&EdgeType::Owns).unwrap(), "\"owns\"");
        assert_eq!(
            serde_json::to_string(&EdgeType::Contains).unwrap(),
            "\"contains\""
        );
        assert_eq!(
            serde_json::to_string(&EdgeType::Routes).unwrap(),
            "\"routes\""
        );
        assert_eq!(
            serde_json::to_string(&EdgeType::Selects).unwrap(),
            "\"selects\""
        );
    }

    #[test]
    fn test_build_resource_graph_traces_ingress_service_deployment_pod() {
        use k8s_openapi::api::core::v1::{ServicePort, ServiceSpec};
        use k8s_openapi::api::networking::v1::{
            HTTPIngressPath, HTTPIngressRuleValue, IngressBackend, IngressRule,
            IngressServiceBackend, IngressSpec, ServiceBackendPort,
        };
        use k8s_openapi::apimachinery::pkg::apis::meta::v1::OwnerReference;

        let deploy = Deployment {
            metadata: ObjectMeta {
                name: Some("api".to_string()),
                namespace: Some("default".to_string()),
                uid: Some("deploy-uid".to_string()),
                ..Default::default()
            },
            spec: Some(DeploymentSpec {
                replicas: Some(1),
                ..Default::default()
            }),
            status: Some(DeploymentStatus {
                ready_replicas: Some(1),
                ..Default::default()
            }),
        };

        let rs = PartialObjectMeta::<ReplicaSet> {
            metadata: ObjectMeta {
                name: Some("api-rs".to_string()),
                namespace: Some("default".to_string()),
                uid: Some("rs-uid".to_string()),
                owner_references: Some(vec![OwnerReference {
                    kind: "Deployment".to_string(),
                    name: "api".to_string(),
                    uid: "deploy-uid".to_string(),
                    ..Default::default()
                }]),
                ..Default::default()
            },
            ..Default::default()
        };

        let mut pod_labels = BTreeMap::new();
        pod_labels.insert("app".to_string(), "api".to_string());
        let pod = Pod {
            metadata: ObjectMeta {
                name: Some("api-pod-1".to_string()),
                namespace: Some("default".to_string()),
                uid: Some("pod-uid".to_string()),
                labels: Some(pod_labels.clone()),
                owner_references: Some(vec![OwnerReference {
                    kind: "ReplicaSet".to_string(),
                    name: "api-rs".to_string(),
                    uid: "rs-uid".to_string(),
                    ..Default::default()
                }]),
                ..Default::default()
            },
            spec: None,
            status: Some(PodStatus {
                phase: Some("Running".to_string()),
                ..Default::default()
            }),
        };

        let mut selector = BTreeMap::new();
        selector.insert("app".to_string(), "api".to_string());
        let service = Service {
            metadata: ObjectMeta {
                name: Some("api-svc".to_string()),
                namespace: Some("default".to_string()),
                uid: Some("svc-uid".to_string()),
                ..Default::default()
            },
            spec: Some(ServiceSpec {
                selector: Some(selector),
                type_: Some("ClusterIP".to_string()),
                ports: Some(vec![ServicePort {
                    port: 80,
                    ..Default::default()
                }]),
                ..Default::default()
            }),
            status: None,
        };

        let ingress = Ingress {
            metadata: ObjectMeta {
                name: Some("api-ing".to_string()),
                namespace: Some("default".to_string()),
                uid: Some("ing-uid".to_string()),
                ..Default::default()
            },
            spec: Some(IngressSpec {
                rules: Some(vec![IngressRule {
                    host: Some("api.local".to_string()),
                    http: Some(HTTPIngressRuleValue {
                        paths: vec![HTTPIngressPath {
                            path: Some("/v1".to_string()),
                            path_type: "Prefix".to_string(),
                            backend: IngressBackend {
                                service: Some(IngressServiceBackend {
                                    name: "api-svc".to_string(),
                                    port: Some(ServiceBackendPort {
                                        number: Some(80),
                                        ..Default::default()
                                    }),
                                }),
                                ..Default::default()
                            },
                        }],
                    }),
                }]),
                ..Default::default()
            }),
            status: None,
        };

        let graph = build_resource_graph(
            vec![],
            vec![deploy],
            vec![rs],
            vec![pod],
            vec![service],
            vec![ingress],
            vec![],
            vec![],
            &["default".to_string()],
            vec![],
        );

        // Single-namespace mode omits outer Namespace node
        assert!(!graph
            .nodes
            .iter()
            .any(|n| n.node_type == NodeType::Namespace));
        assert_eq!(graph.nodes.len(), 4);
        assert_eq!(graph.edges.len(), 2);

        let deploy_node = graph
            .nodes
            .iter()
            .find(|n| n.id == "deploy-default-api")
            .unwrap();
        assert_eq!(deploy_node.parent_id, None);
        assert_eq!(deploy_node.child_count, Some(1));

        let pod_node = graph
            .nodes
            .iter()
            .find(|n| n.id == "pod-default-api-pod-1")
            .unwrap();
        assert_eq!(pod_node.parent_id.as_deref(), Some("deploy-default-api"));

        let svc_node = graph
            .nodes
            .iter()
            .find(|n| n.id == "svc-default-api-svc")
            .unwrap();
        assert_eq!(svc_node.subtitle.as_deref(), Some("ClusterIP :80"));
        assert_eq!(svc_node.status, NodeStatus::Healthy);

        let ing_node = graph
            .nodes
            .iter()
            .find(|n| n.id == "ing-default-api-ing")
            .unwrap();
        assert_eq!(ing_node.subtitle.as_deref(), Some("api.local"));
        assert_eq!(ing_node.status, NodeStatus::Healthy);

        assert!(graph.edges.iter().any(|e| {
            e.source == "ing-default-api-ing"
                && e.target == "svc-default-api-svc"
                && e.edge_type == EdgeType::Routes
                && e.label.as_deref() == Some("/v1")
        }));
        assert!(graph.edges.iter().any(|e| {
            e.source == "svc-default-api-svc"
                && e.target == "pod-default-api-pod-1"
                && e.edge_type == EdgeType::Selects
        }));
    }

    #[test]
    fn test_cross_namespace_external_portal_and_expansion() {
        use k8s_openapi::api::core::v1::{Container, EnvVar, PodSpec, ServicePort, ServiceSpec};
        use k8s_openapi::api::networking::v1::{
            NetworkPolicyIngressRule, NetworkPolicyPeer, NetworkPolicySpec,
        };

        let mut pod_labels = BTreeMap::new();
        pod_labels.insert("app".to_string(), "web".to_string());
        let web_pod = Pod {
            metadata: ObjectMeta {
                name: Some("web-1".to_string()),
                namespace: Some("default".to_string()),
                uid: Some("web-pod-uid".to_string()),
                labels: Some(pod_labels),
                ..Default::default()
            },
            spec: Some(PodSpec {
                containers: vec![Container {
                    name: "web".to_string(),
                    env: Some(vec![EnvVar {
                        name: "AUTH_URL".to_string(),
                        value: Some("http://auth-svc.auth.svc.cluster.local:8080".to_string()),
                        ..Default::default()
                    }]),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            status: Some(PodStatus {
                phase: Some("Running".to_string()),
                ..Default::default()
            }),
        };

        let mut web_sel = BTreeMap::new();
        web_sel.insert("app".to_string(), "web".to_string());
        let web_svc = Service {
            metadata: ObjectMeta {
                name: Some("web-svc".to_string()),
                namespace: Some("default".to_string()),
                uid: Some("web-svc-uid".to_string()),
                ..Default::default()
            },
            spec: Some(ServiceSpec {
                selector: Some(web_sel),
                ports: Some(vec![ServicePort {
                    port: 80,
                    ..Default::default()
                }]),
                ..Default::default()
            }),
            status: None,
        };

        // NetworkPolicy allowing ingress-nginx namespace to reach web pods
        let mut ns_match = BTreeMap::new();
        ns_match.insert(
            "kubernetes.io/metadata.name".to_string(),
            "ingress-nginx".to_string(),
        );
        let netpol = NetworkPolicy {
            metadata: ObjectMeta {
                name: Some("allow-ingress".to_string()),
                namespace: Some("default".to_string()),
                ..Default::default()
            },
            spec: Some(NetworkPolicySpec {
                pod_selector: Some(LabelSelector::default()),
                ingress: Some(vec![NetworkPolicyIngressRule {
                    from: Some(vec![NetworkPolicyPeer {
                        namespace_selector: Some(LabelSelector {
                            match_labels: Some(ns_match),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }]),
                    ..Default::default()
                }]),
                ..Default::default()
            }),
        };

        // 1) Viewing only "default": emits External nodes for "auth" and "ingress-nginx"
        let single = build_resource_graph(
            vec![],
            vec![],
            vec![],
            vec![web_pod.clone()],
            vec![web_svc.clone()],
            vec![],
            vec![netpol],
            vec![],
            &["default".to_string()],
            vec![],
        );

        let auth_ext = single
            .nodes
            .iter()
            .find(|n| n.id == "ext-auth-auth-svc")
            .unwrap();
        assert_eq!(auth_ext.node_type, NodeType::External);
        assert_eq!(auth_ext.namespace.as_deref(), Some("auth"));
        assert!(single.edges.iter().any(|e| {
            e.source == "pod-default-web-1"
                && e.target == "ext-auth-auth-svc"
                && e.edge_type == EdgeType::CrossNamespace
        }));

        let ing_ext = single
            .nodes
            .iter()
            .find(|n| n.id == "ext-ns-ingress-nginx")
            .unwrap();
        assert_eq!(ing_ext.node_type, NodeType::External);
        assert_eq!(ing_ext.namespace.as_deref(), Some("ingress-nginx"));
        assert!(single.edges.iter().any(|e| {
            e.source == "ext-ns-ingress-nginx"
                && e.target == "svc-default-web-svc"
                && e.edge_type == EdgeType::CrossNamespace
        }));

        // 2) After expanding "auth": real Service "svc-auth-auth-svc" replaces external placeholder
        let auth_svc = Service {
            metadata: ObjectMeta {
                name: Some("auth-svc".to_string()),
                namespace: Some("auth".to_string()),
                uid: Some("auth-svc-uid".to_string()),
                ..Default::default()
            },
            spec: Some(ServiceSpec::default()),
            status: None,
        };
        let expanded = build_resource_graph(
            vec![],
            vec![],
            vec![],
            vec![web_pod],
            vec![web_svc, auth_svc],
            vec![],
            vec![],
            vec![],
            &["default".to_string(), "auth".to_string()],
            vec![],
        );

        assert!(!expanded.nodes.iter().any(|n| n.id == "ext-auth-auth-svc"));
        assert!(expanded.nodes.iter().any(|n| n.id == "ns-default"));
        assert!(expanded.nodes.iter().any(|n| n.id == "ns-auth"));
        assert!(expanded.edges.iter().any(|e| {
            e.source == "pod-default-web-1"
                && e.target == "svc-auth-auth-svc"
                && e.edge_type == EdgeType::CrossNamespace
        }));
    }

    #[test]
    fn test_get_pod_status_running_ready() {
        let pod = Pod {
            metadata: ObjectMeta::default(),
            spec: None,
            status: Some(PodStatus {
                phase: Some("Running".to_string()),
                container_statuses: Some(vec![ContainerStatus {
                    name: "nginx".to_string(),
                    ready: true,
                    ..Default::default()
                }]),
                ..Default::default()
            }),
        };

        assert_eq!(get_pod_status(&pod), NodeStatus::Healthy);
    }

    #[test]
    fn test_get_pod_status_running_not_ready() {
        let pod = Pod {
            metadata: ObjectMeta::default(),
            spec: None,
            status: Some(PodStatus {
                phase: Some("Running".to_string()),
                container_statuses: Some(vec![ContainerStatus {
                    name: "nginx".to_string(),
                    ready: false,
                    ..Default::default()
                }]),
                ..Default::default()
            }),
        };

        assert_eq!(get_pod_status(&pod), NodeStatus::Warning);
    }

    #[test]
    fn test_get_pod_status_pending() {
        let pod = Pod {
            metadata: ObjectMeta::default(),
            spec: None,
            status: Some(PodStatus {
                phase: Some("Pending".to_string()),
                ..Default::default()
            }),
        };

        assert_eq!(get_pod_status(&pod), NodeStatus::Warning);
    }

    #[test]
    fn test_get_pod_status_failed() {
        let pod = Pod {
            metadata: ObjectMeta::default(),
            spec: None,
            status: Some(PodStatus {
                phase: Some("Failed".to_string()),
                ..Default::default()
            }),
        };

        assert_eq!(get_pod_status(&pod), NodeStatus::Error);
    }

    #[test]
    fn test_get_pod_status_succeeded() {
        let pod = Pod {
            metadata: ObjectMeta::default(),
            spec: None,
            status: Some(PodStatus {
                phase: Some("Succeeded".to_string()),
                ..Default::default()
            }),
        };

        assert_eq!(get_pod_status(&pod), NodeStatus::Healthy);
    }

    #[test]
    fn test_get_pod_status_unknown() {
        let pod = Pod {
            metadata: ObjectMeta::default(),
            spec: None,
            status: Some(PodStatus {
                phase: Some("SomeUnknownPhase".to_string()),
                ..Default::default()
            }),
        };

        assert_eq!(get_pod_status(&pod), NodeStatus::Unknown);
    }

    #[test]
    fn test_get_pod_status_no_status() {
        let pod = Pod {
            metadata: ObjectMeta::default(),
            spec: None,
            status: None,
        };

        assert_eq!(get_pod_status(&pod), NodeStatus::Unknown);
    }

    #[test]
    fn test_get_deployment_status_healthy() {
        let deployment = Deployment {
            metadata: ObjectMeta::default(),
            spec: Some(DeploymentSpec {
                replicas: Some(3),
                ..Default::default()
            }),
            status: Some(DeploymentStatus {
                ready_replicas: Some(3),
                ..Default::default()
            }),
        };

        assert_eq!(get_deployment_status(&deployment), NodeStatus::Healthy);
    }

    #[test]
    fn test_get_deployment_status_warning() {
        let deployment = Deployment {
            metadata: ObjectMeta::default(),
            spec: Some(DeploymentSpec {
                replicas: Some(3),
                ..Default::default()
            }),
            status: Some(DeploymentStatus {
                ready_replicas: Some(2),
                ..Default::default()
            }),
        };

        assert_eq!(get_deployment_status(&deployment), NodeStatus::Warning);
    }

    #[test]
    fn test_get_deployment_status_error() {
        let deployment = Deployment {
            metadata: ObjectMeta::default(),
            spec: Some(DeploymentSpec {
                replicas: Some(3),
                ..Default::default()
            }),
            status: Some(DeploymentStatus {
                ready_replicas: Some(0),
                ..Default::default()
            }),
        };

        assert_eq!(get_deployment_status(&deployment), NodeStatus::Error);
    }

    #[test]
    fn test_get_deployment_status_zero_replicas() {
        let deployment = Deployment {
            metadata: ObjectMeta::default(),
            spec: Some(DeploymentSpec {
                replicas: Some(0),
                ..Default::default()
            }),
            status: Some(DeploymentStatus {
                ready_replicas: Some(0),
                ..Default::default()
            }),
        };

        assert_eq!(get_deployment_status(&deployment), NodeStatus::Unknown);
    }

    #[test]
    fn test_graph_node_serialization() {
        let node = GraphNode {
            id: "pod-1".to_string(),
            uid: "uid-123".to_string(),
            name: "nginx".to_string(),
            namespace: Some("default".to_string()),
            node_type: NodeType::Pod,
            status: NodeStatus::Healthy,
            labels: HashMap::new(),
            parent_id: Some("deploy-1".to_string()),
            ready_status: Some("1/1".to_string()),
            replicas: None,
            subtitle: None,
            is_group: false,
            child_count: None,
        };

        let json = serde_json::to_string(&node).unwrap();
        assert!(json.contains("\"id\":\"pod-1\""));
        assert!(json.contains("\"node_type\":\"pod\""));
        assert!(json.contains("\"status\":\"healthy\""));
    }

    #[test]
    fn test_graph_edge_serialization() {
        let edge = GraphEdge {
            id: "edge-1".to_string(),
            source: "deploy-1".to_string(),
            target: "pod-1".to_string(),
            edge_type: EdgeType::Owns,
            label: Some("manages".to_string()),
        };

        let json = serde_json::to_string(&edge).unwrap();
        assert!(json.contains("\"edge_type\":\"owns\""));
        assert!(json.contains("\"source\":\"deploy-1\""));
    }
}
