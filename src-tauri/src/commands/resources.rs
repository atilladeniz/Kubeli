use crate::commands::metrics::{parse_cpu_to_nanocores, parse_memory_to_bytes};
use crate::error::KubeliError;
use crate::k8s::AppState;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use chrono::Utc;
use flate2::read::GzDecoder;
use k8s_openapi::api::admissionregistration::v1::{
    MutatingWebhookConfiguration, ValidatingWebhookConfiguration,
};
use k8s_openapi::api::apps::v1::{DaemonSet, Deployment, ReplicaSet, StatefulSet};
use k8s_openapi::api::autoscaling::v2::{HorizontalPodAutoscaler, MetricSpec, MetricStatus};
use k8s_openapi::api::batch::v1::{CronJob, Job};
use k8s_openapi::api::coordination::v1::Lease;
use k8s_openapi::api::core::v1::ServiceAccount;
use k8s_openapi::api::core::v1::{
    ConfigMap, Event, Namespace, Node, Pod, Secret, Service, Toleration,
};
use k8s_openapi::api::core::v1::{LimitRange, ResourceQuota};
use k8s_openapi::api::core::v1::{PersistentVolume, PersistentVolumeClaim};
use k8s_openapi::api::discovery::v1::EndpointSlice;
use k8s_openapi::api::networking::v1::{Ingress, IngressClass, NetworkPolicy};
use k8s_openapi::api::node::v1::RuntimeClass;
use k8s_openapi::api::policy::v1::PodDisruptionBudget;
use k8s_openapi::api::rbac::v1::{ClusterRole, ClusterRoleBinding, Role, RoleBinding};
use k8s_openapi::api::scheduling::v1::PriorityClass;
use k8s_openapi::api::storage::v1::{CSIDriver, CSINode, StorageClass, VolumeAttachment};
use k8s_openapi::apiextensions_apiserver::pkg::apis::apiextensions::v1::CustomResourceDefinition;
use k8s_openapi::apimachinery::pkg::apis::meta::v1::{LabelSelector, OwnerReference};
use k8s_openapi::Resource;
use kube::api::{Api, DeleteParams, ListParams, Patch, PatchParams, PostParams};
use kube::core::DynamicObject;
use kube::discovery::ApiResource;
use kube::ResourceExt;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{command, State};

const DEFAULT_LIST_PAGE_SIZE: u32 = 500;

/// Paginate Kubernetes list queries in 500-item chunks when no explicit `limit`
/// is supplied, preventing oversized API responses on large clusters.
async fn list_items_paginated<K>(
    api: &Api<K>,
    base_params: &ListParams,
) -> Result<Vec<K>, kube::Error>
where
    K: kube::Resource + Clone + serde::de::DeserializeOwned + std::fmt::Debug,
{
    if base_params.limit.is_some() {
        return Ok(api.list(base_params).await?.items);
    }

    let mut items = Vec::new();
    let mut continue_token: Option<String> = None;
    let mut restarted = false;
    loop {
        let mut params = base_params.clone().limit(DEFAULT_LIST_PAGE_SIZE);
        if let Some(token) = &continue_token {
            params = params.continue_token(token);
        }
        let list = match api.list(&params).await {
            Ok(list) => list,
            // The continue token expired between pages (410 Gone): start over once.
            Err(kube::Error::Api(resp))
                if resp.code == 410 && continue_token.is_some() && !restarted =>
            {
                restarted = true;
                continue_token = None;
                items.clear();
                continue;
            }
            Err(e) => return Err(e),
        };
        continue_token = list.metadata.continue_.clone().filter(|t| !t.is_empty());
        items.extend(list.items);
        if continue_token.is_none() {
            break;
        }
    }
    Ok(items)
}

// Helper function to convert BTreeMap to HashMap
fn btree_to_hashmap(
    btree: Option<std::collections::BTreeMap<String, String>>,
) -> HashMap<String, String> {
    btree.map(|b| b.into_iter().collect()).unwrap_or_default()
}

/// Converts a Kubernetes LabelSelector into the query syntax accepted by
/// ListParams and watcher Config, preserving both matchLabels and
/// matchExpressions.
fn label_selector_to_query(selector: &LabelSelector) -> String {
    let mut parts = Vec::new();

    if let Some(labels) = &selector.match_labels {
        parts.extend(labels.iter().map(|(key, value)| format!("{key}={value}")));
    }

    if let Some(expressions) = &selector.match_expressions {
        for expression in expressions {
            let values = expression.values.as_deref().unwrap_or_default().join(",");
            let part = match expression.operator.as_str() {
                "In" => format!("{} in ({})", expression.key, values),
                "NotIn" => format!("{} notin ({})", expression.key, values),
                "Exists" => expression.key.clone(),
                "DoesNotExist" => format!("!{}", expression.key),
                _ => continue,
            };
            parts.push(part);
        }
    }

    parts.join(",")
}

pub fn extract_container_info(
    container: &k8s_openapi::api::core::v1::Container,
    status: Option<&k8s_openapi::api::core::v1::ContainerStatus>,
    include_last_state: bool,
) -> ContainerInfo {
    let (
        ready,
        restart_count,
        state,
        state_reason,
        last_state,
        last_state_reason,
        last_exit_code,
        last_finished_at,
    ) = if let Some(cs) = status {
        let (state_str, reason) = extract_state(&cs.state);

        let (ls, lsr, lec, lfa) = if include_last_state {
            extract_last_state(&cs.last_state)
        } else {
            (None, None, None, None)
        };

        (
            cs.ready,
            cs.restart_count,
            state_str,
            reason,
            ls,
            lsr,
            lec,
            lfa,
        )
    } else {
        (
            false,
            0,
            "Unknown".to_string(),
            None,
            None,
            None,
            None,
            None,
        )
    };

    let env_vars = container
        .env
        .as_ref()
        .map(|envs| {
            envs.iter()
                .map(|env| {
                    let (value_from_kind, value_from) = if let Some(ref vf) = env.value_from {
                        if let Some(ref cm) = vf.config_map_key_ref {
                            (
                                Some("configMap".to_string()),
                                Some(format!("{}:{}", cm.name, cm.key)),
                            )
                        } else if let Some(ref secret) = vf.secret_key_ref {
                            (
                                Some("secret".to_string()),
                                Some(format!("{}:{}", secret.name, secret.key)),
                            )
                        } else if let Some(ref field) = vf.field_ref {
                            (Some("field".to_string()), Some(field.field_path.clone()))
                        } else if let Some(ref resource) = vf.resource_field_ref {
                            (
                                Some("resource".to_string()),
                                Some(resource.resource.clone()),
                            )
                        } else {
                            (Some("unknown".to_string()), None)
                        }
                    } else {
                        (None, None)
                    };
                    ContainerEnvVar {
                        name: env.name.clone(),
                        value: env.value.clone(),
                        value_from_kind,
                        value_from,
                        resolved_value: None,
                    }
                })
                .collect()
        })
        .unwrap_or_default();

    let ports: Vec<ContainerPortInfo> = container
        .ports
        .as_ref()
        .map(|ps| {
            ps.iter()
                .map(|p| ContainerPortInfo {
                    name: p.name.clone(),
                    container_port: p.container_port as u16,
                    protocol: p.protocol.clone().unwrap_or_else(|| "TCP".to_string()),
                })
                .collect()
        })
        .unwrap_or_default();

    ContainerInfo {
        name: container.name.clone(),
        image: container.image.clone().unwrap_or_default(),
        ready,
        restart_count,
        state,
        state_reason,
        last_state,
        last_state_reason,
        last_exit_code,
        last_finished_at,
        probes: extract_probes(container, &ports),
        env_vars,
        ports,
    }
}

/// Collects the container's probes in the order they matter for startup.
fn extract_probes(
    container: &k8s_openapi::api::core::v1::Container,
    ports: &[ContainerPortInfo],
) -> Vec<ContainerProbe> {
    [
        ("startup", &container.startup_probe),
        ("readiness", &container.readiness_probe),
        ("liveness", &container.liveness_probe),
    ]
    .into_iter()
    .filter_map(|(kind, probe)| probe.as_ref().map(|p| probe_info(kind, p, ports)))
    .collect()
}

fn probe_info(
    kind: &str,
    probe: &k8s_openapi::api::core::v1::Probe,
    ports: &[ContainerPortInfo],
) -> ContainerProbe {
    use k8s_openapi::apimachinery::pkg::util::intstr::IntOrString;

    let resolve = |port: &IntOrString| -> (Option<u16>, Option<String>) {
        match port {
            IntOrString::Int(n) => (u16::try_from(*n).ok(), None),
            IntOrString::String(name) => (
                ports
                    .iter()
                    .find(|p| p.name.as_deref() == Some(name.as_str()))
                    .map(|p| p.container_port),
                Some(name.clone()),
            ),
        }
    };

    let (handler, target, (port, port_name)) = if let Some(http) = &probe.http_get {
        let handler = if http.scheme.as_deref() == Some("HTTPS") {
            "https"
        } else {
            "http"
        };
        (
            handler,
            Some(http.path.clone().unwrap_or_else(|| "/".to_string())),
            resolve(&http.port),
        )
    } else if let Some(tcp) = &probe.tcp_socket {
        ("tcp", None, resolve(&tcp.port))
    } else if let Some(grpc) = &probe.grpc {
        (
            "grpc",
            grpc.service.clone(),
            (u16::try_from(grpc.port).ok(), None),
        )
    } else if let Some(exec) = &probe.exec {
        (
            "exec",
            exec.command.as_ref().map(|c| c.join(" ")),
            (None, None),
        )
    } else {
        ("unknown", None, (None, None))
    };

    // Defaults as documented for corev1.Probe
    ContainerProbe {
        kind: kind.to_string(),
        handler: handler.to_string(),
        target,
        port,
        port_name,
        initial_delay_seconds: probe.initial_delay_seconds.unwrap_or(0),
        period_seconds: probe.period_seconds.unwrap_or(10),
        timeout_seconds: probe.timeout_seconds.unwrap_or(1),
        success_threshold: probe.success_threshold.unwrap_or(1),
        failure_threshold: probe.failure_threshold.unwrap_or(3),
    }
}

fn extract_state(
    state: &Option<k8s_openapi::api::core::v1::ContainerState>,
) -> (String, Option<String>) {
    if let Some(s) = state {
        if s.running.is_some() {
            ("Running".to_string(), None)
        } else if let Some(w) = &s.waiting {
            ("Waiting".to_string(), w.reason.clone())
        } else if let Some(t) = &s.terminated {
            ("Terminated".to_string(), t.reason.clone())
        } else {
            ("Unknown".to_string(), None)
        }
    } else {
        ("Unknown".to_string(), None)
    }
}

fn extract_last_state(
    last_state: &Option<k8s_openapi::api::core::v1::ContainerState>,
) -> (Option<String>, Option<String>, Option<i32>, Option<String>) {
    if let Some(ls) = last_state {
        if ls.running.is_some() {
            (Some("Running".to_string()), None, None, None)
        } else if let Some(w) = &ls.waiting {
            (Some("Waiting".to_string()), w.reason.clone(), None, None)
        } else if let Some(t) = &ls.terminated {
            (
                Some("Terminated".to_string()),
                t.reason.clone(),
                Some(t.exit_code),
                t.finished_at.as_ref().map(|ts| ts.0.to_string()),
            )
        } else {
            (None, None, None, None)
        }
    } else {
        (None, None, None, None)
    }
}

/// Pod-specific information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PodInfo {
    pub name: String,
    pub namespace: String,
    pub uid: String,
    pub phase: String,
    pub node_name: Option<String>,
    pub pod_ip: Option<String>,
    pub host_ip: Option<String>,
    pub init_containers: Vec<ContainerInfo>,
    pub containers: Vec<ContainerInfo>,
    pub created_at: Option<String>,
    pub deletion_timestamp: Option<String>,
    pub labels: HashMap<String, String>,
    pub restart_count: i32,
    pub ready_containers: String,
    pub service_account: Option<String>,
    pub node_selector: HashMap<String, String>,
    pub tolerations: Vec<TolerationInfo>,
}

/// Toleration entry from a pod spec
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TolerationInfo {
    pub key: Option<String>,
    pub operator: Option<String>,
    pub value: Option<String>,
    pub effect: Option<String>,
    pub toleration_seconds: Option<i64>,
}

pub fn extract_tolerations(tolerations: Option<Vec<Toleration>>) -> Vec<TolerationInfo> {
    tolerations
        .unwrap_or_default()
        .into_iter()
        .map(|t| TolerationInfo {
            key: t.key,
            operator: t.operator,
            value: t.value,
            effect: t.effect,
            toleration_seconds: t.toleration_seconds,
        })
        .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContainerEnvVar {
    pub name: String,
    pub value: Option<String>,
    pub value_from_kind: Option<String>,
    pub value_from: Option<String>,
    pub resolved_value: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContainerPortInfo {
    pub name: Option<String>,
    pub container_port: u16,
    pub protocol: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContainerInfo {
    pub name: String,
    pub image: String,
    pub ready: bool,
    pub restart_count: i32,
    pub state: String,
    pub state_reason: Option<String>,
    pub last_state: Option<String>,
    pub last_state_reason: Option<String>,
    pub last_exit_code: Option<i32>,
    pub last_finished_at: Option<String>,
    pub env_vars: Vec<ContainerEnvVar>,
    pub ports: Vec<ContainerPortInfo>,
    pub probes: Vec<ContainerProbe>,
}

/// A liveness, readiness or startup probe of a container, with the port
/// already resolved so the UI never has to look up named ports itself.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContainerProbe {
    /// "liveness", "readiness" or "startup"
    pub kind: String,
    /// "http", "https", "tcp", "grpc" or "exec"
    pub handler: String,
    /// HTTP path, gRPC service or the exec command line
    pub target: Option<String>,
    /// Port number; a named port is resolved through the container's ports
    pub port: Option<u16>,
    /// The name when the probe referenced a named port
    pub port_name: Option<String>,
    pub initial_delay_seconds: i32,
    pub period_seconds: i32,
    pub timeout_seconds: i32,
    pub success_threshold: i32,
    pub failure_threshold: i32,
}

/// Deployment-specific information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeploymentInfo {
    pub name: String,
    pub namespace: String,
    pub uid: String,
    pub replicas: i32,
    pub ready_replicas: i32,
    pub available_replicas: i32,
    pub updated_replicas: i32,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
    pub selector: HashMap<String, String>,
    /// Full pod selector, including matchExpressions, in Kubernetes query syntax.
    pub selector_query: String,
}

/// Service-specific information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceInfo {
    pub name: String,
    pub namespace: String,
    pub uid: String,
    pub service_type: String,
    pub cluster_ip: Option<String>,
    pub external_ip: Option<String>,
    pub ports: Vec<ServicePortInfo>,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
    pub selector: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServicePortInfo {
    pub name: Option<String>,
    pub port: i32,
    pub target_port: String,
    pub protocol: String,
    pub node_port: Option<i32>,
}

/// ConfigMap information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfigMapInfo {
    pub name: String,
    pub namespace: String,
    pub uid: String,
    pub data_keys: Vec<String>,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
}

/// Secret information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecretInfo {
    pub name: String,
    pub namespace: String,
    pub uid: String,
    pub secret_type: String,
    pub data_keys: Vec<String>,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
}

/// Node information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeInfo {
    pub name: String,
    pub uid: String,
    pub status: String,
    pub unschedulable: bool,
    pub roles: Vec<String>,
    pub version: Option<String>,
    pub os_image: Option<String>,
    pub kernel_version: Option<String>,
    pub container_runtime: Option<String>,
    pub cpu_capacity: Option<String>,
    pub memory_capacity: Option<String>,
    pub pod_capacity: Option<String>,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
    pub internal_ip: Option<String>,
    pub external_ip: Option<String>,
    /// Pods scheduled on this node, excluding terminated ones
    pub pods_scheduled: i32,
    /// Pods the kubelet accepts, from status.allocatable
    pub pods_allocatable: Option<i32>,
    /// Sum of the container requests of the counted pods, in millicores
    pub cpu_requests_milli: u64,
    /// status.allocatable cpu in millicores
    pub cpu_allocatable_milli: u64,
    /// Sum of the container requests of the counted pods, in bytes
    pub memory_requests_bytes: u64,
    /// status.allocatable memory in bytes
    pub memory_allocatable_bytes: u64,
}

/// What a node currently has scheduled on it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct NodeAllocation {
    pub pods: i32,
    pub cpu_requests_milli: u64,
    pub memory_requests_bytes: u64,
}

/// A pod counts against its node until it reaches a terminal phase. Succeeded
/// and Failed pods (evictions land in Failed) still exist in the API but hold
/// no resources on the kubelet, so counting them would overstate every node.
fn pod_holds_node_resources(pod: &Pod) -> bool {
    !matches!(
        pod.status.as_ref().and_then(|s| s.phase.as_deref()),
        Some("Succeeded") | Some("Failed")
    )
}

/// Sums pods and their container requests per node name, from one pod list.
///
/// Init containers run before the app containers, so the effective request of
/// a pod is the larger of "the biggest init container" and "all app containers
/// together" - the same rule the scheduler applies.
pub fn allocations_by_node(pods: &[Pod]) -> HashMap<String, NodeAllocation> {
    let mut by_node: HashMap<String, NodeAllocation> = HashMap::new();

    for pod in pods.iter().filter(|p| pod_holds_node_resources(p)) {
        let spec = match pod.spec.as_ref() {
            Some(spec) => spec,
            None => continue,
        };
        let node = match spec.node_name.as_deref() {
            Some(node) if !node.is_empty() => node,
            _ => continue,
        };

        let sum_containers = |containers: &[k8s_openapi::api::core::v1::Container]| {
            containers.iter().fold((0u64, 0u64), |(cpu, mem), c| {
                let requests = c.resources.as_ref().and_then(|r| r.requests.as_ref());
                let cpu_req = requests
                    .and_then(|r| r.get("cpu"))
                    .map(|q| parse_cpu_to_nanocores(&q.0) / 1_000_000)
                    .unwrap_or(0);
                let mem_req = requests
                    .and_then(|r| r.get("memory"))
                    .map(|q| parse_memory_to_bytes(&q.0))
                    .unwrap_or(0);
                (cpu + cpu_req, mem + mem_req)
            })
        };

        let (app_cpu, app_mem) = sum_containers(&spec.containers);
        let (init_cpu, init_mem) = spec
            .init_containers
            .as_deref()
            .map(|inits| {
                inits.iter().fold((0u64, 0u64), |(cpu, mem), c| {
                    let (c_cpu, c_mem) = sum_containers(std::slice::from_ref(c));
                    (cpu.max(c_cpu), mem.max(c_mem))
                })
            })
            .unwrap_or((0, 0));

        let entry = by_node.entry(node.to_string()).or_default();
        entry.pods += 1;
        entry.cpu_requests_milli += app_cpu.max(init_cpu);
        entry.memory_requests_bytes += app_mem.max(init_mem);
    }

    by_node
}

/// List parameters for filtering resources
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ListOptions {
    pub namespace: Option<String>,
    pub label_selector: Option<String>,
    pub field_selector: Option<String>,
    pub limit: Option<u32>,
}

/// List all pods in a namespace or all namespaces
#[command]
pub async fn list_pods(
    state: State<'_, AppState>,
    options: ListOptions,
) -> Result<Vec<PodInfo>, KubeliError> {
    let client = state.k8s.get_client().await?;

    let mut list_params = ListParams::default();
    if let Some(label_selector) = &options.label_selector {
        list_params = list_params.labels(label_selector);
    }
    if let Some(field_selector) = &options.field_selector {
        list_params = list_params.fields(field_selector);
    }
    if let Some(limit) = options.limit {
        list_params = list_params.limit(limit);
    }

    let pods: Api<Pod> = if let Some(ns) = &options.namespace {
        Api::namespaced(client, ns)
    } else {
        Api::all(client)
    };

    let pod_list = list_items_paginated(&pods, &list_params).await?;

    let pod_infos: Vec<PodInfo> = pod_list
        .into_iter()
        .map(|pod| {
            let metadata = pod.metadata;
            let spec = pod.spec.unwrap_or_default();
            let status = pod.status.unwrap_or_default();

            let init_containers: Vec<ContainerInfo> = spec
                .init_containers
                .unwrap_or_default()
                .iter()
                .map(|c| {
                    let cs = status
                        .init_container_statuses
                        .as_ref()
                        .and_then(|statuses| statuses.iter().find(|s| s.name == c.name));
                    extract_container_info(c, cs, false)
                })
                .collect();

            let containers: Vec<ContainerInfo> = spec
                .containers
                .iter()
                .map(|c| {
                    let cs = status
                        .container_statuses
                        .as_ref()
                        .and_then(|statuses| statuses.iter().find(|s| s.name == c.name));
                    extract_container_info(c, cs, false)
                })
                .collect();

            let ready_count = containers.iter().filter(|c| c.ready).count();
            let total_count = containers.len();
            let total_restarts: i32 = containers.iter().map(|c| c.restart_count).sum();

            PodInfo {
                name: metadata.name.unwrap_or_default(),
                namespace: metadata.namespace.unwrap_or_default(),
                uid: metadata.uid.unwrap_or_default(),
                phase: status.phase.unwrap_or_else(|| "Unknown".to_string()),
                node_name: spec.node_name,
                pod_ip: status.pod_ip,
                host_ip: status.host_ip,
                init_containers,
                containers,
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                deletion_timestamp: metadata.deletion_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(metadata.labels),
                restart_count: total_restarts,
                ready_containers: format!("{}/{}", ready_count, total_count),
                service_account: spec.service_account_name,
                node_selector: btree_to_hashmap(spec.node_selector),
                tolerations: extract_tolerations(spec.tolerations),
            }
        })
        .collect();

    tracing::info!("Listed {} pods", pod_infos.len());
    Ok(pod_infos)
}

/// Map a Deployment into the frontend info struct. Shared by the list
/// command and the watch stream so both produce identical rows.
pub fn deployment_to_info(deployment: Deployment) -> DeploymentInfo {
    let metadata = deployment.metadata;
    let spec = deployment.spec.unwrap_or_default();
    let status = deployment.status.unwrap_or_default();

    let selector_query = label_selector_to_query(&spec.selector);
    DeploymentInfo {
        name: metadata.name.unwrap_or_default(),
        namespace: metadata.namespace.unwrap_or_default(),
        uid: metadata.uid.unwrap_or_default(),
        replicas: spec.replicas.unwrap_or(0),
        ready_replicas: status.ready_replicas.unwrap_or(0),
        available_replicas: status.available_replicas.unwrap_or(0),
        updated_replicas: status.updated_replicas.unwrap_or(0),
        created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
        labels: btree_to_hashmap(metadata.labels),
        selector: btree_to_hashmap(spec.selector.match_labels),
        selector_query,
    }
}

