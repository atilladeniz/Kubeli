# Changelog

All notable changes to Kubeli will be documented in this file.

## [0.3.93] - 2026-12-21

- Added cross-namespace tracing to the resource diagram
- Added pinned actions to tables
- Added a setting for automatic update checks
- Fixed shell reconnects leaving the old event listener active
- Fixed missing translations in the pod context menu and resolved Vite startup warnings
- Updated the TLS crypto provider from ring to aws-lc-rs
- Improved release security by requiring TLS for uploads, hardening the update server, and deploying with scoped FTP accounts
- Updated dependencies, including higher minimum versions for dompurify and minimatch

## [0.3.92] - 2026-12-02

- Added the option to reorder, hide and resize columns in resource tables
- Fixed RustSec security advisories in Rust dependencies and removed outdated advisory ignores
- Updated dependencies with the December 2026 Dependabot batch and updated cross-spawn and ws in the lockfile

## [0.3.91] - 2026-11-21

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

## [0.3.90] - 2026-10-05

- Updated Tauri to 2.12, including the store, log and updater plugins
- Updated Rust dependencies: rmcp 3.5.0, cocoa 0.27.0, dirs 7.0.0, rustls 0.23.45, rand 0.10.3 and clap 4.6.7
- Fixed open npm security alerts and updated Jest to 30.5 to remove the vulnerable braces package
- Updated CI actions for SignPath code signing (3.0) and CodeQL SARIF upload (4.38.2)

## [0.3.89] - 2026-09-13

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

## [0.3.88] - 2026-09-11

- Fixed pod shell sessions by probing bash, then ash, then sh
- Fixed MCP crashes when stderr closes
- Resolved a code scanning alert and open Dependabot security advisories
- Updated Rust dependencies including rmcp, hyper, uuid, jsonpath-rust, flate2, and futures
- Updated the motion animation library to 13.0.0
- Updated CI actions for paths-filter, rust-cache, signing requests, and CodeQL SARIF upload

## [0.3.87] - 2026-08-10

- Added a restart action for deployments in the workloads context menu
- Fixed Monaco editor 0.56 subpath imports and the hover option
- Updated monaco-editor to 0.56.0, rmcp to 3.1.0, base64 to 0.23.0, and @testing-library/jest-dom to 7.0.0
- Patched transitive dependencies flagged by security advisories

## [0.3.86] - 2026-08-02

- Added signed APT and DNF repositories for Linux installs and updates
- Fixed macOS updates so each architecture receives its own bundle
- Fixed the changelog page to offer the modern AppImage build

## [0.3.85] - 2026-07-31

- Added real-time watch for deployments, services, and remaining workloads, so resource lists update live
- Added aggregated logs across all Jobs of a CronJob
- Added a reconnect option when a shell exec session drops
- Fixed aggregated log streams not resubscribing after a real stream drop
- Fixed the Linux AppImage so it runs on distros with Mesa 25+

## [0.3.84] - 2026-07-27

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

## [0.3.83] - 2026-07-25

- Added Trigger, Suspend, and Resume actions for CronJobs, with an Edit & Trigger flow to review the generated Job YAML before creating it
- Added ServiceAccount links and scheduling information to the Pod detail view
- Added clickable links for URL annotations
- Improved Flux reconcile with source selection, force, reset, and result feedback, and resumed suspended resources before reconciling
- Fixed pod list scroll jitter by measuring real row heights
- Fixed the default namespace setting not being applied on cluster connect
- Fixed small UI issues with table sizing, hover response, and static tabs
- Updated dompurify, postcss, and js-yaml past security advisories
- Pinned the sccache version in CI and renamed the SignPath upload artifact

## [0.3.82] - 2026-07-21

- Kept port forwards alive when switching clusters and in the all-clusters view
- Updated Astro to 7.1.3 to address XSS advisories
- Updated dependencies (fast-uri, brace-expansion, js-yaml, tokio-tungstenite) past security advisories
- Updated CI to actions/setup-node 7.0.0

## [0.3.81] - 2026-07-14

