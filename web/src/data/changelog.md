---
title: Changelog
# Not a page — parsed at build by src/pages/changelog.astro. Edit releases below;
# `make release` prepends new entries here automatically.
---

## v0.3.93 <span class="text-sm font-normal text-neutral-400 ml-2">2026-12-21</span>

- Added cross-namespace tracing to the resource diagram
- Added pinned actions to tables
- Added a setting for automatic update checks
- Fixed shell reconnects leaving the old event listener active
- Fixed missing translations in the pod context menu and resolved Vite startup warnings
- Updated the TLS crypto provider from ring to aws-lc-rs
- Improved release security by requiring TLS for uploads, hardening the update server, and deploying with scoped FTP accounts
- Updated dependencies, including higher minimum versions for dompurify and minimatch

## v0.3.92 <span class="text-sm font-normal text-neutral-400 ml-2">2026-12-02</span>

- Added the option to reorder, hide and resize columns in resource tables
- Fixed RustSec security advisories in Rust dependencies and removed outdated advisory ignores
- Updated dependencies with the December 2026 Dependabot batch and updated cross-spawn and ws in the lockfile

## v0.3.91 <span class="text-sm font-normal text-neutral-400 ml-2">2026-11-21</span>

- Added model, effort and context controls to the AI chat composer
- Added cluster tag management on the home screen
- Added Simplified Chinese (zh) locale
- Fixed AI CLI detection on Windows and switched prompts to be sent on stdin
- Fixed Codex native binary detection with the current npm package layout
- Fixed OpenCode to start in the session workspace instead of using --dir
- Fixed inset shadow on the AI chat input in dark mode
- Fixed SOCKS5 and HTTP proxy settings not applying to cluster connections
- Fixed node list column widths shifting and added sorting by utilization
- Fixed missing settings not being filled with defaults on first load
- Updated dependencies, resolved security advisories and aligned Tauri npm plugins with their Rust crates

## v0.3.90 <span class="text-sm font-normal text-neutral-400 ml-2">2026-10-05</span>

- Updated Tauri to 2.12, including the store, log and updater plugins
- Updated Rust dependencies: rmcp 3.5.0, cocoa 0.27.0, dirs 7.0.0, rustls 0.23.45, rand 0.10.3 and clap 4.6.7
- Fixed open npm security alerts and updated Jest to 30.5 to remove the vulnerable braces package
- Updated CI actions for SignPath code signing (3.0) and CodeQL SARIF upload (4.38.2)

## v0.3.89 <span class="text-sm font-normal text-neutral-400 ml-2">2026-09-13</span>

- Added ValidatingAdmissionPolicy and binding views
- Added a keyboard focus model for resource tables and a shortcut help overlay opened with Cmd/Ctrl+/ rendered from one registry
- Added recent restarts and warnings panels to the cluster overview
- Added scheduled pods with CPU and memory requests per node
- Added container probes with the resolved port to the pod view
- Added automatic reconnect to the last cluster on startup
- Added a GitOps sidebar section grouping Helm, Flux and ArgoCD, shown only when the matching CRDs exist
- Added a collapsible metadata section to the resource overview and a warning count on the Events tab
- Improved performance by pausing watches and polling while the app is idle
- Improved Secrets and ConfigMaps with a shared data section
- Fixed long cluster contexts overflowing the home card
- Fixed log streaming to wait for a waiting container before it starts
- Fixed modifier shortcuts to work with Ctrl on Windows and Linux
- Fixed memory formatting to include Ti and Pi units via a shared formatBytes helper
- Fixed the updater Later snooze so it persists across re-checks
- Fixed Completed pod terminations to show in a neutral colour instead of red

## v0.3.88 <span class="text-sm font-normal text-neutral-400 ml-2">2026-09-11</span>

- Fixed pod shell sessions by probing bash, then ash, then sh
- Fixed MCP crashes when stderr closes
- Resolved a code scanning alert and open Dependabot security advisories
- Updated Rust dependencies including rmcp, hyper, uuid, jsonpath-rust, flate2, and futures
- Updated the motion animation library to 13.0.0
- Updated CI actions for paths-filter, rust-cache, signing requests, and CodeQL SARIF upload

## v0.3.87 <span class="text-sm font-normal text-neutral-400 ml-2">2026-08-10</span>