/// List all deployments
#[command]
pub async fn list_deployments(
    state: State<'_, AppState>,
    options: ListOptions,
) -> Result<Vec<DeploymentInfo>, KubeliError> {
    let client = state.k8s.get_client().await?;

    let mut list_params = ListParams::default();
    if let Some(label_selector) = &options.label_selector {
        list_params = list_params.labels(label_selector);
    }
    if let Some(limit) = options.limit {
        list_params = list_params.limit(limit);
    }

    let deployments: Api<Deployment> = if let Some(ns) = &options.namespace {
        Api::namespaced(client, ns)
    } else {
        Api::all(client)
    };

    let deployment_list = list_items_paginated(&deployments, &list_params).await?;

    let deployment_infos: Vec<DeploymentInfo> = deployment_list
        .into_iter()
        .map(deployment_to_info)
        .collect();

    tracing::info!("Listed {} deployments", deployment_infos.len());
    Ok(deployment_infos)
}

/// Map a Service into the frontend info struct. Shared by the list command
/// and the watch stream so both produce identical rows.
pub fn service_to_info(service: Service) -> ServiceInfo {
    let metadata = service.metadata;
    let spec = service.spec.unwrap_or_default();

    let ports: Vec<ServicePortInfo> = spec
        .ports
        .unwrap_or_default()
        .into_iter()
        .map(|p| ServicePortInfo {
            name: p.name,
            port: p.port,
            target_port: p
                .target_port
                .map(|tp| match tp {
                    k8s_openapi::apimachinery::pkg::util::intstr::IntOrString::Int(i) => {
                        i.to_string()
                    }
                    k8s_openapi::apimachinery::pkg::util::intstr::IntOrString::String(s) => s,
                })
                .unwrap_or_default(),
            protocol: p.protocol.unwrap_or_else(|| "TCP".to_string()),
            node_port: p.node_port,
        })
        .collect();

    let external_ip = spec
        .external_ips
        .as_ref()
        .and_then(|ips: &Vec<String>| ips.first().cloned());

    ServiceInfo {
        name: metadata.name.unwrap_or_default(),
        namespace: metadata.namespace.unwrap_or_default(),
        uid: metadata.uid.unwrap_or_default(),
        service_type: spec.type_.unwrap_or_else(|| "ClusterIP".to_string()),
        cluster_ip: spec.cluster_ip,
        external_ip,
        ports,
        created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
        labels: btree_to_hashmap(metadata.labels),
        selector: btree_to_hashmap(spec.selector),
    }
}

/// List all services
#[command]
pub async fn list_services(
    state: State<'_, AppState>,
    options: ListOptions,
) -> Result<Vec<ServiceInfo>, KubeliError> {
    let client = state.k8s.get_client().await?;

    let mut list_params = ListParams::default();
    if let Some(label_selector) = &options.label_selector {
        list_params = list_params.labels(label_selector);
    }
    if let Some(limit) = options.limit {
        list_params = list_params.limit(limit);
    }

    let services: Api<Service> = if let Some(ns) = &options.namespace {
        Api::namespaced(client, ns)
    } else {
        Api::all(client)
    };

    let service_list = list_items_paginated(&services, &list_params).await?;

    let service_infos: Vec<ServiceInfo> = service_list.into_iter().map(service_to_info).collect();

    tracing::info!("Listed {} services", service_infos.len());
    Ok(service_infos)
}

/// List all configmaps
#[command]
pub async fn list_configmaps(
    state: State<'_, AppState>,
    options: ListOptions,
) -> Result<Vec<ConfigMapInfo>, KubeliError> {
    let client = state.k8s.get_client().await?;

    let mut list_params = ListParams::default();
    if let Some(label_selector) = &options.label_selector {
        list_params = list_params.labels(label_selector);
    }
    if let Some(limit) = options.limit {
        list_params = list_params.limit(limit);
    }

    let configmaps: Api<ConfigMap> = if let Some(ns) = &options.namespace {
        Api::namespaced(client, ns)
    } else {
        Api::all(client)
    };

    let configmap_list = list_items_paginated(&configmaps, &list_params).await?;

    let configmap_infos: Vec<ConfigMapInfo> = configmap_list
        .into_iter()
        .map(|cm| {
            let metadata = cm.metadata;
            let data_keys: Vec<String> = cm
                .data
                .map(|d| d.keys().cloned().collect())
                .unwrap_or_default();

            ConfigMapInfo {
                name: metadata.name.unwrap_or_default(),
                namespace: metadata.namespace.unwrap_or_default(),
                uid: metadata.uid.unwrap_or_default(),
                data_keys,
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(metadata.labels),
            }
        })
        .collect();

    tracing::info!("Listed {} configmaps", configmap_infos.len());
    Ok(configmap_infos)
}

/// List all secrets
#[command]
pub async fn list_secrets(
    state: State<'_, AppState>,
    options: ListOptions,
) -> Result<Vec<SecretInfo>, KubeliError> {
    let client = state.k8s.get_client().await?;

    let mut list_params = ListParams::default();
    if let Some(label_selector) = &options.label_selector {
        list_params = list_params.labels(label_selector);
    }
    if let Some(limit) = options.limit {
        list_params = list_params.limit(limit);
    }

    let secrets: Api<Secret> = if let Some(ns) = &options.namespace {
        Api::namespaced(client, ns)
    } else {
        Api::all(client)
    };

    let secret_list = list_items_paginated(&secrets, &list_params).await?;

    let secret_infos: Vec<SecretInfo> = secret_list
        .into_iter()
        .map(|secret| {
            let metadata = secret.metadata;
            let data_keys: Vec<String> = secret
                .data
                .map(|d| d.keys().cloned().collect())
                .unwrap_or_default();

            SecretInfo {
                name: metadata.name.unwrap_or_default(),
                namespace: metadata.namespace.unwrap_or_default(),
                uid: metadata.uid.unwrap_or_default(),
                secret_type: secret.type_.unwrap_or_else(|| "Opaque".to_string()),
                data_keys,
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(metadata.labels),
            }
        })
        .collect();

    tracing::info!("Listed {} secrets", secret_infos.len());
    Ok(secret_infos)
}

/// List all nodes
#[command]
pub async fn list_nodes(state: State<'_, AppState>) -> Result<Vec<NodeInfo>, KubeliError> {
    let client = state.k8s.get_client().await?;

    let nodes: Api<Node> = Api::all(client.clone());
    let list_params = ListParams::default();

    let node_list = list_items_paginated(&nodes, &list_params).await?;

    // One pod list for every node: the alternative is a request per node.
    // A pod list the user may not read (RBAC) must not fail the node list,
    // so the columns stay empty instead.
    let pod_api: Api<Pod> = Api::all(client);
    let allocations = match list_items_paginated(&pod_api, &ListParams::default()).await {
        Ok(pods) => allocations_by_node(&pods),
        Err(e) => {
            tracing::warn!("Node allocation unavailable, listing pods failed: {e}");
            HashMap::new()
        }
    };

    let node_infos: Vec<NodeInfo> = node_list
        .into_iter()
        .map(|node| {
            let metadata = node.metadata;
            let spec = node.spec.unwrap_or_default();
            let status = node.status.unwrap_or_default();
            let unschedulable = spec.unschedulable.unwrap_or(false);

            // Determine node status from conditions.
            let node_status = status
                .conditions
                .as_ref()
                .and_then(|conditions| {
                    conditions.iter().find(|c| c.type_ == "Ready").map(|c| {
                        if c.status == "True" {
                            "Ready"
                        } else {
                            "NotReady"
                        }
                    })
                })
                .unwrap_or("Unknown")
                .to_string();

            // Get node roles from labels
            let labels = btree_to_hashmap(metadata.labels.clone());
            let roles: Vec<String> = labels
                .keys()
                .filter_map(|k| {
                    if k.starts_with("node-role.kubernetes.io/") {
                        Some(k.replace("node-role.kubernetes.io/", ""))
                    } else {
                        None
                    }
                })
                .collect();

            // Get node info
            let node_info = status.node_info;

            // Get addresses
            let addresses = status.addresses.unwrap_or_default();
            let internal_ip = addresses
                .iter()
                .find(|a| a.type_ == "InternalIP")
                .map(|a| a.address.clone());
            let external_ip = addresses
                .iter()
                .find(|a| a.type_ == "ExternalIP")
                .map(|a| a.address.clone());

            // Get capacity
            let capacity = status.capacity.unwrap_or_default();
            // Allocatable is what the scheduler actually has to hand out;
            // capacity includes what the kubelet reserves for itself.
            let allocatable = status.allocatable.unwrap_or_default();

            let name = metadata.name.unwrap_or_default();
            let allocation = allocations.get(&name).copied().unwrap_or_default();

            NodeInfo {
                name,
                uid: metadata.uid.unwrap_or_default(),
                status: node_status,
                unschedulable,
                roles: if roles.is_empty() {
                    vec!["<none>".to_string()]
                } else {
                    roles
                },
                version: node_info.as_ref().map(|i| i.kubelet_version.clone()),
                os_image: node_info.as_ref().map(|i| i.os_image.clone()),
                kernel_version: node_info.as_ref().map(|i| i.kernel_version.clone()),
                container_runtime: node_info
                    .as_ref()
                    .map(|i| i.container_runtime_version.clone()),
                cpu_capacity: capacity.get("cpu").map(|q| q.0.clone()),
                memory_capacity: capacity.get("memory").map(|q| q.0.clone()),
                pod_capacity: capacity.get("pods").map(|q| q.0.clone()),
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels,
                internal_ip,
                external_ip,
                pods_scheduled: allocation.pods,
                pods_allocatable: allocatable
                    .get("pods")
                    .and_then(|q| q.0.parse::<i32>().ok()),
                cpu_requests_milli: allocation.cpu_requests_milli,
                cpu_allocatable_milli: allocatable
                    .get("cpu")
                    .map(|q| parse_cpu_to_nanocores(&q.0) / 1_000_000)
                    .unwrap_or(0),
                memory_requests_bytes: allocation.memory_requests_bytes,
                memory_allocatable_bytes: allocatable
                    .get("memory")
                    .map(|q| parse_memory_to_bytes(&q.0))
                    .unwrap_or(0),
            }
        })
        .collect();

    tracing::info!("Listed {} nodes", node_infos.len());
    Ok(node_infos)
}

/// Pod metadata needed for resolving env var field references.
struct PodContext {
    name: String,
    namespace: String,
    uid: String,
    node_name: Option<String>,
    pod_ip: Option<String>,
    host_ip: Option<String>,
    service_account: Option<String>,
    labels: HashMap<String, String>,
    annotations: HashMap<String, String>,
}

/// Resolve env var values from ConfigMaps, Secrets, and field references.
/// Uses a cache to avoid redundant API calls for the same ConfigMap/Secret.
async fn resolve_env_vars(
    client: &kube::Client,
    namespace: &str,
    containers: &mut [ContainerInfo],
    pod: &PodContext,
) {
    // Cache for ConfigMap data to avoid redundant fetches
    let mut configmap_cache: HashMap<String, Option<std::collections::BTreeMap<String, String>>> =
        HashMap::new();

    for container in containers.iter_mut() {
        for env_var in container.env_vars.iter_mut() {
            if let (Some(kind), Some(ref_value)) = (&env_var.value_from_kind, &env_var.value_from) {
                match kind.as_str() {
                    "configMap" => {
                        if let Some((cm_name, cm_key)) = ref_value.split_once(':') {
                            let cache_key = cm_name.to_string();
                            let data = if let Some(cached) = configmap_cache.get(&cache_key) {
                                cached.clone()
                            } else {
                                let cms: Api<ConfigMap> =
                                    Api::namespaced(client.clone(), namespace);
                                let fetched = cms.get(cm_name).await.ok().and_then(|cm| cm.data);
                                configmap_cache.insert(cache_key, fetched.clone());
                                fetched
                            };
                            if let Some(data) = data {
                                env_var.resolved_value = data.get(cm_key).cloned();
                            }
                        }
                    }
                    // Secret-backed values are deliberately NOT resolved here:
                    // they would sit decoded in every pod-detail payload. The
                    // UI calls `reveal_env_var` when the user explicitly asks.
                    "secret" => {}
                    "field" => {
                        env_var.resolved_value = resolve_field_ref(ref_value, pod);
                    }
                    _ => {}
                }
            }
        }
    }
}

/// Resolve a fieldRef path to its value from pod metadata/status.
fn resolve_field_ref(field_path: &str, pod: &PodContext) -> Option<String> {
    match field_path {
        "metadata.name" => Some(pod.name.clone()),
        "metadata.namespace" => Some(pod.namespace.clone()),
        "metadata.uid" => Some(pod.uid.clone()),
        "spec.nodeName" => pod.node_name.clone(),
        "spec.serviceAccountName" => pod.service_account.clone(),
        "status.podIP" | "status.podIPs" => pod.pod_ip.clone(),
        "status.hostIP" | "status.hostIPs" => pod.host_ip.clone(),
        path if path.starts_with("metadata.labels['") => {
            let key = path
                .strip_prefix("metadata.labels['")
                .and_then(|s| s.strip_suffix("']"));
            key.and_then(|k| pod.labels.get(k).cloned())
        }
        path if path.starts_with("metadata.annotations['") => {
            let key = path
                .strip_prefix("metadata.annotations['")
                .and_then(|s| s.strip_suffix("']"));
            key.and_then(|k| pod.annotations.get(k).cloned())
        }
        _ => None,
    }
}

/// Get a single pod by name
#[command]
pub async fn get_pod(
    state: State<'_, AppState>,
    namespace: String,
    name: String,
) -> Result<PodInfo, KubeliError> {
    let client = state.k8s.get_client().await?;

    let pods: Api<Pod> = Api::namespaced(client.clone(), &namespace);
    let pod = pods.get(&name).await?;

    let metadata = pod.metadata;
    let spec = pod.spec.unwrap_or_default();
    let status = pod.status.unwrap_or_default();

    let pod_ctx = PodContext {
        name: metadata.name.clone().unwrap_or_default(),
        namespace: metadata.namespace.clone().unwrap_or_default(),
        uid: metadata.uid.clone().unwrap_or_default(),
        node_name: spec.node_name.clone(),
        pod_ip: status.pod_ip.clone(),
        host_ip: status.host_ip.clone(),
        service_account: spec.service_account_name.clone(),
        labels: btree_to_hashmap(metadata.labels.clone()),
        annotations: btree_to_hashmap(metadata.annotations.clone()),
    };

    let mut init_containers: Vec<ContainerInfo> = spec
        .init_containers
        .unwrap_or_default()
        .iter()
        .map(|c| {
            let cs = status
                .init_container_statuses
                .as_ref()
                .and_then(|statuses| statuses.iter().find(|s| s.name == c.name));
            extract_container_info(c, cs, true)
        })
        .collect();

    let mut containers: Vec<ContainerInfo> = spec
        .containers
        .iter()
        .map(|c| {
            let cs = status
                .container_statuses
                .as_ref()
                .and_then(|statuses| statuses.iter().find(|s| s.name == c.name));
            extract_container_info(c, cs, true)
        })
        .collect();

    // Resolve env var values from ConfigMaps, Secrets, and field references
    resolve_env_vars(&client, &namespace, &mut init_containers, &pod_ctx).await;
    resolve_env_vars(&client, &namespace, &mut containers, &pod_ctx).await;

    let ready_count = containers.iter().filter(|c| c.ready).count();
    let total_count = containers.len();
    let total_restarts: i32 = containers.iter().map(|c| c.restart_count).sum();

    Ok(PodInfo {
        name: pod_ctx.name,
        namespace: pod_ctx.namespace,
        uid: pod_ctx.uid,
        phase: status.phase.unwrap_or_else(|| "Unknown".to_string()),
        node_name: pod_ctx.node_name,
        pod_ip: pod_ctx.pod_ip,
        host_ip: pod_ctx.host_ip,
        init_containers,
        containers,
        created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
        deletion_timestamp: metadata.deletion_timestamp.map(|t| t.0.to_string()),
        labels: pod_ctx.labels,
        restart_count: total_restarts,
        ready_containers: format!("{}/{}", ready_count, total_count),
        service_account: pod_ctx.service_account,
        node_selector: btree_to_hashmap(spec.node_selector),
        tolerations: extract_tolerations(spec.tolerations),
    })
}

/// Fetch one secret-backed env var value on demand. `get_pod` never resolves
/// secret values, so they only leave the cluster when the user reveals them.
#[command]
pub async fn reveal_env_var(
    state: State<'_, AppState>,
    namespace: String,
    secret_name: String,
    key: String,
) -> Result<String, KubeliError> {
    let client = state.k8s.get_client().await?;

    let secrets: Api<Secret> = Api::namespaced(client, &namespace);
    let secret = secrets.get(&secret_name).await?;
    let data = secret.data.unwrap_or_default();
    let value = data
        .get(&key)
        .ok_or_else(|| format!("Key '{}' not found in secret '{}'", key, secret_name))?;

    Ok(String::from_utf8(value.0.clone()).unwrap_or_else(|_| "<binary>".to_string()))
}

/// Delete a pod
#[command]
pub async fn delete_pod(
    state: State<'_, AppState>,
    namespace: String,
    name: String,
) -> Result<(), KubeliError> {
    let client = state.k8s.get_client().await?;

    let pods: Api<Pod> = Api::namespaced(client, &namespace);
    pods.delete(&name, &Default::default()).await?;

    tracing::info!("Deleted pod {}/{}", namespace, name);
    Ok(())
}

/// Strip metadata.managedFields from a resource JSON value.
/// managedFields is verbose internal bookkeeping that clutters the YAML view.
fn strip_managed_fields(value: &mut Value) {
    if let Some(metadata) = value.get_mut("metadata").and_then(|m| m.as_object_mut()) {
        metadata.remove("managedFields");
    }
}