- Improved UI with elevated surfaces, better contrast, and snappier motion
- Updated dependencies (rmcp 2.1.0, tokio-tungstenite 0.29.0, dotenvx 2.1.5, @types/node 26.1.0)
- Updated CI build tooling to tauri-action 1.0.0

## [0.3.80] - 2026-07-13

- Added fallback options for release changelog generation
- Fixed broken AI, proxy, log, and shell features
- Fixed frontend races, memory leaks, structural error handling, and connection, teardown, watch, and port-forward lifecycles
- Fixed data-loss paths, Helm forget behavior, and environment-secret redaction
- Strengthened AI tool-use permissions, filesystem scoping, content security policy, MCP handling, and shell security
- Improved startup performance by lazy-loading heavy features, trimming Monaco, and reducing startup JavaScript
- Improved diagram performance with a real ELK web worker, topology-aware relayout, and refreshes without blanking
- Improved performance by virtualizing resource tables, log viewers, and AI chat, optimizing state subscriptions, batching IPC, and reducing query overhead

## [0.3.79] - 2026-07-02

- Redesigned marketing site with Müller-Brockmann grid layout
- Fixed mobile layout issues in changelog, footer, and menu
- Fixed layout-critical styles not applying on first paint
- Updated Kubernetes client (kube 4.0) and other Rust dependencies
- Improved CI with incremental FTP deploys for the landing page

## [0.3.78] - 2026-06-21

- Fixed slow Settings panel open immediately after app launch

## [0.3.77] - 2026-06-21

- Fixed 8 dompurify security advisories by updating dependencies
- Added "use kubeconfig auth only" option for exec-based OIDC clusters

## [0.3.76] - 2026-06-15

- Fixed 4 security advisories by updating vite, launch-editor, js-yaml, and @babel/core
- Switched Windows code signing to SignPath production certificate

## [0.3.75] - 2026-06-15

- Added native OIDC authentication for cluster sign-in with production deep link support
- Added ArgoCD applications view
- Updated Rust dependencies and resolved npm audit advisories (ws, brace-expansion)

## [0.3.74] - 2026-05-23

- Added persistent port-forward history with restartable inactive forwards
- Updated dependencies (Tauri, tokio, rmcp, tower-http, TypeScript, react-day-picker)
- Hardened security with dev-only overrides for fast-uri and postcss
- Improved CI with a Tauri version sync check and updated build actions

## [0.3.73] - 2026-05-03

- Added OpenCode and Droid as AI assistant providers
- Added support for multiple windows in core app permissions
- Fixed Tauri API and CLI version alignment with Rust crate (v2.11)

## [0.3.72] - 2026-04-26

- Fixed log and exec streams being terminated prematurely
- Updated dependencies to address security alerts (rustls-webpki, dompurify, astro)
- Refactored cluster module structure for improved maintainability

## [0.3.71] - 2026-04-14

- Fixed multi-kubeconfig file connection failure
- Updated Rust dependencies (rustls, rand) and CI tooling

## [0.3.70] - 2026-04-10

- Fixed security vulnerabilities by updating Vite to 8.0.8
- Updated Rust dependencies (tokio, hyper, tauri-plugin-deep-link, tauri-plugin-updater)

## [0.3.69] - 2026-04-10

- Added auto-follow logs when opening pod log viewer
- Added starred-by section with company logos to landing page
- Fixed Tauri plugin NPM packages to align with Rust crate versions

## [0.3.68] - 2026-03-30

- Added Cmd+S / Ctrl+S save shortcut to YAML editor
- Fixed npm security vulnerabilities
- Fixed landing page deploy environment gate
- Updated Vite to v8 and @vitejs/plugin-react to v6
- Updated lucide-react to v1.7.0
- Updated CI actions (upload-artifact v7, download-artifact v8, SignPath v2)

## [0.3.67] - 2026-03-29

- Added Windows code signing via SignPath Foundation

## [0.3.66] - 2026-03-28

- Added fullscreen view for aggregated Deployment logs
- Added display options, copy-all, scoped select-all, and search empty state to logs

## [0.3.65] - 2026-03-25