- Added a restart action for deployments in the workloads context menu
- Fixed Monaco editor 0.56 subpath imports and the hover option
- Updated monaco-editor to 0.56.0, rmcp to 3.1.0, base64 to 0.23.0, and @testing-library/jest-dom to 7.0.0
- Patched transitive dependencies flagged by security advisories

## v0.3.86 <span class="text-sm font-normal text-neutral-400 ml-2">2026-08-02</span>

- Added signed APT and DNF repositories for Linux installs and updates
- Fixed macOS updates so each architecture receives its own bundle
- Fixed the changelog page to offer the modern AppImage build

## v0.3.85 <span class="text-sm font-normal text-neutral-400 ml-2">2026-07-31</span>

- Added real-time watch for deployments, services, and remaining workloads, so resource lists update live
- Added aggregated logs across all Jobs of a CronJob
- Added a reconnect option when a shell exec session drops
- Fixed aggregated log streams not resubscribing after a real stream drop
- Fixed the Linux AppImage so it runs on distros with Mesa 25+

## v0.3.84 <span class="text-sm font-normal text-neutral-400 ml-2">2026-07-27</span>

- Added Set Image action for Deployments, StatefulSets and DaemonSets
- Added aggregated logs for StatefulSets, DaemonSets, ReplicaSets and Jobs
- Added download and AI analysis for aggregated deployment logs
- Added ANSI escape code parsing and rendering in the log viewer
- Added configurable metrics refresh interval with disable option
- Added TLS certificate details display for TLS secrets
- Added container list to the workload overview
- Added smart HPA sorting by current utilization
- Fixed OIDC authentication by reading the token per request instead of baking it into the client
- Fixed log stream endings to offer a reconnect instead of showing a raw ServiceError
- Updated elkjs to 0.12.0 and CI dependencies

## v0.3.83 <span class="text-sm font-normal text-neutral-400 ml-2">2026-07-25</span>

- Added Trigger, Suspend, and Resume actions for CronJobs, with an Edit & Trigger flow to review the generated Job YAML before creating it
- Added ServiceAccount links and scheduling information to the Pod detail view
- Added clickable links for URL annotations
- Improved Flux reconcile with source selection, force, reset, and result feedback, and resumed suspended resources before reconciling
- Fixed pod list scroll jitter by measuring real row heights
- Fixed the default namespace setting not being applied on cluster connect
- Fixed small UI issues with table sizing, hover response, and static tabs
- Updated dompurify, postcss, and js-yaml past security advisories
- Pinned the sccache version in CI and renamed the SignPath upload artifact

## v0.3.82 <span class="text-sm font-normal text-neutral-400 ml-2">2026-07-21</span>

- Kept port forwards alive when switching clusters and in the all-clusters view
- Updated Astro to 7.1.3 to address XSS advisories
- Updated dependencies (fast-uri, brace-expansion, js-yaml, tokio-tungstenite) past security advisories
- Updated CI to actions/setup-node 7.0.0

## v0.3.81 <span class="text-sm font-normal text-neutral-400 ml-2">2026-07-14</span>

- Improved UI with elevated surfaces, better contrast, and snappier motion
- Updated dependencies (rmcp 2.1.0, tokio-tungstenite 0.29.0, dotenvx 2.1.5, @types/node 26.1.0)
- Updated CI build tooling to tauri-action 1.0.0

## v0.3.80 <span class="text-sm font-normal text-neutral-400 ml-2">2026-07-13</span>

- Added fallback options for release changelog generation
- Fixed broken AI, proxy, log, and shell features
- Fixed frontend races, memory leaks, structural error handling, and connection, teardown, watch, and port-forward lifecycles
- Fixed data-loss paths, Helm forget behavior, and environment-secret redaction
- Strengthened AI tool-use permissions, filesystem scoping, content security policy, MCP handling, and shell security
- Improved startup performance by lazy-loading heavy features, trimming Monaco, and reducing startup JavaScript
- Improved diagram performance with a real ELK web worker, topology-aware relayout, and refreshes without blanking
- Improved performance by virtualizing resource tables, log viewers, and AI chat, optimizing state subscriptions, batching IPC, and reducing query overhead

## v0.3.79 <span class="text-sm font-normal text-neutral-400 ml-2">2026-07-02</span>