/// Resource YAML response
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceYaml {
    pub yaml: String,
    pub api_version: String,
    pub kind: String,
    pub name: String,
    pub namespace: Option<String>,
    pub uid: String,
    pub labels: HashMap<String, String>,
    pub annotations: HashMap<String, String>,
    pub created_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct DynamicResourceDescriptor {
    group: String,
    version: String,
    kind: String,
    plural: String,
    namespaced: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomResourceQuery {
    pub group: String,
    pub version: String,
    pub kind: String,
    pub plural: String,
    pub namespaced: bool,
    pub namespace: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomResourceInfo {
    pub name: String,
    pub uid: String,
    pub namespace: Option<String>,
    pub kind: String,
    pub api_version: String,
    pub status: Option<String>,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
}

fn build_api_version(group: &str, version: &str) -> String {
    if group.is_empty() {
        version.to_string()
    } else {
        format!("{group}/{version}")
    }
}

fn build_api_resource(descriptor: &DynamicResourceDescriptor) -> ApiResource {
    ApiResource {
        group: descriptor.group.clone(),
        version: descriptor.version.clone(),
        kind: descriptor.kind.clone(),
        plural: descriptor.plural.clone(),
        api_version: build_api_version(&descriptor.group, &descriptor.version),
    }
}

fn parse_custom_resource_type(resource_type: &str) -> Option<DynamicResourceDescriptor> {
    let mut parts = resource_type.split(':');
    let prefix = parts.next()?;
    let group = parts.next()?;
    let version = parts.next()?;
    let kind = parts.next()?;
    let plural = parts.next()?;
    let scope = parts.next()?;

    if prefix != "custom-resource"
        || (scope != "ns" && scope != "cluster")
        || parts.next().is_some()
    {
        return None;
    }

    Some(DynamicResourceDescriptor {
        group: group.to_string(),
        version: version.to_string(),
        kind: kind.to_string(),
        plural: plural.to_string(),
        namespaced: scope == "ns",
    })
}

fn summarize_dynamic_status(obj: &DynamicObject) -> Option<String> {
    let status = obj.data.get("status")?;

    if let Some(phase) = status.get("phase").and_then(|value| value.as_str()) {
        return Some(phase.to_string());
    }

    let conditions = status
        .get("conditions")
        .and_then(|value| value.as_array())?;
    let preferred_types = [
        "Ready",
        "Established",
        "Available",
        "Healthy",
        "Reconciled",
        "Synced",
    ];

    for preferred in preferred_types {
        if let Some(condition) = conditions.iter().find(|condition| {
            condition
                .get("type")
                .and_then(|value| value.as_str())
                .map(|value| value == preferred)
                .unwrap_or(false)
        }) {
            let status_value = condition
                .get("status")
                .and_then(|value| value.as_str())
                .unwrap_or("Unknown");
            let reason = condition
                .get("reason")
                .and_then(|value| value.as_str())
                .unwrap_or(preferred);

            return Some(if status_value == "True" {
                preferred.to_string()
            } else {
                reason.to_string()
            });
        }
    }

    conditions.iter().find_map(|condition| {
        let condition_type = condition.get("type")?.as_str()?;
        let status_value = condition.get("status").and_then(|value| value.as_str())?;

        if status_value == "True" {
            Some(condition_type.to_string())
        } else {
            condition
                .get("reason")
                .and_then(|value| value.as_str())
                .map(|value| value.to_string())
                .or_else(|| Some(condition_type.to_string()))
        }
    })
}

/// Get resource as YAML
#[command]
pub async fn get_resource_yaml(
    state: State<'_, AppState>,
    resource_type: String,
    name: String,
    namespace: Option<String>,
) -> Result<ResourceYaml, KubeliError> {
    let client = state.k8s.get_client().await?;

    // Only helm-release needs special handling (secret decoding).
    // Everything else goes through the generic dynamic API.
    if resource_type.to_lowercase() == "helm-release" {
        return get_helm_release_yaml(client, &name, namespace).await;
    }

    get_resource_yaml_dynamic(client, &resource_type, &name, namespace.as_deref()).await
}

/// Fetch native Helm release data from secrets (base64 + gzip encoded)
async fn get_helm_release_yaml(
    client: kube::Client,
    name: &str,
    namespace: Option<String>,
) -> Result<ResourceYaml, KubeliError> {
    let ns = namespace.ok_or("Namespace required for helm releases")?;
    let api: Api<Secret> = Api::namespaced(client, &ns);
    // Server-side filter on the release name - avoids downloading every
    // release secret in the namespace.
    let lp = ListParams::default().labels(&format!("owner=helm,name={}", name));
    let secrets: Vec<Secret> = api.list(&lp).await?.items;

    let prefix = format!("sh.helm.release.v1.{}.v", name);
    let latest_rev = secrets
        .iter()
        .filter_map(|s| {
            let secret_name = s.metadata.name.as_ref()?;
            if secret_name.starts_with(&prefix) {
                secret_name.strip_prefix(&prefix)?.parse::<i32>().ok()
            } else {
                None
            }
        })
        .max()
        .ok_or_else(|| format!("Helm release '{}' not found", name))?;

    let secret_name = format!("sh.helm.release.v1.{}.v{}", name, latest_rev);
    let secret = api.get(&secret_name).await?;

    let data = secret
        .data
        .as_ref()
        .and_then(|d| d.get("release"))
        .ok_or("Release data not found in secret")?;

    // Decode: base64 -> (maybe base64) -> gzip -> json. Runs on the blocking
    // pool with a decompression cap - multi-MB releases must not stall the
    // async runtime, gzip bombs must not OOM it.
    const MAX_HELM_RELEASE_BYTES: u64 = 64 * 1024 * 1024;
    let data_str = String::from_utf8_lossy(&data.0).into_owned();
    let yaml = tauri::async_runtime::spawn_blocking(move || -> Result<String, KubeliError> {
        let decoded1 = BASE64.decode(&data_str)?;

        let gzip_data = if decoded1.len() >= 2 && decoded1[0] == 0x1f && decoded1[1] == 0x8b {
            decoded1
        } else {
            BASE64.decode(&decoded1)?
        };

        let mut decoder = GzDecoder::new(&gzip_data[..]).take(MAX_HELM_RELEASE_BYTES);
        let mut decompressed = String::new();
        decoder.read_to_string(&mut decompressed)?;

        let release_data: Value = serde_json::from_str(&decompressed)?;
        Ok(serde_yaml::to_string(&release_data)?)
    })
    .await
    .map_err(|e| KubeliError::unknown(format!("Helm decode task failed: {e}")))??;

    Ok(ResourceYaml {
        yaml,
        api_version: "helm.sh/v3".to_string(),
        kind: "Release".to_string(),
        name: name.to_string(),
        namespace: Some(ns),
        uid: secret.metadata.uid.unwrap_or_default(),
        labels: btree_to_hashmap(secret.metadata.labels),
        annotations: btree_to_hashmap(secret.metadata.annotations),
        created_at: secret.metadata.creation_timestamp.map(|t| t.0.to_string()),
    })
}

/// Resolve a resource type string to (group, version, kind, plural, namespaced)
fn resolve_resource_type(resource_type: &str) -> Option<(&str, &str, &str, &str, bool)> {
    // (api_group, version, kind, plural, namespaced)
    match resource_type.to_lowercase().as_str() {
        // Core v1
        "pod" | "pods" => Some(("", "v1", "Pod", "pods", true)),
        "service" | "services" => Some(("", "v1", "Service", "services", true)),
        "configmap" | "configmaps" => Some(("", "v1", "ConfigMap", "configmaps", true)),
        "secret" | "secrets" => Some(("", "v1", "Secret", "secrets", true)),
        "node" | "nodes" => Some(("", "v1", "Node", "nodes", false)),
        "namespace" | "namespaces" => Some(("", "v1", "Namespace", "namespaces", false)),
        "event" | "events" => Some(("", "v1", "Event", "events", true)),
        "serviceaccount" | "serviceaccounts" => {
            Some(("", "v1", "ServiceAccount", "serviceaccounts", true))
        }
        "persistentvolume" | "persistentvolumes" | "pv" => {
            Some(("", "v1", "PersistentVolume", "persistentvolumes", false))
        }
        "persistentvolumeclaim" | "persistentvolumeclaims" | "pvc" => Some((
            "",
            "v1",
            "PersistentVolumeClaim",
            "persistentvolumeclaims",
            true,
        )),
        "resourcequota" | "resourcequotas" => {
            Some(("", "v1", "ResourceQuota", "resourcequotas", true))
        }
        "limitrange" | "limitranges" => Some(("", "v1", "LimitRange", "limitranges", true)),
        // Apps v1
        "deployment" | "deployments" => Some(("apps", "v1", "Deployment", "deployments", true)),
        "replicaset" | "replicasets" => Some(("apps", "v1", "ReplicaSet", "replicasets", true)),
        "statefulset" | "statefulsets" => Some(("apps", "v1", "StatefulSet", "statefulsets", true)),
        "daemonset" | "daemonsets" => Some(("apps", "v1", "DaemonSet", "daemonsets", true)),
        "job" | "jobs" => Some(("batch", "v1", "Job", "jobs", true)),
        "cronjob" | "cronjobs" => Some(("batch", "v1", "CronJob", "cronjobs", true)),
        "ingress" | "ingresses" => Some(("networking.k8s.io", "v1", "Ingress", "ingresses", true)),
        "ingressclass" | "ingressclasses" => Some((
            "networking.k8s.io",
            "v1",
            "IngressClass",
            "ingressclasses",
            false,
        )),
        "endpointslice" | "endpointslices" => Some((
            "discovery.k8s.io",
            "v1",
            "EndpointSlice",
            "endpointslices",
            true,
        )),
        "lease" | "leases" => Some(("coordination.k8s.io", "v1", "Lease", "leases", true)),
        "hpa" | "horizontalpodautoscaler" | "horizontalpodautoscalers" => Some((
            "autoscaling",
            "v2",
            "HorizontalPodAutoscaler",
            "horizontalpodautoscalers",
            true,
        )),
        "pdb" | "poddisruptionbudget" | "poddisruptionbudgets" => Some((
            "policy",
            "v1",
            "PodDisruptionBudget",
            "poddisruptionbudgets",
            true,
        )),
        "storageclass" | "storageclasses" => Some((
            "storage.k8s.io",
            "v1",
            "StorageClass",
            "storageclasses",
            false,
        )),
        "csidriver" | "csidrivers" => {
            Some(("storage.k8s.io", "v1", "CSIDriver", "csidrivers", false))
        }
        "csinode" | "csinodes" => Some(("storage.k8s.io", "v1", "CSINode", "csinodes", false)),
        "volumeattachment" | "volumeattachments" => Some((
            "storage.k8s.io",
            "v1",
            "VolumeAttachment",
            "volumeattachments",
            false,
        )),
        "role" | "roles" => Some(("rbac.authorization.k8s.io", "v1", "Role", "roles", true)),
        "rolebinding" | "rolebindings" => Some((
            "rbac.authorization.k8s.io",
            "v1",
            "RoleBinding",
            "rolebindings",
            true,
        )),
        "clusterrole" | "clusterroles" => Some((
            "rbac.authorization.k8s.io",
            "v1",
            "ClusterRole",
            "clusterroles",
            false,
        )),
        "clusterrolebinding" | "clusterrolebindings" => Some((
            "rbac.authorization.k8s.io",
            "v1",
            "ClusterRoleBinding",
            "clusterrolebindings",
            false,
        )),
        "runtimeclass" | "runtimeclasses" => {
            Some(("node.k8s.io", "v1", "RuntimeClass", "runtimeclasses", false))
        }
        "priorityclass" | "priorityclasses" => Some((
            "scheduling.k8s.io",
            "v1",
            "PriorityClass",
            "priorityclasses",
            false,
        )),
        "customresourcedefinition" | "customresourcedefinitions" | "crd" => Some((
            "apiextensions.k8s.io",
            "v1",
            "CustomResourceDefinition",
            "customresourcedefinitions",
            false,
        )),
        "validatingwebhookconfiguration" | "validatingwebhookconfigurations" => Some((
            "admissionregistration.k8s.io",
            "v1",
            "ValidatingWebhookConfiguration",
            "validatingwebhookconfigurations",
            false,
        )),
        "mutatingwebhookconfiguration" | "mutatingwebhookconfigurations" => Some((
            "admissionregistration.k8s.io",
            "v1",
            "MutatingWebhookConfiguration",
            "mutatingwebhookconfigurations",
            false,
        )),
        // ArgoCD CRDs
        "application" | "applications" => Some((
            "argoproj.io",
            "v1alpha1",
            "Application",
            "applications",
            true,
        )),
        // Flux CRDs
        "kustomization" | "kustomizations" => Some((
            "kustomize.toolkit.fluxcd.io",
            "v1",
            "Kustomization",
            "kustomizations",
            true,
        )),
        "helmrelease" | "helmreleases" => Some((
            "helm.toolkit.fluxcd.io",
            "v2",
            "HelmRelease",
            "helmreleases",
            true,
        )),
        _ => None,
    }
}

fn resolve_dynamic_resource_type(resource_type: &str) -> Option<DynamicResourceDescriptor> {
    parse_custom_resource_type(resource_type).or_else(|| {
        resolve_resource_type(resource_type).map(|(group, version, kind, plural, namespaced)| {
            DynamicResourceDescriptor {
                group: group.to_string(),
                version: version.to_string(),
                kind: kind.to_string(),
                plural: plural.to_string(),
                namespaced,
            }
        })
    })
}

/// Fetch any resource type dynamically using kube discovery
async fn get_resource_yaml_dynamic(
    client: kube::Client,
    resource_type: &str,
    name: &str,
    namespace: Option<&str>,
) -> Result<ResourceYaml, KubeliError> {
    let descriptor = resolve_dynamic_resource_type(resource_type)
        .ok_or_else(|| format!("Unsupported resource type: {}", resource_type))?;
    let api_version = build_api_version(&descriptor.group, &descriptor.version);
    let ar = build_api_resource(&descriptor);

    let api: Api<DynamicObject> = if descriptor.namespaced {
        let ns = namespace.ok_or_else(|| format!("Namespace required for {}", resource_type))?;
        Api::namespaced_with(client, ns, &ar)
    } else {
        Api::all_with(client, &ar)
    };

    let resource = api.get(name).await?;

    // Serialize to JSON Value so we can strip managedFields before YAML output
    let mut value = serde_json::to_value(&resource)?;
    strip_managed_fields(&mut value);

    let yaml = serde_yaml::to_string(&value)?;

    Ok(ResourceYaml {
        yaml,
        api_version,
        kind: descriptor.kind,
        name: resource.name_any(),
        namespace: resource.namespace(),
        uid: resource.metadata.uid.unwrap_or_default(),
        labels: btree_to_hashmap(resource.metadata.labels),
        annotations: btree_to_hashmap(resource.metadata.annotations),
        created_at: resource
            .metadata
            .creation_timestamp
            .map(|t| t.0.to_string()),
    })
}

/// Apply/update a resource from YAML
#[command]
pub async fn apply_resource_yaml(
    state: State<'_, AppState>,
    yaml_content: String,
) -> Result<String, KubeliError> {
    let client = state.k8s.get_client().await?;

    // Parse YAML to get resource metadata
    let value: Value = serde_yaml::from_str(&yaml_content)?;

    let api_version = value["apiVersion"].as_str().ok_or("Missing apiVersion")?;
    let kind = value["kind"].as_str().ok_or("Missing kind")?;
    let name = value["metadata"]["name"]
        .as_str()
        .ok_or("Missing metadata.name")?;
    let namespace = value["metadata"]["namespace"].as_str();

    // Determine the API resource
    let (group, version) = if api_version.contains('/') {
        let parts: Vec<&str> = api_version.splitn(2, '/').collect();
        (parts[0], parts[1])
    } else {
        ("", api_version)
    };

    // Resolve the plural via API discovery - guessing it breaks kinds like
    // StorageClass ("storageclasss"). Fall back to the heuristic offline.
    let gvk = kube::core::GroupVersionKind::gvk(group, version, kind);
    let ar = match kube::discovery::oneshot::pinned_kind(&client, &gvk).await {
        Ok((ar, _caps)) => ar,
        Err(e) => {
            tracing::warn!("Discovery failed for {}/{} {}: {}", group, version, kind, e);
            ApiResource {
                group: group.to_string(),
                version: version.to_string(),
                kind: kind.to_string(),
                api_version: api_version.to_string(),
                plural: get_plural(kind),
            }
        }
    };

    // Create dynamic API
    let api: Api<DynamicObject> = if let Some(ns) = namespace {
        Api::namespaced_with(client, ns, &ar)
    } else {
        Api::all_with(client, &ar)
    };

    // Apply using server-side apply
    let patch_params = PatchParams::apply("kubeli").force();
    let json_str = serde_json::to_string(&value)?;
    let patch = Patch::Apply(serde_json::from_str::<DynamicObject>(&json_str)?);

    api.patch(name, &patch_params, &patch).await?;

    tracing::info!("Applied {} {}", kind, name);
    Ok(format!("{} {} applied successfully", kind, name))
}

/// Delete a resource by type, name and namespace
#[command]
pub async fn delete_resource(
    state: State<'_, AppState>,
    resource_type: String,
    name: String,
    namespace: Option<String>,
) -> Result<(), KubeliError> {
    let client = state.k8s.get_client().await?;

    let descriptor = resolve_dynamic_resource_type(&resource_type)
        .ok_or_else(|| format!("Unsupported resource type: {}", resource_type))?;
    let ar = build_api_resource(&descriptor);

    let api: Api<DynamicObject> = if descriptor.namespaced {
        let ns = namespace.ok_or_else(|| format!("Namespace required for {}", resource_type))?;
        Api::namespaced_with(client, &ns, &ar)
    } else {
        Api::all_with(client, &ar)
    };

    api.delete(&name, &DeleteParams::default()).await?;

    tracing::info!("Deleted {} {}", resource_type, name);
    Ok(())
}

#[command]
pub async fn list_custom_resources(
    state: State<'_, AppState>,
    query: CustomResourceQuery,
) -> Result<Vec<CustomResourceInfo>, KubeliError> {
    let client = state.k8s.get_client().await?;

    let descriptor = DynamicResourceDescriptor {
        group: query.group.clone(),
        version: query.version.clone(),
        kind: query.kind.clone(),
        plural: query.plural.clone(),
        namespaced: query.namespaced,
    };
    let ar = build_api_resource(&descriptor);
    let api_version = build_api_version(&descriptor.group, &descriptor.version);

    let api: Api<DynamicObject> = if descriptor.namespaced {
        if let Some(namespace) = query.namespace.as_deref() {
            Api::namespaced_with(client, namespace, &ar)
        } else {
            Api::all_with(client, &ar)
        }
    } else {
        Api::all_with(client, &ar)
    };

    let list = list_items_paginated(&api, &ListParams::default()).await?;
    let infos: Vec<CustomResourceInfo> = list
        .into_iter()
        .map(|resource| CustomResourceInfo {
            name: resource.metadata.name.clone().unwrap_or_default(),
            uid: resource.metadata.uid.clone().unwrap_or_default(),
            namespace: resource.metadata.namespace.clone(),
            kind: descriptor.kind.clone(),
            api_version: api_version.clone(),
            status: summarize_dynamic_status(&resource),
            created_at: resource
                .metadata
                .creation_timestamp
                .as_ref()
                .map(|timestamp| timestamp.0.to_string()),
            labels: btree_to_hashmap(resource.metadata.labels.clone()),
        })
        .collect();

    tracing::info!(
        "Listed {} custom resources for {}/{}",
        infos.len(),
        descriptor.group,
        descriptor.kind
    );

    Ok(infos)
}

/// Scale a deployment by changing replica count
#[command]
pub async fn scale_deployment(
    state: State<'_, AppState>,
    name: String,
    namespace: String,
    replicas: i32,
) -> Result<(), KubeliError> {
    let client = state.k8s.get_client().await?;

    let api: Api<Deployment> = Api::namespaced(client, &namespace);

    let patch = serde_json::json!({
        "spec": { "replicas": replicas }
    });

    api.patch(&name, &PatchParams::default(), &Patch::Merge(&patch))
        .await?;

    tracing::info!("Scaled deployment {} to {} replicas", name, replicas);
    Ok(())
}

/// Workload kinds whose pod template can have a container image patched.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImagePatchTarget {
    Deployment,
    StatefulSet,
    DaemonSet,
}

/// Builds the strategic merge patch that retargets one container's image.
///
/// `containers` is a list, so a plain merge patch would replace it wholesale
/// with the single entry below. A strategic merge patch merges by the
/// container's `name` instead, leaving sibling containers and every other
/// field on the patched one intact.
fn container_image_patch(
    container_name: &str,
    image: &str,
    init_container: bool,
) -> serde_json::Value {
    let mut patch = serde_json::json!({
        "spec": {
            "template": {
                "spec": {}
            }
        }
    });
    let list_name = if init_container {
        "initContainers"
    } else {
        "containers"
    };
    patch["spec"]["template"]["spec"][list_name] = serde_json::json!([{
        "name": container_name,
        "image": image,
    }]);
    patch
}

/// Sets the image of a single container in a workload's pod template.
#[command]
pub async fn set_container_image(
    state: State<'_, AppState>,
    resource_type: ImagePatchTarget,
    name: String,
    namespace: String,
    container_name: String,
    image: String,
    init_container: bool,
) -> Result<(), KubeliError> {
    let image = image.trim();
    if image.is_empty() {
        return Err(KubeliError::unknown("Image must not be empty"));
    }

    let client = state.k8s.get_client().await?;
    let patch = container_image_patch(&container_name, image, init_container);

    let params = PatchParams::default();
    match resource_type {
        ImagePatchTarget::Deployment => {
            let api: Api<Deployment> = Api::namespaced(client, &namespace);
            api.patch(&name, &params, &Patch::Strategic(&patch)).await?;
        }
        ImagePatchTarget::StatefulSet => {
            let api: Api<StatefulSet> = Api::namespaced(client, &namespace);
            api.patch(&name, &params, &Patch::Strategic(&patch)).await?;
        }
        ImagePatchTarget::DaemonSet => {
            let api: Api<DaemonSet> = Api::namespaced(client, &namespace);
            api.patch(&name, &params, &Patch::Strategic(&patch)).await?;
        }
    }

    tracing::info!(
        "Set image of {}container {} in {}/{} to {}",
        if init_container { "init " } else { "" },
        container_name,
        namespace,
        name,
        image
    );
    Ok(())
}

/// Builds the strategic-merge patch `kubectl rollout restart` applies: it stamps
/// the pod template with a restart annotation. Changing the template makes the
/// controller roll out fresh pods, honoring the deployment's update strategy
/// (no downtime, unlike delete-pod or scale-to-zero).
fn restart_patch(timestamp: &str) -> serde_json::Value {
    serde_json::json!({
        "spec": {
            "template": {
                "metadata": {
                    "annotations": {
                        "kubectl.kubernetes.io/restartedAt": timestamp
                    }
                }
            }
        }
    })
}

/// Trigger a rolling restart of a deployment, mirroring `kubectl rollout restart`.
#[command]
pub async fn restart_deployment(
    state: State<'_, AppState>,
    name: String,
    namespace: String,
) -> Result<(), KubeliError> {
    let client = state.k8s.get_client().await?;

    let api: Api<Deployment> = Api::namespaced(client, &namespace);
    let patch = restart_patch(&Utc::now().to_rfc3339());

    api.patch(&name, &PatchParams::default(), &Patch::Strategic(&patch))
        .await?;

    tracing::info!("Restarted deployment {}/{}", namespace, name);
    Ok(())
}

async fn set_cronjob_suspend(
    state: State<'_, AppState>,
    name: &str,
    namespace: &str,
    suspend: bool,
) -> Result<(), KubeliError> {
    let client = state.k8s.get_client().await?;

    let api: Api<CronJob> = Api::namespaced(client, namespace);
    let patch = serde_json::json!({
        "spec": { "suspend": suspend }
    });

    api.patch(name, &PatchParams::default(), &Patch::Merge(&patch))
        .await?;

    tracing::info!("Set cronjob {}/{} suspend={}", namespace, name, suspend);
    Ok(())
}

#[command]
pub async fn suspend_cronjob(
    state: State<'_, AppState>,
    name: String,
    namespace: String,
) -> Result<(), KubeliError> {
    set_cronjob_suspend(state, &name, &namespace, true).await
}

#[command]
pub async fn resume_cronjob(
    state: State<'_, AppState>,
    name: String,
    namespace: String,
) -> Result<(), KubeliError> {
    set_cronjob_suspend(state, &name, &namespace, false).await
}

/// Build the manual Job a CronJob trigger creates, like
/// `kubectl create job --from=cronjob/<name>`.
fn manual_job_from_cronjob(
    name: &str,
    namespace: &str,
    cronjob: CronJob,
) -> Result<Job, KubeliError> {
    let cronjob_uid = cronjob.metadata.uid.unwrap_or_default();
    let template = cronjob
        .spec
        .ok_or_else(|| KubeliError::unknown(format!("CronJob {name} has no spec")))?
        .job_template;

    // Job names are DNS labels (max 63 chars); leave room for the suffix.
    // Millisecond resolution so two quick triggers don't collide on the name.
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis())
        .unwrap_or_default();
    let suffix = format!("-{timestamp}");
    let base: String = name.chars().take(63 - suffix.len()).collect();
    let job_name = format!("{}{}", base.trim_end_matches('-'), suffix);

    let mut metadata = template.metadata.unwrap_or_default();
    metadata.name = Some(job_name);
    metadata.namespace = Some(namespace.to_string());
    metadata
        .annotations
        .get_or_insert_with(Default::default)
        .insert(
            "cronjob.kubernetes.io/instantiate".to_string(),
            "manual".to_string(),
        );
    metadata.owner_references = Some(vec![OwnerReference {
        api_version: CronJob::API_VERSION.to_string(),
        kind: CronJob::KIND.to_string(),
        name: name.to_string(),
        uid: cronjob_uid,
        ..Default::default()
    }]);

    Ok(Job {
        metadata,
        spec: template.spec,
        status: None,
    })
}

/// Render the manual Job for a CronJob as YAML so the user can review or
/// tweak it before creating (applied via apply_resource_yaml).
#[command]
pub async fn get_cronjob_job_yaml(
    state: State<'_, AppState>,
    name: String,
    namespace: String,
) -> Result<String, KubeliError> {
    let client = state.k8s.get_client().await?;

    let cronjobs: Api<CronJob> = Api::namespaced(client, &namespace);
    let cronjob = cronjobs.get(&name).await?;
    let job = manual_job_from_cronjob(&name, &namespace, cronjob)?;

    // k8s-openapi types don't serialize apiVersion/kind; apply_resource_yaml needs both.
    let mut value = serde_json::to_value(&job)?;
    value["apiVersion"] = Job::API_VERSION.into();
    value["kind"] = Job::KIND.into();
    Ok(serde_yaml::to_string(&value)?)
}

#[command]
pub async fn trigger_cronjob(
    state: State<'_, AppState>,
    name: String,
    namespace: String,
) -> Result<(), KubeliError> {
    let client = state.k8s.get_client().await?;

    let cronjobs: Api<CronJob> = Api::namespaced(client.clone(), &namespace);
    let cronjob = cronjobs.get(&name).await?;
    let job = manual_job_from_cronjob(&name, &namespace, cronjob)?;
    let job_name = job.metadata.name.clone().unwrap_or_default();

    let jobs: Api<Job> = Api::namespaced(client, &namespace);
    jobs.create(&PostParams::default(), &job).await?;

    tracing::info!(
        "Triggered cronjob {}/{} as job {}",
        namespace,
        name,
        job_name
    );
    Ok(())
}

/// Namespace-specific information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NamespaceInfo {
    pub name: String,
    pub uid: String,
    pub status: String,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
    pub annotations: HashMap<String, String>,
}

/// List all namespaces in the cluster
#[command]
pub async fn list_namespaces(
    state: State<'_, AppState>,
) -> Result<Vec<NamespaceInfo>, KubeliError> {
    let client = state.k8s.get_client().await?;

    let namespaces: Api<Namespace> = Api::all(client);
    let list = list_items_paginated(&namespaces, &ListParams::default()).await?;

    let result: Vec<NamespaceInfo> = list
        .into_iter()
        .map(|ns| {
            let status = ns
                .status
                .as_ref()
                .and_then(|s| s.phase.as_ref())
                .cloned()
                .unwrap_or_else(|| "Unknown".to_string());

            NamespaceInfo {
                name: ns.name_any(),
                uid: ns.metadata.uid.unwrap_or_default(),
                status,
                created_at: ns.metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(ns.metadata.labels),
                annotations: btree_to_hashmap(ns.metadata.annotations),
            }
        })
        .collect();

    Ok(result)
}