- Fixed long custom resource names in sidebar being truncated with tooltip on overflow
- Updated Rust dependencies (rmcp 1.2.0, rusqlite 0.39.0, tungstenite 0.29.0)
- Updated CI dependencies (paths-filter v4, download-artifact v8)

## [0.3.64] - 2026-03-22

- Fixed GBM EGL display crash on NVIDIA Wayland (Linux)
- Fixed npm and Cargo audit security vulnerabilities

## [0.3.63] - 2026-03-17

- Fixed blurry Windows app icon on 4K / high-DPI screens
- Improved landing page performance and accessibility
- Added SEO structured data and web app manifest for the website
- Refined and humanized landing page copy
- Updated project documentation and aligned docs with the current setup

## [0.3.62] - 2026-03-14

- Added aggregated log viewing from multiple pods at the Deployment level

## [0.3.61] - 2026-03-14

- Added direct node shell access
- Fixed npm audit vulnerabilities

## [0.3.60] - 2026-03-13

- Added resource icons and tree lines to sidebar navigation
- Fixed EGL display crash on Linux by disabling WebKitGTK compositing

## [0.3.59] - 2026-03-11

- Added user-defined local port option for port forwarding
- Added vet AI code verification integration
- Fixed security vulnerability by updating quinn-proto to 0.11.14
- Updated CI dependencies (actions/github-script v8, trivy-action 0.35.0)

## [0.3.58] - 2026-03-07

- Updated app icon to v2 design
- Added crash resilience system documentation

## [0.3.57] - 2026-03-07

- Fixed macOS crash on startup and after updater restart

## [0.3.56] - 2026-03-07

- Added owner references display in resource detail panel
- Added custom resource navigation and views
- Fixed uncordon action not showing for cordoned nodes
- Improved frontend and Rust test coverage
- Refactored Tauri app bootstrap, setup, and macOS tray into separate modules

## [0.3.55] - 2026-03-04

- Fixed macOS crash when quitting via Cmd+Q and system tray

## [0.3.54] - 2026-03-04

- Fixed main window crashing on close by hiding to system tray instead (macOS)

## [0.3.53] - 2026-03-04

- Added system tray quick access for port-forwarding
- Added post-release CI improvements and Linux support
- Fixed cargo-deny advisory database fetch to use system git
- Updated lucide-react, rmcp, and CI action dependencies

## [0.3.52] - 2026-03-02

- Added full CI/CD publish workflow for all platforms
- Fixed 3 high severity dependency security vulnerabilities

## [0.3.51] - 2026-03-01

- Added port selection popover for multi-port services

## [0.3.50] - 2026-02-28

- Added structured error handling across Rust backend and React frontend
- Migrated OpenSpec to OPSX workflow with expanded skills

## [0.3.49] - 2026-02-25

- Fixed namespace fetching to handle multi-namespace selection individually

## [0.3.48] - 2026-02-24

- Fixed native Codex binary detection for production app compatibility

## [0.3.47] - 2026-02-24

- Added context-aware AI assistant with log selection analysis

## [0.3.46] - 2026-02-24

- Added environment variable value resolution from ConfigMaps, Secrets, and field references

## [0.3.45] - 2026-02-22

- Added smart AI MCP tool optimization for improved token efficiency
- Fixed react-doctor errors and reduced component complexity
- Removed unused react-query dependency and stale Next.js references
- Updated project documentation to reflect Vite/React transition

## [0.3.44] - 2026-02-21

- Added configurable accessible namespaces per cluster

## [0.3.43] - 2026-02-21

- Fixed kubeconfig source path resolution for multi-file setups

## [0.3.42] - 2026-02-20

- Added environment variables display in pod detail panel

## [0.3.41] - 2026-02-19

- Added multi-namespace selection support

## [0.3.40] - 2026-02-19

- Fixed cached resource data not showing on tab switch
- Fixed search query and filter not persisting per tab
- Updated rmcp from 0.14 to 0.15
- Updated monaco-editor from 0.52.2 to 0.55.1
- Updated toml requirement from 0.9 to 1.0 in Rust backend
- Updated globals from 16.5.0 to 17.3.0
- Updated trivy-action from 0.33.1 to 0.34.0

