# ProcessX

**Understand the Engine Behind Every Computer.**

[![Rust](https://img.shields.io/badge/Rust-1.100%2B-orange?style=flat-square&logo=rust)](https://www.rust-lang.org/)
[![React Dashboard](https://img.shields.io/badge/Dashboard-React%20%2B%20Vite-61DAFB?style=flat-square&logo=react&logoColor=000)](https://mr-faisal-0.github.io/ProcessX/)
[![Serialization](https://img.shields.io/badge/Serialization-Serde%20JSON-2EA44F?style=flat-square)](examples/workload.json)
[![GitHub Pages](https://img.shields.io/badge/Live%20Visualizer-GitHub%20Pages-14b8a6?style=flat-square)](https://mr-faisal-0.github.io/ProcessX/)

> **Live Interactive OS & Gantt Visualizer:** [https://mr-faisal-0.github.io/ProcessX/](https://mr-faisal-0.github.io/ProcessX/)

---

## Problem Statement

Operating systems continuously juggle CPU scheduling, process lifecycle transitions, virtual memory paging, thread synchronization, and deadlock avoidance—yet learners usually see these concepts in isolated textbook chapters without observing how they interact together.

**ProcessX** is a Rust-based operating system process and resource simulator (paired with an interactive React dashboard) that demonstrates process lifecycle transitions, CPU scheduling with Gantt timelines, paged memory allocation, multithreaded synchronization, and deadlock detection/prevention.

> *Note: ProcessX is an educational operating-system simulator, not a replacement for an actual OS or kernel.*

---

## Key Features

| Feature | Implementation |
|---|---|
| **Process Creation & Termination** | Create PCBs (`ProcessControlBlock`) with PID, arrival time, CPU burst, priority, and memory footprint; terminate cleanly or release memory |
| **Five-State Process Lifecycle** | Validated state machine (`NEW`, `READY`, `RUNNING`, `WAITING`, `TERMINATED`) supporting preemption (`RUNNING -> READY`) and I/O blocking/waking |
| **CPU Scheduling Algorithms** | **FCFS** (non-preemptive), **SJF** (shortest job first), and **Round Robin** (preemptive with configurable time quantum) |
| **ASCII & Interactive Gantt Charts** | Visual execution timelines with IDLE gap handling, waiting time, turnaround time, response time, CPU utilization %, and context switches |
| **Paged Memory Management** | Fixed-size physical RAM frames (`PagingMemoryManager`), per-process `PageTable` mappings, virtual-to-physical address translation, and internal fragmentation tracking |
| **Allocation Strategy Comparison** | Side-by-side contiguous allocator benchmark (**First-Fit**, **Best-Fit**, **Worst-Fit**) with hole coalescing and external fragmentation metrics |
| **Synchronization & Multithreading** | Real Rust `std::thread` workers synchronized via `Arc<(Mutex<SharedPool>, Condvar)>` and `mpsc` event streams |
| **Deadlock Detection & Avoidance** | Wait-For Resource Allocation Graph (RAG) cycle detection + non-blocking `try_lock` circular-wait probe, canonical lock-ordering prevention, and **Banker's Algorithm** safety checker |
| **JSON Serialization** | Load custom workloads from JSON (`examples/workload.json`) and export complete simulation telemetry via `serde` / `serde_json` |

---

## Process Lifecycle Model

```mermaid
stateDiagram-v2
    [*] --> NEW
    NEW --> READY: Admit
    READY --> RUNNING: Dispatch
    RUNNING --> READY: Preempt (Quantum Expired)
    RUNNING --> WAITING: I/O Wait
    WAITING --> READY: I/O Complete
    RUNNING --> TERMINATED: Exit / Kill
    NEW --> TERMINATED: Kill
    READY --> TERMINATED: Kill
    WAITING --> TERMINATED: Kill
```

---

## Example Demonstration (`P1`, `P2`, `P3`)

Default demonstration workload:

| Process | Arrival Time | CPU Burst | Memory (KB) |
|---|---|---|---|
| `P1` | `0` | `5` | `128` |
| `P2` | `1` | `3` | `192` |
| `P3` | `2` | `4` | `256` |

### FCFS Execution
- **Sequence:** `P1 (0..5) -> P2 (5..8) -> P3 (8..12)`
- **Avg Waiting Time:** `3.33` | **Avg Turnaround Time:** `7.33` | **CPU Utilization:** `100.00%` | **Context Switches:** `2`

### Round Robin (`Quantum = 2`)
- **Sequence:** `P1 (0..2) -> P2 (2..4) -> P3 (4..6) -> P1 (6..8) -> P2 (8..9) -> P3 (9..11) -> P1 (11..12)`
- **Avg Waiting Time:** `5.67` | **Avg Turnaround Time:** `9.67` | **CPU Utilization:** `100.00%` | **Context Switches:** `6`

---

## Technology Stack

| Layer | Technology |
|---|---|
| **Primary Language** | Rust (2021 Edition) |
| **Core Data Structures** | `Vec`, `HashMap`, `VecDeque`, `HashSet` |
| **Concurrency** | `std::thread`, `Arc`, `Mutex`, `Condvar`, `std::sync::mpsc` |
| **Serialization** | `serde`, `serde_json` |
| **Terminal UI** | Interactive CLI Menu & ASCII Gantt / Frame Map Renderer |
| **Web Visualization** | React + Vite Dashboard (published to GitHub Pages via `docs/`) |
| **Testing** | Rust Built-in Test Framework (`cargo test`) |

---

## Quick Start

### 1. Build & Run Rust Tests
```bash
cargo test
```

### 2. Run Terminal Simulator
Interactive menu mode:
```bash
cargo run
```

Direct CLI commands:
```bash
# Full specification demo (FCFS, SJF, RR, Paging, Fit Comparison, Deadlock, Threads)
cargo run -- demo

# Individual schedulers
cargo run -- schedule fcfs
cargo run -- schedule sjf
cargo run -- schedule rr 2

# Load custom JSON workload
cargo run -- workload examples/workload.json

# Memory paging & First/Best/Worst-Fit comparison
cargo run -- memory

# Deadlock cycle detection, ordered lock prevention & Banker's check
cargo run -- deadlock

# Multithreaded synchronization demo
cargo run -- sync

# Export complete simulation report to JSON
cargo run -- export-json processx_report.json
```

### 3. Run or Rebuild React Dashboard
```bash
cd dashboard
npm install
npm run dev      # Local dev server
npm run build    # Builds static bundle into ../docs for GitHub Pages
```

---

## Project Structure

```text
ProcessX/
├── Cargo.toml
├── LICENSE
├── README.md
├── examples/
│   └── workload.json
├── src/
│   ├── lib.rs
│   ├── main.rs
│   ├── process.rs        # PCB, 5-state transitions, ready queue & audit logs
│   ├── scheduler.rs      # FCFS, SJF, Round Robin & Gantt metrics
│   ├── memory.rs         # Paging, address translation & First/Best/Worst-Fit comparison
│   ├── concurrency.rs    # Rust threads, Mutex/Condvar, Deadlock RAG & Banker's Algorithm
│   └── ui.rs             # ASCII Gantt renderer & interactive terminal console
├── tests/
│   └── integration_tests.rs
├── dashboard/            # React + Vite interactive OS visualization app
└── docs/                 # Production GitHub Pages static bundle
```

---

## CV-Ready Project Description

> **ProcessX – Operating System Process & Resource Simulator**
> Developed a Rust-based operating system simulator to demonstrate process lifecycle management, CPU scheduling, and memory allocation. Implemented FCFS, SJF, and Round Robin scheduling, process-state transitions, simulated paging, and resource management. Used Rust's ownership model and concurrency primitives to build reliable systems-level components.