/// Helper to get plural form of resource kind
fn get_plural(kind: &str) -> String {
    match kind.to_lowercase().as_str() {
        "pod" => "pods".to_string(),
        "deployment" => "deployments".to_string(),
        "service" => "services".to_string(),
        "configmap" => "configmaps".to_string(),
        "secret" => "secrets".to_string(),
        "node" => "nodes".to_string(),
        "namespace" => "namespaces".to_string(),
        "persistentvolume" => "persistentvolumes".to_string(),
        "persistentvolumeclaim" => "persistentvolumeclaims".to_string(),
        "serviceaccount" => "serviceaccounts".to_string(),
        "role" => "roles".to_string(),
        "rolebinding" => "rolebindings".to_string(),
        "clusterrole" => "clusterroles".to_string(),
        "clusterrolebinding" => "clusterrolebindings".to_string(),
        "ingress" => "ingresses".to_string(),
        "networkpolicy" => "networkpolicies".to_string(),
        "statefulset" => "statefulsets".to_string(),
        "daemonset" => "daemonsets".to_string(),
        "replicaset" => "replicasets".to_string(),
        "job" => "jobs".to_string(),
        "cronjob" => "cronjobs".to_string(),
        "event" => "events".to_string(),
        "lease" => "leases".to_string(),
        "endpoints" => "endpoints".to_string(),
        other => fallback_plural(other),
    }
}

/// English pluralization heuristic for kinds not in the table above.
/// Matches how Kubernetes derives plurals for built-ins and most CRDs.
fn fallback_plural(lower_kind: &str) -> String {
    if lower_kind.ends_with('s')
        || lower_kind.ends_with('x')
        || lower_kind.ends_with("ch")
        || lower_kind.ends_with("sh")
    {
        format!("{}es", lower_kind)
    } else if let Some(stem) = lower_kind.strip_suffix('y') {
        if stem.ends_with(|c: char| "aeiou".contains(c)) {
            format!("{}s", lower_kind)
        } else {
            format!("{}ies", stem)
        }
    } else {
        format!("{}s", lower_kind)
    }
}

/// Event involved object reference
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventInvolvedObject {
    pub kind: String,
    pub name: String,
    pub namespace: Option<String>,
    pub uid: Option<String>,
    /// e.g. "spec.containers{app}" for kubelet probe events
    pub field_path: Option<String>,
}

/// Event information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventInfo {
    pub name: String,
    pub namespace: String,
    pub uid: String,
    pub event_type: String,
    pub reason: String,
    pub message: String,
    pub involved_object: EventInvolvedObject,
    pub count: i32,
    pub first_timestamp: Option<String>,
    pub last_timestamp: Option<String>,
    pub source_component: Option<String>,
    pub source_host: Option<String>,
    pub created_at: Option<String>,
}

/// List all events in a namespace or all namespaces
#[command]
pub async fn list_events(
    state: State<'_, AppState>,
    options: ListOptions,
) -> Result<Vec<EventInfo>, KubeliError> {
    let client = state.k8s.get_client().await?;

    let mut list_params = ListParams::default();
    if let Some(label_selector) = &options.label_selector {
        list_params = list_params.labels(label_selector);
    }
    if let Some(field_selector) = &options.field_selector {
        list_params = list_params.fields(field_selector);
    }
    if let Some(limit) = options.limit {
        list_params = list_params.limit(limit);
    }

    let events: Api<Event> = if let Some(ns) = &options.namespace {
        Api::namespaced(client, ns)
    } else {
        Api::all(client)
    };

    let event_list = list_items_paginated(&events, &list_params).await?;

    let event_infos: Vec<EventInfo> = event_list
        .into_iter()
        .map(|event| {
            let metadata = event.metadata;
            let involved = event.involved_object;

            EventInfo {
                name: metadata.name.unwrap_or_default(),
                namespace: metadata.namespace.unwrap_or_default(),
                uid: metadata.uid.unwrap_or_default(),
                event_type: event.type_.unwrap_or_else(|| "Normal".to_string()),
                reason: event.reason.unwrap_or_default(),
                message: event.message.unwrap_or_default(),
                involved_object: EventInvolvedObject {
                    kind: involved.kind.unwrap_or_default(),
                    name: involved.name.unwrap_or_default(),
                    namespace: involved.namespace,
                    uid: involved.uid,
                    field_path: involved.field_path,
                },
                count: event.count.unwrap_or(1),
                first_timestamp: event.first_timestamp.map(|t| t.0.to_string()),
                last_timestamp: event.last_timestamp.map(|t| t.0.to_string()),
                source_component: event.source.as_ref().and_then(|s| s.component.clone()),
                source_host: event.source.and_then(|s| s.host),
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
            }
        })
        .collect();

    tracing::info!("Listed {} events", event_infos.len());
    Ok(event_infos)
}

/// Lease information (for leader election)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LeaseInfo {
    pub name: String,
    pub namespace: String,
    pub uid: String,
    pub holder_identity: Option<String>,
    pub lease_duration_seconds: Option<i32>,
    pub acquire_time: Option<String>,
    pub renew_time: Option<String>,
    pub lease_transitions: Option<i32>,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
}

/// List all leases in a namespace or all namespaces
#[command]
pub async fn list_leases(
    state: State<'_, AppState>,
    options: ListOptions,
) -> Result<Vec<LeaseInfo>, KubeliError> {
    let client = state.k8s.get_client().await?;

    let mut list_params = ListParams::default();
    if let Some(label_selector) = &options.label_selector {
        list_params = list_params.labels(label_selector);
    }
    if let Some(limit) = options.limit {
        list_params = list_params.limit(limit);
    }

    let leases: Api<Lease> = if let Some(ns) = &options.namespace {
        Api::namespaced(client, ns)
    } else {
        Api::all(client)
    };

    let lease_list = list_items_paginated(&leases, &list_params).await?;

    let lease_infos: Vec<LeaseInfo> = lease_list
        .into_iter()
        .map(|lease| {
            let metadata = lease.metadata;
            let spec = lease.spec.unwrap_or_default();

            LeaseInfo {
                name: metadata.name.unwrap_or_default(),
                namespace: metadata.namespace.unwrap_or_default(),
                uid: metadata.uid.unwrap_or_default(),
                holder_identity: spec.holder_identity,
                lease_duration_seconds: spec.lease_duration_seconds,
                acquire_time: spec.acquire_time.map(|t| t.0.to_string()),
                renew_time: spec.renew_time.map(|t| t.0.to_string()),
                lease_transitions: spec.lease_transitions,
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(metadata.labels),
            }
        })
        .collect();

    tracing::info!("Listed {} leases", lease_infos.len());
    Ok(lease_infos)
}

/// ReplicaSet information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplicaSetInfo {
    pub name: String,
    pub namespace: String,
    pub uid: String,
    pub replicas: i32,
    pub ready_replicas: i32,
    pub available_replicas: i32,
    pub owner_name: Option<String>,
    pub owner_kind: Option<String>,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
    pub selector: HashMap<String, String>,
    /// Full pod selector, including matchExpressions, in Kubernetes query syntax.
    pub selector_query: String,
}

/// Map a ReplicaSet into the frontend info struct. Shared by the list command
/// and the watch stream so both produce identical rows.
pub fn replicaset_to_info(rs: ReplicaSet) -> ReplicaSetInfo {
    let metadata = rs.metadata;
    let spec = rs.spec.unwrap_or_default();
    let status = rs.status.unwrap_or_default();

    let (owner_name, owner_kind) = metadata
        .owner_references
        .as_ref()
        .and_then(|refs| refs.first())
        .map(|r| (Some(r.name.clone()), Some(r.kind.clone())))
        .unwrap_or((None, None));

    let selector_query = label_selector_to_query(&spec.selector);
    ReplicaSetInfo {
        name: metadata.name.unwrap_or_default(),
        namespace: metadata.namespace.unwrap_or_default(),
        uid: metadata.uid.unwrap_or_default(),
        replicas: status.replicas,
        ready_replicas: status.ready_replicas.unwrap_or(0),
        available_replicas: status.available_replicas.unwrap_or(0),
        owner_name,
        owner_kind,
        created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
        labels: btree_to_hashmap(metadata.labels),
        selector: btree_to_hashmap(spec.selector.match_labels),
        selector_query,
    }
}

/// List all replica sets
#[command]
pub async fn list_replicasets(
    state: State<'_, AppState>,
    options: ListOptions,
) -> Result<Vec<ReplicaSetInfo>, KubeliError> {
    let client = state.k8s.get_client().await?;

    let mut list_params = ListParams::default();
    if let Some(label_selector) = &options.label_selector {
        list_params = list_params.labels(label_selector);
    }
    if let Some(limit) = options.limit {
        list_params = list_params.limit(limit);
    }

    let api: Api<ReplicaSet> = if let Some(ns) = &options.namespace {
        Api::namespaced(client, ns)
    } else {
        Api::all(client)
    };

    let list = list_items_paginated(&api, &list_params).await?;

    let infos: Vec<ReplicaSetInfo> = list.into_iter().map(replicaset_to_info).collect();

    tracing::info!("Listed {} replicasets", infos.len());
    Ok(infos)
}

/// DaemonSet information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DaemonSetInfo {
    pub name: String,
    pub namespace: String,
    pub uid: String,
    pub desired_number_scheduled: i32,
    pub current_number_scheduled: i32,
    pub number_ready: i32,
    pub number_available: i32,
    pub number_misscheduled: i32,
    pub updated_number_scheduled: i32,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
    pub node_selector: HashMap<String, String>,
    /// Pod selector from spec.selector — resolves the DaemonSet's pods
    pub selector: HashMap<String, String>,
    /// Full pod selector, including matchExpressions, in Kubernetes query syntax.
    pub selector_query: String,
}

/// Map a DaemonSet into the frontend info struct. Shared by the list command
/// and the watch stream so both produce identical rows.
pub fn daemonset_to_info(ds: DaemonSet) -> DaemonSetInfo {
    let metadata = ds.metadata;
    let spec = ds.spec.unwrap_or_default();
    let status = ds.status.unwrap_or_default();

    let selector_query = label_selector_to_query(&spec.selector);
    let selector = btree_to_hashmap(spec.selector.match_labels);
    let node_selector = spec
        .template
        .spec
        .and_then(|s| s.node_selector)
        .map(|ns| ns.into_iter().collect())
        .unwrap_or_default();

    DaemonSetInfo {
        name: metadata.name.unwrap_or_default(),
        namespace: metadata.namespace.unwrap_or_default(),
        uid: metadata.uid.unwrap_or_default(),
        desired_number_scheduled: status.desired_number_scheduled,
        current_number_scheduled: status.current_number_scheduled,
        number_ready: status.number_ready,
        number_available: status.number_available.unwrap_or(0),
        number_misscheduled: status.number_misscheduled,
        updated_number_scheduled: status.updated_number_scheduled.unwrap_or(0),
        created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
        labels: btree_to_hashmap(metadata.labels),
        node_selector,
        selector,
        selector_query,
    }
}

/// List all daemon sets
#[command]
pub async fn list_daemonsets(
    state: State<'_, AppState>,
    options: ListOptions,
) -> Result<Vec<DaemonSetInfo>, KubeliError> {
    let client = state.k8s.get_client().await?;

    let mut list_params = ListParams::default();
    if let Some(label_selector) = &options.label_selector {
        list_params = list_params.labels(label_selector);
    }
    if let Some(limit) = options.limit {
        list_params = list_params.limit(limit);
    }

    let api: Api<DaemonSet> = if let Some(ns) = &options.namespace {
        Api::namespaced(client, ns)
    } else {
        Api::all(client)
    };

    let list = list_items_paginated(&api, &list_params).await?;

    let infos: Vec<DaemonSetInfo> = list.into_iter().map(daemonset_to_info).collect();

    tracing::info!("Listed {} daemonsets", infos.len());
    Ok(infos)
}

/// StatefulSet information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatefulSetInfo {
    pub name: String,
    pub namespace: String,
    pub uid: String,
    pub replicas: i32,
    pub ready_replicas: i32,
    pub current_replicas: i32,
    pub updated_replicas: i32,
    pub service_name: Option<String>,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
    /// Pod selector from spec.selector — resolves the StatefulSet's pods
    pub selector: HashMap<String, String>,
    /// Full pod selector, including matchExpressions, in Kubernetes query syntax.
    pub selector_query: String,
}

/// Map a StatefulSet into the frontend info struct. Shared by the list command
/// and the watch stream so both produce identical rows.
pub fn statefulset_to_info(sts: StatefulSet) -> StatefulSetInfo {
    let metadata = sts.metadata;
    let spec = sts.spec.unwrap_or_default();
    let status = sts.status.unwrap_or_default();

    let selector_query = label_selector_to_query(&spec.selector);
    let selector = btree_to_hashmap(spec.selector.match_labels);

    StatefulSetInfo {
        name: metadata.name.unwrap_or_default(),
        namespace: metadata.namespace.unwrap_or_default(),
        uid: metadata.uid.unwrap_or_default(),
        replicas: status.replicas,
        ready_replicas: status.ready_replicas.unwrap_or(0),
        current_replicas: status.current_replicas.unwrap_or(0),
        updated_replicas: status.updated_replicas.unwrap_or(0),
        service_name: spec.service_name,
        created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
        labels: btree_to_hashmap(metadata.labels),
        selector,
        selector_query,
    }
}

/// List all stateful sets
#[command]
pub async fn list_statefulsets(
    state: State<'_, AppState>,
    options: ListOptions,
) -> Result<Vec<StatefulSetInfo>, KubeliError> {
    let client = state.k8s.get_client().await?;

    let mut list_params = ListParams::default();
    if let Some(label_selector) = &options.label_selector {
        list_params = list_params.labels(label_selector);
    }
    if let Some(limit) = options.limit {
        list_params = list_params.limit(limit);
    }

    let api: Api<StatefulSet> = if let Some(ns) = &options.namespace {
        Api::namespaced(client, ns)
    } else {
        Api::all(client)
    };

    let list = list_items_paginated(&api, &list_params).await?;

    let infos: Vec<StatefulSetInfo> = list.into_iter().map(statefulset_to_info).collect();

    tracing::info!("Listed {} statefulsets", infos.len());
    Ok(infos)
}

/// Job information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobInfo {
    pub name: String,
    pub namespace: String,
    pub uid: String,
    pub completions: Option<i32>,
    pub parallelism: Option<i32>,
    pub succeeded: i32,
    pub failed: i32,
    pub active: i32,
    pub start_time: Option<String>,
    pub completion_time: Option<String>,
    pub duration_seconds: Option<i64>,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
    pub status: String,
    /// Controller that created this Job, e.g. the CronJob it belongs to.
    pub owner_name: Option<String>,
    pub owner_kind: Option<String>,
    /// Pod selector from spec.selector — resolves the Job's pods. Normally
    /// the controller-generated `batch.kubernetes.io/controller-uid` label.
    pub selector: HashMap<String, String>,
    /// Full pod selector, including matchExpressions, in Kubernetes query syntax.
    pub selector_query: String,
}

/// List all jobs
#[command]
pub async fn list_jobs(
    state: State<'_, AppState>,
    options: ListOptions,
) -> Result<Vec<JobInfo>, KubeliError> {
    let client = state.k8s.get_client().await?;

    let mut list_params = ListParams::default();
    if let Some(label_selector) = &options.label_selector {
        list_params = list_params.labels(label_selector);
    }
    if let Some(limit) = options.limit {
        list_params = list_params.limit(limit);
    }

    let api: Api<Job> = if let Some(ns) = &options.namespace {
        Api::namespaced(client, ns)
    } else {
        Api::all(client)
    };

    let list = list_items_paginated(&api, &list_params).await?;

    let infos: Vec<JobInfo> = list
        .into_iter()
        .map(|job| {
            let metadata = job.metadata;
            let spec = job.spec.unwrap_or_default();
            let status = job.status.unwrap_or_default();

            let start_time = status.start_time.as_ref().map(|t| t.0.to_string());
            let completion_time = status.completion_time.as_ref().map(|t| t.0.to_string());

            let duration_seconds = match (&status.start_time, &status.completion_time) {
                (Some(start), Some(end)) => Some(end.0.as_second() - start.0.as_second()),
                _ => None,
            };

            let job_status = if status.succeeded.unwrap_or(0) > 0 {
                "Complete"
            } else if status.failed.unwrap_or(0) > 0 {
                "Failed"
            } else if status.active.unwrap_or(0) > 0 {
                "Running"
            } else {
                "Pending"
            };

            let selector_query = spec
                .selector
                .as_ref()
                .map(label_selector_to_query)
                .unwrap_or_default();

            let (owner_name, owner_kind) = metadata
                .owner_references
                .as_ref()
                .and_then(|refs| refs.first())
                .map(|r| (Some(r.name.clone()), Some(r.kind.clone())))
                .unwrap_or((None, None));

            JobInfo {
                name: metadata.name.unwrap_or_default(),
                namespace: metadata.namespace.unwrap_or_default(),
                uid: metadata.uid.unwrap_or_default(),
                completions: spec.completions,
                parallelism: spec.parallelism,
                succeeded: status.succeeded.unwrap_or(0),
                failed: status.failed.unwrap_or(0),
                active: status.active.unwrap_or(0),
                start_time,
                completion_time,
                duration_seconds,
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(metadata.labels),
                status: job_status.to_string(),
                owner_name,
                owner_kind,
                selector: spec
                    .selector
                    .and_then(|s| s.match_labels)
                    .map(|l| l.into_iter().collect())
                    .unwrap_or_default(),
                selector_query,
            }
        })
        .collect();

    tracing::info!("Listed {} jobs", infos.len());
    Ok(infos)
}

/// CronJob information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CronJobInfo {
    pub name: String,
    pub namespace: String,
    pub uid: String,
    pub schedule: String,
    pub suspend: bool,
    pub active_jobs: i32,
    pub last_schedule_time: Option<String>,
    pub last_successful_time: Option<String>,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
}

/// List all cron jobs
#[command]
pub async fn list_cronjobs(
    state: State<'_, AppState>,
    options: ListOptions,
) -> Result<Vec<CronJobInfo>, KubeliError> {
    let client = state.k8s.get_client().await?;

    let mut list_params = ListParams::default();
    if let Some(label_selector) = &options.label_selector {
        list_params = list_params.labels(label_selector);
    }
    if let Some(limit) = options.limit {
        list_params = list_params.limit(limit);
    }

    let api: Api<CronJob> = if let Some(ns) = &options.namespace {
        Api::namespaced(client, ns)
    } else {
        Api::all(client)
    };

    let list = list_items_paginated(&api, &list_params).await?;

    let infos: Vec<CronJobInfo> = list
        .into_iter()
        .map(|cj| {
            let metadata = cj.metadata;
            let spec = cj.spec.unwrap_or_default();
            let status = cj.status.unwrap_or_default();

            CronJobInfo {
                name: metadata.name.unwrap_or_default(),
                namespace: metadata.namespace.unwrap_or_default(),
                uid: metadata.uid.unwrap_or_default(),
                schedule: spec.schedule,
                suspend: spec.suspend.unwrap_or(false),
                active_jobs: status.active.map(|a| a.len() as i32).unwrap_or(0),
                last_schedule_time: status.last_schedule_time.map(|t| t.0.to_string()),
                last_successful_time: status.last_successful_time.map(|t| t.0.to_string()),
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(metadata.labels),
            }
        })
        .collect();

    tracing::info!("Listed {} cronjobs", infos.len());
    Ok(infos)
}

// ============================================================================
// Networking Resources
// ============================================================================

/// Ingress backend information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IngressBackend {
    pub service_name: Option<String>,
    pub service_port: Option<String>,
    pub resource_name: Option<String>,
    pub resource_kind: Option<String>,
}

/// Ingress path information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IngressPath {
    pub path: Option<String>,
    pub path_type: String,
    pub backend: IngressBackend,
}

/// Ingress rule information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IngressRule {
    pub host: Option<String>,
    pub paths: Vec<IngressPath>,
}

/// Ingress TLS information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IngressTLS {
    pub hosts: Vec<String>,
    pub secret_name: Option<String>,
}

/// Ingress information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IngressInfo {
    pub name: String,
    pub namespace: String,
    pub uid: String,
    pub ingress_class_name: Option<String>,
    pub rules: Vec<IngressRule>,
    pub tls: Vec<IngressTLS>,
    pub default_backend: Option<IngressBackend>,
    pub load_balancer_ip: Option<String>,
    pub load_balancer_hostname: Option<String>,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
    pub annotations: HashMap<String, String>,
}