- Redesigned marketing site with Müller-Brockmann grid layout
- Fixed mobile layout issues in changelog, footer, and menu
- Fixed layout-critical styles not applying on first paint
- Updated Kubernetes client (kube 4.0) and other Rust dependencies
- Improved CI with incremental FTP deploys for the landing page

## v0.3.78 <span class="text-sm font-normal text-muted-foreground ml-2">2026-06-21</span>

- Fixed slow Settings panel open immediately after app launch

## v0.3.77 <span class="text-sm font-normal text-muted-foreground ml-2">2026-06-21</span>

- Fixed 8 dompurify security advisories by updating dependencies
- Added "use kubeconfig auth only" option for exec-based OIDC clusters

## v0.3.76 <span class="text-sm font-normal text-muted-foreground ml-2">2026-06-15</span>

- Fixed 4 security advisories by updating vite, launch-editor, js-yaml, and @babel/core
- Switched Windows code signing to SignPath production certificate

## v0.3.75 <span class="text-sm font-normal text-muted-foreground ml-2">2026-06-15</span>

- Added native OIDC authentication for cluster sign-in with production deep link support
- Added ArgoCD applications view
- Updated Rust dependencies and resolved npm audit advisories (ws, brace-expansion)

## v0.3.74 <span class="text-sm font-normal text-muted-foreground ml-2">2026-05-23</span>

- Added persistent port-forward history with restartable inactive forwards
- Updated dependencies (Tauri, tokio, rmcp, tower-http, TypeScript, react-day-picker)
- Hardened security with dev-only overrides for fast-uri and postcss
- Improved CI with a Tauri version sync check and updated build actions

## v0.3.73 <span class="text-sm font-normal text-muted-foreground ml-2">2026-05-03</span>

- Added OpenCode and Droid as AI assistant providers
- Added support for multiple windows in core app permissions
- Fixed Tauri API and CLI version alignment with Rust crate (v2.11)

## v0.3.72 <span class="text-sm font-normal text-muted-foreground ml-2">2026-04-26</span>

- Fixed log and exec streams being terminated prematurely
- Updated dependencies to address security alerts (rustls-webpki, dompurify, astro)
- Refactored cluster module structure for improved maintainability

## v0.3.71 <span class="text-sm font-normal text-muted-foreground ml-2">2026-04-14</span>

- Fixed multi-kubeconfig file connection failure
- Updated Rust dependencies (rustls, rand) and CI tooling

## v0.3.70 <span class="text-sm font-normal text-muted-foreground ml-2">2026-04-10</span>

- Fixed security vulnerabilities by updating Vite to 8.0.8
- Updated Rust dependencies (tokio, hyper, tauri-plugin-deep-link, tauri-plugin-updater)

## v0.3.69 <span class="text-sm font-normal text-muted-foreground ml-2">2026-04-10</span>

- Added auto-follow logs when opening pod log viewer
- Added starred-by section with company logos to landing page
- Fixed Tauri plugin NPM packages to align with Rust crate versions

## v0.3.68 <span class="text-sm font-normal text-muted-foreground ml-2">2026-03-30</span>

- Added Cmd+S / Ctrl+S save shortcut to YAML editor
- Fixed npm security vulnerabilities
- Fixed landing page deploy environment gate
- Updated Vite to v8 and @vitejs/plugin-react to v6
- Updated lucide-react to v1.7.0
- Updated CI actions (upload-artifact v7, download-artifact v8, SignPath v2)

## v0.3.67 <span class="text-sm font-normal text-muted-foreground ml-2">2026-03-29</span>

- Added Windows code signing via SignPath Foundation

## v0.3.66 <span class="text-sm font-normal text-muted-foreground ml-2">2026-03-28</span>

- Added fullscreen view for aggregated Deployment logs
- Added display options, copy-all, scoped select-all, and search empty state to logs

## v0.3.65 <span class="text-sm font-normal text-muted-foreground ml-2">2026-03-25</span>

- Fixed long custom resource names in sidebar being truncated with tooltip on overflow
- Updated Rust dependencies (rmcp 1.2.0, rusqlite 0.39.0, tungstenite 0.29.0)
- Updated CI dependencies (paths-filter v4, download-artifact v8)

## v0.3.64 <span class="text-sm font-normal text-muted-foreground ml-2">2026-03-22</span>

- Fixed GBM EGL display crash on NVIDIA Wayland (Linux)
- Fixed npm and Cargo audit security vulnerabilities