## [0.3.39] - 2026-02-14

- Fixed cluster view layout validation on store rehydration

## [0.3.38] - 2026-02-14

- Refactored home page, sidebar, dashboard, and titlebar into modular feature components
- Refactored Tauri command client into domain-specific modules
- Refactored AI store into modular state and action concerns
- Reorganized layout and tabbar into feature-slice folder structure
- Consolidated updater folder structure
- Updated tech stack documentation from Recharts to uPlot

## [0.3.37] - 2026-02-13

- Added resizable panels and responsive detail UI

## [0.3.36] - 2026-02-13

- Added pod metrics with sparklines and direct kubelet fetching
- Updated Rust `rand` dependency from 0.9 to 0.10
- Reverted ESLint 10.0.0 and globals 17.3.0 bumps due to CI failures

## [0.3.35] - 2026-02-12

- Fixed shell tab management issues

## [0.3.34] - 2026-02-12

- Fixed port forward UI to display the resolved target port instead of the raw port value

## [0.3.33] - 2026-02-11

- Added port forward auto-cleanup and smart reconnect

## [0.3.32] - 2026-02-11

- Added search bar for filtering cluster list

## [0.3.31] - 2026-02-10

- Added resource creation panel with YAML templates

## [0.3.30] - 2026-02-08

- Fixed detail tab not resetting when switching resources via favorites

## [0.3.29] - 2026-02-08

- Fixed UI polish: log selection, detail tabs, Cmd+A, sidebar scroll
- Added supply chain hardening and network audit tooling

## [0.3.28] - 2026-02-08

- Fixed tab limit toast not showing when using Cmd+T/Ctrl+T keyboard shortcut
- Improved SEO for kubeli.dev website
- Migrated public URLs to kubeli.dev domain

## [0.3.27] - 2026-02-08

- Fixed pod status badge localization in pods table

## [0.3.26] - 2026-02-08

- Fixed status filter chip contrast for better readability
- Fixed favorite pod navigation to be actionable

## [0.3.25] - 2026-02-07

- Added clear buttons and scoped Cmd/Ctrl+A behavior to search fields
- Fixed port-forward open icon not working in Tauri sidebar
- Fixed YAML editor cursor/selection issues and added clean copy context menu

## [0.3.24] - 2026-02-06

- Extracted MergeModeSection component for improved readability in KubeconfigTab

## [0.3.23] - 2026-02-06

- Migrated frontend from Next.js to Vite + React for improved Tauri integration and faster development builds

## [0.3.22] - 2026-02-06

- Added YAML editor UX overhaul with edit mode, search, and managedFields filtering
- Fixed pause label for Follow logs button
- Updated Next.js from 16.1.3 to 16.1.6
- Updated React and React DOM from 19.2.3 to 19.2.4
- Updated actions/upload-artifact from 4 to 6
- Removed unused streamingPaused i18n key

## [0.3.21] - 2026-02-05

- Fixed detail pane click handling, events display, content overflow, and locale formatting

## [0.3.20] - 2026-02-05

- Fixed cluster connection to use configured kubeconfig sources instead of defaults
- Fixed cross-namespace pod leaking by restarting watch when namespace changes

## [0.3.19] - 2026-02-04

- Fixed namespace selector not refreshing for newly created namespaces

## [0.3.18] - 2026-02-04

- Fixed filter labels to use proper translation keys for i18n support
- Refactored Kubernetes resource hooks with factory pattern for better maintainability

## [0.3.17] - 2026-02-03

- Added container health details to pod status display for better visibility
- Added automated screenshot capture for all views

## [0.3.16] - 2026-01-31

- Added ability to open pod logs in a new tab

## [0.3.15] - 2026-01-31

- Added kubeconfig sources management
- Added DeepWiki badge to README for enhanced user support

## [0.3.14] - 2026-01-30

- Added adaptive plus button and Cmd+T shortcut to tab bar
- Updated README with download badges for macOS and Windows

## [0.3.13] - 2026-01-30