/// List all ingresses
#[command]
pub async fn list_ingresses(
    state: State<'_, AppState>,
    options: ListOptions,
) -> Result<Vec<IngressInfo>, KubeliError> {
    let client = state.k8s.get_client().await?;

    let mut list_params = ListParams::default();
    if let Some(label_selector) = &options.label_selector {
        list_params = list_params.labels(label_selector);
    }
    if let Some(limit) = options.limit {
        list_params = list_params.limit(limit);
    }

    let api: Api<Ingress> = if let Some(ns) = &options.namespace {
        Api::namespaced(client, ns)
    } else {
        Api::all(client)
    };

    let list = list_items_paginated(&api, &list_params).await?;

    let infos: Vec<IngressInfo> = list
        .into_iter()
        .map(|ingress| {
            let metadata = ingress.metadata;
            let spec = ingress.spec.unwrap_or_default();
            let status = ingress.status.unwrap_or_default();

            let rules = spec
                .rules
                .unwrap_or_default()
                .into_iter()
                .map(|rule| {
                    let paths = rule
                        .http
                        .map(|http| {
                            http.paths
                                .into_iter()
                                .map(|p| {
                                    let backend = IngressBackend {
                                        service_name: p
                                            .backend
                                            .service
                                            .as_ref()
                                            .map(|s| s.name.clone()),
                                        service_port: p.backend.service.as_ref().and_then(|s| {
                                            s.port.as_ref().map(|port| {
                                                port.name.clone().unwrap_or_else(|| {
                                                    port.number
                                                        .map(|n| n.to_string())
                                                        .unwrap_or_default()
                                                })
                                            })
                                        }),
                                        resource_name: p
                                            .backend
                                            .resource
                                            .as_ref()
                                            .map(|r| r.name.clone()),
                                        resource_kind: p
                                            .backend
                                            .resource
                                            .as_ref()
                                            .map(|r| r.kind.clone()),
                                    };
                                    IngressPath {
                                        path: p.path,
                                        path_type: p.path_type,
                                        backend,
                                    }
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    IngressRule {
                        host: rule.host,
                        paths,
                    }
                })
                .collect();

            let tls = spec
                .tls
                .unwrap_or_default()
                .into_iter()
                .map(|t| IngressTLS {
                    hosts: t.hosts.unwrap_or_default(),
                    secret_name: t.secret_name,
                })
                .collect();

            let default_backend = spec.default_backend.map(|b| IngressBackend {
                service_name: b.service.as_ref().map(|s| s.name.clone()),
                service_port: b.service.as_ref().and_then(|s| {
                    s.port.as_ref().map(|port| {
                        port.name.clone().unwrap_or_else(|| {
                            port.number.map(|n| n.to_string()).unwrap_or_default()
                        })
                    })
                }),
                resource_name: b.resource.as_ref().map(|r| r.name.clone()),
                resource_kind: b.resource.as_ref().map(|r| r.kind.clone()),
            });

            let lb_status = status.load_balancer.unwrap_or_default();
            let lb_ingress = lb_status.ingress.unwrap_or_default();
            let first_lb = lb_ingress.first();

            IngressInfo {
                name: metadata.name.unwrap_or_default(),
                namespace: metadata.namespace.unwrap_or_default(),
                uid: metadata.uid.unwrap_or_default(),
                ingress_class_name: spec.ingress_class_name,
                rules,
                tls,
                default_backend,
                load_balancer_ip: first_lb.and_then(|lb| lb.ip.clone()),
                load_balancer_hostname: first_lb.and_then(|lb| lb.hostname.clone()),
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(metadata.labels),
                annotations: btree_to_hashmap(metadata.annotations),
            }
        })
        .collect();

    tracing::info!("Listed {} ingresses", infos.len());
    Ok(infos)
}

/// EndpointSlice port information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EndpointSlicePort {
    pub name: Option<String>,
    pub port: i32,
    pub protocol: String,
    pub app_protocol: Option<String>,
}

/// Endpoint conditions
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EndpointConditions {
    pub ready: Option<bool>,
    pub serving: Option<bool>,
    pub terminating: Option<bool>,
}

/// Endpoint information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EndpointInfo {
    pub addresses: Vec<String>,
    pub conditions: EndpointConditions,
    pub hostname: Option<String>,
    pub node_name: Option<String>,
    pub zone: Option<String>,
    pub target_ref_kind: Option<String>,
    pub target_ref_name: Option<String>,
}

/// EndpointSlice information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EndpointSliceInfo {
    pub name: String,
    pub namespace: String,
    pub uid: String,
    pub address_type: String,
    pub endpoints: Vec<EndpointInfo>,
    pub ports: Vec<EndpointSlicePort>,
    pub service_name: Option<String>,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
}

/// List all endpoint slices
#[command]
pub async fn list_endpoint_slices(
    state: State<'_, AppState>,
    options: ListOptions,
) -> Result<Vec<EndpointSliceInfo>, KubeliError> {
    let client = state.k8s.get_client().await?;

    let mut list_params = ListParams::default();
    if let Some(label_selector) = &options.label_selector {
        list_params = list_params.labels(label_selector);
    }
    if let Some(limit) = options.limit {
        list_params = list_params.limit(limit);
    }

    let api: Api<EndpointSlice> = if let Some(ns) = &options.namespace {
        Api::namespaced(client, ns)
    } else {
        Api::all(client)
    };

    let list = list_items_paginated(&api, &list_params).await?;

    let infos: Vec<EndpointSliceInfo> = list
        .into_iter()
        .map(|es| {
            let metadata = es.metadata;

            let endpoints = es
                .endpoints
                .into_iter()
                .map(|ep| EndpointInfo {
                    addresses: ep.addresses,
                    conditions: EndpointConditions {
                        ready: ep.conditions.as_ref().and_then(|c| c.ready),
                        serving: ep.conditions.as_ref().and_then(|c| c.serving),
                        terminating: ep.conditions.as_ref().and_then(|c| c.terminating),
                    },
                    hostname: ep.hostname,
                    node_name: ep.node_name,
                    zone: ep.zone,
                    target_ref_kind: ep.target_ref.as_ref().and_then(|r| r.kind.clone()),
                    target_ref_name: ep.target_ref.as_ref().and_then(|r| r.name.clone()),
                })
                .collect();

            let ports = es
                .ports
                .unwrap_or_default()
                .into_iter()
                .map(|p| EndpointSlicePort {
                    name: p.name,
                    port: p.port.unwrap_or(0),
                    protocol: p.protocol.unwrap_or_else(|| "TCP".to_string()),
                    app_protocol: p.app_protocol,
                })
                .collect();

            let labels = btree_to_hashmap(metadata.labels.clone());
            let service_name = labels.get("kubernetes.io/service-name").cloned();

            EndpointSliceInfo {
                name: metadata.name.unwrap_or_default(),
                namespace: metadata.namespace.unwrap_or_default(),
                uid: metadata.uid.unwrap_or_default(),
                address_type: es.address_type,
                endpoints,
                ports,
                service_name,
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(metadata.labels),
            }
        })
        .collect();

    tracing::info!("Listed {} endpoint slices", infos.len());
    Ok(infos)
}

/// NetworkPolicy port information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkPolicyPort {
    pub protocol: Option<String>,
    pub port: Option<String>,
    pub end_port: Option<i32>,
}

/// NetworkPolicy peer information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkPolicyPeer {
    pub pod_selector: Option<HashMap<String, String>>,
    pub namespace_selector: Option<HashMap<String, String>>,
    pub ip_block_cidr: Option<String>,
    pub ip_block_except: Option<Vec<String>>,
}

/// NetworkPolicy ingress rule
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkPolicyIngressRule {
    pub ports: Vec<NetworkPolicyPort>,
    pub from: Vec<NetworkPolicyPeer>,
}

/// NetworkPolicy egress rule
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkPolicyEgressRule {
    pub ports: Vec<NetworkPolicyPort>,
    pub to: Vec<NetworkPolicyPeer>,
}

/// NetworkPolicy information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkPolicyInfo {
    pub name: String,
    pub namespace: String,
    pub uid: String,
    pub pod_selector: HashMap<String, String>,
    pub policy_types: Vec<String>,
    pub ingress_rules: Vec<NetworkPolicyIngressRule>,
    pub egress_rules: Vec<NetworkPolicyEgressRule>,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
}

fn convert_network_policy_port(
    port: &k8s_openapi::api::networking::v1::NetworkPolicyPort,
) -> NetworkPolicyPort {
    NetworkPolicyPort {
        protocol: port.protocol.clone(),
        port: port.port.as_ref().map(|p| match p {
            k8s_openapi::apimachinery::pkg::util::intstr::IntOrString::Int(i) => i.to_string(),
            k8s_openapi::apimachinery::pkg::util::intstr::IntOrString::String(s) => s.clone(),
        }),
        end_port: port.end_port,
    }
}

fn convert_network_policy_peer(
    peer: &k8s_openapi::api::networking::v1::NetworkPolicyPeer,
) -> NetworkPolicyPeer {
    NetworkPolicyPeer {
        pod_selector: peer.pod_selector.as_ref().and_then(|s| {
            s.match_labels
                .as_ref()
                .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
        }),
        namespace_selector: peer.namespace_selector.as_ref().and_then(|s| {
            s.match_labels
                .as_ref()
                .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
        }),
        ip_block_cidr: peer.ip_block.as_ref().map(|b| b.cidr.clone()),
        ip_block_except: peer.ip_block.as_ref().and_then(|b| b.except.clone()),
    }
}

/// List all network policies
#[command]
pub async fn list_network_policies(
    state: State<'_, AppState>,
    options: ListOptions,
) -> Result<Vec<NetworkPolicyInfo>, KubeliError> {
    let client = state.k8s.get_client().await?;

    let mut list_params = ListParams::default();
    if let Some(label_selector) = &options.label_selector {
        list_params = list_params.labels(label_selector);
    }
    if let Some(limit) = options.limit {
        list_params = list_params.limit(limit);
    }

    let api: Api<NetworkPolicy> = if let Some(ns) = &options.namespace {
        Api::namespaced(client, ns)
    } else {
        Api::all(client)
    };

    let list = list_items_paginated(&api, &list_params).await?;

    let infos: Vec<NetworkPolicyInfo> = list
        .into_iter()
        .map(|np| {
            let metadata = np.metadata;
            let spec = np.spec.unwrap_or_default();

            let pod_selector: HashMap<String, String> = spec
                .pod_selector
                .and_then(|s| s.match_labels)
                .unwrap_or_default()
                .into_iter()
                .collect();

            let ingress_rules = spec
                .ingress
                .unwrap_or_default()
                .into_iter()
                .map(|rule| NetworkPolicyIngressRule {
                    ports: rule
                        .ports
                        .unwrap_or_default()
                        .iter()
                        .map(convert_network_policy_port)
                        .collect(),
                    from: rule
                        .from
                        .unwrap_or_default()
                        .iter()
                        .map(convert_network_policy_peer)
                        .collect(),
                })
                .collect();

            let egress_rules = spec
                .egress
                .unwrap_or_default()
                .into_iter()
                .map(|rule| NetworkPolicyEgressRule {
                    ports: rule
                        .ports
                        .unwrap_or_default()
                        .iter()
                        .map(convert_network_policy_port)
                        .collect(),
                    to: rule
                        .to
                        .unwrap_or_default()
                        .iter()
                        .map(convert_network_policy_peer)
                        .collect(),
                })
                .collect();

            NetworkPolicyInfo {
                name: metadata.name.unwrap_or_default(),
                namespace: metadata.namespace.unwrap_or_default(),
                uid: metadata.uid.unwrap_or_default(),
                pod_selector,
                policy_types: spec.policy_types.unwrap_or_default(),
                ingress_rules,
                egress_rules,
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(metadata.labels),
            }
        })
        .collect();

    tracing::info!("Listed {} network policies", infos.len());
    Ok(infos)
}

/// IngressClass information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IngressClassInfo {
    pub name: String,
    pub uid: String,
    pub controller: Option<String>,
    pub is_default: bool,
    pub parameters_kind: Option<String>,
    pub parameters_name: Option<String>,
    pub parameters_namespace: Option<String>,
    pub parameters_scope: Option<String>,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
    pub annotations: HashMap<String, String>,
}

/// List all ingress classes
#[command]
pub async fn list_ingress_classes(
    state: State<'_, AppState>,
    options: ListOptions,
) -> Result<Vec<IngressClassInfo>, KubeliError> {
    let client = state.k8s.get_client().await?;

    let mut list_params = ListParams::default();
    if let Some(label_selector) = &options.label_selector {
        list_params = list_params.labels(label_selector);
    }
    if let Some(limit) = options.limit {
        list_params = list_params.limit(limit);
    }

    let api: Api<IngressClass> = Api::all(client);

    let list = list_items_paginated(&api, &list_params).await?;

    let infos: Vec<IngressClassInfo> = list
        .into_iter()
        .map(|ic| {
            let metadata = ic.metadata;
            let spec = ic.spec.unwrap_or_default();
            let annotations = btree_to_hashmap(metadata.annotations.clone());

            let is_default = annotations
                .get("ingressclass.kubernetes.io/is-default-class")
                .map(|v| v == "true")
                .unwrap_or(false);

            IngressClassInfo {
                name: metadata.name.unwrap_or_default(),
                uid: metadata.uid.unwrap_or_default(),
                controller: spec.controller,
                is_default,
                parameters_kind: spec.parameters.as_ref().map(|p| p.kind.clone()),
                parameters_name: spec.parameters.as_ref().map(|p| p.name.clone()),
                parameters_namespace: spec.parameters.as_ref().and_then(|p| p.namespace.clone()),
                parameters_scope: spec.parameters.as_ref().and_then(|p| p.scope.clone()),
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(metadata.labels),
                annotations,
            }
        })
        .collect();

    tracing::info!("Listed {} ingress classes", infos.len());
    Ok(infos)
}

// ============================================================================
// Configuration Resources
// ============================================================================

/// HPA metric target information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HPAMetricTarget {
    pub metric_type: String,
    pub metric_name: Option<String>,
    pub average_utilization: Option<i32>,
    pub average_value: Option<String>,
    pub value: Option<String>,
}

/// HPA metric status information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HPAMetricStatus {
    pub metric_type: String,
    pub metric_name: Option<String>,
    pub current_average_utilization: Option<i32>,
    pub current_average_value: Option<String>,
    pub current_value: Option<String>,
}

/// HPA (Horizontal Pod Autoscaler) v2 information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HPAInfo {
    pub name: String,
    pub namespace: String,
    pub uid: String,
    pub scale_target_ref_kind: String,
    pub scale_target_ref_name: String,
    pub min_replicas: Option<i32>,
    pub max_replicas: i32,
    pub current_replicas: i32,
    pub desired_replicas: i32,
    pub metrics: Vec<HPAMetricTarget>,
    pub current_metrics: Vec<HPAMetricStatus>,
    pub conditions: Vec<String>,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
}

fn hpa_metric_target(metric: MetricSpec) -> HPAMetricTarget {
    let metric_type = metric.type_.clone();
    match metric_type.as_str() {
        "Resource" => {
            let resource = metric.resource.unwrap_or_default();
            HPAMetricTarget {
                metric_type,
                metric_name: Some(resource.name),
                average_utilization: resource.target.average_utilization,
                average_value: resource.target.average_value.map(|q| q.0),
                value: resource.target.value.map(|q| q.0),
            }
        }
        "ContainerResource" => {
            let resource = metric.container_resource.unwrap_or_default();
            HPAMetricTarget {
                metric_type,
                metric_name: Some(format!("{}/{}", resource.container, resource.name)),
                average_utilization: resource.target.average_utilization,
                average_value: resource.target.average_value.map(|q| q.0),
                value: resource.target.value.map(|q| q.0),
            }
        }
        _ => HPAMetricTarget {
            metric_type,
            metric_name: None,
            average_utilization: None,
            average_value: None,
            value: None,
        },
    }
}

fn hpa_metric_status(metric: MetricStatus) -> HPAMetricStatus {
    let metric_type = metric.type_.clone();
    match metric_type.as_str() {
        "Resource" => {
            let resource = metric.resource.unwrap_or_default();
            HPAMetricStatus {
                metric_type,
                metric_name: Some(resource.name),
                current_average_utilization: resource.current.average_utilization,
                current_average_value: resource.current.average_value.map(|q| q.0),
                current_value: resource.current.value.map(|q| q.0),
            }
        }
        "ContainerResource" => {
            let resource = metric.container_resource.unwrap_or_default();
            HPAMetricStatus {
                metric_type,
                metric_name: Some(format!("{}/{}", resource.container, resource.name)),
                current_average_utilization: resource.current.average_utilization,
                current_average_value: resource.current.average_value.map(|q| q.0),
                current_value: resource.current.value.map(|q| q.0),
            }
        }
        _ => HPAMetricStatus {
            metric_type,
            metric_name: None,
            current_average_utilization: None,
            current_average_value: None,
            current_value: None,
        },
    }
}

/// List all HPAs
#[command]
pub async fn list_hpas(
    state: State<'_, AppState>,
    options: ListOptions,
) -> Result<Vec<HPAInfo>, KubeliError> {
    let client = state.k8s.get_client().await?;

    let mut list_params = ListParams::default();
    if let Some(label_selector) = &options.label_selector {
        list_params = list_params.labels(label_selector);
    }
    if let Some(limit) = options.limit {
        list_params = list_params.limit(limit);
    }

    let api: Api<HorizontalPodAutoscaler> = if let Some(ns) = &options.namespace {
        Api::namespaced(client, ns)
    } else {
        Api::all(client)
    };

    let list = list_items_paginated(&api, &list_params).await?;

    let infos: Vec<HPAInfo> = list
        .into_iter()
        .map(|hpa| {
            let metadata = hpa.metadata;
            let spec = hpa.spec.unwrap_or_default();
            let status = hpa.status.unwrap_or_default();
            let scale_target = spec.scale_target_ref;

            let metrics: Vec<HPAMetricTarget> = spec
                .metrics
                .unwrap_or_default()
                .into_iter()
                .map(hpa_metric_target)
                .collect();

            let current_metrics: Vec<HPAMetricStatus> = status
                .current_metrics
                .unwrap_or_default()
                .into_iter()
                .map(hpa_metric_status)
                .collect();

            let conditions: Vec<String> = status
                .conditions
                .unwrap_or_default()
                .into_iter()
                .filter(|c| c.status == "True")
                .map(|c| c.type_)
                .collect();

            HPAInfo {
                name: metadata.name.unwrap_or_default(),
                namespace: metadata.namespace.unwrap_or_default(),
                uid: metadata.uid.unwrap_or_default(),
                scale_target_ref_kind: scale_target.kind,
                scale_target_ref_name: scale_target.name,
                min_replicas: spec.min_replicas,
                max_replicas: spec.max_replicas,
                current_replicas: status.current_replicas.unwrap_or(0),
                desired_replicas: status.desired_replicas,
                metrics,
                current_metrics,
                conditions,
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(metadata.labels),
            }
        })
        .collect();

    tracing::info!("Listed {} HPAs", infos.len());
    Ok(infos)
}

/// LimitRange item information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LimitRangeItem {
    pub limit_type: String,
    pub default_limits: HashMap<String, String>,
    pub default_requests: HashMap<String, String>,
    pub max: HashMap<String, String>,
    pub min: HashMap<String, String>,
    pub max_limit_request_ratio: HashMap<String, String>,
}

/// LimitRange information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LimitRangeInfo {
    pub name: String,
    pub namespace: String,
    pub uid: String,
    pub limits: Vec<LimitRangeItem>,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
}

fn quantity_map_to_string_map(
    map: Option<
        std::collections::BTreeMap<String, k8s_openapi::apimachinery::pkg::api::resource::Quantity>,
    >,
) -> HashMap<String, String> {
    map.map(|m| m.into_iter().map(|(k, v)| (k, v.0)).collect())
        .unwrap_or_default()
}

/// List all LimitRanges
#[command]
pub async fn list_limit_ranges(
    state: State<'_, AppState>,
    options: ListOptions,
) -> Result<Vec<LimitRangeInfo>, KubeliError> {
    let client = state.k8s.get_client().await?;

    let mut list_params = ListParams::default();
    if let Some(label_selector) = &options.label_selector {
        list_params = list_params.labels(label_selector);
    }
    if let Some(limit) = options.limit {
        list_params = list_params.limit(limit);
    }

    let api: Api<LimitRange> = if let Some(ns) = &options.namespace {
        Api::namespaced(client, ns)
    } else {
        Api::all(client)
    };

    let list = list_items_paginated(&api, &list_params).await?;

    let infos: Vec<LimitRangeInfo> = list
        .into_iter()
        .map(|lr| {
            let metadata = lr.metadata;
            let spec = lr.spec.unwrap_or_default();

            let limits: Vec<LimitRangeItem> = spec
                .limits
                .into_iter()
                .map(|item| LimitRangeItem {
                    limit_type: item.type_,
                    default_limits: quantity_map_to_string_map(item.default),
                    default_requests: quantity_map_to_string_map(item.default_request),
                    max: quantity_map_to_string_map(item.max),
                    min: quantity_map_to_string_map(item.min),
                    max_limit_request_ratio: quantity_map_to_string_map(
                        item.max_limit_request_ratio,
                    ),
                })
                .collect();

            LimitRangeInfo {
                name: metadata.name.unwrap_or_default(),
                namespace: metadata.namespace.unwrap_or_default(),
                uid: metadata.uid.unwrap_or_default(),
                limits,
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(metadata.labels),
            }
        })
        .collect();

    tracing::info!("Listed {} LimitRanges", infos.len());
    Ok(infos)
}

/// ResourceQuota information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceQuotaInfo {
    pub name: String,
    pub namespace: String,
    pub uid: String,
    pub hard: HashMap<String, String>,
    pub used: HashMap<String, String>,
    pub scopes: Vec<String>,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
}

/// List all ResourceQuotas
#[command]
pub async fn list_resource_quotas(
    state: State<'_, AppState>,
    options: ListOptions,
) -> Result<Vec<ResourceQuotaInfo>, KubeliError> {
    let client = state.k8s.get_client().await?;

    let mut list_params = ListParams::default();
    if let Some(label_selector) = &options.label_selector {
        list_params = list_params.labels(label_selector);
    }
    if let Some(limit) = options.limit {
        list_params = list_params.limit(limit);
    }

    let api: Api<ResourceQuota> = if let Some(ns) = &options.namespace {
        Api::namespaced(client, ns)
    } else {
        Api::all(client)
    };

    let list = list_items_paginated(&api, &list_params).await?;

    let infos: Vec<ResourceQuotaInfo> = list
        .into_iter()
        .map(|rq| {
            let metadata = rq.metadata;
            let spec = rq.spec.unwrap_or_default();
            let status = rq.status.unwrap_or_default();

            ResourceQuotaInfo {
                name: metadata.name.unwrap_or_default(),
                namespace: metadata.namespace.unwrap_or_default(),
                uid: metadata.uid.unwrap_or_default(),
                hard: quantity_map_to_string_map(spec.hard),
                used: quantity_map_to_string_map(status.used),
                scopes: spec.scopes.unwrap_or_default(),
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(metadata.labels),
            }
        })
        .collect();

    tracing::info!("Listed {} ResourceQuotas", infos.len());
    Ok(infos)
}

/// PodDisruptionBudget information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PDBInfo {
    pub name: String,
    pub namespace: String,
    pub uid: String,
    pub min_available: Option<String>,
    pub max_unavailable: Option<String>,
    pub current_healthy: i32,
    pub desired_healthy: i32,
    pub disruptions_allowed: i32,
    pub expected_pods: i32,
    pub selector: HashMap<String, String>,
    pub conditions: Vec<String>,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
}

/// List all PodDisruptionBudgets
#[command]
pub async fn list_pdbs(
    state: State<'_, AppState>,
    options: ListOptions,
) -> Result<Vec<PDBInfo>, KubeliError> {
    let client = state.k8s.get_client().await?;

    let mut list_params = ListParams::default();
    if let Some(label_selector) = &options.label_selector {
        list_params = list_params.labels(label_selector);
    }
    if let Some(limit) = options.limit {
        list_params = list_params.limit(limit);
    }

    let api: Api<PodDisruptionBudget> = if let Some(ns) = &options.namespace {
        Api::namespaced(client, ns)
    } else {
        Api::all(client)
    };

    let list = list_items_paginated(&api, &list_params).await?;

    let infos: Vec<PDBInfo> = list
        .into_iter()
        .map(|pdb| {
            let metadata = pdb.metadata;
            let spec = pdb.spec.unwrap_or_default();
            let status = pdb.status.unwrap_or_default();

            let min_available = spec.min_available.map(|v| match v {
                k8s_openapi::apimachinery::pkg::util::intstr::IntOrString::Int(i) => i.to_string(),
                k8s_openapi::apimachinery::pkg::util::intstr::IntOrString::String(s) => s,
            });

            let max_unavailable = spec.max_unavailable.map(|v| match v {
                k8s_openapi::apimachinery::pkg::util::intstr::IntOrString::Int(i) => i.to_string(),
                k8s_openapi::apimachinery::pkg::util::intstr::IntOrString::String(s) => s,
            });

            let selector = spec
                .selector
                .and_then(|s| s.match_labels)
                .map(|m| m.into_iter().collect())
                .unwrap_or_default();

            let conditions: Vec<String> = status
                .conditions
                .unwrap_or_default()
                .into_iter()
                .filter(|c| c.status == "True")
                .map(|c| c.type_)
                .collect();

            PDBInfo {
                name: metadata.name.unwrap_or_default(),
                namespace: metadata.namespace.unwrap_or_default(),
                uid: metadata.uid.unwrap_or_default(),
                min_available,
                max_unavailable,
                current_healthy: status.current_healthy,
                desired_healthy: status.desired_healthy,
                disruptions_allowed: status.disruptions_allowed,
                expected_pods: status.expected_pods,
                selector,
                conditions,
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(metadata.labels),
            }
        })
        .collect();

    tracing::info!("Listed {} PDBs", infos.len());
    Ok(infos)
}