## v0.3.63 <span class="text-sm font-normal text-muted-foreground ml-2">2026-03-17</span>

- Fixed blurry Windows app icon on 4K / high-DPI screens
- Improved landing page performance and accessibility
- Added SEO structured data and web app manifest for the website
- Refined and humanized landing page copy
- Updated project documentation and aligned docs with the current setup

## v0.3.62 <span class="text-sm font-normal text-muted-foreground ml-2">2026-03-14</span>

- Added aggregated log viewing from multiple pods at the Deployment level

## v0.3.61 <span class="text-sm font-normal text-muted-foreground ml-2">2026-03-14</span>

- Added direct node shell access
- Fixed npm audit vulnerabilities

## v0.3.60 <span class="text-sm font-normal text-muted-foreground ml-2">2026-03-13</span>

- Added resource icons and tree lines to sidebar navigation
- Fixed EGL display crash on Linux by disabling WebKitGTK compositing

## v0.3.59 <span class="text-sm font-normal text-muted-foreground ml-2">2026-03-11</span>

- Added user-defined local port option for port forwarding
- Added vet AI code verification integration
- Fixed security vulnerability by updating quinn-proto to 0.11.14
- Updated CI dependencies (actions/github-script v8, trivy-action 0.35.0)

## v0.3.58 <span class="text-sm font-normal text-muted-foreground ml-2">2026-03-07</span>

- Updated app icon to v2 design
- Added crash resilience system documentation

## v0.3.57 <span class="text-sm font-normal text-muted-foreground ml-2">2026-03-07</span>

- Fixed macOS crash on startup and after updater restart

## v0.3.56 <span class="text-sm font-normal text-muted-foreground ml-2">2026-03-07</span>

- Added owner references display in resource detail panel
- Added custom resource navigation and views
- Fixed uncordon action not showing for cordoned nodes
- Improved frontend and Rust test coverage
- Refactored Tauri app bootstrap, setup, and macOS tray into separate modules

## v0.3.55 <span class="text-sm font-normal text-muted-foreground ml-2">2026-03-04</span>

- Fixed macOS crash when quitting via Cmd+Q and system tray

## v0.3.54 <span class="text-sm font-normal text-muted-foreground ml-2">2026-03-04</span>

- Fixed main window crashing on close by hiding to system tray instead (macOS)

## v0.3.53 <span class="text-sm font-normal text-muted-foreground ml-2">2026-03-04</span>

- Added system tray quick access for port-forwarding
- Added post-release CI improvements and Linux support
- Fixed cargo-deny advisory database fetch to use system git
- Updated lucide-react, rmcp, and CI action dependencies

## v0.3.52 <span class="text-sm font-normal text-muted-foreground ml-2">2026-03-02</span>

- Added full CI/CD publish workflow for all platforms
- Fixed 3 high severity dependency security vulnerabilities

## v0.3.51 <span class="text-sm font-normal text-muted-foreground ml-2">2026-03-01</span>

- Added port selection popover for multi-port services

## v0.3.50 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-28</span>

- Added structured error handling across Rust backend and React frontend
- Migrated OpenSpec to OPSX workflow with expanded skills

## v0.3.49 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-25</span>

- Fixed namespace fetching to handle multi-namespace selection individually

## v0.3.48 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-24</span>

- Fixed native Codex binary detection for production app compatibility

## v0.3.47 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-24</span>

- Added context-aware AI assistant with log selection analysis

## v0.3.46 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-24</span>

- Added environment variable value resolution from ConfigMaps, Secrets, and field references

## v0.3.45 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-22</span>

- Added smart AI MCP tool optimization for improved token efficiency
- Fixed react-doctor errors and reduced component complexity
- Removed unused react-query dependency and stale Next.js references
- Updated project documentation to reflect Vite/React transition

## v0.3.44 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-21</span>

- Added configurable accessible namespaces per cluster

## v0.3.43 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-21</span>

- Fixed kubeconfig source path resolution for multi-file setups

## v0.3.42 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-20</span>

- Added environment variables display in pod detail panel

## v0.3.41 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-19</span>

- Added multi-namespace selection support

## v0.3.40 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-19</span>

- Fixed cached resource data not showing on tab switch
- Fixed search query and filter not persisting per tab
- Updated rmcp from 0.14 to 0.15
- Updated monaco-editor from 0.52.2 to 0.55.1
- Updated toml requirement from 0.9 to 1.0 in Rust backend
- Updated globals from 16.5.0 to 17.3.0
- Updated trivy-action from 0.33.1 to 0.34.0