- Simplified ShortcutsHelpDialog component

## [0.3.12] - 2026-01-29

- Refactored ResourceList and ResourceDetail into modular extracted components

## [0.3.11] - 2026-01-29

- Fixed restart dialog text to clarify it refers to restarting the app, not the computer

## [0.3.10] - 2026-01-29

- Refactored Settings panel into modular components for improved maintainability

## [0.3.9] - 2026-01-29

- Fixed mouse wheel horizontal scroll and grabbing cursor on tabs

## [0.3.8] - 2026-01-28

- Added tab navigation with drag and drop support
- Fixed test warnings by suppressing act() and console.error noise

## [0.3.7] - 2026-01-28

- Refactored LogViewer component into modular architecture
- Fixed comparison pages to reflect Windows support
- Added proposal for performance profiling via `make perf`
- Added proposal for OpenCode and Ollama AI providers

## [0.3.6] - 2026-01-28

- Refactored AI components into modular architecture with dedicated hooks, utilities, and tests

## [0.3.5] - 2026-01-27

- Added custom code quality skills for analysis and refactoring
- Refactored dashboard to modular architecture with factory pattern
- Added 42 Rust unit tests for graph, logs, and MCP modules
- Added comprehensive store tests with test coverage infrastructure
- Split CI backend into separate Lint and Unit Tests jobs
- Moved next/image mock inline to jest.setup.ts
- Removed unused taskmaster configuration

## [0.3.4] - 2026-01-26

- Updated rmcp from 0.13 to 0.14
- Updated Jest and related packages to v30
- Updated lucide-react to 0.563.0
- Updated GitHub Actions (upload-artifact v6, cache v5)
- Added CI workflow to auto-update package-lock.json for Dependabot PRs
- Fixed CI issues with Dependabot PR handling and husky errors
- Added Windows development documentation

## [0.3.3] - 2026-01-24

- Fixed AI analyze button in LogViewer being enabled when no CLI is available

## [0.3.2] - 2026-01-24

Based on the commits provided, here's the changelog entry for version 0.3.2:

- Fixed AI button being enabled when Claude CLI is not installed or authenticated

## [0.3.1] - 2026-01-24

- Fixed window vibrancy transparency on Windows for better readability

## [0.3.0] - 2026-01-24

- Added Windows build support with cross-platform improvements
- Fixed Makefile to load .env before Windows build for signing key
- Fixed build-deploy to build all platforms

## [0.2.43] - 2026-01-24

- Improved trackpad gesture handling for Mac in resource diagram

## [0.2.42] - 2026-01-24

- Fixed invalid template pod in scale-pods sample
- Fixed PV capacity sorting to correctly interpret storage units
- Added website SEO optimization and redesign
- Added Local Testing Lab for simulated Kubernetes environments
- Added automated tests and CI gates
- Updated Rust lint CI job for faster builds

## [0.2.41] - 2026-01-21

- Fixed auto-update check to run only once globally

## [0.2.40] - 2026-01-21

- Fixed auto-check toast stability issue by using useRef for stable toast strings

## [0.2.39] - 2026-01-21

- Fixed i18n translations for update check toast notifications
- Fixed toast display on automatic update check at startup

## [0.2.38] - 2026-01-21

- Fixed loading spinner to show only on the clicked cluster button
- Improved update check toast notification UX
- Fixed delete button icon spacing

## [0.2.37] - 2026-01-20

- Added Flux CD support for HelmReleases and Kustomizations
- Added security scanning with Trivy and Semgrep
- Added SBOM generation for enterprise compliance
- Fixed security scanning configuration and alerts
- Updated Trivy (0.68.1) and Semgrep (1.112.0) versions
- Refactored semgrep suppressions to use config-based rule exclusions

## [0.2.36] - 2026-01-19

- Added pod management enhancements in Dashboard and ResourceList components
- Added Nextra documentation website setup
- Added SBOM generation for npm and Rust dependencies
- Updated preview image in assets

## [0.2.35] - 2026-01-19

- Enhanced resource deletion functionality in ResourceDetail component

## [0.2.34] - 2026-01-19