// =============================================================================
// Storage Resources
// =============================================================================

/// Persistent Volume information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PVInfo {
    pub name: String,
    pub uid: String,
    pub capacity: Option<String>,
    pub access_modes: Vec<String>,
    pub reclaim_policy: Option<String>,
    pub status: String,
    pub claim_name: Option<String>,
    pub claim_namespace: Option<String>,
    pub storage_class_name: Option<String>,
    pub volume_mode: Option<String>,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
}

/// List Persistent Volumes
#[command]
pub async fn list_persistent_volumes(
    state: State<'_, AppState>,
) -> Result<Vec<PVInfo>, KubeliError> {
    tracing::info!("Listing persistent volumes");
    let client = state.k8s.get_client().await?;

    let api: Api<PersistentVolume> = Api::all(client.clone());
    let list = list_items_paginated(&api, &ListParams::default()).await?;

    let infos: Vec<PVInfo> = list
        .into_iter()
        .map(|pv| {
            let metadata = pv.metadata;
            let spec = pv.spec.unwrap_or_default();
            let status = pv.status.unwrap_or_default();

            let capacity = spec
                .capacity
                .as_ref()
                .and_then(|c| c.get("storage"))
                .map(|q| q.0.clone());

            let claim_ref = spec.claim_ref;
            let claim_name = claim_ref.as_ref().and_then(|r| r.name.clone());
            let claim_namespace = claim_ref.as_ref().and_then(|r| r.namespace.clone());

            PVInfo {
                name: metadata.name.unwrap_or_default(),
                uid: metadata.uid.unwrap_or_default(),
                capacity,
                access_modes: spec.access_modes.unwrap_or_default(),
                reclaim_policy: spec.persistent_volume_reclaim_policy,
                status: status.phase.unwrap_or_else(|| "Unknown".to_string()),
                claim_name,
                claim_namespace,
                storage_class_name: spec.storage_class_name,
                volume_mode: spec.volume_mode,
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(metadata.labels),
            }
        })
        .collect();

    tracing::info!("Listed {} persistent volumes", infos.len());
    Ok(infos)
}

/// Persistent Volume Claim information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PVCInfo {
    pub name: String,
    pub namespace: String,
    pub uid: String,
    pub status: String,
    pub volume_name: Option<String>,
    pub storage_class_name: Option<String>,
    pub access_modes: Vec<String>,
    pub capacity: Option<String>,
    pub requested_storage: Option<String>,
    pub volume_mode: Option<String>,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
}

/// List Persistent Volume Claims
#[command]
pub async fn list_persistent_volume_claims(
    state: State<'_, AppState>,
    namespace: Option<String>,
) -> Result<Vec<PVCInfo>, KubeliError> {
    tracing::info!(
        "Listing persistent volume claims in namespace: {:?}",
        namespace
    );
    let client = state.k8s.get_client().await?;

    let api: Api<PersistentVolumeClaim> = match &namespace {
        Some(ns) if !ns.is_empty() => Api::namespaced(client.clone(), ns),
        _ => Api::all(client.clone()),
    };

    let list = list_items_paginated(&api, &ListParams::default()).await?;

    let infos: Vec<PVCInfo> = list
        .into_iter()
        .map(|pvc| {
            let metadata = pvc.metadata;
            let spec = pvc.spec.unwrap_or_default();
            let status = pvc.status.unwrap_or_default();

            let capacity = status
                .capacity
                .as_ref()
                .and_then(|c| c.get("storage"))
                .map(|q| q.0.clone());

            let requested_storage = spec
                .resources
                .as_ref()
                .and_then(|r| r.requests.as_ref())
                .and_then(|req| req.get("storage"))
                .map(|q| q.0.clone());

            PVCInfo {
                name: metadata.name.unwrap_or_default(),
                namespace: metadata.namespace.unwrap_or_default(),
                uid: metadata.uid.unwrap_or_default(),
                status: status.phase.unwrap_or_else(|| "Unknown".to_string()),
                volume_name: spec.volume_name,
                storage_class_name: spec.storage_class_name,
                access_modes: spec.access_modes.unwrap_or_default(),
                capacity,
                requested_storage,
                volume_mode: spec.volume_mode,
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(metadata.labels),
            }
        })
        .collect();

    tracing::info!("Listed {} persistent volume claims", infos.len());
    Ok(infos)
}

/// Storage Class information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageClassInfo {
    pub name: String,
    pub uid: String,
    pub provisioner: String,
    pub reclaim_policy: Option<String>,
    pub volume_binding_mode: Option<String>,
    pub allow_volume_expansion: bool,
    pub parameters: HashMap<String, String>,
    pub is_default: bool,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
}

/// List Storage Classes
#[command]
pub async fn list_storage_classes(
    state: State<'_, AppState>,
) -> Result<Vec<StorageClassInfo>, KubeliError> {
    tracing::info!("Listing storage classes");
    let client = state.k8s.get_client().await?;

    let api: Api<StorageClass> = Api::all(client.clone());
    let list = list_items_paginated(&api, &ListParams::default()).await?;

    let infos: Vec<StorageClassInfo> = list
        .into_iter()
        .map(|sc| {
            let metadata = sc.metadata;

            let is_default = metadata
                .annotations
                .as_ref()
                .map(|a| {
                    a.get("storageclass.kubernetes.io/is-default-class")
                        .or_else(|| a.get("storageclass.beta.kubernetes.io/is-default-class"))
                        .map(|v| v == "true")
                        .unwrap_or(false)
                })
                .unwrap_or(false);

            StorageClassInfo {
                name: metadata.name.unwrap_or_default(),
                uid: metadata.uid.unwrap_or_default(),
                provisioner: sc.provisioner,
                reclaim_policy: sc.reclaim_policy,
                volume_binding_mode: sc.volume_binding_mode,
                allow_volume_expansion: sc.allow_volume_expansion.unwrap_or(false),
                parameters: sc
                    .parameters
                    .map(|p| p.into_iter().collect())
                    .unwrap_or_default(),
                is_default,
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(metadata.labels),
            }
        })
        .collect();

    tracing::info!("Listed {} storage classes", infos.len());
    Ok(infos)
}

/// CSI Driver information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CSIDriverInfo {
    pub name: String,
    pub uid: String,
    pub attach_required: bool,
    pub pod_info_on_mount: bool,
    pub storage_capacity: bool,
    pub volume_lifecycle_modes: Vec<String>,
    pub fs_group_policy: Option<String>,
    pub token_requests: Vec<String>,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
}

/// List CSI Drivers
#[command]
pub async fn list_csi_drivers(
    state: State<'_, AppState>,
) -> Result<Vec<CSIDriverInfo>, KubeliError> {
    tracing::info!("Listing CSI drivers");
    let client = state.k8s.get_client().await?;

    let api: Api<CSIDriver> = Api::all(client.clone());
    let list = list_items_paginated(&api, &ListParams::default()).await?;

    let infos: Vec<CSIDriverInfo> = list
        .into_iter()
        .map(|driver| {
            let metadata = driver.metadata;
            let spec = driver.spec;

            let token_requests: Vec<String> = spec
                .token_requests
                .unwrap_or_default()
                .into_iter()
                .map(|tr| tr.audience)
                .collect();

            CSIDriverInfo {
                name: metadata.name.unwrap_or_default(),
                uid: metadata.uid.unwrap_or_default(),
                attach_required: spec.attach_required.unwrap_or(true),
                pod_info_on_mount: spec.pod_info_on_mount.unwrap_or(false),
                storage_capacity: spec.storage_capacity.unwrap_or(false),
                volume_lifecycle_modes: spec.volume_lifecycle_modes.unwrap_or_default(),
                fs_group_policy: spec.fs_group_policy,
                token_requests,
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(metadata.labels),
            }
        })
        .collect();

    tracing::info!("Listed {} CSI drivers", infos.len());
    Ok(infos)
}

/// CSI Node Driver information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CSINodeDriver {
    pub name: String,
    pub node_id: String,
    pub allocatable_count: Option<i32>,
    pub topology_keys: Vec<String>,
}

/// CSI Node information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CSINodeInfo {
    pub name: String,
    pub uid: String,
    pub drivers: Vec<CSINodeDriver>,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
}

/// List CSI Nodes
#[command]
pub async fn list_csi_nodes(state: State<'_, AppState>) -> Result<Vec<CSINodeInfo>, KubeliError> {
    tracing::info!("Listing CSI nodes");
    let client = state.k8s.get_client().await?;

    let api: Api<CSINode> = Api::all(client.clone());
    let list = list_items_paginated(&api, &ListParams::default()).await?;

    let infos: Vec<CSINodeInfo> = list
        .into_iter()
        .map(|node| {
            let metadata = node.metadata;
            let spec = node.spec;

            let drivers: Vec<CSINodeDriver> = spec
                .drivers
                .into_iter()
                .map(|d| CSINodeDriver {
                    name: d.name,
                    node_id: d.node_id,
                    allocatable_count: d.allocatable.and_then(|a| a.count),
                    topology_keys: d.topology_keys.unwrap_or_default(),
                })
                .collect();

            CSINodeInfo {
                name: metadata.name.unwrap_or_default(),
                uid: metadata.uid.unwrap_or_default(),
                drivers,
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(metadata.labels),
            }
        })
        .collect();

    tracing::info!("Listed {} CSI nodes", infos.len());
    Ok(infos)
}

/// Volume Attachment information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VolumeAttachmentInfo {
    pub name: String,
    pub uid: String,
    pub attacher: String,
    pub pv_name: Option<String>,
    pub node_name: String,
    pub attached: bool,
    pub attachment_metadata: HashMap<String, String>,
    pub detach_error: Option<String>,
    pub attach_error: Option<String>,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
}

/// List Volume Attachments
#[command]
pub async fn list_volume_attachments(
    state: State<'_, AppState>,
) -> Result<Vec<VolumeAttachmentInfo>, KubeliError> {
    tracing::info!("Listing volume attachments");
    let client = state.k8s.get_client().await?;

    let api: Api<VolumeAttachment> = Api::all(client.clone());
    let list = list_items_paginated(&api, &ListParams::default()).await?;

    let infos: Vec<VolumeAttachmentInfo> = list
        .into_iter()
        .map(|va| {
            let metadata = va.metadata;
            let spec = va.spec;
            let status = va.status;

            let pv_name = spec.source.persistent_volume_name;

            let (attached, attachment_metadata, detach_error, attach_error) = match status {
                Some(s) => {
                    let detach_err = s.detach_error.map(|e| e.message.unwrap_or_default());
                    let attach_err = s.attach_error.map(|e| e.message.unwrap_or_default());
                    (
                        s.attached,
                        s.attachment_metadata
                            .map(|m| m.into_iter().collect())
                            .unwrap_or_default(),
                        detach_err,
                        attach_err,
                    )
                }
                None => (false, HashMap::new(), None, None),
            };

            VolumeAttachmentInfo {
                name: metadata.name.unwrap_or_default(),
                uid: metadata.uid.unwrap_or_default(),
                attacher: spec.attacher,
                pv_name,
                node_name: spec.node_name,
                attached,
                attachment_metadata,
                detach_error,
                attach_error,
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(metadata.labels),
            }
        })
        .collect();

    tracing::info!("Listed {} volume attachments", infos.len());
    Ok(infos)
}

// =============================================================================
// Access Control Resources
// =============================================================================

/// Service Account information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceAccountInfo {
    pub name: String,
    pub namespace: String,
    pub uid: String,
    pub secrets: Vec<String>,
    pub image_pull_secrets: Vec<String>,
    pub automount_service_account_token: Option<bool>,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
}

/// List Service Accounts
#[command]
pub async fn list_service_accounts(
    state: State<'_, AppState>,
    namespace: Option<String>,
) -> Result<Vec<ServiceAccountInfo>, KubeliError> {
    tracing::info!("Listing service accounts in namespace: {:?}", namespace);
    let client = state.k8s.get_client().await?;

    let api: Api<ServiceAccount> = match &namespace {
        Some(ns) if !ns.is_empty() => Api::namespaced(client.clone(), ns),
        _ => Api::all(client.clone()),
    };

    let list = list_items_paginated(&api, &ListParams::default()).await?;

    let infos: Vec<ServiceAccountInfo> = list
        .into_iter()
        .map(|sa| {
            let metadata = sa.metadata;

            let secrets: Vec<String> = sa
                .secrets
                .unwrap_or_default()
                .into_iter()
                .filter_map(|s| s.name)
                .collect();

            let image_pull_secrets: Vec<String> = sa
                .image_pull_secrets
                .unwrap_or_default()
                .into_iter()
                .map(|s| s.name)
                .collect();

            ServiceAccountInfo {
                name: metadata.name.unwrap_or_default(),
                namespace: metadata.namespace.unwrap_or_default(),
                uid: metadata.uid.unwrap_or_default(),
                secrets,
                image_pull_secrets,
                automount_service_account_token: sa.automount_service_account_token,
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(metadata.labels),
            }
        })
        .collect();

    tracing::info!("Listed {} service accounts", infos.len());
    Ok(infos)
}

/// Policy Rule for Roles/ClusterRoles
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyRule {
    pub verbs: Vec<String>,
    pub api_groups: Vec<String>,
    pub resources: Vec<String>,
    pub resource_names: Vec<String>,
    pub non_resource_urls: Vec<String>,
}

/// Role information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoleInfo {
    pub name: String,
    pub namespace: String,
    pub uid: String,
    pub rules: Vec<PolicyRule>,
    pub rules_count: usize,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
}

/// List Roles
#[command]
pub async fn list_roles(
    state: State<'_, AppState>,
    namespace: Option<String>,
) -> Result<Vec<RoleInfo>, KubeliError> {
    tracing::info!("Listing roles in namespace: {:?}", namespace);
    let client = state.k8s.get_client().await?;

    let api: Api<Role> = match &namespace {
        Some(ns) if !ns.is_empty() => Api::namespaced(client.clone(), ns),
        _ => Api::all(client.clone()),
    };

    let list = list_items_paginated(&api, &ListParams::default()).await?;

    let infos: Vec<RoleInfo> = list
        .into_iter()
        .map(|role| {
            let metadata = role.metadata;

            let rules: Vec<PolicyRule> = role
                .rules
                .unwrap_or_default()
                .into_iter()
                .map(|r| PolicyRule {
                    verbs: r.verbs,
                    api_groups: r.api_groups.unwrap_or_default(),
                    resources: r.resources.unwrap_or_default(),
                    resource_names: r.resource_names.unwrap_or_default(),
                    non_resource_urls: r.non_resource_urls.unwrap_or_default(),
                })
                .collect();

            let rules_count = rules.len();

            RoleInfo {
                name: metadata.name.unwrap_or_default(),
                namespace: metadata.namespace.unwrap_or_default(),
                uid: metadata.uid.unwrap_or_default(),
                rules,
                rules_count,
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(metadata.labels),
            }
        })
        .collect();

    tracing::info!("Listed {} roles", infos.len());
    Ok(infos)
}

/// RoleBinding Subject
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoleBindingSubject {
    pub kind: String,
    pub name: String,
    pub namespace: Option<String>,
    pub api_group: Option<String>,
}

/// Role Binding information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoleBindingInfo {
    pub name: String,
    pub namespace: String,
    pub uid: String,
    pub role_kind: String,
    pub role_name: String,
    pub subjects: Vec<RoleBindingSubject>,
    pub subjects_count: usize,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
}

/// List Role Bindings
#[command]
pub async fn list_role_bindings(
    state: State<'_, AppState>,
    namespace: Option<String>,
) -> Result<Vec<RoleBindingInfo>, KubeliError> {
    tracing::info!("Listing role bindings in namespace: {:?}", namespace);
    let client = state.k8s.get_client().await?;

    let api: Api<RoleBinding> = match &namespace {
        Some(ns) if !ns.is_empty() => Api::namespaced(client.clone(), ns),
        _ => Api::all(client.clone()),
    };

    let list = list_items_paginated(&api, &ListParams::default()).await?;

    let infos: Vec<RoleBindingInfo> = list
        .into_iter()
        .map(|rb| {
            let metadata = rb.metadata;
            let role_ref = rb.role_ref;

            let subjects: Vec<RoleBindingSubject> = rb
                .subjects
                .unwrap_or_default()
                .into_iter()
                .map(|s| RoleBindingSubject {
                    kind: s.kind,
                    name: s.name,
                    namespace: s.namespace,
                    api_group: s.api_group,
                })
                .collect();

            let subjects_count = subjects.len();

            RoleBindingInfo {
                name: metadata.name.unwrap_or_default(),
                namespace: metadata.namespace.unwrap_or_default(),
                uid: metadata.uid.unwrap_or_default(),
                role_kind: role_ref.kind,
                role_name: role_ref.name,
                subjects,
                subjects_count,
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(metadata.labels),
            }
        })
        .collect();

    tracing::info!("Listed {} role bindings", infos.len());
    Ok(infos)
}

/// Cluster Role information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClusterRoleInfo {
    pub name: String,
    pub uid: String,
    pub rules: Vec<PolicyRule>,
    pub rules_count: usize,
    pub aggregation_rule: Option<Vec<String>>,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
}

/// List Cluster Roles
#[command]
pub async fn list_cluster_roles(
    state: State<'_, AppState>,
) -> Result<Vec<ClusterRoleInfo>, KubeliError> {
    tracing::info!("Listing cluster roles");
    let client = state.k8s.get_client().await?;

    let api: Api<ClusterRole> = Api::all(client.clone());
    let list = list_items_paginated(&api, &ListParams::default()).await?;

    let infos: Vec<ClusterRoleInfo> = list
        .into_iter()
        .map(|cr| {
            let metadata = cr.metadata;

            let rules: Vec<PolicyRule> = cr
                .rules
                .unwrap_or_default()
                .into_iter()
                .map(|r| PolicyRule {
                    verbs: r.verbs,
                    api_groups: r.api_groups.unwrap_or_default(),
                    resources: r.resources.unwrap_or_default(),
                    resource_names: r.resource_names.unwrap_or_default(),
                    non_resource_urls: r.non_resource_urls.unwrap_or_default(),
                })
                .collect();

            let rules_count = rules.len();

            let aggregation_rule = cr.aggregation_rule.and_then(|ar| {
                ar.cluster_role_selectors.map(|selectors| {
                    selectors
                        .into_iter()
                        .filter_map(|s| {
                            s.match_labels.map(|ml| {
                                ml.into_iter()
                                    .map(|(k, v)| format!("{}={}", k, v))
                                    .collect::<Vec<_>>()
                                    .join(",")
                            })
                        })
                        .collect()
                })
            });

            ClusterRoleInfo {
                name: metadata.name.unwrap_or_default(),
                uid: metadata.uid.unwrap_or_default(),
                rules,
                rules_count,
                aggregation_rule,
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(metadata.labels),
            }
        })
        .collect();

    tracing::info!("Listed {} cluster roles", infos.len());
    Ok(infos)
}

/// Cluster Role Binding information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClusterRoleBindingInfo {
    pub name: String,
    pub uid: String,
    pub role_name: String,
    pub subjects: Vec<RoleBindingSubject>,
    pub subjects_count: usize,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
}

/// List Cluster Role Bindings
#[command]
pub async fn list_cluster_role_bindings(
    state: State<'_, AppState>,
) -> Result<Vec<ClusterRoleBindingInfo>, KubeliError> {
    tracing::info!("Listing cluster role bindings");
    let client = state.k8s.get_client().await?;

    let api: Api<ClusterRoleBinding> = Api::all(client.clone());
    let list = list_items_paginated(&api, &ListParams::default()).await?;

    let infos: Vec<ClusterRoleBindingInfo> = list
        .into_iter()
        .map(|crb| {
            let metadata = crb.metadata;
            let role_ref = crb.role_ref;

            let subjects: Vec<RoleBindingSubject> = crb
                .subjects
                .unwrap_or_default()
                .into_iter()
                .map(|s| RoleBindingSubject {
                    kind: s.kind,
                    name: s.name,
                    namespace: s.namespace,
                    api_group: s.api_group,
                })
                .collect();

            let subjects_count = subjects.len();

            ClusterRoleBindingInfo {
                name: metadata.name.unwrap_or_default(),
                uid: metadata.uid.unwrap_or_default(),
                role_name: role_ref.name,
                subjects,
                subjects_count,
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(metadata.labels),
            }
        })
        .collect();

    tracing::info!("Listed {} cluster role bindings", infos.len());
    Ok(infos)
}

// =============================================================================
// Administration Resources
// =============================================================================