## v0.3.39 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-14</span>

- Fixed cluster view layout validation on store rehydration

## v0.3.38 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-14</span>

- Refactored home page, sidebar, dashboard, and titlebar into modular feature components
- Refactored Tauri command client into domain-specific modules
- Refactored AI store into modular state and action concerns
- Reorganized layout and tabbar into feature-slice folder structure
- Consolidated updater folder structure
- Updated tech stack documentation from Recharts to uPlot

## v0.3.37 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-13</span>

- Added resizable panels and responsive detail UI

## v0.3.36 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-13</span>

- Added pod metrics with sparklines and direct kubelet fetching
- Updated Rust `rand` dependency from 0.9 to 0.10
- Reverted ESLint 10.0.0 and globals 17.3.0 bumps due to CI failures

## v0.3.35 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-12</span>

- Fixed shell tab management issues

## v0.3.34 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-12</span>

- Fixed port forward UI to display the resolved target port instead of the raw port value

## v0.3.33 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-11</span>

- Added port forward auto-cleanup and smart reconnect

## v0.3.32 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-11</span>

- Added search bar for filtering cluster list

## v0.3.31 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-10</span>

- Added resource creation panel with YAML templates

## v0.3.30 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-08</span>

- Fixed detail tab not resetting when switching resources via favorites

## v0.3.29 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-08</span>

- Fixed UI polish: log selection, detail tabs, Cmd+A, sidebar scroll
- Added supply chain hardening and network audit tooling

## v0.3.28 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-08</span>

- Fixed tab limit toast not showing when using Cmd+T/Ctrl+T keyboard shortcut
- Improved SEO for kubeli.dev website
- Migrated public URLs to kubeli.dev domain

## v0.3.27 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-08</span>

- Fixed pod status badge localization in pods table

## v0.3.26 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-08</span>

- Fixed status filter chip contrast for better readability
- Fixed favorite pod navigation to be actionable

## v0.3.25 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-07</span>

- Added clear buttons and scoped Cmd/Ctrl+A behavior to search fields
- Fixed port-forward open icon not working in Tauri sidebar
- Fixed YAML editor cursor/selection issues and added clean copy context menu

## v0.3.24 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-06</span>

- Extracted MergeModeSection component for improved readability in KubeconfigTab

## v0.3.23 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-06</span>

- Migrated frontend from Next.js to Vite + React for improved Tauri integration and faster development builds

## v0.3.22 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-06</span>

- Added YAML editor UX overhaul with edit mode, search, and managedFields filtering
- Fixed pause label for Follow logs button
- Updated Next.js from 16.1.3 to 16.1.6
- Updated React and React DOM from 19.2.3 to 19.2.4
- Updated actions/upload-artifact from 4 to 6
- Removed unused streamingPaused i18n key

## v0.3.21 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-05</span>

- Fixed detail pane click handling, events display, content overflow, and locale formatting

## v0.3.20 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-05</span>

- Fixed cluster connection to use configured kubeconfig sources instead of defaults
- Fixed cross-namespace pod leaking by restarting watch when namespace changes

## v0.3.19 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-04</span>

- Fixed namespace selector not refreshing for newly created namespaces

## v0.3.18 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-04</span>

- Fixed filter labels to use proper translation keys for i18n support
- Refactored Kubernetes resource hooks with factory pattern for better maintainability

## v0.3.17 <span class="text-sm font-normal text-muted-foreground ml-2">2026-02-03</span>

- Added container health details to pod status display for better visibility
- Added automated screenshot capture for all views

## v0.3.16 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-31</span>

- Added ability to open pod logs in a new tab

## v0.3.15 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-31</span>

- Added kubeconfig sources management
- Added DeepWiki badge to README for enhanced user support

## v0.3.14 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-30</span>

- Added adaptive plus button and Cmd+T shortcut to tab bar
- Updated README with download badges for macOS and Windows

## v0.3.13 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-30</span>

- Simplified ShortcutsHelpDialog component

## v0.3.12 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-29</span>

- Refactored ResourceList and ResourceDetail into modular extracted components

## v0.3.11 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-29</span>

- Fixed restart dialog text to clarify it refers to restarting the app, not the computer