- Added pod row click handler in Dashboard component
- Fixed DMG download URL to point to GitHub releases
- Updated build-deploy target in Makefile

## [0.2.33] - 2026-01-18

- Added batch log stream updates for improved performance
- Fixed pod watch lifecycle stability
- Updated CI to disable macOS build job
- Added TaskMaster data for project management

## [0.2.32] - 2026-01-17

- Fixed chrono imports in main.rs for macOS app menu functionality

## [0.2.31] - 2026-01-17

- Updated `kube` Rust dependency from 1.1 to 3.0

## [0.2.30] - 2026-01-17

- Added automatic changelog generation with Claude Code CLI
- Fixed copyright year to 2026 in settings and configuration files

## [0.2.29] - 2026-01-17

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

## [0.2.28] - 2026-01-17

- Added **Pre-commit hooks** with Husky and lint-staged for automatic code formatting
- ESLint auto-fix for TypeScript/JavaScript files on commit
- Cargo fmt for Rust files on commit
- Updated all npm dependencies to latest versions
- Improved CI/CD workflow with proper Linux dependencies
- Fixed all Clippy warnings in Rust codebase
- Fixed environment variable loading for values with spaces

## [0.2.25] - 2026-01-17

- Added **MCP Server** (Model Context Protocol) for IDE integration
- One-click installation for Claude Code, Codex, VS Code, and Cursor
- Example prompts dialog with copy functionality for MCP usage
- Automatic dev/production path detection for MCP configuration

## [0.2.24] - 2025-01-16

- Added complete internationalization (i18n) support with English and German translations
- All Dashboard views, table columns, and empty messages are now translatable
- Language can be changed in Settings

## [0.2.23] - 2025-01-16

- Fixed unused provider field warning in AI session management
- Session info now includes which AI provider (Claude/Codex) is being used

## [0.2.21] - 2025-01-15

- Added support for **OpenAI Codex CLI** as alternative AI provider
- Choose between Claude Code CLI or Codex CLI in Settings
- Auto-detection of available AI CLI tools

## [0.2.17] - 2025-01-14

- Configurable update check interval in Settings
- Improved Tauri readiness detection for more reliable startup

## [0.2.15] - 2025-01-14

- Improved auto-update check logic and error handling
- Enhanced settings management and UI preferences

## [0.2.8] - 2025-01-14

- Enhanced CLI path detection for various version managers (nvm, fnm, asdf, volta)
- Updated installation instructions for AI CLI setup

## [0.2.7] - 2025-01-12

- Fixed settings persistence and state rehydration
- Improved vibrancy level validation

## [0.2.5] - 2025-01-12

- Added vibrancy level settings for window blur effect (Off, Standard, High)
- New screenshots and updated homepage layout

## [0.2.4] - 2025-01-12

- Added Monaco editor for YAML viewing and editing
- Enhanced ResourceDetail component with better code display

## [0.2.3] - 2025-01-12

- Added log export functionality in LogViewer
- Enhanced LogViewer component with improved layout
- Expanded default capabilities with additional file system and dialog permissions

## [0.2.1] - 2025-01-12

- Implemented deployment scaling feature
- Enhanced proxy type selection and PATH handling
- Improved port forward browser settings

## [0.2.0] - 2025-01-12

- New landing page built with Astro framework
- Major version bump with stabilized features

## [0.1.x] - 2025-01-01

- AI session history UI for conversations
- Session persistence with SQLite storage
- Permission system for AI tool executions
- Delete confirmation dialogs

## [0.0.x] - 2024-12-30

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

## [0.0.1] - 2024-12-20

### Initial Release

- Multi-cluster Kubernetes management
- Real-time pod watching with Kubernetes watch API
- Resource browser for core Kubernetes resources
- Pod log streaming with filtering and search
- Interactive terminal access to containers
- Port forwarding with status tracking
- Metrics dashboard (CPU/memory visualization)
- Keyboard shortcuts and filter system
- Bulk actions for resources
- Rainbow color coding for namespaces and deployments
- Update notification system
- Port forward browser dialog
- Visual Resource Diagram with React Flow