// CRD structs
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CRDVersionInfo {
    pub name: String,
    pub served: bool,
    pub storage: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CRDInfo {
    pub name: String,
    pub uid: String,
    pub group: String,
    pub scope: String,
    pub kind: String,
    pub singular: String,
    pub plural: String,
    pub short_names: Vec<String>,
    pub versions: Vec<CRDVersionInfo>,
    pub stored_versions: Vec<String>,
    pub conditions_ready: bool,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
}

#[command]
pub async fn list_crds(state: State<'_, AppState>) -> Result<Vec<CRDInfo>, KubeliError> {
    tracing::info!("Listing CRDs");
    let client = state.k8s.get_client().await?;

    let api: Api<CustomResourceDefinition> = Api::all(client.clone());
    let list = list_items_paginated(&api, &ListParams::default()).await?;

    let infos: Vec<CRDInfo> = list
        .into_iter()
        .map(|crd| {
            let metadata = crd.metadata;
            let spec = crd.spec;
            let status = crd.status;
            let names = spec.names;

            let versions: Vec<CRDVersionInfo> = spec
                .versions
                .into_iter()
                .map(|v| CRDVersionInfo {
                    name: v.name,
                    served: v.served,
                    storage: v.storage,
                })
                .collect();

            let stored_versions = status
                .as_ref()
                .and_then(|s| s.stored_versions.clone())
                .unwrap_or_default();

            let conditions_ready = status
                .and_then(|s| s.conditions)
                .map(|conds| {
                    conds
                        .iter()
                        .any(|c| c.type_ == "Established" && c.status == "True")
                })
                .unwrap_or(false);

            CRDInfo {
                name: metadata.name.unwrap_or_default(),
                uid: metadata.uid.unwrap_or_default(),
                group: spec.group,
                scope: spec.scope,
                kind: names.kind,
                singular: names.singular.unwrap_or_default(),
                plural: names.plural,
                short_names: names.short_names.unwrap_or_default(),
                versions,
                stored_versions,
                conditions_ready,
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(metadata.labels),
            }
        })
        .collect();

    tracing::info!("Listed {} CRDs", infos.len());
    Ok(infos)
}

// Priority Class structs
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PriorityClassInfo {
    pub name: String,
    pub uid: String,
    pub value: i32,
    pub global_default: bool,
    pub preemption_policy: String,
    pub description: Option<String>,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
}

#[command]
pub async fn list_priority_classes(
    state: State<'_, AppState>,
) -> Result<Vec<PriorityClassInfo>, KubeliError> {
    tracing::info!("Listing priority classes");
    let client = state.k8s.get_client().await?;

    let api: Api<PriorityClass> = Api::all(client.clone());
    let list = list_items_paginated(&api, &ListParams::default()).await?;

    let infos: Vec<PriorityClassInfo> = list
        .into_iter()
        .map(|pc| {
            let metadata = pc.metadata;

            PriorityClassInfo {
                name: metadata.name.unwrap_or_default(),
                uid: metadata.uid.unwrap_or_default(),
                value: pc.value,
                global_default: pc.global_default.unwrap_or(false),
                preemption_policy: pc
                    .preemption_policy
                    .unwrap_or_else(|| "PreemptLowerPriority".to_string()),
                description: pc.description,
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(metadata.labels),
            }
        })
        .collect();

    tracing::info!("Listed {} priority classes", infos.len());
    Ok(infos)
}

// Runtime Class structs
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeClassInfo {
    pub name: String,
    pub uid: String,
    pub handler: String,
    pub scheduling_node_selector: Option<HashMap<String, String>>,
    pub scheduling_tolerations_count: usize,
    pub overhead_pod_fixed: Option<HashMap<String, String>>,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
}

#[command]
pub async fn list_runtime_classes(
    state: State<'_, AppState>,
) -> Result<Vec<RuntimeClassInfo>, KubeliError> {
    tracing::info!("Listing runtime classes");
    let client = state.k8s.get_client().await?;

    let api: Api<RuntimeClass> = Api::all(client.clone());
    let list = list_items_paginated(&api, &ListParams::default()).await?;

    let infos: Vec<RuntimeClassInfo> = list
        .into_iter()
        .map(|rc| {
            let metadata = rc.metadata;

            let scheduling_node_selector = rc
                .scheduling
                .as_ref()
                .and_then(|s| s.node_selector.clone())
                .map(|ns| ns.into_iter().collect());

            let scheduling_tolerations_count = rc
                .scheduling
                .as_ref()
                .and_then(|s| s.tolerations.as_ref())
                .map(|t| t.len())
                .unwrap_or(0);

            let overhead_pod_fixed = rc
                .overhead
                .and_then(|o| o.pod_fixed)
                .map(|pf| pf.into_iter().map(|(k, v)| (k, v.0)).collect());

            RuntimeClassInfo {
                name: metadata.name.unwrap_or_default(),
                uid: metadata.uid.unwrap_or_default(),
                handler: rc.handler,
                scheduling_node_selector,
                scheduling_tolerations_count,
                overhead_pod_fixed,
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(metadata.labels),
            }
        })
        .collect();

    tracing::info!("Listed {} runtime classes", infos.len());
    Ok(infos)
}

// Webhook structs
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebhookRuleInfo {
    pub api_groups: Vec<String>,
    pub api_versions: Vec<String>,
    pub operations: Vec<String>,
    pub resources: Vec<String>,
    pub scope: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MutatingWebhookDetail {
    pub name: String,
    pub client_config_service: Option<String>,
    pub client_config_url: Option<String>,
    pub failure_policy: String,
    pub match_policy: Option<String>,
    pub side_effects: String,
    pub timeout_seconds: Option<i32>,
    pub rules: Vec<WebhookRuleInfo>,
    pub admission_review_versions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MutatingWebhookInfo {
    pub name: String,
    pub uid: String,
    pub webhooks: Vec<MutatingWebhookDetail>,
    pub webhooks_count: usize,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
}

#[command]
pub async fn list_mutating_webhooks(
    state: State<'_, AppState>,
) -> Result<Vec<MutatingWebhookInfo>, KubeliError> {
    tracing::info!("Listing mutating webhook configurations");
    let client = state.k8s.get_client().await?;

    let api: Api<MutatingWebhookConfiguration> = Api::all(client.clone());
    let list = list_items_paginated(&api, &ListParams::default()).await?;

    let infos: Vec<MutatingWebhookInfo> = list
        .into_iter()
        .map(|mwc| {
            let metadata = mwc.metadata;

            let webhooks: Vec<MutatingWebhookDetail> = mwc
                .webhooks
                .unwrap_or_default()
                .into_iter()
                .map(|w| {
                    let client_config_service = w
                        .client_config
                        .service
                        .map(|s| format!("{}/{}", s.namespace, s.name));

                    let rules: Vec<WebhookRuleInfo> = w
                        .rules
                        .unwrap_or_default()
                        .into_iter()
                        .map(|r| WebhookRuleInfo {
                            api_groups: r.api_groups.unwrap_or_default(),
                            api_versions: r.api_versions.unwrap_or_default(),
                            operations: r.operations.unwrap_or_default(),
                            resources: r.resources.unwrap_or_default(),
                            scope: r.scope,
                        })
                        .collect();

                    MutatingWebhookDetail {
                        name: w.name,
                        client_config_service,
                        client_config_url: w.client_config.url,
                        failure_policy: w.failure_policy.unwrap_or_else(|| "Fail".to_string()),
                        match_policy: w.match_policy,
                        side_effects: w.side_effects,
                        timeout_seconds: w.timeout_seconds,
                        rules,
                        admission_review_versions: w.admission_review_versions,
                    }
                })
                .collect();

            let webhooks_count = webhooks.len();

            MutatingWebhookInfo {
                name: metadata.name.unwrap_or_default(),
                uid: metadata.uid.unwrap_or_default(),
                webhooks,
                webhooks_count,
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(metadata.labels),
            }
        })
        .collect();

    tracing::info!("Listed {} mutating webhook configurations", infos.len());
    Ok(infos)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidatingWebhookDetail {
    pub name: String,
    pub client_config_service: Option<String>,
    pub client_config_url: Option<String>,
    pub failure_policy: String,
    pub match_policy: Option<String>,
    pub side_effects: String,
    pub timeout_seconds: Option<i32>,
    pub rules: Vec<WebhookRuleInfo>,
    pub admission_review_versions: Vec<String>,
}

/// One CEL validation of a ValidatingAdmissionPolicy
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PolicyValidationInfo {
    pub expression: String,
    pub message: Option<String>,
    pub message_expression: Option<String>,
    /// "Audit", "Deny" or "Warn"; the API defaults it to Deny
    pub reason: Option<String>,
}

/// A named CEL variable a policy's validations can refer to
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PolicyVariableInfo {
    pub name: String,
    pub expression: String,
}

/// A resource rule out of a policy's matchConstraints
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PolicyRuleInfo {
    pub api_groups: Vec<String>,
    pub api_versions: Vec<String>,
    pub operations: Vec<String>,
    pub resources: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ValidatingAdmissionPolicyInfo {
    pub name: String,
    pub uid: String,
    /// "Fail" or "Ignore"; the API defaults it to Fail
    pub failure_policy: String,
    /// apiVersion/kind of the params resource, when the policy takes one
    pub param_kind: Option<String>,
    pub match_rules: Vec<PolicyRuleInfo>,
    /// One line per rule, e.g. "CREATE, UPDATE apps/v1 deployments"
    pub match_summary: Vec<String>,
    pub validations: Vec<PolicyValidationInfo>,
    pub validations_count: usize,
    pub variables: Vec<PolicyVariableInfo>,
    /// CEL preconditions that gate whether the policy runs at all
    pub match_conditions: Vec<PolicyVariableInfo>,
    /// Bindings pointing at this policy, filled in by list_validating_admission_policies
    pub bindings_count: usize,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ValidatingAdmissionPolicyBindingInfo {
    pub name: String,
    pub uid: String,
    pub policy_name: Option<String>,
    /// "Deny", "Warn" and/or "Audit"; empty means the API default applies
    pub validation_actions: Vec<String>,
    /// The params object the policy is evaluated against, "namespace/name" or a selector
    pub param_ref: Option<String>,
    /// Human-readable namespaceSelector, None when the binding matches every namespace
    pub namespace_selector: Option<String>,
    pub object_selector: Option<String>,
    pub match_rules: Vec<PolicyRuleInfo>,
    pub match_summary: Vec<String>,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
}

/// Renders a LabelSelector the way kubectl does: "a=b,c in (d,e)".
/// None means "no selector", which matches everything.
fn format_label_selector(selector: &LabelSelector) -> Option<String> {
    let query = label_selector_to_query(selector);
    if query.is_empty() {
        None
    } else {
        Some(query)
    }
}

/// Flattens matchConstraints into rules plus one readable line per rule.
fn policy_match_rules(
    match_resources: Option<&k8s_openapi::api::admissionregistration::v1::MatchResources>,
) -> (Vec<PolicyRuleInfo>, Vec<String>) {
    let rules: Vec<PolicyRuleInfo> = match_resources
        .and_then(|m| m.resource_rules.as_ref())
        .map(|rules| {
            rules
                .iter()
                .map(|r| PolicyRuleInfo {
                    api_groups: r.api_groups.clone().unwrap_or_default(),
                    api_versions: r.api_versions.clone().unwrap_or_default(),
                    operations: r.operations.clone().unwrap_or_default(),
                    resources: r.resources.clone().unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default();

    let summary = rules
        .iter()
        .map(|r| {
            // The core group is the empty string in the API; "core" reads better
            let groups: Vec<&str> = r
                .api_groups
                .iter()
                .map(|g| if g.is_empty() { "core" } else { g.as_str() })
                .collect();
            let group_version = match (groups.is_empty(), r.api_versions.is_empty()) {
                (true, true) => String::new(),
                (false, true) => groups.join(","),
                (true, false) => r.api_versions.join(","),
                (false, false) => format!("{}/{}", groups.join(","), r.api_versions.join(",")),
            };
            let operations = if r.operations.is_empty() {
                "*".to_string()
            } else {
                r.operations.join(", ")
            };
            [operations, group_version, r.resources.join(",")]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();

    (rules, summary)
}

#[command]
pub async fn list_validating_admission_policies(
    state: State<'_, AppState>,
) -> Result<Vec<ValidatingAdmissionPolicyInfo>, KubeliError> {
    use k8s_openapi::api::admissionregistration::v1::{
        ValidatingAdmissionPolicy, ValidatingAdmissionPolicyBinding,
    };

    tracing::info!("Listing validating admission policies");
    let client = state.k8s.get_client().await?;

    let api: Api<ValidatingAdmissionPolicy> = Api::all(client.clone());
    let list = list_items_paginated(&api, &ListParams::default()).await?;

    // One binding list for all policies: the count per policy is what makes an
    // unbound policy (which does nothing) visible at a glance. A binding list
    // the user may not read leaves the counts at zero rather than failing.
    let bindings_api: Api<ValidatingAdmissionPolicyBinding> = Api::all(client);
    let mut bindings_per_policy: HashMap<String, usize> = HashMap::new();
    match list_items_paginated(&bindings_api, &ListParams::default()).await {
        Ok(bindings) => {
            for binding in bindings {
                if let Some(policy) = binding.spec.and_then(|s| s.policy_name) {
                    *bindings_per_policy.entry(policy).or_insert(0) += 1;
                }
            }
        }
        Err(e) => tracing::warn!("Binding counts unavailable, listing bindings failed: {e}"),
    }

    let infos: Vec<ValidatingAdmissionPolicyInfo> = list
        .into_iter()
        .map(|policy| {
            let metadata = policy.metadata;
            let spec = policy.spec.unwrap_or_default();

            let validations: Vec<PolicyValidationInfo> = spec
                .validations
                .unwrap_or_default()
                .into_iter()
                .map(|v| PolicyValidationInfo {
                    expression: v.expression,
                    message: v.message,
                    message_expression: v.message_expression,
                    reason: v.reason,
                })
                .collect();

            let variables: Vec<PolicyVariableInfo> = spec
                .variables
                .unwrap_or_default()
                .into_iter()
                .map(|v| PolicyVariableInfo {
                    name: v.name,
                    expression: v.expression,
                })
                .collect();

            let match_conditions: Vec<PolicyVariableInfo> = spec
                .match_conditions
                .unwrap_or_default()
                .into_iter()
                .map(|c| PolicyVariableInfo {
                    name: c.name,
                    expression: c.expression,
                })
                .collect();

            let (match_rules, match_summary) = policy_match_rules(spec.match_constraints.as_ref());
            let name = metadata.name.unwrap_or_default();
            let bindings_count = bindings_per_policy.get(&name).copied().unwrap_or(0);

            ValidatingAdmissionPolicyInfo {
                name,
                uid: metadata.uid.unwrap_or_default(),
                failure_policy: spec.failure_policy.unwrap_or_else(|| "Fail".to_string()),
                param_kind: spec.param_kind.map(|p| match (p.api_version, p.kind) {
                    (Some(v), Some(k)) => format!("{v}/{k}"),
                    (None, Some(k)) => k,
                    (Some(v), None) => v,
                    (None, None) => String::new(),
                }),
                match_rules,
                match_summary,
                validations_count: validations.len(),
                validations,
                variables,
                match_conditions,
                bindings_count,
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(metadata.labels),
            }
        })
        .collect();

    tracing::info!("Listed {} validating admission policies", infos.len());
    Ok(infos)
}

#[command]
pub async fn list_validating_admission_policy_bindings(
    state: State<'_, AppState>,
) -> Result<Vec<ValidatingAdmissionPolicyBindingInfo>, KubeliError> {
    use k8s_openapi::api::admissionregistration::v1::ValidatingAdmissionPolicyBinding;

    tracing::info!("Listing validating admission policy bindings");
    let client = state.k8s.get_client().await?;

    let api: Api<ValidatingAdmissionPolicyBinding> = Api::all(client);
    let list = list_items_paginated(&api, &ListParams::default()).await?;

    let infos: Vec<ValidatingAdmissionPolicyBindingInfo> = list
        .into_iter()
        .map(|binding| {
            let metadata = binding.metadata;
            let spec = binding.spec.unwrap_or_default();

            let (match_rules, match_summary) = policy_match_rules(spec.match_resources.as_ref());

            let param_ref = spec.param_ref.and_then(|p| {
                // Either a concrete object or a selector, never both
                match (p.name, p.namespace, p.selector) {
                    (Some(name), Some(ns), _) => Some(format!("{ns}/{name}")),
                    (Some(name), None, _) => Some(name),
                    (None, ns, Some(selector)) => {
                        format_label_selector(&selector).map(|q| match ns {
                            Some(ns) => format!("{ns}/[{q}]"),
                            None => format!("[{q}]"),
                        })
                    }
                    (None, _, None) => None,
                }
            });

            ValidatingAdmissionPolicyBindingInfo {
                name: metadata.name.unwrap_or_default(),
                uid: metadata.uid.unwrap_or_default(),
                policy_name: spec.policy_name,
                validation_actions: spec.validation_actions.unwrap_or_default(),
                param_ref,
                namespace_selector: spec
                    .match_resources
                    .as_ref()
                    .and_then(|m| m.namespace_selector.as_ref())
                    .and_then(format_label_selector),
                object_selector: spec
                    .match_resources
                    .as_ref()
                    .and_then(|m| m.object_selector.as_ref())
                    .and_then(format_label_selector),
                match_rules,
                match_summary,
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(metadata.labels),
            }
        })
        .collect();

    tracing::info!(
        "Listed {} validating admission policy bindings",
        infos.len()
    );
    Ok(infos)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidatingWebhookInfo {
    pub name: String,
    pub uid: String,
    pub webhooks: Vec<ValidatingWebhookDetail>,
    pub webhooks_count: usize,
    pub created_at: Option<String>,
    pub labels: HashMap<String, String>,
}

#[command]
pub async fn list_validating_webhooks(
    state: State<'_, AppState>,
) -> Result<Vec<ValidatingWebhookInfo>, KubeliError> {
    tracing::info!("Listing validating webhook configurations");
    let client = state.k8s.get_client().await?;

    let api: Api<ValidatingWebhookConfiguration> = Api::all(client.clone());
    let list = list_items_paginated(&api, &ListParams::default()).await?;

    let infos: Vec<ValidatingWebhookInfo> = list
        .into_iter()
        .map(|vwc| {
            let metadata = vwc.metadata;

            let webhooks: Vec<ValidatingWebhookDetail> = vwc
                .webhooks
                .unwrap_or_default()
                .into_iter()
                .map(|w| {
                    let client_config_service = w
                        .client_config
                        .service
                        .map(|s| format!("{}/{}", s.namespace, s.name));

                    let rules: Vec<WebhookRuleInfo> = w
                        .rules
                        .unwrap_or_default()
                        .into_iter()
                        .map(|r| WebhookRuleInfo {
                            api_groups: r.api_groups.unwrap_or_default(),
                            api_versions: r.api_versions.unwrap_or_default(),
                            operations: r.operations.unwrap_or_default(),
                            resources: r.resources.unwrap_or_default(),
                            scope: r.scope,
                        })
                        .collect();

                    ValidatingWebhookDetail {
                        name: w.name,
                        client_config_service,
                        client_config_url: w.client_config.url,
                        failure_policy: w.failure_policy.unwrap_or_else(|| "Fail".to_string()),
                        match_policy: w.match_policy,
                        side_effects: w.side_effects,
                        timeout_seconds: w.timeout_seconds,
                        rules,
                        admission_review_versions: w.admission_review_versions,
                    }
                })
                .collect();

            let webhooks_count = webhooks.len();

            ValidatingWebhookInfo {
                name: metadata.name.unwrap_or_default(),
                uid: metadata.uid.unwrap_or_default(),
                webhooks,
                webhooks_count,
                created_at: metadata.creation_timestamp.map(|t| t.0.to_string()),
                labels: btree_to_hashmap(metadata.labels),
            }
        })
        .collect();

    tracing::info!("Listed {} validating webhook configurations", infos.len());
    Ok(infos)
}

#[cfg(test)]
mod tests {
    use super::*;
    use k8s_openapi::apimachinery::pkg::apis::meta::v1::LabelSelectorRequirement;

    #[test]
    fn label_selector_query_preserves_labels_and_expressions() {
        let selector = LabelSelector {
            match_labels: Some(
                [("app".to_string(), "demo".to_string())]
                    .into_iter()
                    .collect(),
            ),
            match_expressions: Some(vec![
                LabelSelectorRequirement {
                    key: "tier".to_string(),
                    operator: "In".to_string(),
                    values: Some(vec!["api".to_string(), "worker".to_string()]),
                },
                LabelSelectorRequirement {
                    key: "track".to_string(),
                    operator: "NotIn".to_string(),
                    values: Some(vec!["legacy".to_string()]),
                },
                LabelSelectorRequirement {
                    key: "managed".to_string(),
                    operator: "Exists".to_string(),
                    values: None,
                },
                LabelSelectorRequirement {
                    key: "debug".to_string(),
                    operator: "DoesNotExist".to_string(),
                    values: None,
                },
            ]),
        };

        assert_eq!(
            label_selector_to_query(&selector),
            "app=demo,tier in (api,worker),track notin (legacy),managed,!debug"
        );
    }

    #[test]
    fn image_patch_targets_the_named_container_only() {
        let patch = container_image_patch("web", "nginx:1.26", false);
        let containers = patch["spec"]["template"]["spec"]["containers"]
            .as_array()
            .expect("containers must be a list");

        // The name is the strategic-merge key; without it Kubernetes would
        // replace the whole container list instead of merging into one entry.
        assert_eq!(containers.len(), 1);
        assert_eq!(containers[0]["name"], "web");
        assert_eq!(containers[0]["image"], "nginx:1.26");
    }

    #[test]
    fn image_patch_carries_nothing_but_name_and_image() {
        let patch = container_image_patch("web", "nginx:1.26", false);
        let container = &patch["spec"]["template"]["spec"]["containers"][0];

        // Any extra key here would overwrite that field on the live container
        let keys: Vec<&String> = container.as_object().unwrap().keys().collect();
        assert_eq!(keys.len(), 2, "unexpected keys in patch: {:?}", keys);
    }

    #[test]
    fn image_patch_touches_only_the_pod_template() {
        let patch = container_image_patch("web", "nginx:1.26", false);
        let spec = patch["spec"].as_object().unwrap();

        // replicas, selector, strategy and the rest must stay untouched
        assert_eq!(spec.keys().collect::<Vec<_>>(), vec!["template"]);
        let template = patch["spec"]["template"].as_object().unwrap();
        assert_eq!(template.keys().collect::<Vec<_>>(), vec!["spec"]);
    }

    #[test]
    fn image_patch_targets_init_containers_when_requested() {
        let patch = container_image_patch("migrate", "busybox:1.37", true);
        let pod_spec = patch["spec"]["template"]["spec"].as_object().unwrap();

        assert!(!pod_spec.contains_key("containers"));
        assert_eq!(
            pod_spec["initContainers"],
            serde_json::json!([{
                "name": "migrate",
                "image": "busybox:1.37",
            }])
        );
    }

    #[test]
    fn image_patch_target_serializes_to_lowercase() {
        // The frontend sends these as plain strings
        assert_eq!(
            serde_json::to_value(ImagePatchTarget::Deployment).unwrap(),
            serde_json::json!("deployment")
        );
        assert_eq!(
            serde_json::to_value(ImagePatchTarget::StatefulSet).unwrap(),
            serde_json::json!("statefulset")
        );
        assert_eq!(
            serde_json::to_value(ImagePatchTarget::DaemonSet).unwrap(),
            serde_json::json!("daemonset")
        );
    }

    #[test]
    fn hpa_container_resource_metrics_keep_utilization_and_container_identity() {
        use k8s_openapi::api::autoscaling::v2::{
            ContainerResourceMetricSource, ContainerResourceMetricStatus, MetricTarget,
            MetricValueStatus,
        };

        let target = hpa_metric_target(MetricSpec {
            type_: "ContainerResource".to_string(),
            container_resource: Some(ContainerResourceMetricSource {
                container: "api".to_string(),
                name: "cpu".to_string(),
                target: MetricTarget {
                    average_utilization: Some(75),
                    type_: "Utilization".to_string(),
                    ..Default::default()
                },
            }),
            ..Default::default()
        });
        let current = hpa_metric_status(MetricStatus {
            type_: "ContainerResource".to_string(),
            container_resource: Some(ContainerResourceMetricStatus {
                container: "api".to_string(),
                name: "cpu".to_string(),
                current: MetricValueStatus {
                    average_utilization: Some(60),
                    ..Default::default()
                },
            }),
            ..Default::default()
        });

        assert_eq!(target.metric_name.as_deref(), Some("api/cpu"));
        assert_eq!(target.average_utilization, Some(75));
        assert_eq!(current.metric_name.as_deref(), Some("api/cpu"));
        assert_eq!(current.current_average_utilization, Some(60));
    }

    #[test]
    fn hpa_container_resource_metric_identity_distinguishes_containers() {
        use k8s_openapi::api::autoscaling::v2::{ContainerResourceMetricSource, MetricTarget};

        let metric = |container: &str| {
            hpa_metric_target(MetricSpec {
                type_: "ContainerResource".to_string(),
                container_resource: Some(ContainerResourceMetricSource {
                    container: container.to_string(),
                    name: "cpu".to_string(),
                    target: MetricTarget::default(),
                }),
                ..Default::default()
            })
        };

        assert_ne!(metric("api").metric_name, metric("sidecar").metric_name);
    }

    #[test]
    fn manual_job_keeps_template_metadata_and_respects_name_limit() {
        use k8s_openapi::api::batch::v1::{CronJobSpec, JobTemplateSpec};

        let long_name = "a".repeat(80);
        let cronjob = CronJob {
            metadata: kube::core::ObjectMeta {
                uid: Some("cronjob-uid-1".to_string()),
                ..Default::default()
            },
            spec: Some(CronJobSpec {
                schedule: "* * * * *".to_string(),
                job_template: JobTemplateSpec {
                    metadata: Some(kube::core::ObjectMeta {
                        labels: Some([("app".to_string(), "demo".to_string())].into()),
                        annotations: Some([("team".to_string(), "platform".to_string())].into()),
                        ..Default::default()
                    }),
                    spec: None,
                },
                ..Default::default()
            }),
            ..Default::default()
        };

        let job = manual_job_from_cronjob(&long_name, "kubeli-demo", cronjob).unwrap();
        let name = job.metadata.name.unwrap();
        assert!(name.len() <= 63, "job name must stay a DNS label: {name}");
        let annotations = job.metadata.annotations.unwrap();
        assert_eq!(annotations["cronjob.kubernetes.io/instantiate"], "manual");
        // Template annotations survive alongside the manual marker
        assert_eq!(annotations["team"], "platform");
        assert_eq!(job.metadata.labels.unwrap()["app"], "demo");
        assert_eq!(job.metadata.namespace.as_deref(), Some("kubeli-demo"));
        let owners = job.metadata.owner_references.unwrap();
        assert_eq!(owners[0].kind, "CronJob");
        assert_eq!(owners[0].uid, "cronjob-uid-1");
        assert_eq!(owners[0].name, long_name);
    }

    #[test]
    fn manual_job_fails_without_spec() {
        assert!(manual_job_from_cronjob("x", "ns", CronJob::default()).is_err());
    }

    fn test_pod_context() -> PodContext {
        let mut labels = HashMap::new();
        labels.insert("app".to_string(), "demo-api".to_string());
        let mut annotations = HashMap::new();
        annotations.insert("note".to_string(), "test".to_string());

        PodContext {
            name: "demo-api-abc123".to_string(),
            namespace: "kubeli-demo".to_string(),
            uid: "uid-12345".to_string(),
            node_name: Some("minikube".to_string()),
            pod_ip: Some("10.244.0.5".to_string()),
            host_ip: Some("192.168.49.2".to_string()),
            service_account: Some("default".to_string()),
            labels,
            annotations,
        }
    }

    /// (apiGroups, apiVersions, operations, resources) of one match rule
    type RuleSpec<'a> = (Vec<&'a str>, Vec<&'a str>, Vec<&'a str>, Vec<&'a str>);

    fn match_resources(
        rules: Vec<RuleSpec<'_>>,
    ) -> k8s_openapi::api::admissionregistration::v1::MatchResources {
        use k8s_openapi::api::admissionregistration::v1::{
            MatchResources, NamedRuleWithOperations,
        };
        MatchResources {
            resource_rules: Some(
                rules
                    .into_iter()
                    .map(
                        |(groups, versions, ops, resources)| NamedRuleWithOperations {
                            api_groups: Some(groups.iter().map(|s| s.to_string()).collect()),
                            api_versions: Some(versions.iter().map(|s| s.to_string()).collect()),
                            operations: Some(ops.iter().map(|s| s.to_string()).collect()),
                            resources: Some(resources.iter().map(|s| s.to_string()).collect()),
                            ..Default::default()
                        },
                    )
                    .collect(),
            ),
            ..Default::default()
        }
    }

    fn alloc_pod(
        node: Option<&str>,
        phase: &str,
        containers: Vec<(&str, &str)>,
        init: Vec<(&str, &str)>,
    ) -> Pod {
        use k8s_openapi::api::core::v1::{Container, PodSpec, PodStatus, ResourceRequirements};
        use k8s_openapi::apimachinery::pkg::api::resource::Quantity;
        use std::collections::BTreeMap;

        let build = |list: Vec<(&str, &str)>, prefix: &str| -> Vec<Container> {
            list.into_iter()
                .enumerate()
                .map(|(i, (cpu, mem))| {
                    let mut requests = BTreeMap::new();
                    requests.insert("cpu".to_string(), Quantity(cpu.to_string()));
                    requests.insert("memory".to_string(), Quantity(mem.to_string()));
                    Container {
                        name: format!("{prefix}-{i}"),
                        resources: Some(ResourceRequirements {
                            requests: Some(requests),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }
                })
                .collect()
        };

        Pod {
            spec: Some(PodSpec {
                node_name: node.map(|n| n.to_string()),
                containers: build(containers, "app"),
                init_containers: if init.is_empty() {
                    None
                } else {
                    Some(build(init, "init"))
                },
                ..Default::default()
            }),
            status: Some(PodStatus {
                phase: Some(phase.to_string()),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn probe_container(
        ports: Vec<k8s_openapi::api::core::v1::ContainerPort>,
    ) -> k8s_openapi::api::core::v1::Container {
        use k8s_openapi::api::core::v1::{
            Container, ExecAction, HTTPGetAction, Probe, TCPSocketAction,
        };
        use k8s_openapi::apimachinery::pkg::util::intstr::IntOrString;
        Container {
            name: "app".into(),
            ports: Some(ports),
            liveness_probe: Some(Probe {
                http_get: Some(HTTPGetAction {
                    path: Some("/healthz".into()),
                    port: IntOrString::String("http".into()),
                    scheme: Some("HTTPS".into()),
                    ..Default::default()
                }),
                initial_delay_seconds: Some(15),
                failure_threshold: Some(5),
                ..Default::default()
            }),
            readiness_probe: Some(Probe {
                tcp_socket: Some(TCPSocketAction {
                    port: IntOrString::Int(5432),
                    ..Default::default()
                }),
                period_seconds: Some(5),
                ..Default::default()
            }),
            startup_probe: Some(Probe {
                exec: Some(ExecAction {
                    command: Some(vec!["cat".into(), "/tmp/ready".into()]),
                }),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[test]
    fn test_policy_match_rules_renders_one_line_per_rule() {
        let resources = match_resources(vec![
            (
                vec!["apps"],
                vec!["v1"],
                vec!["CREATE", "UPDATE"],
                vec!["deployments"],
            ),
            (vec![""], vec!["v1"], vec!["CREATE"], vec!["pods"]),
        ]);

        let (rules, summary) = policy_match_rules(Some(&resources));

        assert_eq!(rules.len(), 2);
        assert_eq!(rules[0].resources, vec!["deployments"]);
        assert_eq!(
            summary,
            vec![
                "CREATE, UPDATE apps/v1 deployments".to_string(),
                // The core group is "" in the API and must not render as "/v1"
                "CREATE core/v1 pods".to_string(),
            ]
        );
    }

    #[test]
    fn test_policy_match_rules_without_constraints_is_empty() {
        let (rules, summary) = policy_match_rules(None);
        assert!(rules.is_empty());
        assert!(summary.is_empty());
    }

    #[test]
    fn test_policy_match_rules_missing_operations_render_as_star() {
        use k8s_openapi::api::admissionregistration::v1::{
            MatchResources, NamedRuleWithOperations,
        };
        let resources = MatchResources {
            resource_rules: Some(vec![NamedRuleWithOperations {
                api_groups: Some(vec!["apps".into()]),
                api_versions: Some(vec!["v1".into()]),
                resources: Some(vec!["deployments".into()]),
                ..Default::default()
            }]),
            ..Default::default()
        };

        let (_, summary) = policy_match_rules(Some(&resources));
        assert_eq!(summary, vec!["* apps/v1 deployments".to_string()]);
    }

    #[test]
    fn test_format_label_selector_none_for_an_empty_selector() {
        use k8s_openapi::apimachinery::pkg::apis::meta::v1::LabelSelector;
        use std::collections::BTreeMap;

        // An empty selector matches everything, which is not the same as "a=b"
        assert_eq!(format_label_selector(&LabelSelector::default()), None);

        let mut labels = BTreeMap::new();
        labels.insert("env".to_string(), "prod".to_string());
        let selector = LabelSelector {
            match_labels: Some(labels),
            ..Default::default()
        };
        assert_eq!(
            format_label_selector(&selector),
            Some("env=prod".to_string())
        );
    }

    #[test]
    fn test_allocations_by_node_sums_running_pods() {
        let pods = vec![
            alloc_pod(
                Some("node-a"),
                "Running",
                vec![("100m", "128Mi"), ("250m", "256Mi")],
                vec![],
            ),
            alloc_pod(Some("node-a"), "Pending", vec![("1", "1Gi")], vec![]),
            alloc_pod(Some("node-b"), "Running", vec![("500m", "512Mi")], vec![]),
        ];

        let by_node = allocations_by_node(&pods);

        let a = by_node.get("node-a").unwrap();
        assert_eq!(a.pods, 2);
        assert_eq!(a.cpu_requests_milli, 100 + 250 + 1000);
        assert_eq!(
            a.memory_requests_bytes,
            (128 + 256) * 1024 * 1024 + 1024 * 1024 * 1024
        );

        let b = by_node.get("node-b").unwrap();
        assert_eq!(b.pods, 1);
        assert_eq!(b.cpu_requests_milli, 500);
    }

    #[test]
    fn test_allocations_by_node_excludes_terminated_and_unscheduled() {
        let pods = vec![
            alloc_pod(Some("node-a"), "Running", vec![("100m", "128Mi")], vec![]),
            // Succeeded and Failed (an eviction lands in Failed) hold nothing
            alloc_pod(Some("node-a"), "Succeeded", vec![("500m", "512Mi")], vec![]),
            alloc_pod(Some("node-a"), "Failed", vec![("500m", "512Mi")], vec![]),
            // Not scheduled yet
            alloc_pod(None, "Pending", vec![("500m", "512Mi")], vec![]),
        ];

        let by_node = allocations_by_node(&pods);

        let a = by_node.get("node-a").unwrap();
        assert_eq!(a.pods, 1);
        assert_eq!(a.cpu_requests_milli, 100);
        assert_eq!(by_node.len(), 1);
    }

    #[test]
    fn test_allocations_by_node_init_containers_take_the_maximum() {
        // The scheduler charges the larger of "biggest init container" and
        // "all app containers together", never the sum of both.
        let big_init = vec![alloc_pod(
            Some("node-a"),
            "Running",
            vec![("100m", "128Mi")],
            vec![("2", "1Gi"), ("500m", "256Mi")],
        )];
        let a = allocations_by_node(&big_init);
        let a = a.get("node-a").unwrap();
        assert_eq!(a.cpu_requests_milli, 2000);
        assert_eq!(a.memory_requests_bytes, 1024 * 1024 * 1024);

        let small_init = vec![alloc_pod(
            Some("node-a"),
            "Running",
            vec![("1", "512Mi"), ("1", "512Mi")],
            vec![("100m", "64Mi")],
        )];
        let b = allocations_by_node(&small_init);
        let b = b.get("node-a").unwrap();
        assert_eq!(b.cpu_requests_milli, 2000);
        assert_eq!(b.memory_requests_bytes, 1024 * 1024 * 1024);
    }

    #[test]
    fn test_allocations_by_node_pod_without_requests_counts_as_zero() {
        let pods = vec![alloc_pod(Some("node-a"), "Running", vec![], vec![])];
        let by_node = allocations_by_node(&pods);
        let a = by_node.get("node-a").unwrap();
        assert_eq!(a.pods, 1);
        assert_eq!(a.cpu_requests_milli, 0);
        assert_eq!(a.memory_requests_bytes, 0);
    }

    #[test]
    fn test_extract_probes_resolves_named_port_and_defaults() {
        use k8s_openapi::api::core::v1::ContainerPort;
        let container = probe_container(vec![ContainerPort {
            name: Some("http".into()),
            container_port: 8080,
            ..Default::default()
        }]);

        let probes = extract_probes(
            &container,
            &[ContainerPortInfo {
                name: Some("http".into()),
                container_port: 8080,
                protocol: "TCP".into(),
            }],
        );

        assert_eq!(
            probes.iter().map(|p| p.kind.as_str()).collect::<Vec<_>>(),
            vec!["startup", "readiness", "liveness"]
        );

        let liveness = &probes[2];
        assert_eq!(liveness.handler, "https");
        assert_eq!(liveness.target.as_deref(), Some("/healthz"));
        assert_eq!(liveness.port, Some(8080));
        assert_eq!(liveness.port_name.as_deref(), Some("http"));
        assert_eq!(liveness.initial_delay_seconds, 15);
        assert_eq!(liveness.failure_threshold, 5);
        // Defaults for the fields the probe did not set
        assert_eq!(liveness.period_seconds, 10);
        assert_eq!(liveness.timeout_seconds, 1);
        assert_eq!(liveness.success_threshold, 1);

        let readiness = &probes[1];
        assert_eq!(readiness.handler, "tcp");
        assert_eq!(readiness.port, Some(5432));
        assert_eq!(readiness.port_name, None);
        assert_eq!(readiness.period_seconds, 5);

        let startup = &probes[0];
        assert_eq!(startup.handler, "exec");
        assert_eq!(startup.target.as_deref(), Some("cat /tmp/ready"));
        assert_eq!(startup.port, None);
    }

    #[test]
    fn test_extract_probes_unknown_named_port_keeps_the_name() {
        let container = probe_container(vec![]);
        let probes = extract_probes(&container, &[]);
        let liveness = probes.iter().find(|p| p.kind == "liveness").unwrap();
        assert_eq!(liveness.port, None);
        assert_eq!(liveness.port_name.as_deref(), Some("http"));
    }

    #[test]
    fn test_extract_probes_grpc_and_none() {
        use k8s_openapi::api::core::v1::{Container, GRPCAction, Probe};
        let container = Container {
            name: "grpc".into(),
            liveness_probe: Some(Probe {
                grpc: Some(GRPCAction {
                    port: 9090,
                    service: Some("health".into()),
                }),
                ..Default::default()
            }),
            ..Default::default()
        };
        let probes = extract_probes(&container, &[]);
        assert_eq!(probes.len(), 1);
        assert_eq!(probes[0].handler, "grpc");
        assert_eq!(probes[0].port, Some(9090));
        assert_eq!(probes[0].target.as_deref(), Some("health"));

        let none = Container {
            name: "plain".into(),
            ..Default::default()
        };
        assert!(extract_probes(&none, &[]).is_empty());
    }

    #[test]
    fn test_extract_tolerations_maps_all_fields() {
        let tolerations = vec![
            Toleration {
                key: Some("node.kubernetes.io/not-ready".to_string()),
                operator: Some("Exists".to_string()),
                value: None,
                effect: Some("NoExecute".to_string()),
                toleration_seconds: Some(300),
            },
            Toleration {
                key: Some("dedicated".to_string()),
                operator: Some("Equal".to_string()),
                value: Some("gpu".to_string()),
                effect: Some("NoSchedule".to_string()),
                toleration_seconds: None,
            },
        ];

        let infos = extract_tolerations(Some(tolerations));

        assert_eq!(infos.len(), 2);
        assert_eq!(
            infos[0].key.as_deref(),
            Some("node.kubernetes.io/not-ready")
        );
        assert_eq!(infos[0].operator.as_deref(), Some("Exists"));
        assert_eq!(infos[0].value, None);
        assert_eq!(infos[0].effect.as_deref(), Some("NoExecute"));
        assert_eq!(infos[0].toleration_seconds, Some(300));
        assert_eq!(infos[1].value.as_deref(), Some("gpu"));
        assert_eq!(infos[1].toleration_seconds, None);
    }

    #[test]
    fn test_extract_tolerations_none_is_empty() {
        assert!(extract_tolerations(None).is_empty());
    }

    #[test]
    fn test_resolve_field_ref_metadata() {
        let pod = test_pod_context();
        assert_eq!(
            resolve_field_ref("metadata.name", &pod),
            Some("demo-api-abc123".to_string())
        );
        assert_eq!(
            resolve_field_ref("metadata.namespace", &pod),
            Some("kubeli-demo".to_string())
        );
        assert_eq!(
            resolve_field_ref("metadata.uid", &pod),
            Some("uid-12345".to_string())
        );
    }

    #[test]
    fn test_resolve_field_ref_spec() {
        let pod = test_pod_context();
        assert_eq!(
            resolve_field_ref("spec.nodeName", &pod),
            Some("minikube".to_string())
        );
        assert_eq!(
            resolve_field_ref("spec.serviceAccountName", &pod),
            Some("default".to_string())
        );
    }

    #[test]
    fn test_resolve_field_ref_status() {
        let pod = test_pod_context();
        assert_eq!(
            resolve_field_ref("status.podIP", &pod),
            Some("10.244.0.5".to_string())
        );
        assert_eq!(
            resolve_field_ref("status.hostIP", &pod),
            Some("192.168.49.2".to_string())
        );
    }

    #[test]
    fn test_resolve_field_ref_labels_and_annotations() {
        let pod = test_pod_context();
        assert_eq!(
            resolve_field_ref("metadata.labels['app']", &pod),
            Some("demo-api".to_string())
        );
        assert_eq!(
            resolve_field_ref("metadata.annotations['note']", &pod),
            Some("test".to_string())
        );
        assert_eq!(resolve_field_ref("metadata.labels['missing']", &pod), None);
    }

    #[test]
    fn test_resolve_field_ref_unknown_path() {
        let pod = test_pod_context();
        assert_eq!(resolve_field_ref("unknown.path", &pod), None);
    }

    #[test]
    fn test_resolve_field_ref_none_values() {
        let pod = PodContext {
            name: "pod".to_string(),
            namespace: "ns".to_string(),
            uid: "uid".to_string(),
            node_name: None,
            pod_ip: None,
            host_ip: None,
            service_account: None,
            labels: HashMap::new(),
            annotations: HashMap::new(),
        };
        assert_eq!(resolve_field_ref("spec.nodeName", &pod), None);
        assert_eq!(resolve_field_ref("status.podIP", &pod), None);
        assert_eq!(resolve_field_ref("status.hostIP", &pod), None);
        assert_eq!(resolve_field_ref("spec.serviceAccountName", &pod), None);
    }

    #[test]
    fn test_parse_custom_resource_type() {
        assert_eq!(
            parse_custom_resource_type(
                "custom-resource:cert-manager.io:v1:Certificate:certificates:ns"
            ),
            Some(DynamicResourceDescriptor {
                group: "cert-manager.io".to_string(),
                version: "v1".to_string(),
                kind: "Certificate".to_string(),
                plural: "certificates".to_string(),
                namespaced: true,
            })
        );
    }

    #[test]
    fn test_resolve_dynamic_resource_type_falls_back_to_builtin_resources() {
        assert_eq!(
            resolve_dynamic_resource_type("pods"),
            Some(DynamicResourceDescriptor {
                group: "".to_string(),
                version: "v1".to_string(),
                kind: "Pod".to_string(),
                plural: "pods".to_string(),
                namespaced: true,
            })
        );
    }

    #[test]
    fn test_summarize_dynamic_status_prefers_ready_condition() {
        let resource: DynamicObject = serde_json::from_value(serde_json::json!({
            "apiVersion": "cert-manager.io/v1",
            "kind": "Certificate",
            "metadata": {
                "name": "demo"
            },
            "status": {
                "conditions": [
                    { "type": "Ready", "status": "True" }
                ]
            }
        }))
        .expect("valid dynamic object");

        assert_eq!(
            summarize_dynamic_status(&resource),
            Some("Ready".to_string())
        );
    }

    #[test]
    fn test_summarize_dynamic_status_uses_phase_when_present() {
        let resource: DynamicObject = serde_json::from_value(serde_json::json!({
            "apiVersion": "example.io/v1",
            "kind": "Example",
            "metadata": {
                "name": "demo"
            },
            "status": {
                "phase": "Active"
            }
        }))
        .expect("valid dynamic object");

        assert_eq!(
            summarize_dynamic_status(&resource),
            Some("Active".to_string())
        );
    }

    #[tokio::test]
    async fn test_resolve_env_vars_never_resolves_secret_values() {
        // Regression (security): secret values used to be fetched and decoded
        // into every get_pod payload. They must stay unresolved until the user
        // explicitly calls reveal_env_var. The client points at an unroutable
        // address - if this test hangs or errors, the secret arm hit the API.
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        let config = kube::Config::new("http://127.0.0.1:1".parse().unwrap());
        let client = kube::Client::try_from(config).expect("client");

        let mut containers = vec![ContainerInfo {
            name: "app".into(),
            image: "img".into(),
            ready: true,
            restart_count: 0,
            state: "Running".into(),
            state_reason: None,
            last_state: None,
            last_state_reason: None,
            last_exit_code: None,
            last_finished_at: None,
            probes: vec![],
            env_vars: vec![ContainerEnvVar {
                name: "DB_PASSWORD".into(),
                value: None,
                value_from_kind: Some("secret".into()),
                value_from: Some("db-secret:password".into()),
                resolved_value: None,
            }],
            ports: vec![],
        }];
        let pod = PodContext {
            name: "pod".into(),
            namespace: "default".into(),
            uid: "uid".into(),
            node_name: None,
            pod_ip: None,
            host_ip: None,
            service_account: None,
            labels: HashMap::new(),
            annotations: HashMap::new(),
        };

        resolve_env_vars(&client, "default", &mut containers, &pod).await;

        assert_eq!(containers[0].env_vars[0].resolved_value, None);
    }

    #[test]
    fn test_get_plural_handles_irregular_kinds() {
        // Regression: the old fallback appended a bare "s", producing
        // "storageclasss" / "ingressclasss" and failing every apply.
        assert_eq!(get_plural("StorageClass"), "storageclasses");
        assert_eq!(get_plural("IngressClass"), "ingressclasses");
        assert_eq!(get_plural("Ingress"), "ingresses");
        assert_eq!(get_plural("NetworkPolicy"), "networkpolicies");
        assert_eq!(get_plural("PriorityClass"), "priorityclasses");
        assert_eq!(get_plural("Endpoints"), "endpoints");
        assert_eq!(get_plural("Pod"), "pods");
        assert_eq!(get_plural("Gateway"), "gateways");
        assert_eq!(get_plural("MyCrd"), "mycrds");
    }

    #[test]
    fn restart_patch_stamps_pod_template_annotation() {
        // Regression: the restart annotation must land on the POD TEMPLATE
        // (spec.template.metadata.annotations), not the workload's own metadata.
        // Only a template change bumps the pod-template hash and triggers a new
        // rollout; annotating the workload itself is a silent no-op.
        let patch = restart_patch("2026-08-05T12:00:00+00:00");
        assert_eq!(
            patch["spec"]["template"]["metadata"]["annotations"]
                ["kubectl.kubernetes.io/restartedAt"],
            "2026-08-05T12:00:00+00:00"
        );
    }
}