## v0.3.10 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-29</span>

- Refactored Settings panel into modular components for improved maintainability

## v0.3.9 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-29</span>

- Fixed mouse wheel horizontal scroll and grabbing cursor on tabs

## v0.3.8 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-28</span>

- Added tab navigation with drag and drop support
- Fixed test warnings by suppressing act() and console.error noise

## v0.3.7 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-28</span>

- Refactored LogViewer component into modular architecture
- Fixed comparison pages to reflect Windows support
- Added proposal for performance profiling via `make perf`
- Added proposal for OpenCode and Ollama AI providers

## v0.3.6 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-28</span>

- Refactored AI components into modular architecture with dedicated hooks, utilities, and tests

## v0.3.5 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-27</span>

- Added custom code quality skills for analysis and refactoring
- Refactored dashboard to modular architecture with factory pattern
- Added 42 Rust unit tests for graph, logs, and MCP modules
- Added comprehensive store tests with test coverage infrastructure
- Split CI backend into separate Lint and Unit Tests jobs
- Moved next/image mock inline to jest.setup.ts
- Removed unused taskmaster configuration

## v0.3.4 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-26</span>

- Updated rmcp from 0.13 to 0.14
- Updated Jest and related packages to v30
- Updated lucide-react to 0.563.0
- Updated GitHub Actions (upload-artifact v6, cache v5)
- Added CI workflow to auto-update package-lock.json for Dependabot PRs
- Fixed CI issues with Dependabot PR handling and husky errors
- Added Windows development documentation

## v0.3.3 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-24</span>

- Fixed AI analyze button in LogViewer being enabled when no CLI is available

## v0.3.2 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-24</span>

Based on the commits provided, here's the changelog entry for version 0.3.2:

- Fixed AI button being enabled when Claude CLI is not installed or authenticated

## v0.3.1 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-24</span>

- Fixed window vibrancy transparency on Windows for better readability

## v0.3.0 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-24</span>

- Added Windows build support with cross-platform improvements
- Fixed Makefile to load .env before Windows build for signing key
- Fixed build-deploy to build all platforms

## v0.2.43 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-24</span>

- Improved trackpad gesture handling for Mac in resource diagram

## v0.2.42 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-24</span>

- Fixed invalid template pod in scale-pods sample
- Fixed PV capacity sorting to correctly interpret storage units
- Added website SEO optimization and redesign
- Added Local Testing Lab for simulated Kubernetes environments
- Added automated tests and CI gates
- Updated Rust lint CI job for faster builds

## v0.2.41 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-21</span>

- Fixed auto-update check to run only once globally

## v0.2.40 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-21</span>

- Fixed auto-check toast stability issue by using useRef for stable toast strings

## v0.2.39 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-21</span>

- Fixed i18n translations for update check toast notifications
- Fixed toast display on automatic update check at startup

## v0.2.38 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-21</span>

- Fixed loading spinner to show only on the clicked cluster button
- Improved update check toast notification UX
- Fixed delete button icon spacing

## v0.2.37 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-20</span>

- Added Flux CD support for HelmReleases and Kustomizations
- Added security scanning with Trivy and Semgrep
- Added SBOM generation for enterprise compliance
- Fixed security scanning configuration and alerts
- Updated Trivy (0.68.1) and Semgrep (1.112.0) versions
- Refactored semgrep suppressions to use config-based rule exclusions

## v0.2.36 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-19</span>

- Added pod management enhancements in Dashboard and ResourceList components
- Added Nextra documentation website setup
- Added SBOM generation for npm and Rust dependencies
- Updated preview image in assets

## v0.2.35 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-19</span>

- Enhanced resource deletion functionality in ResourceDetail component

## v0.2.34 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-19</span>

- Added pod row click handler in Dashboard component
- Fixed DMG download URL to point to GitHub releases
- Updated build-deploy target in Makefile

## v0.2.33 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-18</span>

- Added batch log stream updates for improved performance
- Fixed pod watch lifecycle stability
- Updated CI to disable macOS build job
- Added TaskMaster data for project management

## v0.2.32 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-17</span>

- Fixed chrono imports in main.rs for macOS app menu functionality

## v0.2.31 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-17</span>

- Updated `kube` Rust dependency from 1.1 to 3.0

## v0.2.30 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-17</span>

- Added automatic changelog generation with Claude Code CLI
- Fixed copyright year to 2026 in settings and configuration files

## v0.2.29 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-17</span>

- Fixed dependency compatibility issues after Dependabot updates
- Updated reqwest from 0.12 to 0.13
- Updated toml from 0.8 to 0.9
- Updated k8s-openapi from 0.25 to 0.27
- Updated rusqlite from 0.32 to 0.38
- Updated tungstenite from 0.26 to 0.28
- Updated rand from 0.8 to 0.9
- Updated jsonpath-rust from 0.7 to 1.0
- Updated GitHub Actions (checkout v6, setup-node v6, github-script v8)
- Added CODE_OF_CONDUCT, SECURITY policy, and README badges
- Added automatic GitHub release to build-deploy workflow

## v0.2.28 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-17</span>

- Added **Pre-commit hooks** with Husky and lint-staged for automatic code formatting
- ESLint auto-fix for TypeScript/JavaScript files on commit
- Cargo fmt for Rust files on commit
- Updated all npm dependencies to latest versions
- Improved CI/CD workflow with proper Linux dependencies
- Fixed all Clippy warnings in Rust codebase
- Fixed environment variable loading for values with spaces

## v0.2.25 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-17</span>

- Added **MCP Server** (Model Context Protocol) for IDE integration
- One-click installation for Claude Code, Codex, VS Code, and Cursor
- Example prompts dialog with copy functionality for MCP usage
- Automatic dev/production path detection for MCP configuration

## v0.2.24 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-16</span>

- Added complete internationalization (i18n) support with English and German translations
- All Dashboard views, table columns, and empty messages are now translatable
- Language can be changed in Settings

## v0.2.23 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-16</span>

- Fixed unused provider field warning in AI session management
- Session info now includes which AI provider (Claude/Codex) is being used

## v0.2.21 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-15</span>

- Added support for **OpenAI Codex CLI** as alternative AI provider
- Choose between Claude Code CLI or Codex CLI in Settings
- Auto-detection of available AI CLI tools

## v0.2.17 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-14</span>

- Configurable update check interval in Settings
- Improved Tauri readiness detection for more reliable startup

## v0.2.15 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-14</span>

- Improved auto-update check logic and error handling
- Enhanced settings management and UI preferences

## v0.2.8 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-14</span>

- Enhanced CLI path detection for various version managers (nvm, fnm, asdf, volta)
- Updated installation instructions for AI CLI setup

## v0.2.7 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-12</span>

- Fixed settings persistence and state rehydration
- Improved vibrancy level validation

## v0.2.5 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-12</span>

- Added vibrancy level settings for window blur effect (Off, Standard, High)
- New screenshots and updated homepage layout

## v0.2.4 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-12</span>

- Added Monaco editor for YAML viewing and editing
- Enhanced ResourceDetail component with better code display

## v0.2.3 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-12</span>

- Added log export functionality in LogViewer
- Enhanced LogViewer component with improved layout
- Expanded default capabilities with additional file system and dialog permissions

## v0.2.1 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-12</span>

- Implemented deployment scaling feature
- Enhanced proxy type selection and PATH handling
- Improved port forward browser settings

## v0.2.0 <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-12</span>

- New landing page built with Astro framework
- Major version bump with stabilized features

## v0.1.x <span class="text-sm font-normal text-muted-foreground ml-2">2026-01-01</span>

- AI session history UI for conversations
- Session persistence with SQLite storage
- Permission system for AI tool executions
- Delete confirmation dialogs

## v0.0.x <span class="text-sm font-normal text-muted-foreground ml-2">2025-12-30</span>

- AI Assistant with Claude CLI integration
- Proxy support for corporate environments
- Enhanced log viewer with advanced features
- Resource favorites and quick access
- Helm Releases management
- Auto-reconnect and connection health monitoring
- Access Control and Administration resources
- Extended resources (Networking, Configuration, Storage)
- Workloads Overview dashboard
- Extended workload resources (ReplicaSets, DaemonSets, StatefulSets, Jobs, CronJobs)
- Events and Leases cluster resource views

## Initial Release <span class="text-sm font-normal text-muted-foreground ml-2">2025-12-20</span>

- Keyboard shortcuts and filter system
- Bulk actions for resources
- Rainbow color coding for namespaces and deployments
- Update notification system
- Port forward browser dialog
- Visual Resource Diagram with React Flow
